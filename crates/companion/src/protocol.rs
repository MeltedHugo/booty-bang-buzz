use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Command {
    ButtplugConnect {
        url: String,
        #[serde(default = "default_true")]
        auto_scan: bool,
    },
    ButtplugDisconnect,
    ButtplugScan {
        scanning: bool,
    },
    ButtplugVibrate {
        intensity: f32,
        #[serde(default)]
        disabled_devices: Vec<String>,
    },
    ButtplugStop,
    OpenshockFetch {
        base_url: String,
        token: String,
    },
    OpenshockControl {
        base_url: String,
        token: String,
        shocker_ids: Vec<String>,
        kind: String,
        intensity: u8,
        duration_ms: u32,
        tag: String,
    },
    Shutdown,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize)]
pub struct BpDeviceInfo {
    pub index: u32,
    pub name: String,
    pub vibrator_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct OsShockerInfo {
    pub id: String,
    pub name: String,
    pub hub_name: String,
    pub paused: bool,
    pub can_shock: bool,
    pub can_vibrate: bool,
    pub can_sound: bool,
}

#[derive(Debug, Serialize)]
#[serde(tag = "ev", rename_all = "snake_case")]
pub enum Event {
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

pub fn emit(ev: &Event) {
    if let Ok(line) = serde_json::to_string(ev) {
        use std::io::Write;
        let stdout = std::io::stdout();
        let mut lock = stdout.lock();
        let _ = writeln!(lock, "{line}");
        let _ = lock.flush();
    }
}
