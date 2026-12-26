use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::fd::AsFd;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use pengvin_mod::{Host, LogLevel};
use serde::{Deserialize, Serialize};

use crate::logging;

static COMPANION_BYTES: &[u8] = include_bytes!(env!("BOOTY_BANG_BUZZ_COMPANION"));

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum BpConnectionState {
    #[default]
    Disconnected,
    Connecting,
    Connected,
    Error,
}

impl BpConnectionState {
    pub const fn label(&self) -> &'static str {
        match self {
            Self::Disconnected => "Disconnected",
            Self::Connecting => "Connecting...",
            Self::Connected => "Connected",
            Self::Error => "Error",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BpDeviceInfo {
    #[serde(rename = "index")]
    pub index: u32,
    pub name: String,
    pub vibrator_count: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OsShockerInfo {
    pub id: String,
    pub name: String,
    pub hub_name: String,
    pub paused: bool,
    pub can_shock: bool,
    pub can_vibrate: bool,
    pub can_sound: bool,
}

#[derive(Debug, Clone, Default)]
pub struct CompanionStatus {
    pub bp_state: BpConnectionState,
    pub bp_server_name: String,
    pub bp_scanning: bool,
    pub bp_error: Option<String>,
    pub bp_devices: Vec<BpDeviceInfo>,
    pub os_shockers: Vec<OsShockerInfo>,
    pub os_last_status: Option<String>,
    pub os_last_error: Option<String>,
    pub os_fetching: bool,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "ev", rename_all = "snake_case")]
enum IncomingEvent {
    ButtplugStatus {
        state: String,
        server_name: String,
        scanning: bool,
        error: Option<String>,
    },
    ButtplugDevices {
        devices: Vec<BpDeviceInfo>,
    },
    OpenshockShockers {
        ok: bool,
        shockers: Vec<OsShockerInfo>,
        error: Option<String>,
    },
    OpenshockResult {
        ok: bool,
        tag: String,
        status: u16,
        error: Option<String>,
    },
}

#[derive(Serialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum OutgoingCommand<'a> {
    ButtplugConnect {
        url: &'a str,
        auto_scan: bool,
    },
    ButtplugDisconnect,
    ButtplugScan {
        scanning: bool,
    },
    ButtplugVibrate {
        intensity: f32,
        disabled_devices: &'a [String],
    },
    ButtplugStop,
    OpenshockFetch {
        base_url: &'a str,
        token: &'a str,
    },
    OpenshockControl {
        base_url: &'a str,
        token: &'a str,
        shocker_ids: &'a [String],
        kind: &'a str,
        intensity: u8,
        duration_ms: u32,
        tag: &'a str,
    },
    Shutdown,
}

pub struct CompanionShared {
    host: Host,
    pub status: Mutex<CompanionStatus>,
    pub pending_os_sync: Mutex<Option<Vec<OsShockerInfo>>>,
    pub pending_toasts: Mutex<Vec<String>>,
}

impl CompanionShared {
    fn push_toast(&self, msg: String) {
        self.pending_toasts
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(msg);
    }
}

pub struct CompanionBridge {
    host: Host,
    bin_path: Mutex<Option<PathBuf>>,
    tx: Mutex<Option<Sender<String>>>,
    ended: Mutex<Option<Arc<AtomicBool>>>,
    last_start_attempt: Mutex<Option<Instant>>,
    pub shared: Arc<CompanionShared>,
}

impl CompanionBridge {
    pub fn new(host: Host) -> Self {
        Self {
            host,
            bin_path: Mutex::new(None),
            tx: Mutex::new(None),
            ended: Mutex::new(None),
            last_start_attempt: Mutex::new(None),
            shared: Arc::new(CompanionShared {
                host,
                status: Mutex::new(CompanionStatus::default()),
                pending_os_sync: Mutex::new(None),
                pending_toasts: Mutex::new(Vec::new()),
            }),
        }
    }

    fn ensure_binary(&self) -> Result<PathBuf, String> {
        let mut guard = self.bin_path.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(p) = guard.as_ref()
            && p.is_file()
        {
            return Ok(p.clone());
        }
        let mod_dir = self.host.mod_dir();
        if !mod_dir.is_empty() {
            let bundled = Path::new(mod_dir).join("booty-bang-buzz-companion");
            if bundled.is_file() {
                *guard = Some(bundled.clone());
                return Ok(bundled);
            }
        }
        let data_dir = self.host.data_dir();
        if data_dir.is_empty() {
            return Err("No data_dir available to unpack companion binary".into());
        }
        let dst = Path::new(data_dir).join("booty-bang-buzz-companion");
        unpack_binary(&dst, COMPANION_BYTES)
            .map_err(|e| format!("Failed to unpack companion to {}: {e}", dst.display()))?;
        *guard = Some(dst.clone());
        Ok(dst)
    }

