//! Booty Bang Buzz Mod — PengVIn native Linux mod integrating Buttplug.io and OpenShock.

mod companion;
mod config;
mod damage;
mod haptics;
mod logging;
mod menu;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pengvin_mod::actions::{ActionId, KeyChord};
use pengvin_mod::input::{PAD_ALL_BUTTONS, Pad, VK_OEM_4, VK_OEM_6};
use pengvin_mod::overlay::Overlay;
use pengvin_mod::{Host, NativeMod, declare_mod};

use crate::companion::{BpConnectionState, CompanionBridge, read_clipboard_text};
use crate::config::{ConfigManager, Settings, ShockerEntry};
use crate::damage::{DamageEvent, DamagePolicy, DamageTracker, HealthWatch};
use crate::haptics::{GameplayEventDetector, HapticEventKind, HapticMixer};
use crate::menu::{MenuAction, MenuState, Telemetry, TextId};

const TOAST_MS: u32 = 2500;
const CONFIG_POLL_INTERVAL: Duration = Duration::from_secs(1);
const BP_CONNECT_RETRY: Duration = Duration::from_secs(5);

struct Runtime {
    config_mgr: ConfigManager,
    settings: Settings,
    menu: MenuState,
    os_damage: DamageTracker,
    bp_damage: DamageTracker,
    events: GameplayEventDetector,
    mixer: HapticMixer,
    telemetry: Telemetry,
    last_config_poll: Instant,
    last_bp_send: Instant,
    last_bp_connect_attempt: Option<Instant>,
    last_bp_intensity: f32,
    os_startup_fetched: bool,
    watches_installed: bool,
}

pub struct BootyBangBuzzMod {
    host: Host,
    started_at: Instant,
    companion: CompanionBridge,
    health_watch: HealthWatch,
    rt: Mutex<Runtime>,
    menu_open_flag: AtomicBool,
    act_open_menu: AtomicU32,
    act_master_toggle: AtomicU32,
    pending_wheel: AtomicI32,
    pending_paste_result: Arc<Mutex<Option<(TextId, String)>>>,
}

fn with_mod<F: FnOnce(&BootyBangBuzzMod)>(user: usize, f: F) {
    if user == 0 {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let m = unsafe { &*(user as *const BootyBangBuzzMod) };
        f(m);
    }));
}

unsafe extern "C" fn on_action_open_menu(user: usize, _id: ActionId) {
    with_mod(user, |m| {
        let open = {
            let mut rt = m.rt.lock().unwrap_or_else(|e| e.into_inner());
            rt.menu.toggle_open(m.host)
        };
        m.menu_open_flag.store(open, Ordering::Release);
    });
}

fn notify_master_toggle(
    host: Host,
    enabled: bool,
    bp: bool,
    os: bool,
    log_events: bool,
    source: &str,
) {
    let msg = if enabled {
        if !bp && !os {
            "Booty Bang Buzz Mod: Master ON (enable Buttplug/OpenShock in menu)"
        } else {
            "Booty Bang Buzz Mod: Master ON"
        }
    } else {
        "Booty Bang Buzz Mod: Master OFF"
    };
    host.toast(msg, TOAST_MS);
    if log_events {
        logging::info(
            host,
            &format!(
                "Booty Bang Buzz Mod: Master toggled {} ({source})",
                if enabled { "ON" } else { "OFF" }
            ),
        );
    }
}

unsafe extern "C" fn on_action_master_toggle(user: usize, _id: ActionId) {
    with_mod(user, |m| {
        let (enabled, bp, os, log_on) = {
            let mut rt = m.rt.lock().unwrap_or_else(|e| e.into_inner());
            rt.settings.general.master_enabled = !rt.settings.general.master_enabled;
            let master = rt.settings.general.master_enabled;
            if !master {
                rt.menu.test_vibrate_until = None;
                rt.mixer.clear();
                rt.last_bp_intensity = 0.0;
            }
            (
                master,
                rt.settings.buttplug.enabled,
                rt.settings.openshock.enabled,
                rt.settings.general.log_events,
            )
        };
        if !enabled {
            m.companion.buttplug_stop();
        }
        notify_master_toggle(m.host, enabled, bp, os, log_on, "hotkey");
    });
}

