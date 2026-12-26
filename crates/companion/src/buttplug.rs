use std::collections::HashMap;
use std::io::ErrorKind;
use std::net::TcpStream;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Error as WsError, Message, WebSocket};

use crate::protocol::{BpDeviceInfo, Event, emit};

pub enum BpCmd {
    Connect { url: String, auto_scan: bool },
    Disconnect,
    Scan(bool),
    Vibrate { intensity: f32, disabled_devices: Vec<String> },
    Stop,
    Shutdown,
}

#[derive(Clone, Debug)]
struct Device {
    index: u32,
    name: String,
    scalar_vibrate_indices: Vec<u32>,
    legacy_vibrate_count: u32,
}

impl Device {
    fn vibrator_count(&self) -> usize {
        if !self.scalar_vibrate_indices.is_empty() {
            self.scalar_vibrate_indices.len()
        } else {
            self.legacy_vibrate_count as usize
        }
    }
}

struct Session {
    ws: WebSocket<MaybeTlsStream<TcpStream>>,
    next_id: u64,
    server_name: String,
    scanning: bool,
    ping_interval: Option<Duration>,
    last_ping: Instant,
    devices: Vec<Device>,
    last_sent: HashMap<u32, f32>,
    pending_vibrate: Option<(f32, Vec<String>)>,
}

impl Session {
    fn next_msg_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn send_json(&mut self, payload: Value) -> Result<(), String> {
        let text = payload.to_string();
        self.ws
            .send(Message::Text(text.into()))
            .map_err(|e| format!("WebSocket send failed: {e}"))
    }

    fn send_stop_all(&mut self) {
        self.pending_vibrate = None;
        let id = self.next_msg_id();
        let _ = self.send_json(json!([{"StopAllDevices": {"Id": id}}]));
        for dev in &self.devices {
            self.last_sent.insert(dev.index, 0.0);
        }
    }

    fn send_vibrate(&mut self, intensity: f32, disabled_devices: &[String]) -> Result<(), String> {
        let target = intensity.clamp(0.0, 1.0);
        if target > 0.0 {
            self.pending_vibrate = Some((target, disabled_devices.to_vec()));
        } else {
            self.pending_vibrate = None;
        }
        let devices = self.devices.clone();
        for dev in &devices {
            if dev.vibrator_count() == 0 {
                continue;
            }
            let disabled = disabled_devices.iter().any(|n| n == &dev.name);
            let want = if disabled { 0.0 } else { target };
            let prev = self.last_sent.get(&dev.index).copied().unwrap_or(-1.0);
            if (prev - want).abs() < 0.005 && !(want == 0.0 && prev > 0.0) {
                continue;
            }

            let id = self.next_msg_id();
            if !dev.scalar_vibrate_indices.is_empty() {
                let scalars: Vec<Value> = dev
                    .scalar_vibrate_indices
                    .iter()
                    .map(|&idx| {
                        json!({
                            "Index": idx,
                            "Scalar": want,
                            "ActuatorType": "Vibrate"
                        })
                    })
                    .collect();
                self.send_json(json!([{
                    "ScalarCmd": {
                        "Id": id,
                        "DeviceIndex": dev.index,
                        "Scalars": scalars
                    }
                }]))?;
            } else if dev.legacy_vibrate_count > 0 {
                let speeds: Vec<Value> = (0..dev.legacy_vibrate_count)
                    .map(|idx| json!({ "Index": idx, "Speed": want }))
                    .collect();
                self.send_json(json!([{
                    "VibrateCmd": {
                        "Id": id,
                        "DeviceIndex": dev.index,
                        "Speeds": speeds
                    }
                }]))?;
            }
            self.last_sent.insert(dev.index, want);
        }
        Ok(())
    }

    fn emit_devices(&self) {
        let devices = self
            .devices
            .iter()
            .map(|d| BpDeviceInfo {
                index: d.index,
                name: d.name.clone(),
                vibrator_count: d.vibrator_count(),
            })
            .collect();
        emit(&Event::ButtplugDevices { devices });
    }

    fn emit_status(&self, state: &str, error: Option<String>) {
        emit(&Event::ButtplugStatus {
            state: state.to_owned(),
            server_name: self.server_name.clone(),
            scanning: self.scanning,
            error,
        });
    }