    fn ensure_running(&self) -> Result<(), String> {
        {
            let tx_guard = self.tx.lock().unwrap_or_else(|e| e.into_inner());
            let ended_guard = self.ended.lock().unwrap_or_else(|e| e.into_inner());
            if tx_guard.is_some()
                && ended_guard
                    .as_ref()
                    .is_some_and(|flag| !flag.load(Ordering::Acquire))
            {
                return Ok(());
            }
        }

        {
            let mut last = self
                .last_start_attempt
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if let Some(t) = *last
                && t.elapsed() < Duration::from_secs(2)
            {
                return Err("Companion restarting, please wait".into());
            }
            *last = Some(Instant::now());
        }

        let bin = self.ensure_binary()?;
        let bin_str = bin
            .to_str()
            .ok_or_else(|| "Companion path is not valid UTF-8".to_owned())?;

        let (read_pipe, mut write_pipe) =
            std::io::pipe().map_err(|e| format!("Failed to create companion pipe: {e}"))?;

        let started = self
            .host
            .programs()
            .start(&[bin_str], Some(read_pipe.as_fd()), 0, true)
            .map_err(|e| format!("Failed to launch companion (network=true required): {e}"))?;
        drop(read_pipe);

        logging::info(
            self.host,
            &format!(
                "Booty Bang Buzz Mod: launched network companion (pid={})",
                started.pid
            ),
        );

        let ended = Arc::new(AtomicBool::new(false));
        let ended_out = Arc::clone(&ended);
        let (cmd_tx, cmd_rx) = mpsc::channel::<String>();

        thread::Builder::new()
            .name("bbbb-companion-in".into())
            .spawn(move || {
                while let Ok(line) = cmd_rx.recv() {
                    if writeln!(write_pipe, "{line}").is_err() || write_pipe.flush().is_err() {
                        break;
                    }
                }
            })
            .map_err(|e| format!("Failed to spawn writer thread: {e}"))?;

        // Stdout event reader.
        let host = self.host;
        let shared = Arc::clone(&self.shared);
        let out_handle = thread::Builder::new()
            .name("bbbb-companion-out".into())
            .spawn(move || {
                for line in BufReader::new(started.output).lines().map_while(Result::ok) {
                    shared.handle_event_line(&line);
                }
                ended_out.store(true, Ordering::Release);
            });

        let err_handle = thread::Builder::new()
            .name("bbbb-companion-err".into())
            .spawn(move || {
                for line in BufReader::new(started.errors).lines().map_while(Result::ok) {
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    let (level, text) = if let Some(rest) = trimmed.strip_prefix("[INFO] ") {
                        (LogLevel::Info, rest)
                    } else if let Some(rest) = trimmed.strip_prefix("[WARN] ") {
                        (LogLevel::Warn, rest)
                    } else {
                        (LogLevel::Warn, trimmed)
                    };
                    logging::log(host, level, &format!("booty-bang-buzz-companion: {text}"));
                }
            });

        // Detach reader handles; shutdown closes `tx` which terminates the child and closes stdout/stderr.
        let _ = out_handle;
        let _ = err_handle;

        *self.tx.lock().unwrap_or_else(|e| e.into_inner()) = Some(cmd_tx);
        *self.ended.lock().unwrap_or_else(|e| e.into_inner()) = Some(ended);
        Ok(())
    }

    fn send(&self, cmd: &OutgoingCommand<'_>) -> Result<(), String> {
        self.ensure_running()?;
        let line = serde_json::to_string(cmd).map_err(|e| format!("Serialize error: {e}"))?;
        let tx_guard = self.tx.lock().unwrap_or_else(|e| e.into_inner());
        let Some(tx) = tx_guard.as_ref() else {
            return Err("Companion channel closed".into());
        };
        tx.send(line)
            .map_err(|_| "Companion channel disconnected".to_owned())
    }

    pub fn buttplug_connect(&self, url: &str, auto_scan: bool) -> Result<(), String> {
        self.send(&OutgoingCommand::ButtplugConnect { url, auto_scan })
    }

