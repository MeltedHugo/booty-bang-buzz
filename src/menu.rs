use std::time::{Duration, Instant};

use pengvin_mod::Host;
use pengvin_mod::input::{
    MOD_CTRL, MOD_SHIFT, MOUSE_LEFT, PAD_A, PAD_B, PAD_DPAD_DOWN, PAD_DPAD_LEFT, PAD_DPAD_RIGHT,
    PAD_DPAD_UP, PAD_LEFT_SHOULDER, PAD_RIGHT_SHOULDER, Pad, VK_BACK, VK_DOWN, VK_E, VK_ESCAPE,
    VK_LEFT, VK_NEXT, VK_PRIOR, VK_Q, VK_RETURN, VK_RIGHT, VK_SPACE, VK_UP, VK_V,
};
use pengvin_mod::overlay::Overlay;

use crate::companion::{BpConnectionState, CompanionStatus};
use crate::config::{HitMode, Settings};

const TABS: [&str; 4] = ["Overview", "Buttplug.io", "OpenShock", "General & Hotkeys"];

const PANEL_W: f32 = 640.0;
const PANEL_H: f32 = 540.0;
const HEADER_H: f32 = 60.0;
const TABS_H: f32 = 34.0;
const FOOTER_H: f32 = 34.0;
const BODY_PAD: f32 = 14.0;
const ROW_H: f32 = 30.0;
const SECTION_H: f32 = 24.0;
const ROW_GAP: f32 = 4.0;

// Colors (straight RGBA)
const COL_BG: [f32; 4] = [0.07, 0.08, 0.11, 0.94];
const COL_HEADER: [f32; 4] = [0.10, 0.11, 0.16, 0.98];
const COL_BORDER: [f32; 4] = [0.28, 0.34, 0.45, 0.90];
const COL_CARD: [f32; 4] = [0.12, 0.14, 0.19, 0.92];
const COL_ROW: [f32; 4] = [0.14, 0.16, 0.22, 0.85];
const COL_ROW_SEL: [f32; 4] = [0.21, 0.25, 0.35, 0.96];
const COL_ACCENT: [f32; 4] = [0.91, 0.31, 0.56, 1.0];
const COL_ACCENT_SOFT: [f32; 4] = [0.91, 0.31, 0.56, 0.24];
const COL_OK: [f32; 4] = [0.26, 0.82, 0.48, 1.0];
const COL_WARN: [f32; 4] = [0.96, 0.72, 0.26, 1.0];
const COL_ERR: [f32; 4] = [0.94, 0.32, 0.32, 1.0];
const COL_TEXT: [f32; 4] = [0.94, 0.96, 0.98, 1.0];
const COL_MUTED: [f32; 4] = [0.64, 0.68, 0.76, 1.0];
const COL_TRACK: [f32; 4] = [0.22, 0.25, 0.32, 1.0];