impl BootyBangBuzzMod {
    fn now_ms(&self) -> u64 {
        self.started_at.elapsed().as_millis() as u64
    }

    fn hotkey_labels(&self) -> (String, String) {
        let ext = self.host.actions_ext();
        let open_id = self.act_open_menu.load(Ordering::Relaxed);
        let master_id = self.act_master_toggle.load(Ordering::Relaxed);
        let open = ext
            .format_binding(open_id)
            .unwrap_or_else(|| "RightBracket".to_owned());
        let master = ext
            .format_binding(master_id)
            .unwrap_or_else(|| "LeftBracket".to_owned());
        (open, master)
    }

    fn handle_menu_action(&self, rt: &mut Runtime, act: MenuAction) {
        match act {
            MenuAction::None => {}
            MenuAction::CloseMenu => {
                rt.menu.close(self.host);
                self.menu_open_flag.store(false, Ordering::Release);
            }
            MenuAction::MasterToggled => {
                let enabled = rt.settings.general.master_enabled;
                if !enabled {
                    rt.menu.test_vibrate_until = None;
                    rt.mixer.clear();
                    rt.last_bp_intensity = 0.0;
                    self.companion.buttplug_stop();
                }
                notify_master_toggle(
                    self.host,
                    enabled,
                    rt.settings.buttplug.enabled,
                    rt.settings.openshock.enabled,
                    rt.settings.general.log_events,
                    "menu",
                );
            }
            MenuAction::SettingsChanged { save } => {
                if !rt.settings.general.master_enabled || !rt.settings.buttplug.enabled {
                    rt.mixer.clear();
                    rt.last_bp_intensity = 0.0;
                    self.companion.buttplug_stop();
                }
                if !rt.settings.buttplug.enabled
                    && self
                        .companion
                        .shared
                        .status
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .bp_state
                        == BpConnectionState::Connected
                {
                    // Keep connection if user only paused output, or stop motors cleanly.
                    self.companion.buttplug_stop();
                }
                if save
                    && let Err(e) = rt.config_mgr.save(&rt.settings)
                {
                    logging::warn(
                        self.host,
                        &format!("Booty Bang Buzz Mod: save failed: {e}"),
                    );
                }
            }
            MenuAction::ConnectButtplug => {
                rt.last_bp_connect_attempt = Some(Instant::now());
                if let Err(e) = self
                    .companion
                    .buttplug_connect(&rt.settings.buttplug.server_url, rt.settings.buttplug.auto_scan)
                {
                    self.toast_err(&rt.settings, &e);
                }
            }
            MenuAction::DisconnectButtplug => {
                self.companion.buttplug_disconnect();
            }
            MenuAction::ToggleBpScan => {
                let scanning = self
                    .companion
                    .shared
                    .status
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .bp_scanning;
                if let Err(e) = self.companion.buttplug_scan(!scanning) {
                    self.toast_err(&rt.settings, &e);
                }
            }
            MenuAction::FetchOpenShock => {
                if let Err(e) = self
                    .companion
                    .openshock_fetch(&rt.settings.openshock.base_url, &rt.settings.openshock.api_token)
                {
                    self.toast_err(&rt.settings, &e);
                }
            }
            MenuAction::TestVibrate => {
                let (bp_state, dev_count) = {
                    let st = self
                        .companion
                        .shared
                        .status
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    (st.bp_state.clone(), st.bp_devices.len())
                };
                if matches!(
                    bp_state,
                    BpConnectionState::Disconnected | BpConnectionState::Error
                ) && let Err(e) = self.companion.buttplug_connect(
                    &rt.settings.buttplug.server_url,
                    rt.settings.buttplug.auto_scan,
                ) {
                    self.toast_err(&rt.settings, &e);
                }
                rt.last_bp_intensity = 0.5;
                self.companion
                    .buttplug_vibrate(0.5, &rt.settings.buttplug.disabled_devices);
                if rt.settings.general.toast_notifications && dev_count == 0 {
                    self.host.toast(
                        "Booty Bang Buzz Mod: Test sent, but no Buttplug devices are connected",
                        TOAST_MS,
                    );
                }
            }
            MenuAction::TestHitShock => {
                let ids = rt.settings.openshock.enabled_shocker_ids();
                let res = self.companion.openshock_control(
                    &rt.settings.openshock.base_url,
                    &rt.settings.openshock.api_token,
                    &ids,
                    rt.settings.openshock.command_type.api_name(),
                    rt.settings.openshock.hit_fixed_intensity,
                    rt.settings.openshock.hit_duration_ms,
                    "test",
                );
                if let Err(e) = res {
                    self.toast_err(&rt.settings, &e);
                }
            }
            MenuAction::EmergencyStop => {
                rt.settings.force_startup_off();
                rt.menu.test_vibrate_until = None;
                rt.mixer.clear();
                rt.last_bp_intensity = 0.0;
                self.companion.buttplug_stop();
                if rt.settings.general.toast_notifications {
                    self.host.toast("Booty Bang Buzz Mod: EMERGENCY STOP (All OFF)", TOAST_MS);
                }
            }
            MenuAction::SaveConfig => match rt.config_mgr.save(&rt.settings) {
                Ok(()) => {
                    if rt.settings.general.toast_notifications {
                        self.host
                            .toast("Booty Bang Buzz Mod: Saved booty-bang-buzz-mod.toml", TOAST_MS);
                    }
                }
                Err(e) => self.toast_err(&rt.settings, &e),
            },
            MenuAction::ReloadConfig => match rt.config_mgr.reload_now() {
                Ok(new_s) => {
                    rt.settings = new_s;
                    if rt.settings.general.toast_notifications {
                        self.host.toast(
                            "Booty Bang Buzz Mod: Reloaded booty-bang-buzz-mod.toml",
                            TOAST_MS,
                        );
                    }
                }
                Err(e) => self.toast_err(&rt.settings, &e),
            },
            MenuAction::ResetDefaults => {
                let mut defaults = Settings::default();
                defaults.force_startup_off();
                rt.settings = defaults;
                let _ = rt.config_mgr.save(&rt.settings);
                self.companion.buttplug_stop();
                if rt.settings.general.toast_notifications {
                    self.host
                        .toast("Booty Bang Buzz Mod: Reset all settings to defaults", TOAST_MS);
                }
            }
            MenuAction::RequestPaste(field) => {
                let host = self.host;
                let slot = Arc::clone(&self.pending_paste_result);
                let _ = std::thread::Builder::new()
                    .name("bbbb-paste".into())
                    .spawn(move || {
                        if let Some(txt) = read_clipboard_text(host) {
                            *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some((field, txt));
                        }
                    });
            }
            MenuAction::AddManualShocker(id) => {
                let trimmed = id.trim();
                if !trimmed.is_empty()
                    && !rt.settings.openshock.shockers.iter().any(|s| s.id == trimmed)
                {
                    let n = rt.settings.openshock.shockers.len() + 1;
                    rt.settings.openshock.shockers.push(ShockerEntry {
                        id: trimmed.to_owned(),
                        name: format!("Shocker {n}"),
                        enabled: true,
                    });
                    let _ = rt.config_mgr.save(&rt.settings);
                }
            }
            MenuAction::RemoveShocker(index) => {
                if index < rt.settings.openshock.shockers.len() {
                    rt.settings.openshock.shockers.remove(index);
                    let _ = rt.config_mgr.save(&rt.settings);
                }
            }
        }
    }