    fn handle_incoming(&mut self, text: &str) {
        let Ok(Value::Array(items)) = serde_json::from_str::<Value>(text) else {
            return;
        };
        let mut devices_changed = false;
        let mut status_changed = false;
        for item in items {
            let Some(obj) = item.as_object() else {
                continue;
            };
            if let Some(info) = obj.get("ServerInfo") {
                if let Some(name) = info.get("ServerName").and_then(|v| v.as_str()) {
                    self.server_name = name.to_owned();
                }
                if let Some(max_ping) = info.get("MaxPingTime").and_then(|v| v.as_u64())
                    && max_ping > 0
                {
                    let half = (max_ping / 2).max(100);
                    self.ping_interval = Some(Duration::from_millis(half));
                }
                status_changed = true;
            } else if let Some(list) = obj.get("DeviceList") {
                self.devices.clear();
                if let Some(arr) = list.get("Devices").and_then(|v| v.as_array()) {
                    for dev in arr {
                        if let Some(parsed) = parse_device(dev) {
                            eprintln!(
                                "[INFO] [buttplug] device in list: #{} '{}' ({} vibrator(s))",
                                parsed.index,
                                parsed.name,
                                parsed.vibrator_count()
                            );
                            self.devices.push(parsed);
                        }
                    }
                }
                self.last_sent.clear();
                devices_changed = true;
            } else if let Some(dev) = obj.get("DeviceAdded") {
                if let Some(parsed) = parse_device(dev) {
                    eprintln!(
                        "[INFO] [buttplug] device added: #{} '{}' ({} vibrator(s))",
                        parsed.index,
                        parsed.name,
                        parsed.vibrator_count()
                    );
                    self.devices.retain(|d| d.index != parsed.index);
                    self.last_sent.remove(&parsed.index);
                    self.devices.push(parsed);
                    self.devices.sort_by_key(|d| d.index);
                    devices_changed = true;
                }
            } else if let Some(rem) = obj.get("DeviceRemoved") {
                if let Some(idx) = rem.get("DeviceIndex").and_then(|v| v.as_u64()) {
                    if let Some(old) = self.devices.iter().find(|d| u64::from(d.index) == idx) {
                        eprintln!("[INFO] [buttplug] device removed: #{} '{}'", old.index, old.name);
                    }
                    self.devices.retain(|d| u64::from(d.index) != idx);
                    self.last_sent.remove(&(idx as u32));
                    devices_changed = true;
                }
            } else if obj.contains_key("ScanningFinished") {
                self.scanning = false;
                status_changed = true;
            } else if let Some(err) = obj.get("Error") {
                let msg = err
                    .get("ErrorMessage")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Unknown Buttplug error");
                eprintln!("[WARN] [buttplug] server error: {msg}");
            }
        }
        if devices_changed {
            self.emit_devices();
            if let Some((intensity, disabled)) = self.pending_vibrate.clone()
                && intensity > 0.0
                && !self.devices.is_empty()
            {
                let _ = self.send_vibrate(intensity, &disabled);
            }
        }
        if status_changed {
            self.emit_status("connected", None);
        }
    }
}

fn parse_device(v: &Value) -> Option<Device> {
    let index = v.get("DeviceIndex")?.as_u64()? as u32;
    let name = v
        .get("DeviceName")
        .and_then(|n| n.as_str())
        .unwrap_or("Unnamed Device")
        .to_owned();
    let msgs = v.get("DeviceMessages").and_then(|m| m.as_object());

    let mut scalar_vibrate_indices = Vec::new();
    let mut legacy_vibrate_count = 0u32;

    if let Some(msgs) = msgs {
        if let Some(scalars) = msgs.get("ScalarCmd").and_then(|s| s.as_array()) {
            for (pos, entry) in scalars.iter().enumerate() {
                let act = entry
                    .get("ActuatorType")
                    .and_then(|a| a.as_str())
                    .unwrap_or("Vibrate");
                if act.eq_ignore_ascii_case("Vibrate") {
                    let idx = entry
                        .get("Index")
                        .and_then(|i| i.as_u64())
                        .map_or(pos as u32, |i| i as u32);
                    scalar_vibrate_indices.push(idx);
                }
            }
        }
        if let Some(vib) = msgs.get("VibrateCmd") {
            legacy_vibrate_count = vib
                .get("FeatureCount")
                .and_then(|c| c.as_u64())
                .unwrap_or(0) as u32;
        }
    }

    Some(Device {
        index,
        name,
        scalar_vibrate_indices,
        legacy_vibrate_count,
    })
}