#[derive(Debug, Clone, Default)]
pub struct Telemetry {
    pub bp_output: f32,
    pub last_bp_event: String,
    pub last_damage_event: String,
    pub player_hp: f32,
    pub player_armor: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToggleId {
    MasterEnabled,
    BpEnabled,
    BpAutoConnect,
    BpAutoScan,
    BpShootEnabled,
    BpMeleeEnabled,
    BpVehDamageEnabled,
    BpPlayerDamageEnabled,
    BpPlayerIncludeArmor,
    BpPlayerDeathEnabled,
    OsEnabled,
    OsShockOnHit,
    OsShockOnDeath,
    OsIncludeArmor,
    OsIgnoreScriptHealth,
    ShowHud,
    ToastNotifications,
    LogEvents,
    RevealToken,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntId {
    BpIntervalMs,
    BpShootDurationMs,
    BpShootCooldownMs,
    BpMeleeDurationMs,
    BpMeleeCooldownMs,
    BpVehDurationMs,
    BpVehCooldownMs,
    BpPlayerDurationMs,
    BpPlayerCooldownMs,
    BpDeathDurationMs,
    OsHitFixedIntensity,
    OsHitMinIntensity,
    OsHitMaxIntensity,
    OsHitDurationMs,
    OsHitCooldownMs,
    OsDeathIntensity,
    OsDeathDurationMs,
    OsDeathCooldownMs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloatId {
    BpScale,
    BpMin,
    BpMax,
    BpShootIntensity,
    BpMeleeIntensity,
    BpVehFixedIntensity,
    BpVehMinIntensity,
    BpVehMaxIntensity,
    BpVehDamageForMax,
    BpVehMinDamage,
    BpPlayerFixedIntensity,
    BpPlayerMinIntensity,
    BpPlayerMaxIntensity,
    BpPlayerDamageForMax,
    BpPlayerMinDamage,
    BpDeathIntensity,
    OsHitDamageForMax,
    OsHitMinDamage,
    MenuScale,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoiceId {
    BpVehMode,
    BpPlayerMode,
    OsCommandType,
    OsHitMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextId {
    BpServerUrl,
    OsBaseUrl,
    OsApiToken,
    NewShockerUuid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonId {
    EmergencyStop,
    TestVibrate,
    TestHitShock,
    SaveConfig,
    ReloadConfig,
    BpConnectToggle,
    BpScanToggle,
    OsFetchShockers,
    OsPasteToken,
    OsAddShocker,
    ResetDefaults,
}

#[derive(Debug, Clone)]
pub enum RowKind {
    Section,
    Info {
        value: String,
        color: [f32; 4],
    },
    Toggle {
        id: ToggleId,
        value: bool,
    },
    IntSlider {
        id: IntId,
        value: i64,
        min: i64,
        max: i64,
        step: i64,
        suffix: &'static str,
    },
    FloatSlider {
        id: FloatId,
        value: f32,
        min: f32,
        max: f32,
        step: f32,
        suffix: &'static str,
        decimals: usize,
    },
    Choice {
        id: ChoiceId,
        value: String,
    },
    Text {
        id: TextId,
        value: String,
        masked: bool,
    },
    Button {
        id: ButtonId,
        hint: String,
        danger: bool,
    },
    BpDevice {
        name: String,
        enabled: bool,
        vibrators: usize,
    },
    OsShocker {
        index: usize,
        enabled: bool,
        meta: String,
    },
}

impl RowKind {
    fn is_interactive(&self) -> bool {
        !matches!(self, Self::Section | Self::Info { .. })
    }
}

#[derive(Debug, Clone)]
struct Row {
    label: String,
    kind: RowKind,
}

#[derive(Debug, Clone)]
pub struct TextEdit {
    pub field: TextId,
    pub buffer: String,
}

#[derive(Debug, Clone)]
pub enum MenuAction {
    None,
    CloseMenu,
    MasterToggled,
    SettingsChanged { save: bool },
    ConnectButtplug,
    DisconnectButtplug,
    ToggleBpScan,
    FetchOpenShock,
    TestVibrate,
    TestHitShock,
    EmergencyStop,
    SaveConfig,
    ReloadConfig,
    ResetDefaults,
    RequestPaste(TextId),
    AddManualShocker(String),
    RemoveShocker(usize),
}

pub struct MenuState {
    pub open: bool,
    pub tab: usize,
    pub selected: usize,
    pub scroll_y: f32,
    pub edit: Option<TextEdit>,
    pub reveal_token: bool,
    pub new_shocker_uuid: String,
    pub test_vibrate_until: Option<Instant>,
    pub confirm_reset_until: Option<Instant>,
    pub prev_pad_buttons: u32,
    pub prev_mouse_left: bool,
    pub last_panel_rect: [f32; 4],
}

impl Default for MenuState {
    fn default() -> Self {
        Self {
            open: false,
            tab: 0,
            selected: 1,
            scroll_y: 0.0,
            edit: None,
            reveal_token: false,
            new_shocker_uuid: String::new(),
            test_vibrate_until: None,
            confirm_reset_until: None,
            prev_pad_buttons: 0,
            prev_mouse_left: false,
            last_panel_rect: [0.0; 4],
        }
    }
}

impl MenuState {
    pub fn toggle_open(&mut self, host: Host) -> bool {
        self.open = !self.open;
        if !self.open {
            self.edit = None;
            self.confirm_reset_until = None;
        }
        let _ = host.input().focus(self.open);
        host.input().set_cursor_visible(self.open);
        self.open
    }

    pub fn close(&mut self, host: Host) {
        if self.open {
            self.open = false;
            self.edit = None;
            self.confirm_reset_until = None;
            let _ = host.input().focus(false);
            host.input().set_cursor_visible(false);
        }
    }

    pub fn apply_paste(&mut self, field: TextId, text: &str, settings: &mut Settings) -> bool {
        let cleaned: String = text.chars().filter(|c| !c.is_control()).collect();
        if let Some(edit) = self.edit.as_mut()
            && edit.field == field
        {
            edit.buffer.push_str(&cleaned);
            return false;
        }
        match field {
            TextId::BpServerUrl => settings.buttplug.server_url = cleaned,
            TextId::OsBaseUrl => settings.openshock.base_url = cleaned,
            TextId::OsApiToken => settings.openshock.api_token = cleaned,
            TextId::NewShockerUuid => {
                self.new_shocker_uuid = cleaned;
                return false;
            }
        }
        settings.sanitize();
        true
    }

    fn build_rows(
        &self,
        settings: &Settings,
        status: &CompanionStatus,
        tel: &Telemetry,
        open_hk: &str,
        master_hk: &str,
        cfg_path: &str,
    ) -> Vec<Row> {
        let mut rows = Vec::new();
        match self.tab {
            0 => {
                rows.push(Row {
                    label: "Master Controls".into(),
                    kind: RowKind::Section,
                });
                rows.push(Row {
                    label: "Master Output Enabled".into(),
                    kind: RowKind::Toggle {
                        id: ToggleId::MasterEnabled,
                        value: settings.general.master_enabled,
                    },
                });
                rows.push(Row {
                    label: "Buttplug.io Vibration".into(),
                    kind: RowKind::Toggle {
                        id: ToggleId::BpEnabled,
                        value: settings.buttplug.enabled,
                    },
                });
                rows.push(Row {
                    label: "OpenShock Feedback".into(),
                    kind: RowKind::Toggle {
                        id: ToggleId::OsEnabled,
                        value: settings.openshock.enabled,
                    },
                });
                rows.push(Row {
                    label: "EMERGENCY STOP ALL".into(),
                    kind: RowKind::Button {
                        id: ButtonId::EmergencyStop,
                        hint: "Disarms & stops toys".into(),
                        danger: true,
                    },
                });

                rows.push(Row {
                    label: "Live Status".into(),
                    kind: RowKind::Section,
                });
                let bp_color = match status.bp_state {
                    BpConnectionState::Connected => COL_OK,
                    BpConnectionState::Connecting => COL_WARN,
                    BpConnectionState::Error => COL_ERR,
                    BpConnectionState::Disconnected => COL_MUTED,
                };
                let bp_text = if status.bp_state == BpConnectionState::Connected {
                    format!(
                        "{} ({}) - {} device(s)",
                        status.bp_state.label(),
                        if status.bp_server_name.is_empty() {
                            "Intiface"
                        } else {
                            &status.bp_server_name
                        },
                        status.bp_devices.len()
                    )
                } else if let Some(err) = status.bp_error.as_deref() {
                    format!("{}: {err}", status.bp_state.label())
                } else {
                    status.bp_state.label().to_owned()
                };
                rows.push(Row {
                    label: "Buttplug Server".into(),
                    kind: RowKind::Info {
                        value: bp_text,
                        color: bp_color,
                    },
                });
                push_device_rows(&mut rows, settings, status);

                let enabled_shockers = settings.openshock.enabled_shocker_ids().len();
                let os_text = if status.os_fetching {
                    "Fetching shockers...".to_owned()
                } else if let Some(err) = status.os_last_error.as_deref() {
                    format!("Error: {err}")
                } else if let Some(last) = status.os_last_status.as_deref() {
                    format!("{enabled_shockers} armed | {last}")
                } else {
                    format!("{enabled_shockers} shocker(s) armed")
                };
                let os_color = if status.os_last_error.is_some() {
                    COL_ERR
                } else if enabled_shockers > 0 && !settings.openshock.api_token.is_empty() {
                    COL_OK
                } else {
                    COL_MUTED
                };
                rows.push(Row {
                    label: "OpenShock Status".into(),
                    kind: RowKind::Info {
                        value: os_text,
                        color: os_color,
                    },
                });

                rows.push(Row {
                    label: "Buttplug Output / Last Event".into(),
                    kind: RowKind::Info {
                        value: format!(
                            "{:.0}% | {}",
                            tel.bp_output * 100.0,
                            if tel.last_bp_event.is_empty() {
                                "Idle"
                            } else {
                                &tel.last_bp_event
                            }
                        ),
                        color: COL_TEXT,
                    },
                });
                rows.push(Row {
                    label: "Player Vitals / Last Event".into(),
                    kind: RowKind::Info {
                        value: format!(
                            "HP {:.0} | Armor {:.0} | {}",
                            tel.player_hp.max(0.0),
                            tel.player_armor.max(0.0),
                            if tel.last_damage_event.is_empty() {
                                "None"
                            } else {
                                &tel.last_damage_event
                            }
                        ),
                        color: COL_TEXT,
                    },
                });

                rows.push(Row {
                    label: "Quick Tests & Config".into(),
                    kind: RowKind::Section,
                });
                rows.push(Row {
                    label: "Test Buttplug Vibration (0.5s)".into(),
                    kind: RowKind::Button {
                        id: ButtonId::TestVibrate,
                        hint: "50% pulse".into(),
                        danger: false,
                    },
                });
                rows.push(Row {
                    label: "Test OpenShock Hit Command".into(),
                    kind: RowKind::Button {
                        id: ButtonId::TestHitShock,
                        hint: format!(
                            "{} {}% {}ms",
                            settings.openshock.command_type.label(),
                            settings.openshock.hit_fixed_intensity,
                            settings.openshock.hit_duration_ms
                        ),
                        danger: false,
                    },
                });
                rows.push(Row {
                    label: "Save Config File".into(),
                    kind: RowKind::Button {
                        id: ButtonId::SaveConfig,
                        hint: "booty-bang-buzz-mod.toml".into(),
                        danger: false,
                    },
                });
                rows.push(Row {
                    label: "Reload Config File".into(),
                    kind: RowKind::Button {
                        id: ButtonId::ReloadConfig,
                        hint: "Read from disk".into(),
                        danger: false,
                    },
                });
            }
            1 => {
                rows.push(Row {
                    label: "Buttplug.io Connection".into(),
                    kind: RowKind::Section,
                });
                rows.push(Row {
                    label: "Enable Buttplug Vibration".into(),
                    kind: RowKind::Toggle {
                        id: ToggleId::BpEnabled,
                        value: settings.buttplug.enabled,
                    },
                });
                rows.push(Row {
                    label: "Intiface WebSocket URL".into(),
                    kind: RowKind::Text {
                        id: TextId::BpServerUrl,
                        value: settings.buttplug.server_url.clone(),
                        masked: false,
                    },
                });
                let conn_hint = match status.bp_state {
                    BpConnectionState::Connected => "Connected -> Disconnect",
                    BpConnectionState::Connecting => "Connecting...",
                    BpConnectionState::Error => "Retry Connect",
                    BpConnectionState::Disconnected => "Connect now",
                };
                rows.push(Row {
                    label: if status.bp_state == BpConnectionState::Connected {
                        "Disconnect from Intiface".into()
                    } else {
                        "Connect to Intiface".into()
                    },
                    kind: RowKind::Button {
                        id: ButtonId::BpConnectToggle,
                        hint: conn_hint.into(),
                        danger: false,
                    },
                });
                rows.push(Row {
                    label: if status.bp_scanning {
                        "Stop Device Scan".into()
                    } else {
                        "Start Device Scan".into()
                    },
                    kind: RowKind::Button {
                        id: ButtonId::BpScanToggle,
                        hint: if status.bp_scanning {
                            "Scanning...".into()
                        } else {
                            "Discover toys".into()
                        },
                        danger: false,
                    },
                });
                rows.push(Row {
                    label: "Auto-Connect on Startup".into(),
                    kind: RowKind::Toggle {
                        id: ToggleId::BpAutoConnect,
                        value: settings.buttplug.auto_connect,
                    },
                });
                rows.push(Row {
                    label: "Auto-Scan on Connect".into(),
                    kind: RowKind::Toggle {
                        id: ToggleId::BpAutoScan,
                        value: settings.buttplug.auto_scan,
                    },
                });

                rows.push(Row {
                    label: format!("Connected Devices ({})", status.bp_devices.len()),
                    kind: RowKind::Section,
                });
                push_device_rows(&mut rows, settings, status);

                rows.push(Row {
                    label: "Output Limits".into(),
                    kind: RowKind::Section,
                });
                rows.push(Row {
                    label: "Intensity Multiplier".into(),
                    kind: RowKind::FloatSlider {
                        id: FloatId::BpScale,
                        value: settings.buttplug.intensity_scale * 100.0,
                        min: 0.0,
                        max: 200.0,
                        step: 5.0,
                        suffix: "%",
                        decimals: 0,
                    },
                });
                rows.push(Row {
                    label: "Minimum Floor".into(),
                    kind: RowKind::FloatSlider {
                        id: FloatId::BpMin,
                        value: settings.buttplug.min_intensity * 100.0,
                        min: 0.0,
                        max: 100.0,
                        step: 5.0,
                        suffix: "%",
                        decimals: 0,
                    },
                });
                rows.push(Row {
                    label: "Maximum Safety Cap".into(),
                    kind: RowKind::FloatSlider {
                        id: FloatId::BpMax,
                        value: settings.buttplug.max_intensity * 100.0,
                        min: 0.0,
                        max: 100.0,
                        step: 5.0,
                        suffix: "%",
                        decimals: 0,
                    },
                });
                rows.push(Row {
                    label: "Update Interval".into(),
                    kind: RowKind::IntSlider {
                        id: IntId::BpIntervalMs,
                        value: settings.buttplug.update_interval_ms as i64,
                        min: 20,
                        max: 250,
                        step: 5,
                        suffix: " ms",
                    },
                });

                rows.push(Row {
                    label: "Event: Shooting a Gun".into(),
                    kind: RowKind::Section,
                });
                rows.push(Row {
                    label: "Vibrate on Gun Shot".into(),
                    kind: RowKind::Toggle {
                        id: ToggleId::BpShootEnabled,
                        value: settings.buttplug.shoot_enabled,
                    },
                });
                rows.push(Row {
                    label: "Shot Intensity".into(),
                    kind: RowKind::FloatSlider {
                        id: FloatId::BpShootIntensity,
                        value: settings.buttplug.shoot_intensity * 100.0,
                        min: 5.0,
                        max: 100.0,
                        step: 5.0,
                        suffix: "%",
                        decimals: 0,
                    },
                });
                rows.push(Row {
                    label: "Shot Duration".into(),
                    kind: RowKind::IntSlider {
                        id: IntId::BpShootDurationMs,
                        value: settings.buttplug.shoot_duration_ms as i64,
                        min: 40,
                        max: 1000,
                        step: 20,
                        suffix: " ms",
                    },
                });
                rows.push(Row {
                    label: "Shot Cooldown".into(),
                    kind: RowKind::IntSlider {
                        id: IntId::BpShootCooldownMs,
                        value: settings.buttplug.shoot_cooldown_ms as i64,
                        min: 20,
                        max: 1000,
                        step: 15,
                        suffix: " ms",
                    },
                });

                rows.push(Row {
                    label: "Event: Melee Hit Landed".into(),
                    kind: RowKind::Section,
                });
                rows.push(Row {
                    label: "Vibrate on Melee Hit".into(),
                    kind: RowKind::Toggle {
                        id: ToggleId::BpMeleeEnabled,
                        value: settings.buttplug.melee_enabled,
                    },
                });
                rows.push(Row {
                    label: "Melee Intensity".into(),
                    kind: RowKind::FloatSlider {
                        id: FloatId::BpMeleeIntensity,
                        value: settings.buttplug.melee_intensity * 100.0,
                        min: 5.0,
                        max: 100.0,
                        step: 5.0,
                        suffix: "%",
                        decimals: 0,
                    },
                });
                rows.push(Row {
                    label: "Melee Duration".into(),
                    kind: RowKind::IntSlider {
                        id: IntId::BpMeleeDurationMs,
                        value: settings.buttplug.melee_duration_ms as i64,
                        min: 50,
                        max: 1500,
                        step: 25,
                        suffix: " ms",
                    },
                });
                rows.push(Row {
                    label: "Melee Cooldown".into(),
                    kind: RowKind::IntSlider {
                        id: IntId::BpMeleeCooldownMs,
                        value: settings.buttplug.melee_cooldown_ms as i64,
                        min: 50,
                        max: 1500,
                        step: 25,
                        suffix: " ms",
                    },
                });

                rows.push(Row {
                    label: "Event: Car Receiving Damage".into(),
                    kind: RowKind::Section,
                });
                rows.push(Row {
                    label: "Vibrate on Car Damage".into(),
                    kind: RowKind::Toggle {
                        id: ToggleId::BpVehDamageEnabled,
                        value: settings.buttplug.vehicle_damage_enabled,
                    },
                });
                rows.push(Row {
                    label: "Car Intensity Mode".into(),
                    kind: RowKind::Choice {
                        id: ChoiceId::BpVehMode,
                        value: settings.buttplug.vehicle_damage_mode.label().to_owned(),
                    },
                });
                if settings.buttplug.vehicle_damage_mode == HitMode::Fixed {
                    rows.push(Row {
                        label: "Car Fixed Intensity".into(),
                        kind: RowKind::FloatSlider {
                            id: FloatId::BpVehFixedIntensity,
                            value: settings.buttplug.vehicle_damage_fixed_intensity * 100.0,
                            min: 5.0,
                            max: 100.0,
                            step: 5.0,
                            suffix: "%",
                            decimals: 0,
                        },
                    });
                } else {
                    rows.push(Row {
                        label: "Car Min Intensity".into(),
                        kind: RowKind::FloatSlider {
                            id: FloatId::BpVehMinIntensity,
                            value: settings.buttplug.vehicle_damage_intensity_min * 100.0,
                            min: 5.0,
                            max: 100.0,
                            step: 5.0,
                            suffix: "%",
                            decimals: 0,
                        },
                    });
                    rows.push(Row {
                        label: "Car Max Intensity".into(),
                        kind: RowKind::FloatSlider {
                            id: FloatId::BpVehMaxIntensity,
                            value: settings.buttplug.vehicle_damage_intensity_max * 100.0,
                            min: 5.0,
                            max: 100.0,
                            step: 5.0,
                            suffix: "%",
                            decimals: 0,
                        },
                    });
                    rows.push(Row {
                        label: "Car Damage for Max".into(),
                        kind: RowKind::FloatSlider {
                            id: FloatId::BpVehDamageForMax,
                            value: settings.buttplug.vehicle_damage_for_max,
                            min: 10.0,
                            max: 500.0,
                            step: 10.0,
                            suffix: " HP",
                            decimals: 0,
                        },
                    });
                }
                rows.push(Row {
                    label: "Car Min Damage Threshold".into(),
                    kind: RowKind::FloatSlider {
                        id: FloatId::BpVehMinDamage,
                        value: settings.buttplug.vehicle_damage_min,
                        min: 0.5,
                        max: 50.0,
                        step: 0.5,
                        suffix: " HP",
                        decimals: 1,
                    },
                });
                rows.push(Row {
                    label: "Car Damage Duration".into(),
                    kind: RowKind::IntSlider {
                        id: IntId::BpVehDurationMs,
                        value: settings.buttplug.vehicle_damage_duration_ms as i64,
                        min: 50,
                        max: 2000,
                        step: 25,
                        suffix: " ms",
                    },
                });
                rows.push(Row {
                    label: "Car Damage Cooldown".into(),
                    kind: RowKind::IntSlider {
                        id: IntId::BpVehCooldownMs,
                        value: settings.buttplug.vehicle_damage_cooldown_ms as i64,
                        min: 50,
                        max: 2000,
                        step: 25,
                        suffix: " ms",
                    },
                });

                rows.push(Row {
                    label: "Event: Player Receiving Damage".into(),
                    kind: RowKind::Section,
                });
                rows.push(Row {
                    label: "Vibrate on Player Damage".into(),
                    kind: RowKind::Toggle {
                        id: ToggleId::BpPlayerDamageEnabled,
                        value: settings.buttplug.player_damage_enabled,
                    },
                });
                rows.push(Row {
                    label: "Player Intensity Mode".into(),
                    kind: RowKind::Choice {
                        id: ChoiceId::BpPlayerMode,
                        value: settings.buttplug.player_damage_mode.label().to_owned(),
                    },
                });
                if settings.buttplug.player_damage_mode == HitMode::Fixed {
                    rows.push(Row {
                        label: "Player Fixed Intensity".into(),
                        kind: RowKind::FloatSlider {
                            id: FloatId::BpPlayerFixedIntensity,
                            value: settings.buttplug.player_damage_fixed_intensity * 100.0,
                            min: 5.0,
                            max: 100.0,
                            step: 5.0,
                            suffix: "%",
                            decimals: 0,
                        },
                    });
                } else {
                    rows.push(Row {
                        label: "Player Min Intensity".into(),
                        kind: RowKind::FloatSlider {
                            id: FloatId::BpPlayerMinIntensity,
                            value: settings.buttplug.player_damage_intensity_min * 100.0,
                            min: 5.0,
                            max: 100.0,
                            step: 5.0,
                            suffix: "%",
                            decimals: 0,
                        },
                    });
                    rows.push(Row {
                        label: "Player Max Intensity".into(),
                        kind: RowKind::FloatSlider {
                            id: FloatId::BpPlayerMaxIntensity,
                            value: settings.buttplug.player_damage_intensity_max * 100.0,
                            min: 5.0,
                            max: 100.0,
                            step: 5.0,
                            suffix: "%",
                            decimals: 0,
                        },
                    });
                    rows.push(Row {
                        label: "Player Damage for Max".into(),
                        kind: RowKind::FloatSlider {
                            id: FloatId::BpPlayerDamageForMax,
                            value: settings.buttplug.player_damage_for_max,
                            min: 5.0,
                            max: 300.0,
                            step: 5.0,
                            suffix: " HP",
                            decimals: 0,
                        },
                    });
                }
                rows.push(Row {
                    label: "Player Min Damage Threshold".into(),
                    kind: RowKind::FloatSlider {
                        id: FloatId::BpPlayerMinDamage,
                        value: settings.buttplug.player_damage_min,
                        min: 0.5,
                        max: 50.0,
                        step: 0.5,
                        suffix: " HP",
                        decimals: 1,
                    },
                });
                rows.push(Row {
                    label: "Player Damage Duration".into(),
                    kind: RowKind::IntSlider {
                        id: IntId::BpPlayerDurationMs,
                        value: settings.buttplug.player_damage_duration_ms as i64,
                        min: 50,
                        max: 2000,
                        step: 25,
                        suffix: " ms",
                    },
                });
                rows.push(Row {
                    label: "Player Damage Cooldown".into(),
                    kind: RowKind::IntSlider {
                        id: IntId::BpPlayerCooldownMs,
                        value: settings.buttplug.player_damage_cooldown_ms as i64,
                        min: 50,
                        max: 2000,
                        step: 25,
                        suffix: " ms",
                    },
                });
                rows.push(Row {
                    label: "Include Player Armor Hits".into(),
                    kind: RowKind::Toggle {
                        id: ToggleId::BpPlayerIncludeArmor,
                        value: settings.buttplug.player_include_armor_hits,
                    },
                });

                rows.push(Row {
                    label: "Event: Player Death".into(),
                    kind: RowKind::Section,
                });
                rows.push(Row {
                    label: "Vibrate on Player Death".into(),
                    kind: RowKind::Toggle {
                        id: ToggleId::BpPlayerDeathEnabled,
                        value: settings.buttplug.player_death_enabled,
                    },
                });
                rows.push(Row {
                    label: "Death Vibrate Intensity".into(),
                    kind: RowKind::FloatSlider {
                        id: FloatId::BpDeathIntensity,
                        value: settings.buttplug.player_death_intensity * 100.0,
                        min: 5.0,
                        max: 100.0,
                        step: 5.0,
                        suffix: "%",
                        decimals: 0,
                    },
                });
                rows.push(Row {
                    label: "Death Vibrate Duration".into(),
                    kind: RowKind::IntSlider {
                        id: IntId::BpDeathDurationMs,
                        value: settings.buttplug.player_death_duration_ms as i64,
                        min: 100,
                        max: 5000,
                        step: 100,
                        suffix: " ms",
                    },
                });
            }
            2 => {
                rows.push(Row {
                    label: "OpenShock API".into(),
                    kind: RowKind::Section,
                });
                rows.push(Row {
                    label: "Enable OpenShock".into(),
                    kind: RowKind::Toggle {
                        id: ToggleId::OsEnabled,
                        value: settings.openshock.enabled,
                    },
                });
                rows.push(Row {
                    label: "API Base URL".into(),
                    kind: RowKind::Text {
                        id: TextId::OsBaseUrl,
                        value: settings.openshock.base_url.clone(),
                        masked: false,
                    },
                });
                rows.push(Row {
                    label: "API Token".into(),
                    kind: RowKind::Text {
                        id: TextId::OsApiToken,
                        value: settings.openshock.api_token.clone(),
                        masked: !self.reveal_token,
                    },
                });
                rows.push(Row {
                    label: "Show API Token".into(),
                    kind: RowKind::Toggle {
                        id: ToggleId::RevealToken,
                        value: self.reveal_token,
                    },
                });
                rows.push(Row {
                    label: "Paste API Token from Clipboard".into(),
                    kind: RowKind::Button {
                        id: ButtonId::OsPasteToken,
                        hint: "Ctrl+V or click".into(),
                        danger: false,
                    },
                });
                rows.push(Row {
                    label: "Fetch Shockers from OpenShock".into(),
                    kind: RowKind::Button {
                        id: ButtonId::OsFetchShockers,
                        hint: "GET /1/shockers/own".into(),
                        danger: false,
                    },
                });
                rows.push(Row {
                    label: "Command Type".into(),
                    kind: RowKind::Choice {
                        id: ChoiceId::OsCommandType,
                        value: settings.openshock.command_type.label().to_owned(),
                    },
                });

                rows.push(Row {
                    label: "On Player Hit".into(),
                    kind: RowKind::Section,
                });
                rows.push(Row {
                    label: "Shock on Hit".into(),
                    kind: RowKind::Toggle {
                        id: ToggleId::OsShockOnHit,
                        value: settings.openshock.shock_on_hit,
                    },
                });
                rows.push(Row {
                    label: "Hit Intensity Mode".into(),
                    kind: RowKind::Choice {
                        id: ChoiceId::OsHitMode,
                        value: settings.openshock.hit_mode.label().to_owned(),
                    },
                });
                if settings.openshock.hit_mode == HitMode::Fixed {
                    rows.push(Row {
                        label: "Hit Fixed Intensity".into(),
                        kind: RowKind::IntSlider {
                            id: IntId::OsHitFixedIntensity,
                            value: i64::from(settings.openshock.hit_fixed_intensity),
                            min: 1,
                            max: 100,
                            step: 1,
                            suffix: "%",
                        },
                    });
                } else {
                    rows.push(Row {
                        label: "Hit Min Intensity".into(),
                        kind: RowKind::IntSlider {
                            id: IntId::OsHitMinIntensity,
                            value: i64::from(settings.openshock.hit_intensity_min),
                            min: 1,
                            max: 100,
                            step: 1,
                            suffix: "%",
                        },
                    });
                    rows.push(Row {
                        label: "Hit Max Intensity".into(),
                        kind: RowKind::IntSlider {
                            id: IntId::OsHitMaxIntensity,
                            value: i64::from(settings.openshock.hit_intensity_max),
                            min: 1,
                            max: 100,
                            step: 1,
                            suffix: "%",
                        },
                    });
                    rows.push(Row {
                        label: "Damage for Max Intensity".into(),
                        kind: RowKind::FloatSlider {
                            id: FloatId::OsHitDamageForMax,
                            value: settings.openshock.hit_damage_for_max,
                            min: 5.0,
                            max: 300.0,
                            step: 5.0,
                            suffix: " HP",
                            decimals: 0,
                        },
                    });
                }
                rows.push(Row {
                    label: "Hit Duration".into(),
                    kind: RowKind::IntSlider {
                        id: IntId::OsHitDurationMs,
                        value: i64::from(settings.openshock.hit_duration_ms),
                        min: 300,
                        max: 5000,
                        step: 100,
                        suffix: " ms",
                    },
                });
                rows.push(Row {
                    label: "Min Damage Threshold".into(),
                    kind: RowKind::FloatSlider {
                        id: FloatId::OsHitMinDamage,
                        value: settings.openshock.hit_min_damage,
                        min: 0.5,
                        max: 50.0,
                        step: 0.5,
                        suffix: " HP",
                        decimals: 1,
                    },
                });
                rows.push(Row {
                    label: "Hit Cooldown".into(),
                    kind: RowKind::IntSlider {
                        id: IntId::OsHitCooldownMs,
                        value: settings.openshock.hit_cooldown_ms as i64,
                        min: 300,
                        max: 10_000,
                        step: 100,
                        suffix: " ms",
                    },
                });
                rows.push(Row {
                    label: "Include Armor Hits".into(),
                    kind: RowKind::Toggle {
                        id: ToggleId::OsIncludeArmor,
                        value: settings.openshock.include_armor_hits,
                    },
                });
                rows.push(Row {
                    label: "Ignore Script Health Resets".into(),
                    kind: RowKind::Toggle {
                        id: ToggleId::OsIgnoreScriptHealth,
                        value: settings.openshock.ignore_script_health_set,
                    },
                });

                rows.push(Row {
                    label: "On Player Death".into(),
                    kind: RowKind::Section,
                });
                rows.push(Row {
                    label: "Shock on Death".into(),
                    kind: RowKind::Toggle {
                        id: ToggleId::OsShockOnDeath,
                        value: settings.openshock.shock_on_death,
                    },
                });
                rows.push(Row {
                    label: "Death Intensity".into(),
                    kind: RowKind::IntSlider {
                        id: IntId::OsDeathIntensity,
                        value: i64::from(settings.openshock.death_intensity),
                        min: 1,
                        max: 100,
                        step: 1,
                        suffix: "%",
                    },
                });
                rows.push(Row {
                    label: "Death Duration".into(),
                    kind: RowKind::IntSlider {
                        id: IntId::OsDeathDurationMs,
                        value: i64::from(settings.openshock.death_duration_ms),
                        min: 300,
                        max: 15_000,
                        step: 100,
                        suffix: " ms",
                    },
                });
                rows.push(Row {
                    label: "Death Cooldown".into(),
                    kind: RowKind::IntSlider {
                        id: IntId::OsDeathCooldownMs,
                        value: settings.openshock.death_cooldown_ms as i64,
                        min: 1000,
                        max: 30_000,
                        step: 500,
                        suffix: " ms",
                    },
                });

                rows.push(Row {
                    label: format!("Shockers ({})", settings.openshock.shockers.len()),
                    kind: RowKind::Section,
                });
                for (idx, s) in settings.openshock.shockers.iter().enumerate() {
                    let meta = status
                        .os_shockers
                        .iter()
                        .find(|info| info.id == s.id)
                        .map(|info| {
                            let state = if info.paused {
                                "paused"
                            } else {
                                let allowed = match settings.openshock.command_type {
                                    crate::config::OpenShockKind::Shock => info.can_shock,
                                    crate::config::OpenShockKind::Vibrate => info.can_vibrate,
                                    crate::config::OpenShockKind::Sound => info.can_sound,
                                };
                                if allowed { "ready" } else { "no permission" }
                            };
                            format!("{} ({state})", info.hub_name)
                        })
                        .unwrap_or_else(|| short_id(&s.id));
                    rows.push(Row {
                        label: s.name.clone(),
                        kind: RowKind::OsShocker {
                            index: idx,
                            enabled: s.enabled,
                            meta,
                        },
                    });
                }
                rows.push(Row {
                    label: "Manual Shocker UUID".into(),
                    kind: RowKind::Text {
                        id: TextId::NewShockerUuid,
                        value: self.new_shocker_uuid.clone(),
                        masked: false,
                    },
                });
                rows.push(Row {
                    label: "Add Manual Shocker UUID".into(),
                    kind: RowKind::Button {
                        id: ButtonId::OsAddShocker,
                        hint: "Append to list".into(),
                        danger: false,
                    },
                });
            }
            _ => {
                rows.push(Row {
                    label: "Hotkeys (Rebind in PengVIn -> Mods -> Hotkeys)".into(),
                    kind: RowKind::Section,
                });
                rows.push(Row {
                    label: "Open Menu Hotkey".into(),
                    kind: RowKind::Info {
                        value: open_hk.to_owned(),
                        color: COL_ACCENT,
                    },
                });
                rows.push(Row {
                    label: "Master Toggle Hotkey".into(),
                    kind: RowKind::Info {
                        value: master_hk.to_owned(),
                        color: COL_ACCENT,
                    },
                });

                rows.push(Row {
                    label: "UI & Logging".into(),
                    kind: RowKind::Section,
                });
                rows.push(Row {
                    label: "Show Mini HUD Indicator".into(),
                    kind: RowKind::Toggle {
                        id: ToggleId::ShowHud,
                        value: settings.general.show_hud_indicator,
                    },
                });
                rows.push(Row {
                    label: "Toast Notifications".into(),
                    kind: RowKind::Toggle {
                        id: ToggleId::ToastNotifications,
                        value: settings.general.toast_notifications,
                    },
                });
                rows.push(Row {
                    label: "Log Events to PengVIn Log".into(),
                    kind: RowKind::Toggle {
                        id: ToggleId::LogEvents,
                        value: settings.general.log_events,
                    },
                });
                rows.push(Row {
                    label: "Menu Scale".into(),
                    kind: RowKind::FloatSlider {
                        id: FloatId::MenuScale,
                        value: settings.general.menu_scale,
                        min: 0.75,
                        max: 2.0,
                        step: 0.05,
                        suffix: "x",
                        decimals: 2,
                    },
                });

                rows.push(Row {
                    label: "Config File".into(),
                    kind: RowKind::Section,
                });
                rows.push(Row {
                    label: "Path".into(),
                    kind: RowKind::Info {
                        value: cfg_path.to_owned(),
                        color: COL_MUTED,
                    },
                });
                rows.push(Row {
                    label: "Save Config Now".into(),
                    kind: RowKind::Button {
                        id: ButtonId::SaveConfig,
                        hint: "Write booty-bang-buzz-mod.toml".into(),
                        danger: false,
                    },
                });
                rows.push(Row {
                    label: "Reload Config Now".into(),
                    kind: RowKind::Button {
                        id: ButtonId::ReloadConfig,
                        hint: "Read booty-bang-buzz-mod.toml".into(),
                        danger: false,
                    },
                });
                let confirming = self
                    .confirm_reset_until
                    .is_some_and(|t| Instant::now() < t);
                rows.push(Row {
                    label: if confirming {
                        "Click/Press Again to Confirm Reset".into()
                    } else {
                        "Reset All Settings to Default".into()
                    },
                    kind: RowKind::Button {
                        id: ButtonId::ResetDefaults,
                        hint: if confirming {
                            "Confirm!".into()
                        } else {
                            "Resets all fields".into()
                        },
                        danger: true,
                    },
                });
            }
        }
        rows
    }

    fn clamp_selection(&mut self, rows: &[Row]) {
        if rows.is_empty() {
            self.selected = 0;
            return;
        }
        if self.selected >= rows.len() || !rows[self.selected].kind.is_interactive() {
            if let Some(first) = rows.iter().position(|r| r.kind.is_interactive()) {
                self.selected = first;
            } else {
                self.selected = 0;
            }
        }
    }

    fn move_selection(&mut self, rows: &[Row], delta: i32) {
        if rows.is_empty() {
            return;
        }
        let len = rows.len() as i32;
        let mut cur = self.selected as i32;
        for _ in 0..rows.len() {
            cur = (cur + delta).rem_euclid(len);
            if rows[cur as usize].kind.is_interactive() {
                self.selected = cur as usize;
                self.ensure_selected_visible(rows);
                return;
            }
        }
    }

    fn ensure_selected_visible(&mut self, rows: &[Row]) {
        let view_h = PANEL_H - HEADER_H - TABS_H - FOOTER_H - BODY_PAD * 2.0;
        let (top, bottom) = row_y_span(rows, self.selected);
        if top < self.scroll_y {
            self.scroll_y = top;
        } else if bottom > self.scroll_y + view_h {
            self.scroll_y = bottom - view_h;
        }
        let total_h = total_rows_height(rows);
        self.scroll_y = self.scroll_y.clamp(0.0, (total_h - view_h).max(0.0));
    }

    #[allow(clippy::too_many_arguments)]
    pub fn handle_key(
        &mut self,
        host: Host,
        vk: u8,
        down: bool,
        modifiers: u8,
        settings: &mut Settings,
        status: &CompanionStatus,
        tel: &Telemetry,
        open_hk: &str,
        master_hk: &str,
        cfg_path: &str,
    ) -> (bool, MenuAction) {
        if !self.open {
            return (false, MenuAction::None);
        }
        if !down {
            return (true, MenuAction::None);
        }

        // Inline text editing mode
        if let Some(mut edit) = self.edit.take() {
            match vk {
                VK_ESCAPE => {
                    return (true, MenuAction::None);
                }
                VK_RETURN => {
                    let act = self.commit_text_edit(edit, settings);
                    return (true, act);
                }
                VK_BACK => {
                    edit.buffer.pop();
                    self.edit = Some(edit);
                    return (true, MenuAction::None);
                }
                VK_V if (modifiers & MOD_CTRL) != 0 => {
                    let field = edit.field;
                    self.edit = Some(edit);
                    return (true, MenuAction::RequestPaste(field));
                }
                _ => {
                    if (modifiers & MOD_CTRL) == 0
                        && let Some(ch) = read_key_text(host, vk, modifiers)
                    {
                        let clean: String = ch.chars().filter(|c| !c.is_control()).collect();
                        edit.buffer.push_str(&clean);
                    }
                    self.edit = Some(edit);
                    return (true, MenuAction::None);
                }
            }
        }

        let rows = self.build_rows(settings, status, tel, open_hk, master_hk, cfg_path);
        self.clamp_selection(&rows);

        match vk {
            VK_ESCAPE => return (true, MenuAction::CloseMenu),
            VK_Q => {
                self.tab = (self.tab + TABS.len() - 1) % TABS.len();
                self.selected = 0;
                self.scroll_y = 0.0;
                return (true, MenuAction::None);
            }
            VK_E => {
                self.tab = (self.tab + 1) % TABS.len();
                self.selected = 0;
                self.scroll_y = 0.0;
                return (true, MenuAction::None);
            }
            VK_UP => {
                self.move_selection(&rows, -1);
                return (true, MenuAction::None);
            }
            VK_DOWN => {
                self.move_selection(&rows, 1);
                return (true, MenuAction::None);
            }
            VK_PRIOR => {
                self.move_selection(&rows, -5);
                return (true, MenuAction::None);
            }
            VK_NEXT => {
                self.move_selection(&rows, 5);
                return (true, MenuAction::None);
            }
            VK_LEFT => {
                let mult = if (modifiers & MOD_SHIFT) != 0 { 5.0 } else { 1.0 };
                let act = self.adjust_row(&rows, self.selected, -mult, settings, status);
                return (true, act);
            }
            VK_RIGHT => {
                let mult = if (modifiers & MOD_SHIFT) != 0 { 5.0 } else { 1.0 };
                let act = self.adjust_row(&rows, self.selected, mult, settings, status);
                return (true, act);
            }
            VK_RETURN | VK_SPACE => {
                let act = self.activate_row(&rows, self.selected, settings, status);
                return (true, act);
            }
            VK_BACK => {
                if let Some(Row {
                    kind: RowKind::OsShocker { index, .. },
                    ..
                }) = rows.get(self.selected)
                {
                    return (true, MenuAction::RemoveShocker(*index));
                }
                return (true, MenuAction::CloseMenu);
            }
            _ => {}
        }

        (true, MenuAction::None)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn handle_gamepad(
        &mut self,
        pad: &Pad,
        settings: &mut Settings,
        status: &CompanionStatus,
        tel: &Telemetry,
        open_hk: &str,
        master_hk: &str,
        cfg_path: &str,
    ) -> MenuAction {
        if !self.open {
            self.prev_pad_buttons = pad.buttons;
            return MenuAction::None;
        }
        let pressed = pad.buttons & !self.prev_pad_buttons;
        self.prev_pad_buttons = pad.buttons;
        if pressed == 0 {
            return MenuAction::None;
        }

        let rows = self.build_rows(settings, status, tel, open_hk, master_hk, cfg_path);
        self.clamp_selection(&rows);

        if (pressed & PAD_B) != 0 {
            if self.edit.take().is_some() {
                return MenuAction::None;
            }
            return MenuAction::CloseMenu;
        }
        if (pressed & PAD_LEFT_SHOULDER) != 0 {
            self.tab = (self.tab + TABS.len() - 1) % TABS.len();
            self.selected = 0;
            self.scroll_y = 0.0;
            return MenuAction::None;
        }
        if (pressed & PAD_RIGHT_SHOULDER) != 0 {
            self.tab = (self.tab + 1) % TABS.len();
            self.selected = 0;
            self.scroll_y = 0.0;
            return MenuAction::None;
        }
        if (pressed & PAD_DPAD_UP) != 0 {
            self.move_selection(&rows, -1);
            return MenuAction::None;
        }
        if (pressed & PAD_DPAD_DOWN) != 0 {
            self.move_selection(&rows, 1);
            return MenuAction::None;
        }
        if (pressed & PAD_DPAD_LEFT) != 0 {
            return self.adjust_row(&rows, self.selected, -1.0, settings, status);
        }
        if (pressed & PAD_DPAD_RIGHT) != 0 {
            return self.adjust_row(&rows, self.selected, 1.0, settings, status);
        }
        if (pressed & PAD_A) != 0 {
            return self.activate_row(&rows, self.selected, settings, status);
        }
        MenuAction::None
    }

    #[allow(clippy::too_many_arguments)]
    pub fn handle_mouse_poll(
        &mut self,
        host: Host,
        wheel_delta: i32,
        settings: &mut Settings,
        status: &CompanionStatus,
        tel: &Telemetry,
        open_hk: &str,
        master_hk: &str,
        cfg_path: &str,
    ) -> MenuAction {
        if !self.open {
            self.prev_mouse_left = false;
            return MenuAction::None;
        }

        let Some((mx, my)) = host.input().pointer_pos() else {
            return MenuAction::None;
        };
        let scale = settings.general.menu_scale.clamp(0.75, 2.0);
        let [px, py, pw, ph] = self.last_panel_rect;
        if pw <= 0.0 || ph <= 0.0 {
            return MenuAction::None;
        }

        let rows = self.build_rows(settings, status, tel, open_hk, master_hk, cfg_path);
        let view_h = PANEL_H - HEADER_H - TABS_H - FOOTER_H - BODY_PAD * 2.0;
        let total_h = total_rows_height(&rows);

        if wheel_delta != 0 && mx >= px && mx <= px + pw && my >= py && my <= py + ph {
            let step = if wheel_delta > 0 { -34.0 } else { 34.0 };
            self.scroll_y = (self.scroll_y + step).clamp(0.0, (total_h - view_h).max(0.0));
        }

        // Convert mouse coordinates into unscaled panel space.
        let lx = (mx - px) / scale;
        let ly = (my - py) / scale;

        let buttons = unsafe { (host.raw().input_more.mouse_buttons)(host.raw().input_more.ctx) };
        let left_down = (buttons & MOUSE_LEFT) != 0;
        let left_clicked = left_down && !self.prev_mouse_left;
        self.prev_mouse_left = left_down;

        if lx < 0.0 || lx > PANEL_W || ly < 0.0 || ly > PANEL_H {
            return MenuAction::None;
        }

        // Close button top-right
        if left_clicked && lx >= PANEL_W - 44.0 && ly <= HEADER_H {
            return MenuAction::CloseMenu;
        }

        // Tab bar hit-test
        if (HEADER_H..=HEADER_H + TABS_H).contains(&ly) {
            let tab_w = PANEL_W / TABS.len() as f32;
            let idx = (lx / tab_w).floor() as usize;
            if idx < TABS.len() && left_clicked {
                self.tab = idx;
                self.edit = None;
                self.selected = 0;
                self.scroll_y = 0.0;
            }
            return MenuAction::None;
        }

        // Body rows hit-test
        let body_top = HEADER_H + TABS_H + BODY_PAD;
        let body_bottom = PANEL_H - FOOTER_H - BODY_PAD;
        if (body_top..=body_bottom).contains(&ly) && (BODY_PAD..=PANEL_W - BODY_PAD).contains(&lx) {
            let content_y = (ly - body_top) + self.scroll_y;
            let mut cur_y = 0.0_f32;
            for (idx, row) in rows.iter().enumerate() {
                let h = row_height(&row.kind);
                if content_y >= cur_y && content_y <= cur_y + h {
                    if row.kind.is_interactive() {
                        self.selected = idx;
                        if left_clicked {
                            // Check if user clicked left/right side of a slider for +/- control.
                            match &row.kind {
                                RowKind::IntSlider { .. } | RowKind::FloatSlider { .. } => {
                                    let val_x0 = PANEL_W - BODY_PAD - 210.0;
                                    let mid_x = PANEL_W - BODY_PAD - 105.0;
                                    if lx >= val_x0 && lx < mid_x {
                                        return self.adjust_row(&rows, idx, -1.0, settings, status);
                                    } else if lx >= mid_x {
                                        return self.adjust_row(&rows, idx, 1.0, settings, status);
                                    }
                                }
                                _ => {}
                            }
                            return self.activate_row(&rows, idx, settings, status);
                        }
                    }
                    break;
                }
                cur_y += h + ROW_GAP;
            }
        }

        MenuAction::None
    }

    fn commit_text_edit(&mut self, edit: TextEdit, settings: &mut Settings) -> MenuAction {
        let val = edit.buffer.trim().to_owned();
        match edit.field {
            TextId::BpServerUrl => {
                if !val.is_empty() {
                    settings.buttplug.server_url = val;
                }
            }
            TextId::OsBaseUrl => {
                if !val.is_empty() {
                    settings.openshock.base_url = val;
                }
            }
            TextId::OsApiToken => {
                settings.openshock.api_token = val;
            }
            TextId::NewShockerUuid => {
                self.new_shocker_uuid = val;
                return MenuAction::None;
            }
        }
        settings.sanitize();
        MenuAction::SettingsChanged { save: true }
    }

    fn activate_row(
        &mut self,
        rows: &[Row],
        idx: usize,
        settings: &mut Settings,
        status: &CompanionStatus,
    ) -> MenuAction {
        let Some(row) = rows.get(idx) else {
            return MenuAction::None;
        };
        match &row.kind {
            RowKind::Section | RowKind::Info { .. } => MenuAction::None,
            RowKind::Toggle { id, .. } => self.toggle(*id, settings),
            RowKind::Choice { id, .. } => {
                self.cycle_choice(*id, 1, settings);
                MenuAction::SettingsChanged { save: true }
            }
            RowKind::IntSlider { .. } | RowKind::FloatSlider { .. } => {
                self.adjust_row(rows, idx, 1.0, settings, status)
            }
            RowKind::Text { id, value, .. } => {
                self.edit = Some(TextEdit {
                    field: *id,
                    buffer: value.clone(),
                });
                MenuAction::None
            }
            RowKind::Button { id, .. } => match id {
                ButtonId::EmergencyStop => MenuAction::EmergencyStop,
                ButtonId::TestVibrate => {
                    self.test_vibrate_until = Some(Instant::now() + Duration::from_millis(500));
                    MenuAction::TestVibrate
                }
                ButtonId::TestHitShock => MenuAction::TestHitShock,
                ButtonId::SaveConfig => MenuAction::SaveConfig,
                ButtonId::ReloadConfig => MenuAction::ReloadConfig,
                ButtonId::BpConnectToggle => {
                    if status.bp_state == BpConnectionState::Connected {
                        MenuAction::DisconnectButtplug
                    } else {
                        MenuAction::ConnectButtplug
                    }
                }
                ButtonId::BpScanToggle => MenuAction::ToggleBpScan,
                ButtonId::OsFetchShockers => MenuAction::FetchOpenShock,
                ButtonId::OsPasteToken => MenuAction::RequestPaste(TextId::OsApiToken),
                ButtonId::OsAddShocker => {
                    let id = self.new_shocker_uuid.trim().to_owned();
                    self.new_shocker_uuid.clear();
                    MenuAction::AddManualShocker(id)
                }
                ButtonId::ResetDefaults => {
                    let now = Instant::now();
                    if self.confirm_reset_until.is_some_and(|t| now < t) {
                        self.confirm_reset_until = None;
                        MenuAction::ResetDefaults
                    } else {
                        self.confirm_reset_until = Some(now + Duration::from_secs(4));
                        MenuAction::None
                    }
                }
            },
            RowKind::BpDevice { name, enabled, .. } => {
                if *enabled {
                    if !settings.buttplug.disabled_devices.iter().any(|d| d == name) {
                        settings.buttplug.disabled_devices.push(name.clone());
                    }
                } else {
                    settings.buttplug.disabled_devices.retain(|d| d != name);
                }
                MenuAction::SettingsChanged { save: true }
            }
            RowKind::OsShocker { index, .. } => {
                if let Some(s) = settings.openshock.shockers.get_mut(*index) {
                    s.enabled = !s.enabled;
                }
                MenuAction::SettingsChanged { save: true }
            }
        }
    }

    fn adjust_row(
        &mut self,
        rows: &[Row],
        idx: usize,
        dir: f32,
        settings: &mut Settings,
        _status: &CompanionStatus,
    ) -> MenuAction {
        let Some(row) = rows.get(idx) else {
            return MenuAction::None;
        };
        let step_dir = if dir >= 0.0 { 1 } else { -1 };
        match &row.kind {
            RowKind::Toggle { id, .. } => self.toggle(*id, settings),
            RowKind::Choice { id, .. } => {
                self.cycle_choice(*id, step_dir, settings);
                MenuAction::SettingsChanged { save: true }
            }
            RowKind::IntSlider { id, step, .. } => {
                let delta = (dir.round() as i64) * (*step);
                let bp = &mut settings.buttplug;
                let os = &mut settings.openshock;
                match id {
                    IntId::BpIntervalMs => {
                        bp.update_interval_ms =
                            (bp.update_interval_ms as i64 + delta).clamp(20, 250) as u64;
                    }
                    IntId::BpShootDurationMs => {
                        bp.shoot_duration_ms =
                            (bp.shoot_duration_ms as i64 + delta).clamp(40, 2000) as u64;
                    }
                    IntId::BpShootCooldownMs => {
                        bp.shoot_cooldown_ms =
                            (bp.shoot_cooldown_ms as i64 + delta).clamp(20, 2000) as u64;
                    }
                    IntId::BpMeleeDurationMs => {
                        bp.melee_duration_ms =
                            (bp.melee_duration_ms as i64 + delta).clamp(50, 3000) as u64;
                    }
                    IntId::BpMeleeCooldownMs => {
                        bp.melee_cooldown_ms =
                            (bp.melee_cooldown_ms as i64 + delta).clamp(50, 3000) as u64;
                    }
                    IntId::BpVehDurationMs => {
                        bp.vehicle_damage_duration_ms =
                            (bp.vehicle_damage_duration_ms as i64 + delta).clamp(50, 5000) as u64;
                    }
                    IntId::BpVehCooldownMs => {
                        bp.vehicle_damage_cooldown_ms =
                            (bp.vehicle_damage_cooldown_ms as i64 + delta).clamp(50, 5000) as u64;
                    }
                    IntId::BpPlayerDurationMs => {
                        bp.player_damage_duration_ms =
                            (bp.player_damage_duration_ms as i64 + delta).clamp(50, 5000) as u64;
                    }
                    IntId::BpPlayerCooldownMs => {
                        bp.player_damage_cooldown_ms =
                            (bp.player_damage_cooldown_ms as i64 + delta).clamp(50, 5000) as u64;
                    }
                    IntId::BpDeathDurationMs => {
                        bp.player_death_duration_ms =
                            (bp.player_death_duration_ms as i64 + delta).clamp(100, 10_000) as u64;
                    }
                    IntId::OsHitFixedIntensity => {
                        os.hit_fixed_intensity = (i64::from(os.hit_fixed_intensity) + delta).clamp(1, 100) as u8;
                    }
                    IntId::OsHitMinIntensity => {
                        os.hit_intensity_min = (i64::from(os.hit_intensity_min) + delta).clamp(1, 100) as u8;
                    }
                    IntId::OsHitMaxIntensity => {
                        os.hit_intensity_max = (i64::from(os.hit_intensity_max) + delta).clamp(1, 100) as u8;
                    }
                    IntId::OsHitDurationMs => {
                        os.hit_duration_ms = (i64::from(os.hit_duration_ms) + delta).clamp(300, 30_000) as u32;
                    }
                    IntId::OsHitCooldownMs => {
                        os.hit_cooldown_ms = (os.hit_cooldown_ms as i64 + delta).clamp(300, 30_000) as u64;
                    }
                    IntId::OsDeathIntensity => {
                        os.death_intensity = (i64::from(os.death_intensity) + delta).clamp(1, 100) as u8;
                    }
                    IntId::OsDeathDurationMs => {
                        os.death_duration_ms = (i64::from(os.death_duration_ms) + delta).clamp(300, 30_000) as u32;
                    }
                    IntId::OsDeathCooldownMs => {
                        os.death_cooldown_ms = (os.death_cooldown_ms as i64 + delta).clamp(1000, 60_000) as u64;
                    }
                }
                settings.sanitize();
                MenuAction::SettingsChanged { save: true }
            }
            RowKind::FloatSlider { id, step, .. } => {
                let delta = dir * (*step);
                let bp = &mut settings.buttplug;
                match id {
                    FloatId::BpScale => bp.intensity_scale += delta / 100.0,
                    FloatId::BpMin => bp.min_intensity += delta / 100.0,
                    FloatId::BpMax => bp.max_intensity += delta / 100.0,
                    FloatId::BpShootIntensity => bp.shoot_intensity += delta / 100.0,
                    FloatId::BpMeleeIntensity => bp.melee_intensity += delta / 100.0,
                    FloatId::BpVehFixedIntensity => {
                        bp.vehicle_damage_fixed_intensity += delta / 100.0;
                    }
                    FloatId::BpVehMinIntensity => bp.vehicle_damage_intensity_min += delta / 100.0,
                    FloatId::BpVehMaxIntensity => bp.vehicle_damage_intensity_max += delta / 100.0,
                    FloatId::BpVehDamageForMax => bp.vehicle_damage_for_max += delta,
                    FloatId::BpVehMinDamage => bp.vehicle_damage_min += delta,
                    FloatId::BpPlayerFixedIntensity => {
                        bp.player_damage_fixed_intensity += delta / 100.0;
                    }
                    FloatId::BpPlayerMinIntensity => {
                        bp.player_damage_intensity_min += delta / 100.0;
                    }
                    FloatId::BpPlayerMaxIntensity => {
                        bp.player_damage_intensity_max += delta / 100.0;
                    }
                    FloatId::BpPlayerDamageForMax => bp.player_damage_for_max += delta,
                    FloatId::BpPlayerMinDamage => bp.player_damage_min += delta,
                    FloatId::BpDeathIntensity => bp.player_death_intensity += delta / 100.0,
                    FloatId::OsHitDamageForMax => settings.openshock.hit_damage_for_max += delta,
                    FloatId::OsHitMinDamage => settings.openshock.hit_min_damage += delta,
                    FloatId::MenuScale => settings.general.menu_scale += delta,
                }
                settings.sanitize();
                MenuAction::SettingsChanged { save: true }
            }
            RowKind::BpDevice { name, enabled, .. } => {
                if *enabled {
                    if !settings.buttplug.disabled_devices.iter().any(|d| d == name) {
                        settings.buttplug.disabled_devices.push(name.clone());
                    }
                } else {
                    settings.buttplug.disabled_devices.retain(|d| d != name);
                }
                MenuAction::SettingsChanged { save: true }
            }
            RowKind::OsShocker { index, .. } => {
                if let Some(s) = settings.openshock.shockers.get_mut(*index) {
                    s.enabled = !s.enabled;
                }
                MenuAction::SettingsChanged { save: true }
            }
            _ => MenuAction::None,
        }
    }

    fn toggle(&mut self, id: ToggleId, settings: &mut Settings) -> MenuAction {
        match id {
            ToggleId::MasterEnabled => {
                settings.general.master_enabled = !settings.general.master_enabled;
                return MenuAction::MasterToggled;
            }
            ToggleId::BpEnabled => {
                settings.buttplug.enabled = !settings.buttplug.enabled;
            }
            ToggleId::BpAutoConnect => {
                settings.buttplug.auto_connect = !settings.buttplug.auto_connect;
            }
            ToggleId::BpAutoScan => {
                settings.buttplug.auto_scan = !settings.buttplug.auto_scan;
            }
            ToggleId::BpShootEnabled => {
                settings.buttplug.shoot_enabled = !settings.buttplug.shoot_enabled;
            }
            ToggleId::BpMeleeEnabled => {
                settings.buttplug.melee_enabled = !settings.buttplug.melee_enabled;
            }
            ToggleId::BpVehDamageEnabled => {
                settings.buttplug.vehicle_damage_enabled = !settings.buttplug.vehicle_damage_enabled;
            }
            ToggleId::BpPlayerDamageEnabled => {
                settings.buttplug.player_damage_enabled = !settings.buttplug.player_damage_enabled;
            }
            ToggleId::BpPlayerIncludeArmor => {
                settings.buttplug.player_include_armor_hits =
                    !settings.buttplug.player_include_armor_hits;
            }
            ToggleId::BpPlayerDeathEnabled => {
                settings.buttplug.player_death_enabled = !settings.buttplug.player_death_enabled;
            }
            ToggleId::OsEnabled => {
                settings.openshock.enabled = !settings.openshock.enabled;
            }
            ToggleId::OsShockOnHit => {
                settings.openshock.shock_on_hit = !settings.openshock.shock_on_hit;
            }
            ToggleId::OsShockOnDeath => {
                settings.openshock.shock_on_death = !settings.openshock.shock_on_death;
            }
            ToggleId::OsIncludeArmor => {
                settings.openshock.include_armor_hits = !settings.openshock.include_armor_hits;
            }
            ToggleId::OsIgnoreScriptHealth => {
                settings.openshock.ignore_script_health_set =
                    !settings.openshock.ignore_script_health_set;
            }
            ToggleId::ShowHud => {
                settings.general.show_hud_indicator = !settings.general.show_hud_indicator;
            }
            ToggleId::ToastNotifications => {
                settings.general.toast_notifications = !settings.general.toast_notifications;
            }
            ToggleId::LogEvents => {
                settings.general.log_events = !settings.general.log_events;
            }
            ToggleId::RevealToken => {
                self.reveal_token = !self.reveal_token;
                return MenuAction::None;
            }
        }
        MenuAction::SettingsChanged { save: true }
    }

    fn cycle_choice(&self, id: ChoiceId, _dir: i32, settings: &mut Settings) {
        match id {
            ChoiceId::BpVehMode => {
                settings.buttplug.vehicle_damage_mode = settings.buttplug.vehicle_damage_mode.next();
            }
            ChoiceId::BpPlayerMode => {
                settings.buttplug.player_damage_mode = settings.buttplug.player_damage_mode.next();
            }
            ChoiceId::OsCommandType => {
                settings.openshock.command_type = if _dir >= 0 {
                    settings.openshock.command_type.next()
                } else {
                    settings.openshock.command_type.prev()
                };
            }
            ChoiceId::OsHitMode => {
                settings.openshock.hit_mode = settings.openshock.hit_mode.next();
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        surface: &Overlay,
        settings: &Settings,
        status: &CompanionStatus,
        tel: &Telemetry,
        open_hk: &str,
        master_hk: &str,
        cfg_path: &str,
    ) {
        if !self.open {
            if settings.general.show_hud_indicator {
                render_hud_pill(surface, settings, status);
            }
            return;
        }

        let scale = settings.general.menu_scale.clamp(0.75, 2.0);
        let pw = (PANEL_W * scale).min(surface.width - 24.0);
        let ph = (PANEL_H * scale).min(surface.height - 24.0);
        let s = pw / PANEL_W;
        let px = ((surface.width - pw) * 0.5).max(12.0);
        let py = ((surface.height - ph) * 0.5).max(12.0);
        self.last_panel_rect = [px, py, pw, ph];

        // Backdrop
        surface.rect(px, py, pw, ph, COL_BG, 10.0 * s);
        surface.outline(px, py, pw, ph, COL_BORDER, 10.0 * s, 1.5 * s);

        // Header
        surface.rect(px, py, pw, HEADER_H * s, COL_HEADER, 10.0 * s);
        surface.text(
            px + 16.0 * s,
            py + 9.0 * s,
            "Booty Bang Buzz Mod",
            1.15 * s,
            COL_ACCENT,
            0,
        );

        let badge_txt = if settings.general.master_enabled {
            "MASTER: ON"
        } else {
            "MASTER: OFF"
        };
        let badge_col = if settings.general.master_enabled {
            COL_OK
        } else {
            COL_ERR
        };
        surface.text(px + 265.0 * s, py + 11.0 * s, badge_txt, 0.92 * s, badge_col, 0);

        let sub_txt = format!(
            "BP: {} | OS: {}",
            if settings.buttplug.enabled { "ON" } else { "OFF" },
            if settings.openshock.enabled { "ON" } else { "OFF" }
        );
        surface.text(
            px + pw - 58.0 * s,
            py + 12.0 * s,
            &sub_txt,
            0.84 * s,
            COL_MUTED,
            2,
        );
        surface.text(px + pw - 22.0 * s, py + 9.0 * s, "X", 1.05 * s, COL_TEXT, 1);

        let (dev_banner, dev_banner_col) = header_device_banner(settings, status);
        surface.text(
            px + 16.0 * s,
            py + 35.0 * s,
            &dev_banner,
            0.80 * s,
            dev_banner_col,
            0,
        );

        // Tabs
        let tab_y = py + HEADER_H * s;
        let tab_w = pw / TABS.len() as f32;
        for (idx, name) in TABS.iter().enumerate() {
            let tx = px + idx as f32 * tab_w;
            let active = idx == self.tab;
            let bg = if active { COL_ACCENT_SOFT } else { COL_CARD };
            surface.rect(tx + 1.0, tab_y, tab_w - 2.0, TABS_H * s, bg, 4.0 * s);
            if active {
                surface.rect(
                    tx + 4.0 * s,
                    tab_y + TABS_H * s - 3.0 * s,
                    tab_w - 8.0 * s,
                    3.0 * s,
                    COL_ACCENT,
                    1.0,
                );
            }
            surface.text(
                tx + tab_w * 0.5,
                tab_y + 8.0 * s,
                name,
                0.90 * s,
                if active { COL_TEXT } else { COL_MUTED },
                1,
            );
        }

        // Scrollable Body
        let rows = self.build_rows(settings, status, tel, open_hk, master_hk, cfg_path);
        self.clamp_selection(&rows);

        let body_x = px + BODY_PAD * s;
        let body_y = py + (HEADER_H + TABS_H + BODY_PAD) * s;
        let body_w = pw - BODY_PAD * 2.0 * s;
        let body_h = ph - (HEADER_H + TABS_H + FOOTER_H + BODY_PAD * 2.0) * s;
        let unscaled_view_h = body_h / s;
        let total_h = total_rows_height(&rows);
        self.scroll_y = self
            .scroll_y
            .clamp(0.0, (total_h - unscaled_view_h).max(0.0));

        surface.push_clip(body_x, body_y, body_w, body_h);
        let mut cur_y = 0.0_f32;
        for (idx, row) in rows.iter().enumerate() {
            let h = row_height(&row.kind);
            let ry = body_y + (cur_y - self.scroll_y) * s;
            let rh = h * s;
            if ry + rh >= body_y - 4.0 && ry <= body_y + body_h + 4.0 {
                let selected = idx == self.selected && row.kind.is_interactive();
                render_row(surface, row, body_x, ry, body_w, rh, s, selected, self.edit.as_ref());
            }
            cur_y += h + ROW_GAP;
        }
        surface.pop_clip();

        // Scrollbar if needed
        if total_h > unscaled_view_h && total_h > 0.0 {
            let track_x = px + pw - 8.0 * s;
            let frac = (unscaled_view_h / total_h).clamp(0.08, 1.0);
            let thumb_h = body_h * frac;
            let scroll_frac = self.scroll_y / (total_h - unscaled_view_h).max(1.0);
            let thumb_y = body_y + scroll_frac * (body_h - thumb_h);
            surface.rect(track_x, body_y, 4.0 * s, body_h, COL_TRACK, 2.0 * s);
            surface.rect(track_x, thumb_y, 4.0 * s, thumb_h, COL_ACCENT, 2.0 * s);
        }

        // Footer
        let foot_y = py + ph - FOOTER_H * s;
        surface.rect(px, foot_y, pw, FOOTER_H * s, COL_HEADER, 6.0 * s);
        let foot_text = if self.edit.is_some() {
            "Editing text: Type | Backspace | Ctrl+V Paste | Enter Save | Esc Cancel"
        } else {
            "Up/Down Select | Left/Right Adjust | Enter/A Toggle | Q/E or LB/RB Page | Esc/B Close"
        };
        surface.text(
            px + 14.0 * s,
            foot_y + 9.0 * s,
            foot_text,
            0.78 * s,
            COL_MUTED,
            0,
        );
    }
}

fn push_device_rows(rows: &mut Vec<Row>, settings: &Settings, status: &CompanionStatus) {
    if status.bp_devices.is_empty() {
        let (msg, col) = if status.bp_state != BpConnectionState::Connected {
            ("Intiface disconnected (start Intiface & Connect)", COL_ERR)
        } else if status.bp_scanning {
            ("Scanning Intiface for devices...", COL_WARN)
        } else {
            ("No devices connected (turn toy on & Scan)", COL_WARN)
        };
        rows.push(Row {
            label: "Connected Toys".into(),
            kind: RowKind::Info {
                value: msg.into(),
                color: col,
            },
        });
        return;
    }

    for dev in &status.bp_devices {
        let enabled = !settings
            .buttplug
            .disabled_devices
            .iter()
            .any(|d| d == &dev.name);
        rows.push(Row {
            label: format!("Toy: {}", dev.name),
            kind: RowKind::BpDevice {
                name: dev.name.clone(),
                enabled,
                vibrators: dev.vibrator_count,
            },
        });
    }
}

fn header_device_banner(settings: &Settings, status: &CompanionStatus) -> (String, [f32; 4]) {
    if status.bp_devices.is_empty() {
        return match status.bp_state {
            BpConnectionState::Connected => (
                if status.bp_scanning {
                    "Intiface Connected | Scanning for devices...".to_owned()
                } else {
                    "Intiface Connected | Devices: None connected".to_owned()
                },
                COL_WARN,
            ),
            BpConnectionState::Connecting => {
                ("Connecting to Intiface Central...".to_owned(), COL_WARN)
            }
            BpConnectionState::Error => (
                format!(
                    "Intiface Error: {}",
                    status.bp_error.as_deref().unwrap_or("connection failed")
                ),
                COL_ERR,
            ),
            BpConnectionState::Disconnected => (
                "Intiface Disconnected | Devices: None connected".to_owned(),
                COL_MUTED,
            ),
        };
    }

    let list: Vec<String> = status
        .bp_devices
        .iter()
        .map(|d| {
            let off = settings
                .buttplug
                .disabled_devices
                .iter()
                .any(|x| x == &d.name);
            if off {
                format!("{} (OFF)", d.name)
            } else {
                format!("{} ({}m)", d.name, d.vibrator_count)
            }
        })
        .collect();
    let joined = list.join(", ");
    let summary = format!("Connected ({}): {joined}", status.bp_devices.len());
    if summary.len() > 68 {
        (format!("{}...", &summary[..65]), COL_OK)
    } else {
        (summary, COL_OK)
    }
}

fn render_hud_pill(surface: &Overlay, settings: &Settings, status: &CompanionStatus) {
    let bp_label = if settings.buttplug.enabled {
        format!("ON ({})", status.bp_devices.len())
    } else if !status.bp_devices.is_empty() {
        format!("OFF ({} dev)", status.bp_devices.len())
    } else {
        "OFF".to_owned()
    };
    let text = format!(
        "Booty Bang Buzz: {} | BP:{bp_label} | OS:{}",
        if settings.general.master_enabled { "ON" } else { "OFF" },
        if settings.openshock.enabled { "ON" } else { "OFF" }
    );
    let col = if settings.general.master_enabled {
        COL_OK
    } else {
        COL_MUTED
    };
    surface.rect(14.0, 14.0, 325.0, 26.0, [0.06, 0.07, 0.10, 0.80], 6.0);
    surface.outline(14.0, 14.0, 325.0, 26.0, COL_BORDER, 6.0, 1.0);
    surface.text(24.0, 19.0, &text, 0.82, col, 0);
}

#[allow(clippy::too_many_arguments)]
fn render_row(
    surface: &Overlay,
    row: &Row,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    s: f32,
    selected: bool,
    edit: Option<&TextEdit>,
) {
    match &row.kind {
        RowKind::Section => {
            surface.text(x + 4.0 * s, y + 5.0 * s, &row.label, 0.90 * s, COL_ACCENT, 0);
            surface.line(
                x + 4.0 * s,
                y + h - 2.0 * s,
                x + w - 4.0 * s,
                y + h - 2.0 * s,
                [0.28, 0.34, 0.45, 0.55],
                1.0,
            );
            return;
        }
        RowKind::Info { value, color } => {
            surface.rect(x, y, w, h, [0.10, 0.11, 0.15, 0.72], 5.0 * s);
            surface.text(x + 12.0 * s, y + 7.0 * s, &row.label, 0.84 * s, COL_MUTED, 0);
            surface.text(x + w - 12.0 * s, y + 7.0 * s, value, 0.84 * s, *color, 2);
            return;
        }
        _ => {}
    }

    let bg = if selected { COL_ROW_SEL } else { COL_ROW };
    surface.rect(x, y, w, h, bg, 5.0 * s);
    if selected {
        surface.outline(x, y, w, h, COL_ACCENT, 5.0 * s, 1.3 * s);
    }

    let label_col = if selected { COL_TEXT } else { [0.86, 0.88, 0.92, 1.0] };
    surface.text(x + 12.0 * s, y + 7.0 * s, &row.label, 0.86 * s, label_col, 0);

    match &row.kind {
        RowKind::Toggle { value, .. } => {
            let txt = if *value { "ON" } else { "OFF" };
            let col = if *value { COL_OK } else { COL_ERR };
            surface.rect(
                x + w - 62.0 * s,
                y + 4.0 * s,
                50.0 * s,
                h - 8.0 * s,
                if *value {
                    [0.14, 0.34, 0.22, 0.9]
                } else {
                    [0.32, 0.14, 0.16, 0.9]
                },
                4.0 * s,
            );
            surface.text(x + w - 37.0 * s, y + 7.0 * s, txt, 0.85 * s, col, 1);
        }
        RowKind::IntSlider {
            value,
            min,
            max,
            suffix,
            ..
        } => {
            let frac = ((*value - *min) as f32 / (*max - *min).max(1) as f32).clamp(0.0, 1.0);
            draw_slider(surface, x, y, w, h, s, frac, &format!("< {value}{suffix} >"));
        }
        RowKind::FloatSlider {
            value,
            min,
            max,
            suffix,
            decimals,
            ..
        } => {
            let frac = ((*value - *min) / (*max - *min).max(0.001)).clamp(0.0, 1.0);
            let txt = format!("< {value:.prec$}{suffix} >", prec = *decimals);
            draw_slider(surface, x, y, w, h, s, frac, &txt);
        }
        RowKind::Choice { value, .. } => {
            surface.text(
                x + w - 12.0 * s,
                y + 7.0 * s,
                &format!("< {value} >"),
                0.85 * s,
                COL_WARN,
                2,
            );
        }
        RowKind::Text { id, value, masked } => {
            let active_edit = edit.filter(|e| e.field == *id);
            let display = if let Some(e) = active_edit {
                format!("{}|", e.buffer)
            } else if value.is_empty() {
                "(empty - press Enter to edit)".to_owned()
            } else if *masked {
                format!("{} ({} chars)", "*".repeat(value.len().min(12)), value.len())
            } else if value.len() > 34 {
                format!("{}...", &value[..31])
            } else {
                value.clone()
            };
            let box_w = 240.0 * s;
            let box_x = x + w - box_w - 10.0 * s;
            surface.rect(
                box_x,
                y + 3.0 * s,
                box_w,
                h - 6.0 * s,
                [0.08, 0.09, 0.12, 0.95],
                4.0 * s,
            );
            if active_edit.is_some() {
                surface.outline(box_x, y + 3.0 * s, box_w, h - 6.0 * s, COL_OK, 4.0 * s, 1.2 * s);
            }
            let col = if active_edit.is_some() {
                COL_OK
            } else if value.is_empty() {
                COL_MUTED
            } else {
                COL_TEXT
            };
            surface.text(box_x + box_w - 8.0 * s, y + 7.0 * s, &display, 0.80 * s, col, 2);
        }
        RowKind::Button { hint, danger, .. } => {
            let col = if *danger { COL_ERR } else { COL_ACCENT };
            surface.text(
                x + w - 12.0 * s,
                y + 7.0 * s,
                &format!("[{hint}]"),
                0.84 * s,
                col,
                2,
            );
        }
        RowKind::BpDevice {
            enabled, vibrators, ..
        } => {
            let txt = format!(
                "{vibrators} motor(s) | {}",
                if *enabled { "ON" } else { "OFF" }
            );
            surface.text(
                x + w - 12.0 * s,
                y + 7.0 * s,
                &txt,
                0.84 * s,
                if *enabled { COL_OK } else { COL_MUTED },
                2,
            );
        }
        RowKind::OsShocker { enabled, meta, .. } => {
            let txt = format!("{meta} | {}", if *enabled { "ON" } else { "OFF" });
            surface.text(
                x + w - 12.0 * s,
                y + 7.0 * s,
                &txt,
                0.84 * s,
                if *enabled { COL_OK } else { COL_MUTED },
                2,
            );
        }
        RowKind::Section | RowKind::Info { .. } => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_slider(surface: &Overlay, x: f32, y: f32, w: f32, h: f32, s: f32, frac: f32, text: &str) {
    let bar_w = 100.0 * s;
    let bar_x = x + w - 215.0 * s;
    let bar_y = y + h * 0.5 - 3.0 * s;
    surface.rect(bar_x, bar_y, bar_w, 6.0 * s, COL_TRACK, 3.0 * s);
    if frac > 0.01 {
        surface.rect(bar_x, bar_y, bar_w * frac, 6.0 * s, COL_ACCENT, 3.0 * s);
    }
    surface.text(x + w - 12.0 * s, y + 7.0 * s, text, 0.85 * s, COL_TEXT, 2);
}

fn row_height(kind: &RowKind) -> f32 {
    match kind {
        RowKind::Section => SECTION_H,
        _ => ROW_H,
    }
}

fn row_y_span(rows: &[Row], target: usize) -> (f32, f32) {
    let mut y = 0.0_f32;
    for (idx, row) in rows.iter().enumerate() {
        let h = row_height(&row.kind);
        if idx == target {
            return (y, y + h);
        }
        y += h + ROW_GAP;
    }
    (y, y)
}

fn total_rows_height(rows: &[Row]) -> f32 {
    rows.iter()
        .map(|r| row_height(&r.kind) + ROW_GAP)
        .sum::<f32>()
        .max(0.0)
}

fn short_id(id: &str) -> String {
    if id.len() <= 10 {
        id.to_owned()
    } else {
        format!("{}...", &id[..8])
    }
}

fn read_key_text(host: Host, vk: u8, modifiers: u8) -> Option<String> {
    let mut buf = [0u8; 32];
    let kbd = host.raw().keyboard;
    let len = unsafe { (kbd.key_text)(kbd.ctx, vk, modifiers, buf.as_mut_ptr(), buf.len()) };
    if len == 0 {
        return None;
    }
    let slice = &buf[..len.min(buf.len())];
    std::str::from_utf8(slice).ok().map(str::to_owned)
}