    fn toast_err(&self, settings: &Settings, err: &str) {
        logging::warn(self.host, &format!("Booty Bang Buzz Mod: {err}"));
        if settings.general.toast_notifications {
            self.host
                .toast(&format!("Booty Bang Buzz Mod: {err}"), TOAST_MS);
        }
    }

    fn send_shock(&self, settings: &Settings, intensity: u8, duration_ms: u32, tag: &str) {
        let ids = settings.openshock.enabled_shocker_ids();
        if ids.is_empty() || settings.openshock.api_token.trim().is_empty() {
            if settings.general.log_events {
                logging::info(
                    self.host,
                    &format!("Booty Bang Buzz Mod: {tag} skipped (no token or enabled shockers)"),
                );
            }
            return;
        }
        if settings.general.log_events {
            logging::info(
                self.host,
                &format!(
                    "Booty Bang Buzz Mod: sending {tag} ({} {intensity}% for {duration_ms}ms to {} shocker(s))",
                    settings.openshock.command_type.label(),
                    ids.len()
                ),
            );
        }
        if let Err(e) = self.companion.openshock_control(
            &settings.openshock.base_url,
            &settings.openshock.api_token,
            &ids,
            settings.openshock.command_type.api_name(),
            intensity,
            duration_ms,
            tag,
        ) {
            logging::warn(
                self.host,
                &format!("Booty Bang Buzz Mod: {tag} failed: {e}"),
            );
        }
    }
}