    pub fn buttplug_disconnect(&self) {
        if self.is_running() {
            let _ = self.send(&OutgoingCommand::ButtplugDisconnect);
        }
        let mut st = self.shared.status.lock().unwrap_or_else(|e| e.into_inner());
        st.bp_state = BpConnectionState::Disconnected;
        st.bp_scanning = false;
        st.bp_devices.clear();
        st.bp_error = None;
    }

    pub fn buttplug_scan(&self, scanning: bool) -> Result<(), String> {
        self.send(&OutgoingCommand::ButtplugScan { scanning })
    }

    pub fn buttplug_vibrate(&self, intensity: f32, disabled_devices: &[String]) {
        if !self.is_running() {
            return;
        }
        let _ = self.send(&OutgoingCommand::ButtplugVibrate {
            intensity,
            disabled_devices,
        });
    }

    pub fn buttplug_stop(&self) {
        if self.is_running() {
            let _ = self.send(&OutgoingCommand::ButtplugStop);
        }
    }

    pub fn openshock_fetch(&self, base_url: &str, token: &str) -> Result<(), String> {
        {
            let mut st = self.shared.status.lock().unwrap_or_else(|e| e.into_inner());
            st.os_fetching = true;
            st.os_last_error = None;
            st.os_last_status = Some("Fetching shockers...".into());
        }
        if let Err(e) = self.send(&OutgoingCommand::OpenshockFetch { base_url, token }) {
            let mut st = self.shared.status.lock().unwrap_or_else(|e| e.into_inner());
            st.os_fetching = false;
            st.os_last_error = Some(e.clone());
            return Err(e);
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn openshock_control(
        &self,
        base_url: &str,
        token: &str,
        shocker_ids: &[String],
        kind: &str,
        intensity: u8,
        duration_ms: u32,
        tag: &str,
    ) -> Result<(), String> {
        self.send(&OutgoingCommand::OpenshockControl {
            base_url,
            token,
            shocker_ids,
            kind,
            intensity,
            duration_ms,
            tag,
        })
    }

    pub fn is_running(&self) -> bool {
        let tx = self.tx.lock().unwrap_or_else(|e| e.into_inner());
        let ended = self.ended.lock().unwrap_or_else(|e| e.into_inner());
        tx.is_some()
            && ended
                .as_ref()
                .is_some_and(|flag| !flag.load(Ordering::Acquire))
    }

    pub fn shutdown(&self) {
        if let Some(tx) = self.tx.lock().unwrap_or_else(|e| e.into_inner()).take() {
            if let Ok(line) = serde_json::to_string(&OutgoingCommand::Shutdown) {
                let _ = tx.send(line);
            }
            drop(tx);
        }
    }
}

impl CompanionShared {
    fn handle_event_line(&self, line: &str) {
        let Ok(ev) = serde_json::from_str::<IncomingEvent>(line) else {
            return;
        };
        match ev {
            IncomingEvent::ButtplugStatus {
                state,
                server_name,
                scanning,
                error,
            } => {
                let new_state = match state.as_str() {
                    "connecting" => BpConnectionState::Connecting,
                    "connected" => BpConnectionState::Connected,
                    "error" => BpConnectionState::Error,
                    _ => BpConnectionState::Disconnected,
                };
                let (was_connected, server_label) = {
                    let mut st = self.status.lock().unwrap_or_else(|e| e.into_inner());
                    let prev = st.bp_state.clone();
                    st.bp_state = new_state.clone();
                    st.bp_server_name = server_name.clone();
                    st.bp_scanning = scanning;
                    st.bp_error = error.clone();
                    let label = if server_name.is_empty() {
                        "Intiface".to_owned()
                    } else {
                        server_name
                    };
                    (prev == BpConnectionState::Connected, label)
                };

                if !was_connected && new_state == BpConnectionState::Connected {
                    logging::info(
                        self.host,
                        &format!("Booty Bang Buzz Mod: Connected to {server_label}"),
                    );
                    self.push_toast(format!("Booty Bang Buzz Mod: Connected to {server_label}"));
                } else if was_connected && new_state != BpConnectionState::Connected {
                    logging::info(
                        self.host,
                        &format!("Booty Bang Buzz Mod: Disconnected from {server_label}"),
                    );
                    self.push_toast(format!(
                        "Booty Bang Buzz Mod: Disconnected from {server_label}"
                    ));
                }

                if let Some(err) = error {
                    logging::warn(self.host, &format!("Booty Bang Buzz Mod Buttplug: {err}"));
                }
            }
            IncomingEvent::ButtplugDevices { devices } => {
                let prev = {
                    let mut st = self.status.lock().unwrap_or_else(|e| e.into_inner());
                    std::mem::replace(&mut st.bp_devices, devices.clone())
                };
                for d in &devices {
                    let newly_connected = !prev
                        .iter()
                        .any(|old| old.index == d.index && old.name == d.name);
                    if newly_connected {
                        let plural = if d.vibrator_count == 1 { "" } else { "s" };
                        let msg = if d.vibrator_count > 0 {
                            format!(
                                "Booty Bang Buzz Mod: Device connected - {} ({} motor{})",
                                d.name, d.vibrator_count, plural
                            )
                        } else {
                            format!(
                                "Booty Bang Buzz Mod: Device connected - {} (no vibrate motors reported)",
                                d.name
                            )
                        };
                        logging::info(self.host, &msg);
                        self.push_toast(msg);
                    }
                }
                for old in &prev {
                    let removed = !devices
                        .iter()
                        .any(|d| d.index == old.index && d.name == old.name);
                    if removed {
                        let msg =
                            format!("Booty Bang Buzz Mod: Device disconnected - {}", old.name);
                        logging::info(self.host, &msg);
                        self.push_toast(msg);
                    }
                }
            }
            IncomingEvent::OpenshockShockers {
                ok,
                shockers,
                error,
            } => {
                {
                    let mut st = self.status.lock().unwrap_or_else(|e| e.into_inner());
                    st.os_fetching = false;
                    if ok {
                        st.os_shockers = shockers.clone();
                        st.os_last_error = None;
                        st.os_last_status = Some(format!("Fetched {} shocker(s)", shockers.len()));
                    } else {
                        st.os_last_error = error.clone();
                        st.os_last_status = Some("Fetch failed".into());
                    }
                }
                if ok {
                    *self
                        .pending_os_sync
                        .lock()
                        .unwrap_or_else(|e| e.into_inner()) = Some(shockers);
                    self.push_toast("Booty Bang Buzz Mod: OpenShock shockers updated".into());
                } else if let Some(err) = error {
                    self.push_toast(format!("Booty Bang Buzz Mod OpenShock: {err}"));
                }
            }
            IncomingEvent::OpenshockResult {
                ok,
                tag,
                status,
                error,
            } => {
                let mut st = self.status.lock().unwrap_or_else(|e| e.into_inner());
                if ok {
                    st.os_last_error = None;
                    st.os_last_status = Some(format!("Sent {tag} (HTTP {status})"));
                    if tag == "test" {
                        self.push_toast(format!(
                            "Booty Bang Buzz Mod: OpenShock test sent (HTTP {status})"
                        ));
                    }
                } else {
                    let msg = error.unwrap_or_else(|| format!("HTTP {status}"));
                    st.os_last_status = Some(format!("{tag} failed"));
                    st.os_last_error = Some(msg.clone());
                    logging::warn(
                        self.host,
                        &format!("Booty Bang Buzz Mod OpenShock ({tag}): {msg}"),
                    );
                    if tag == "test" {
                        self.push_toast(format!(
                            "Booty Bang Buzz Mod OpenShock test failed: {msg}"
                        ));
                    }
                }
            }
        }
    }
}

fn unpack_binary(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let ready = fs::metadata(path).is_ok_and(|m| m.permissions().mode() & 0o100 != 0)
        && fs::read(path).is_ok_and(|old| old == bytes);
    if ready {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    let res = fs::write(&tmp, bytes)
        .and_then(|()| fs::set_permissions(&tmp, fs::Permissions::from_mode(0o700)))
        .and_then(|()| fs::rename(&tmp, path));
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

/// Best-effort clipboard text read using Linux clipboard tools via `host.programs()`.
pub fn read_clipboard_text(host: Host) -> Option<String> {
    use std::io::Read;
    let candidates: &[&[&str]] = &[
        &["wl-paste", "--no-newline"],
        &["xclip", "-o", "-selection", "clipboard"],
        &["xsel", "-ob"],
    ];
    for argv in candidates {
        if let Ok(mut started) = host.programs().start(argv, None, 0, false) {
            let mut buf = String::new();
            let _ = started.output.read_to_string(&mut buf);
            let trimmed = buf.trim_matches(['\r', '\n']);
            if !trimmed.is_empty() {
                return Some(trimmed.to_owned());
            }
        }
    }
    None
}
