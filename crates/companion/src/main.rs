mod buttplug;
mod openshock;
mod protocol;

use std::io::BufRead;
use std::sync::mpsc;
use std::thread;

use buttplug::BpCmd;
use openshock::OsCmd;
use protocol::Command;

fn main() {
    let (bp_tx, bp_rx) = mpsc::channel();
    let (os_tx, os_rx) = mpsc::channel();

    let bp_handle = thread::spawn(move || buttplug::run(bp_rx));
    let os_handle = thread::spawn(move || openshock::run(os_rx));

    let stdin = std::io::stdin();
    for line in stdin.lock().lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        match serde_json::from_str::<Command>(trimmed) {
            Ok(Command::ButtplugConnect { url, auto_scan }) => {
                let _ = bp_tx.send(BpCmd::Connect { url, auto_scan });
            }
            Ok(Command::ButtplugDisconnect) => {
                let _ = bp_tx.send(BpCmd::Disconnect);
            }
            Ok(Command::ButtplugScan { scanning }) => {
                let _ = bp_tx.send(BpCmd::Scan(scanning));
            }
            Ok(Command::ButtplugVibrate {
                intensity,
                disabled_devices,
            }) => {
                let _ = bp_tx.send(BpCmd::Vibrate {
                    intensity,
                    disabled_devices,
                });
            }
            Ok(Command::ButtplugStop) => {
                let _ = bp_tx.send(BpCmd::Stop);
            }
            Ok(Command::OpenshockFetch { base_url, token }) => {
                let _ = os_tx.send(OsCmd::Fetch { base_url, token });
            }
            Ok(Command::OpenshockControl {
                base_url,
                token,
                shocker_ids,
                kind,
                intensity,
                duration_ms,
                tag,
            }) => {
                let _ = os_tx.send(OsCmd::Control {
                    base_url,
                    token,
                    shocker_ids,
                    kind,
                    intensity,
                    duration_ms,
                    tag,
                });
            }
            Ok(Command::Shutdown) => break,
            Err(e) => {
                eprintln!("[WARN] [booty-bang-buzz-companion] invalid command: {e}");
            }
        }
    }

    let _ = bp_tx.send(BpCmd::Shutdown);
    let _ = os_tx.send(OsCmd::Shutdown);
    let _ = bp_handle.join();
    let _ = os_handle.join();
}