impl NativeMod for BootyBangBuzzMod {
    const HAS_OVERLAY: bool = true;
    const HAS_KEY_LISTENER: bool = true;
    const HAS_MOUSE_LISTENER: bool = true;
    const HAS_GAMEPAD_LISTENER: bool = true;

    fn init(host: Host) -> Result<Self, String> {
        let (config_mgr, settings, notice) = ConfigManager::new(host.data_dir(), host.mod_dir());
        if let Some(msg) = notice {
            logging::warn(host, &format!("Booty Bang Buzz Mod: {msg}"));
        }
        logging::info(
            host,
            "Booty Bang Buzz Mod initialized (Master OFF by default)",
        );

        Ok(Self {
            host,
            started_at: Instant::now(),
            companion: CompanionBridge::new(host),
            health_watch: HealthWatch::new(),
            rt: Mutex::new(Runtime {
                config_mgr,
                settings,
                menu: MenuState::default(),
                os_damage: DamageTracker::new(),
                bp_damage: DamageTracker::new(),
                events: GameplayEventDetector::new(),
                mixer: HapticMixer::new(),
                telemetry: Telemetry::default(),
                last_config_poll: Instant::now(),
                last_bp_send: Instant::now(),
                last_bp_connect_attempt: None,
                last_bp_intensity: 0.0,
                os_startup_fetched: false,
                watches_installed: false,
            }),
            menu_open_flag: AtomicBool::new(false),
            act_open_menu: AtomicU32::new(0),
            act_master_toggle: AtomicU32::new(0),
            pending_wheel: AtomicI32::new(0),
            pending_paste_result: Arc::new(Mutex::new(None)),
        })
    }

    fn register(&self, host: Host) -> Result<(), String> {
        let user = std::ptr::from_ref(self) as usize;

        let actions = host.actions();
        let open_id = actions
            .action("open_menu", "Open Booty Bang Buzz Mod Menu")
            .description("Open or close the Booty Bang Buzz Mod configuration menu.")
            .default_key(KeyChord::new(VK_OEM_6, 0))
            .consume(true)
            .on_trigger(on_action_open_menu, user)
            .unwrap_or(0);
        self.act_open_menu.store(open_id, Ordering::Release);

        let master_id = actions
            .action("master_toggle", "Master Toggle (Buttplug & OpenShock)")
            .description("Quickly enable or disable all Booty Bang Buzz Mod outputs.")
            .default_key(KeyChord::new(VK_OEM_4, 0))
            .consume(false)
            .on_trigger(on_action_master_toggle, user)
            .unwrap_or(0);
        self.act_master_toggle.store(master_id, Ordering::Release);

        Ok(())
    }