fn set_stream_timeout(stream: &MaybeTlsStream<TcpStream>, timeout: Option<Duration>) {
    match stream {
        MaybeTlsStream::Plain(s) => {
            let _ = s.set_read_timeout(timeout);
        }
        MaybeTlsStream::Rustls(s) => {
            let _ = s.sock.set_read_timeout(timeout);
        }
        _ => {}
    }
}

fn connect_session(url: &str, auto_scan: bool) -> Result<Session, String> {
    emit(&Event::ButtplugStatus {
        state: "connecting".into(),
        server_name: String::new(),
        scanning: false,
        error: None,
    });
    let (mut ws, _) = tungstenite::connect(url).map_err(|e| format!("Connect failed: {e}"))?;
    set_stream_timeout(ws.get_ref(), Some(Duration::from_millis(25)));

    ws.send(Message::Text(
        json!([{
            "RequestServerInfo": {
                "Id": 1,
                "ClientName": "Booty Bang Buzz Mod",
                "MessageVersion": 3
            }
        }])
        .to_string()
        .into(),
    ))
    .map_err(|e| format!("Handshake send failed: {e}"))?;

    let mut session = Session {
        ws,
        next_id: 2,
        server_name: "Intiface".into(),
        scanning: false,
        ping_interval: None,
        last_ping: Instant::now(),
        devices: Vec::new(),
        last_sent: HashMap::new(),
        pending_vibrate: None,
    };

    // Wait briefly for ServerInfo.
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        match session.ws.read() {
            Ok(Message::Text(txt)) => {
                session.handle_incoming(&txt);
                break;
            }
            Ok(Message::Close(_)) => return Err("Server closed connection during handshake".into()),
            Ok(_) => {}
            Err(WsError::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(e) => return Err(format!("Handshake read failed: {e}")),
        }
    }

    let id_list = session.next_msg_id();
    session.send_json(json!([{"RequestDeviceList": {"Id": id_list}}]))?;
    // Give the server a brief moment to return the initial DeviceList right away.
    let list_deadline = Instant::now() + Duration::from_millis(200);
    while Instant::now() < list_deadline {
        match session.ws.read() {
            Ok(Message::Text(txt)) => {
                session.handle_incoming(&txt);
                if txt.contains("DeviceList") {
                    break;
                }
            }
            Ok(_) => {}
            Err(WsError::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
            {
                break;
            }
            Err(_) => break,
        }
    }
    if auto_scan {
        let id_scan = session.next_msg_id();
        if session
            .send_json(json!([{"StartScanning": {"Id": id_scan}}]))
            .is_ok()
        {
            session.scanning = true;
        }
    }
    session.emit_status("connected", None);
    Ok(session)
}

pub fn run(rx: Receiver<BpCmd>) {
    let mut session: Option<Session> = None;

    loop {
        if let Some(sess) = session.as_mut() {
            // Drain incoming WebSocket frames without blocking long.
            loop {
                match sess.ws.read() {
                    Ok(Message::Text(txt)) => sess.handle_incoming(&txt),
                    Ok(Message::Ping(data)) => {
                        let _ = sess.ws.send(Message::Pong(data));
                    }
                    Ok(Message::Close(_)) => {
                        emit(&Event::ButtplugDevices { devices: vec![] });
                        emit(&Event::ButtplugStatus {
                            state: "disconnected".into(),
                            server_name: String::new(),
                            scanning: false,
                            error: Some("Server closed connection".into()),
                        });
                        session = None;
                        break;
                    }
                    Ok(_) => {}
                    Err(WsError::Io(e))
                        if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
                    {
                        break;
                    }
                    Err(e) => {
                        emit(&Event::ButtplugDevices { devices: vec![] });
                        emit(&Event::ButtplugStatus {
                            state: "error".into(),
                            server_name: String::new(),
                            scanning: false,
                            error: Some(format!("Connection lost: {e}")),
                        });
                        session = None;
                        break;
                    }
                }
            }
        }

        // Send periodic Buttplug Ping if MaxPingTime was requested by server.
        if let Some(sess) = session.as_mut()
            && let Some(interval) = sess.ping_interval
            && sess.last_ping.elapsed() >= interval
        {
            let id = sess.next_msg_id();
            if sess.send_json(json!([{"Ping": {"Id": id}}])).is_err() {
                session = None;
                emit(&Event::ButtplugDevices { devices: vec![] });
                emit(&Event::ButtplugStatus {
                    state: "error".into(),
                    server_name: String::new(),
                    scanning: false,
                    error: Some("Ping failed".into()),
                });
            } else {
                sess.last_ping = Instant::now();
            }
        }

        // Process pending commands; coalesce rapid Vibrate commands so only the newest runs.
        let first_cmd = if session.is_some() {
            match rx.try_recv() {
                Ok(c) => Some(c),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => break,
            }
        } else {
            match rx.recv() {
                Ok(c) => Some(c),
                Err(_) => break,
            }
        };

        if let Some(cmd) = first_cmd {
            let mut batch = vec![cmd];
            while let Ok(more) = rx.try_recv() {
                batch.push(more);
            }

            let mut latest_vibrate: Option<(f32, Vec<String>)> = None;
            let mut should_exit = false;

            for c in batch {
                match c {
                    BpCmd::Shutdown => {
                        if let Some(mut sess) = session.take() {
                            sess.send_stop_all();
                            let _ = sess.ws.close(None);
                        }
                        should_exit = true;
                        break;
                    }
                    BpCmd::Disconnect => {
                        latest_vibrate = None;
                        if let Some(mut sess) = session.take() {
                            sess.send_stop_all();
                            let _ = sess.ws.close(None);
                        }
                        emit(&Event::ButtplugDevices { devices: vec![] });
                        emit(&Event::ButtplugStatus {
                            state: "disconnected".into(),
                            server_name: String::new(),
                            scanning: false,
                            error: None,
                        });
                    }
                    BpCmd::Connect { url, auto_scan } => {
                        latest_vibrate = None;
                        if let Some(mut sess) = session.take() {
                            sess.send_stop_all();
                            let _ = sess.ws.close(None);
                        }
                        match connect_session(&url, auto_scan) {
                            Ok(s) => session = Some(s),
                            Err(err) => {
                                emit(&Event::ButtplugDevices { devices: vec![] });
                                emit(&Event::ButtplugStatus {
                                    state: "error".into(),
                                    server_name: String::new(),
                                    scanning: false,
                                    error: Some(err),
                                });
                            }
                        }
                    }
                    BpCmd::Scan(scanning) => {
                        if let Some(sess) = session.as_mut() {
                            let id = sess.next_msg_id();
                            let msg = if scanning {
                                json!([{"StartScanning": {"Id": id}}])
                            } else {
                                json!([{"StopScanning": {"Id": id}}])
                            };
                            if sess.send_json(msg).is_ok() {
                                sess.scanning = scanning;
                                sess.emit_status("connected", None);
                            }
                        }
                    }
                    BpCmd::Stop => {
                        latest_vibrate = None;
                        if let Some(sess) = session.as_mut() {
                            sess.send_stop_all();
                        }
                    }
                    BpCmd::Vibrate {
                        intensity,
                        disabled_devices,
                    } => {
                        latest_vibrate = Some((intensity, disabled_devices));
                    }
                }
            }

            if should_exit {
                break;
            }

            if let Some((intensity, disabled)) = latest_vibrate
                && let Some(sess) = session.as_mut()
                && let Err(err) = sess.send_vibrate(intensity, &disabled)
            {
                emit(&Event::ButtplugDevices { devices: vec![] });
                emit(&Event::ButtplugStatus {
                    state: "error".into(),
                    server_name: String::new(),
                    scanning: false,
                    error: Some(err),
                });
                session = None;
            }
        }
    }
}