    fn tick(&self, _frame: u32, _dt: f64, player_ready: bool) {
        let frame = self.health_watch.advance_frame();
        let now_ms = self.now_ms();

        // Drain async companion events meant for main state.
        let fetched_shockers = self
            .companion
            .shared
            .pending_os_sync
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        let pending_toasts = {
            let mut q = self
                .companion
                .shared
                .pending_toasts
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut *q)
        };
        let pending_paste = self
            .pending_paste_result
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        let wheel = self.pending_wheel.swap(0, Ordering::AcqRel);

        let mut rt_guard = self.rt.lock().unwrap_or_else(|e| e.into_inner());
        let rt = &mut *rt_guard;

        if rt.settings.general.toast_notifications {
            for toast_msg in pending_toasts {
                self.host.toast(&toast_msg, TOAST_MS);
            }
        }

        if let Some((field, txt)) = pending_paste
            && rt.menu.apply_paste(field, &txt, &mut rt.settings)
        {
            let _ = rt.config_mgr.save(&rt.settings);
        }

        if let Some(shockers) = fetched_shockers {
            let mut merged = Vec::with_capacity(shockers.len());
            for s in shockers {
                let enabled = rt
                    .settings
                    .openshock
                    .shockers
                    .iter()
                    .find(|old| old.id == s.id)
                    .is_none_or(|old| old.enabled);
                merged.push(ShockerEntry {
                    id: s.id,
                    name: s.name,
                    enabled,
                });
            }
            // Keep any manually entered UUIDs not returned by the API.
            for old in &rt.settings.openshock.shockers {
                if !old.id.is_empty() && !merged.iter().any(|m| m.id == old.id) {
                    merged.push(old.clone());
                }
            }
            rt.settings.openshock.shockers = merged;
            let _ = rt.config_mgr.save(&rt.settings);
        }

        // Poll config file for live edits every 1s.
        if rt.last_config_poll.elapsed() >= CONFIG_POLL_INTERVAL {
            rt.last_config_poll = Instant::now();
            if let Some(res) = rt.config_mgr.poll_changed() {
                match res {
                    Ok(new_settings) => {
                        rt.settings = new_settings;
                        if rt.settings.general.toast_notifications {
                            self.host
                                .toast("Booty Bang Buzz Mod: Config reloaded", TOAST_MS);
                        }
                    }
                    Err(e) => self.toast_err(&rt.settings, &e),
                }
            }
        }

        // Install script-thread native watches once.
        if !rt.watches_installed && self.host.natives().on_script_thread() {
            rt.watches_installed = true;
            self.health_watch.install(self.host);
        }

        // Refresh OpenShock shocker metadata once at startup if an API token is configured.
        if !rt.os_startup_fetched && !rt.settings.openshock.api_token.trim().is_empty() {
            rt.os_startup_fetched = true;
            let _ = self
                .companion
                .openshock_fetch(&rt.settings.openshock.base_url, &rt.settings.openshock.api_token);
        }

        // Handle menu blocking & mouse polling while open.
        if rt.menu.open {
            self.host.input().block_title(
                pengvin_mod::input::BLOCK_KEYBOARD
                    | pengvin_mod::input::BLOCK_MOUSE
                    | pengvin_mod::input::BLOCK_ALL_PAD,
            );
            let status_snap = self
                .companion
                .shared
                .status
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            let tel_snap = rt.telemetry.clone();
            let (open_hk, master_hk) = self.hotkey_labels();
            let cfg_path = rt
                .config_mgr
                .path()
                .map_or_else(|| "unavailable".to_owned(), |p| p.display().to_string());
            let mut settings_clone = rt.settings.clone();
            let act = rt.menu.handle_mouse_poll(
                self.host,
                wheel,
                &mut settings_clone,
                &status_snap,
                &tel_snap,
                &open_hk,
                &master_hk,
                &cfg_path,
            );
            rt.settings = settings_clone;
            self.handle_menu_action(rt, act);
        }

        // ------------------------------------------------------------------
        // 1) In-game event sampling (player damage/death, shooting, melee, car damage)
        // ------------------------------------------------------------------
        if player_ready && self.host.natives().on_script_thread() {
            let (ped, hp, armor) = damage::sample_player_vitals(self.host);
            self.health_watch.set_player(ped);
            rt.telemetry.player_hp = hp;
            rt.telemetry.player_armor = armor;

            let script_set_frame = self.health_watch.script_set_frame();
            let os_cfg = rt.settings.openshock.clone();
            let os_policy = DamagePolicy::from(&os_cfg);
            if let Some(ev) =
                rt.os_damage
                    .step(ped, hp, armor, frame, script_set_frame, now_ms, &os_policy)
            {
                let active =
                    rt.settings.general.master_enabled && rt.settings.openshock.enabled;
                match ev {
                    DamageEvent::Hit { damage } => {
                        let intensity = os_cfg.compute_hit_intensity(damage);
                        rt.telemetry.last_damage_event =
                            format!("Hit -{damage:.1} -> {intensity}%");
                        if active {
                            self.send_shock(
                                &rt.settings,
                                intensity,
                                os_cfg.hit_duration_ms,
                                "hit",
                            );
                        }
                    }
                    DamageEvent::Death => {
                        rt.telemetry.last_damage_event =
                            format!("Death -> {}%", os_cfg.death_intensity);
                        if active {
                            self.send_shock(
                                &rt.settings,
                                os_cfg.death_intensity,
                                os_cfg.death_duration_ms,
                                "death",
                            );
                        }
                    }
                }
            }

            let bp_cfg = rt.settings.buttplug.clone();
            let bp_policy = DamagePolicy::from(&bp_cfg);
            if let Some(ev) =
                rt.bp_damage
                    .step(ped, hp, armor, frame, script_set_frame, now_ms, &bp_policy)
            {
                match ev {
                    DamageEvent::Hit { damage } => {
                        let amp = bp_cfg.compute_player_damage_intensity(damage);
                        if rt.mixer.trigger(
                            HapticEventKind::PlayerDamage,
                            amp,
                            bp_cfg.player_damage_duration_ms,
                            bp_cfg.player_damage_cooldown_ms,
                            now_ms,
                            format!("Player Hit (-{damage:.1})"),
                        ) && rt.settings.general.log_events
                        {
                            logging::info(
                                self.host,
                                &format!(
                                    "Booty Bang Buzz Mod event: player hit -{damage:.1} ({:.0}%)",
                                    amp * 100.0
                                ),
                            );
                        }
                    }
                    DamageEvent::Death => {
                        if rt.mixer.trigger(
                            HapticEventKind::PlayerDeath,
                            bp_cfg.player_death_intensity,
                            bp_cfg.player_death_duration_ms,
                            0,
                            now_ms,
                            format!(
                                "Player Death ({:.0}%)",
                                bp_cfg.player_death_intensity * 100.0
                            ),
                        ) && rt.settings.general.log_events
                        {
                            logging::info(self.host, "Booty Bang Buzz Mod event: player death");
                        }
                    }
                }
            }

            let gameplay = rt.events.sample(self.host, ped, now_ms, &bp_cfg);
            if gameplay.shot_fired
                && bp_cfg.shoot_enabled
                && rt.mixer.trigger(
                    HapticEventKind::Shoot,
                    bp_cfg.shoot_intensity,
                    bp_cfg.shoot_duration_ms,
                    bp_cfg.shoot_cooldown_ms,
                    now_ms,
                    format!("Gun Shot ({:.0}%)", bp_cfg.shoot_intensity * 100.0),
                )
                && rt.settings.general.log_events
            {
                logging::info(self.host, "Booty Bang Buzz Mod event: shot fired");
            }
            if gameplay.melee_hit
                && bp_cfg.melee_enabled
                && rt.mixer.trigger(
                    HapticEventKind::MeleeHit,
                    bp_cfg.melee_intensity,
                    bp_cfg.melee_duration_ms,
                    bp_cfg.melee_cooldown_ms,
                    now_ms,
                    format!("Melee Hit ({:.0}%)", bp_cfg.melee_intensity * 100.0),
                )
                && rt.settings.general.log_events
            {
                logging::info(self.host, "Booty Bang Buzz Mod event: melee hit");
            }
            if let Some(veh_dmg) = gameplay.vehicle_damage && bp_cfg.vehicle_damage_enabled {
                let amp = bp_cfg.compute_vehicle_damage_intensity(veh_dmg);
                if rt.mixer.trigger(
                    HapticEventKind::VehicleDamage,
                    amp,
                    bp_cfg.vehicle_damage_duration_ms,
                    bp_cfg.vehicle_damage_cooldown_ms,
                    now_ms,
                    format!("Car Damage (-{veh_dmg:.1})"),
                ) && rt.settings.general.log_events
                {
                    logging::info(
                        self.host,
                        &format!(
                            "Booty Bang Buzz Mod event: car damage -{veh_dmg:.1} ({:.0}%)",
                            amp * 100.0
                        ),
                    );
                }
            }
        } else {
            rt.os_damage.reset();
            rt.bp_damage.reset();
            rt.events.reset();
        }

        // ------------------------------------------------------------------
        // 2) Buttplug.io connection & event-pulse output dispatch
        // ------------------------------------------------------------------
        let (_raw_bp, mapped) = rt.mixer.sample(now_ms, &rt.settings.buttplug);
        rt.telemetry.last_bp_event = rt.mixer.last_event_summary().to_owned();

        let test_active = rt
            .menu
            .test_vibrate_until
            .is_some_and(|until| Instant::now() < until);
        if !test_active {
            rt.menu.test_vibrate_until = None;
        }

        let want_bp_active =
            (rt.settings.general.master_enabled && rt.settings.buttplug.enabled) || test_active;

        if rt.settings.buttplug.enabled || rt.settings.buttplug.auto_connect {
            let bp_state = self
                .companion
                .shared
                .status
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .bp_state
                .clone();
            if matches!(
                bp_state,
                BpConnectionState::Disconnected | BpConnectionState::Error
            ) && rt
                .last_bp_connect_attempt
                .is_none_or(|t| t.elapsed() >= BP_CONNECT_RETRY)
            {
                rt.last_bp_connect_attempt = Some(Instant::now());
                let _ = self.companion.buttplug_connect(
                    &rt.settings.buttplug.server_url,
                    rt.settings.buttplug.auto_scan,
                );
            }
        }

        let interval = Duration::from_millis(rt.settings.buttplug.update_interval_ms);
        if want_bp_active {
            let target = if test_active { 0.5 } else { mapped };
            rt.telemetry.bp_output = target;

            let starting = target > 0.0 && rt.last_bp_intensity == 0.0;
            let stopping = target == 0.0 && rt.last_bp_intensity > 0.0;
            let changed_significantly = (target - rt.last_bp_intensity).abs() >= 0.01;
            if starting || stopping || (changed_significantly && rt.last_bp_send.elapsed() >= interval)
            {
                rt.last_bp_send = Instant::now();
                rt.last_bp_intensity = target;
                if target == 0.0 {
                    self.companion.buttplug_stop();
                } else {
                    self.companion
                        .buttplug_vibrate(target, &rt.settings.buttplug.disabled_devices);
                }
            }
        } else {
            rt.telemetry.bp_output = 0.0;
            rt.mixer.clear();
            if rt.last_bp_intensity > 0.0 {
                rt.last_bp_intensity = 0.0;
                self.companion.buttplug_stop();
            }
        }
    }

    fn overlay(&self, surface: &Overlay) {
        let mut rt_guard = self.rt.lock().unwrap_or_else(|e| e.into_inner());
        let rt = &mut *rt_guard;
        let status = self
            .companion
            .shared
            .status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let settings = rt.settings.clone();
        let tel = rt.telemetry.clone();
        let (open_hk, master_hk) = self.hotkey_labels();
        let cfg_path = rt
            .config_mgr
            .path()
            .map_or_else(|| "unavailable".to_owned(), |p| p.display().to_string());
        rt.menu
            .render(surface, &settings, &status, &tel, &open_hk, &master_hk, &cfg_path);
    }

    fn on_key(&self, vk: u8, down: bool, _repeats: u16, modifiers: u8) -> bool {
        if !self.menu_open_flag.load(Ordering::Acquire) {
            return false;
        }
        let mut rt_guard = self.rt.lock().unwrap_or_else(|e| e.into_inner());
        let rt = &mut *rt_guard;
        if !rt.menu.open {
            return false;
        }
        let status = self
            .companion
            .shared
            .status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let tel = rt.telemetry.clone();
        let (open_hk, master_hk) = self.hotkey_labels();
        let cfg_path = rt
            .config_mgr
            .path()
            .map_or_else(|| "unavailable".to_owned(), |p| p.display().to_string());
        let mut settings_clone = rt.settings.clone();
        let (consumed, act) = rt.menu.handle_key(
            self.host,
            vk,
            down,
            modifiers,
            &mut settings_clone,
            &status,
            &tel,
            &open_hk,
            &master_hk,
            &cfg_path,
        );
        rt.settings = settings_clone;
        self.handle_menu_action(rt, act);
        consumed
    }

    fn on_mouse(&self, _buttons: u8, _dx: i32, _dy: i32, wheel: i32) -> bool {
        if !self.menu_open_flag.load(Ordering::Acquire) {
            return false;
        }
        if wheel != 0 {
            self.pending_wheel.fetch_add(wheel, Ordering::Relaxed);
        }
        true
    }

    fn on_gamepad(&self, slot: u32, connected: bool, pad: &mut Pad) -> u32 {
        if slot != 0 || !connected || !self.menu_open_flag.load(Ordering::Acquire) {
            return 0;
        }
        let mut rt_guard = self.rt.lock().unwrap_or_else(|e| e.into_inner());
        let rt = &mut *rt_guard;
        if !rt.menu.open {
            return 0;
        }
        let status = self
            .companion
            .shared
            .status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let tel = rt.telemetry.clone();
        let (open_hk, master_hk) = self.hotkey_labels();
        let cfg_path = rt
            .config_mgr
            .path()
            .map_or_else(|| "unavailable".to_owned(), |p| p.display().to_string());
        let mut settings_clone = rt.settings.clone();
        let act = rt.menu.handle_gamepad(
            pad,
            &mut settings_clone,
            &status,
            &tel,
            &open_hk,
            &master_hk,
            &cfg_path,
        );
        rt.settings = settings_clone;
        self.handle_menu_action(rt, act);
        PAD_ALL_BUTTONS
    }

    fn shutdown(&self) {
        self.health_watch.uninstall(self.host);
        {
            let mut rt_guard = self.rt.lock().unwrap_or_else(|e| e.into_inner());
            let rt = &mut *rt_guard;
            rt.menu.close(self.host);
            self.menu_open_flag.store(false, Ordering::Release);
        }
        self.companion.buttplug_stop();
        self.companion.shutdown();
    }
}

declare_mod!(BootyBangBuzzMod);
