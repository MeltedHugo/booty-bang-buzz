use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

pub const CONFIG_FILENAME: &str = "booty-bang-buzz-mod.toml";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum OpenShockKind {
    #[default]
    Shock,
    Vibrate,
    Sound,
}

impl OpenShockKind {
    pub const ALL: [Self; 3] = [Self::Shock, Self::Vibrate, Self::Sound];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Shock => "Shock",
            Self::Vibrate => "Vibrate",
            Self::Sound => "Sound",
        }
    }

    pub const fn api_name(self) -> &'static str {
        match self {
            Self::Shock => "Shock",
            Self::Vibrate => "Vibrate",
            Self::Sound => "Sound",
        }
    }

    pub fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|&v| v == self).unwrap_or(0);
        Self::ALL[(idx + 1) % Self::ALL.len()]
    }

    pub fn prev(self) -> Self {
        let idx = Self::ALL.iter().position(|&v| v == self).unwrap_or(0);
        Self::ALL[(idx + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HitMode {
    #[default]
    DamageScaled,
    Fixed,
}

impl HitMode {
    pub const fn label(self) -> &'static str {
        match self {
            Self::DamageScaled => "Damage Scaled",
            Self::Fixed => "Fixed Intensity",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::DamageScaled => Self::Fixed,
            Self::Fixed => Self::DamageScaled,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralConfig {
    /// Always reset to `false` when opening the game.
    pub master_enabled: bool,
    pub show_hud_indicator: bool,
    pub toast_notifications: bool,
    pub log_events: bool,
    pub menu_scale: f32,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            master_enabled: false,
            show_hud_indicator: false,
            toast_notifications: true,
            log_events: false,
            menu_scale: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ButtplugConfig {
    /// Active behind `general.master_enabled` by default (`true`); persisted in `booty-bang-buzz-mod.toml`.
    pub enabled: bool,
    pub server_url: String,
    pub auto_connect: bool,
    pub auto_scan: bool,
    pub intensity_scale: f32,
    pub min_intensity: f32,
    pub max_intensity: f32,
    pub update_interval_ms: u64,
    pub disabled_devices: Vec<String>,

    // Shooting a gun
    pub shoot_enabled: bool,
    pub shoot_intensity: f32,
    pub shoot_duration_ms: u64,
    pub shoot_cooldown_ms: u64,

    // Landing a melee attack
    pub melee_enabled: bool,
    pub melee_intensity: f32,
    pub melee_duration_ms: u64,
    pub melee_cooldown_ms: u64,

    // Vehicle receiving damage
    pub vehicle_damage_enabled: bool,
    pub vehicle_damage_mode: HitMode,
    pub vehicle_damage_fixed_intensity: f32,
    pub vehicle_damage_intensity_min: f32,
    pub vehicle_damage_intensity_max: f32,
    pub vehicle_damage_for_max: f32,
    pub vehicle_damage_min: f32,
    pub vehicle_damage_duration_ms: u64,
    pub vehicle_damage_cooldown_ms: u64,

    // Player receiving damage
    pub player_damage_enabled: bool,
    pub player_damage_mode: HitMode,
    pub player_damage_fixed_intensity: f32,
    pub player_damage_intensity_min: f32,
    pub player_damage_intensity_max: f32,
    pub player_damage_for_max: f32,
    pub player_damage_min: f32,
    pub player_damage_duration_ms: u64,
    pub player_damage_cooldown_ms: u64,
    pub player_include_armor_hits: bool,

    // Player death
    pub player_death_enabled: bool,
    pub player_death_intensity: f32,
    pub player_death_duration_ms: u64,
}

impl Default for ButtplugConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            server_url: "ws://127.0.0.1:12345".to_owned(),
            auto_connect: true,
            auto_scan: true,
            intensity_scale: 1.0,
            min_intensity: 0.0,
            max_intensity: 1.0,
            update_interval_ms: 25,
            disabled_devices: Vec::new(),

            shoot_enabled: true,
            shoot_intensity: 0.75,
            shoot_duration_ms: 140,
            shoot_cooldown_ms: 75,

            melee_enabled: true,
            melee_intensity: 0.85,
            melee_duration_ms: 220,
            melee_cooldown_ms: 200,

            vehicle_damage_enabled: true,
            vehicle_damage_mode: HitMode::DamageScaled,
            vehicle_damage_fixed_intensity: 0.70,
            vehicle_damage_intensity_min: 0.25,
            vehicle_damage_intensity_max: 1.0,
            vehicle_damage_for_max: 80.0,
            vehicle_damage_min: 2.0,
            vehicle_damage_duration_ms: 300,
            vehicle_damage_cooldown_ms: 250,

            player_damage_enabled: true,
            player_damage_mode: HitMode::DamageScaled,
            player_damage_fixed_intensity: 0.65,
            player_damage_intensity_min: 0.30,
            player_damage_intensity_max: 0.95,
            player_damage_for_max: 60.0,
            player_damage_min: 2.0,
            player_damage_duration_ms: 300,
            player_damage_cooldown_ms: 250,
            player_include_armor_hits: true,

            player_death_enabled: true,
            player_death_intensity: 1.0,
            player_death_duration_ms: 1200,
        }
    }
}

impl ButtplugConfig {
    /// Applies global intensity scaling and safety floor/cap to a `[0.0, 1.0]` event amplitude.
    pub fn apply_output_limits(&self, raw: f32) -> f32 {
        if !raw.is_finite() || raw <= 0.001 {
            return 0.0;
        }
        let scaled = (raw * self.intensity_scale.clamp(0.0, 2.0)).clamp(0.0, 1.0);
        if scaled <= 0.001 {
            return 0.0;
        }
        let min_v = self.min_intensity.clamp(0.0, 1.0);
        let max_v = self.max_intensity.clamp(min_v, 1.0);
        (min_v + scaled * (max_v - min_v)).clamp(0.0, max_v)
    }

    pub fn compute_vehicle_damage_intensity(&self, damage: f32) -> f32 {
        scaled_unit_intensity(
            self.vehicle_damage_mode,
            damage,
            self.vehicle_damage_fixed_intensity,
            self.vehicle_damage_intensity_min,
            self.vehicle_damage_intensity_max,
            self.vehicle_damage_min,
            self.vehicle_damage_for_max,
        )
    }

    pub fn compute_player_damage_intensity(&self, damage: f32) -> f32 {
        scaled_unit_intensity(
            self.player_damage_mode,
            damage,
            self.player_damage_fixed_intensity,
            self.player_damage_intensity_min,
            self.player_damage_intensity_max,
            self.player_damage_min,
            self.player_damage_for_max,
        )
    }
}

fn scaled_unit_intensity(
    mode: HitMode,
    damage: f32,
    fixed: f32,
    min_int: f32,
    max_int: f32,
    min_dmg: f32,
    max_dmg: f32,
) -> f32 {
    match mode {
        HitMode::Fixed => fixed.clamp(0.01, 1.0),
        HitMode::DamageScaled => {
            let lo = min_int.clamp(0.01, 1.0);
            let hi = max_int.clamp(lo, 1.0);
            let min_d = min_dmg.max(0.0);
            let max_d = max_dmg.max(min_d + 1.0);
            let t = ((damage - min_d) / (max_d - min_d)).clamp(0.0, 1.0);
            (lo + t * (hi - lo)).clamp(lo, hi)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShockerEntry {
    pub id: String,
    pub name: String,
    pub enabled: bool,
}

impl Default for ShockerEntry {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: "Shocker".to_owned(),
            enabled: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OpenShockConfig {
    /// Active behind `general.master_enabled` by default (`true`); persisted in `booty-bang-buzz-mod.toml`.
    pub enabled: bool,
    pub base_url: String,
    pub api_token: String,
    pub command_type: OpenShockKind,
    pub shock_on_hit: bool,
    pub shock_on_death: bool,
    pub hit_mode: HitMode,
    pub hit_fixed_intensity: u8,
    pub hit_intensity_min: u8,
    pub hit_intensity_max: u8,
    pub hit_damage_for_max: f32,
    pub hit_duration_ms: u32,
    pub hit_min_damage: f32,
    pub hit_cooldown_ms: u64,
    pub include_armor_hits: bool,
    pub ignore_script_health_set: bool,
    pub death_intensity: u8,
    pub death_duration_ms: u32,
    pub death_cooldown_ms: u64,
    pub shockers: Vec<ShockerEntry>,
}

impl Default for OpenShockConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            base_url: "https://api.openshock.app".to_owned(),
            api_token: String::new(),
            command_type: OpenShockKind::Shock,
            shock_on_hit: true,
            shock_on_death: true,
            hit_mode: HitMode::DamageScaled,
            hit_fixed_intensity: 25,
            hit_intensity_min: 10,
            hit_intensity_max: 45,
            hit_damage_for_max: 60.0,
            hit_duration_ms: 500,
            hit_min_damage: 2.0,
            hit_cooldown_ms: 1000,
            include_armor_hits: true,
            ignore_script_health_set: true,
            death_intensity: 70,
            death_duration_ms: 1500,
            death_cooldown_ms: 5000,
            shockers: Vec::new(),
        }
    }
}

impl OpenShockConfig {
    pub fn compute_hit_intensity(&self, damage: f32) -> u8 {
        match self.hit_mode {
            HitMode::Fixed => self.hit_fixed_intensity.clamp(1, 100),
            HitMode::DamageScaled => {
                let lo = self.hit_intensity_min.clamp(1, 100);
                let hi = self.hit_intensity_max.clamp(lo, 100);
                let max_dmg = self.hit_damage_for_max.max(1.0);
                let min_dmg = self.hit_min_damage.max(0.0);
                let span = (max_dmg - min_dmg).max(1.0);
                let t = ((damage - min_dmg) / span).clamp(0.0, 1.0);
                let val = f32::from(lo) + t * f32::from(hi - lo);
                (val.round() as u8).clamp(lo, hi)
            }
        }
    }

    pub fn enabled_shocker_ids(&self) -> Vec<String> {
        self.shockers
            .iter()
            .filter(|s| s.enabled && !s.id.trim().is_empty())
            .map(|s| s.id.trim().to_owned())
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Settings {
    pub general: GeneralConfig,
    pub buttplug: ButtplugConfig,
    pub openshock: OpenShockConfig,
}

impl Settings {
    pub fn sanitize(&mut self) {
        self.general.menu_scale = if self.general.menu_scale.is_finite() {
            self.general.menu_scale.clamp(0.75, 2.0)
        } else {
            1.0
        };

        let bp = &mut self.buttplug;
        if bp.server_url.trim().is_empty() {
            bp.server_url = "ws://127.0.0.1:12345".to_owned();
        } else {
            bp.server_url = bp.server_url.trim().to_owned();
        }
        bp.intensity_scale = clamp_finite(bp.intensity_scale, 0.0, 2.0, 1.0);
        bp.min_intensity = clamp_finite(bp.min_intensity, 0.0, 1.0, 0.0);
        bp.max_intensity = clamp_finite(bp.max_intensity, bp.min_intensity, 1.0, 1.0);
        bp.update_interval_ms = bp.update_interval_ms.clamp(20, 250);

        bp.shoot_intensity = clamp_finite(bp.shoot_intensity, 0.01, 1.0, 0.75);
        bp.shoot_duration_ms = bp.shoot_duration_ms.clamp(40, 2000);
        bp.shoot_cooldown_ms = bp.shoot_cooldown_ms.clamp(20, 2000);

        bp.melee_intensity = clamp_finite(bp.melee_intensity, 0.01, 1.0, 0.85);
        bp.melee_duration_ms = bp.melee_duration_ms.clamp(50, 3000);
        bp.melee_cooldown_ms = bp.melee_cooldown_ms.clamp(50, 3000);

        bp.vehicle_damage_fixed_intensity =
            clamp_finite(bp.vehicle_damage_fixed_intensity, 0.01, 1.0, 0.70);
        bp.vehicle_damage_intensity_min =
            clamp_finite(bp.vehicle_damage_intensity_min, 0.01, 1.0, 0.25);
        bp.vehicle_damage_intensity_max = clamp_finite(
            bp.vehicle_damage_intensity_max,
            bp.vehicle_damage_intensity_min,
            1.0,
            1.0,
        );
        bp.vehicle_damage_min = clamp_finite(bp.vehicle_damage_min, 0.5, 200.0, 2.0);
        bp.vehicle_damage_for_max =
            clamp_finite(bp.vehicle_damage_for_max, bp.vehicle_damage_min + 1.0, 1000.0, 80.0);
        bp.vehicle_damage_duration_ms = bp.vehicle_damage_duration_ms.clamp(50, 5000);
        bp.vehicle_damage_cooldown_ms = bp.vehicle_damage_cooldown_ms.clamp(50, 5000);

        bp.player_damage_fixed_intensity =
            clamp_finite(bp.player_damage_fixed_intensity, 0.01, 1.0, 0.65);
        bp.player_damage_intensity_min =
            clamp_finite(bp.player_damage_intensity_min, 0.01, 1.0, 0.30);
        bp.player_damage_intensity_max = clamp_finite(
            bp.player_damage_intensity_max,
            bp.player_damage_intensity_min,
            1.0,
            0.95,
        );
        bp.player_damage_min = clamp_finite(bp.player_damage_min, 0.1, 100.0, 2.0);
        bp.player_damage_for_max =
            clamp_finite(bp.player_damage_for_max, bp.player_damage_min + 1.0, 500.0, 60.0);
        bp.player_damage_duration_ms = bp.player_damage_duration_ms.clamp(50, 5000);
        bp.player_damage_cooldown_ms = bp.player_damage_cooldown_ms.clamp(50, 5000);

        bp.player_death_intensity = clamp_finite(bp.player_death_intensity, 0.01, 1.0, 1.0);
        bp.player_death_duration_ms = bp.player_death_duration_ms.clamp(100, 10_000);

        let os = &mut self.openshock;
        if os.base_url.trim().is_empty() {
            os.base_url = "https://api.openshock.app".to_owned();
        } else {
            os.base_url = os.base_url.trim().trim_end_matches('/').to_owned();
        }
        os.api_token = os.api_token.trim().to_owned();
        os.hit_fixed_intensity = os.hit_fixed_intensity.clamp(1, 100);
        os.hit_intensity_min = os.hit_intensity_min.clamp(1, 100);
        os.hit_intensity_max = os.hit_intensity_max.clamp(os.hit_intensity_min, 100);
        os.hit_damage_for_max = clamp_finite(os.hit_damage_for_max, 1.0, 500.0, 60.0);
        os.hit_duration_ms = os.hit_duration_ms.clamp(300, 30_000);
        os.hit_min_damage = clamp_finite(os.hit_min_damage, 0.1, 100.0, 2.0);
        os.hit_cooldown_ms = os.hit_cooldown_ms.clamp(300, 30_000);
        os.death_intensity = os.death_intensity.clamp(1, 100);
        os.death_duration_ms = os.death_duration_ms.clamp(300, 30_000);
        os.death_cooldown_ms = os.death_cooldown_ms.clamp(1000, 60_000);
        for s in &mut os.shockers {
            s.id = s.id.trim().to_owned();
            s.name = s.name.trim().to_owned();
            if s.name.is_empty() {
                s.name = "Shocker".to_owned();
            }
        }
    }

    /// Forces the master toggle off at startup for safety while leaving configured services armed behind it.
    pub fn force_startup_off(&mut self) {
        self.general.master_enabled = false;
    }

    pub fn to_commented_toml(&self) -> Result<String, String> {
        let body = toml::to_string_pretty(self).map_err(|e| format!("TOML serialize error: {e}"))?;
        Ok(format!(
            "# Booty Bang Buzz Mod Configuration\n\
             # Note: For safety, general.master_enabled always starts as false when the\n\
             # game launches (buttplug.enabled and openshock.enabled persist your choice\n\
             # behind the master toggle). Editing this file reloads settings within 1s.\n\n\
             {body}"
        ))
    }
}

fn clamp_finite(v: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v.clamp(min, max)
    } else {
        fallback
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FileFingerprint {
    mtime_secs: u64,
    mtime_nanos: u32,
    len: u64,
    content_hash: u64,
}

impl FileFingerprint {
    fn from_meta_and_bytes(meta: &fs::Metadata, bytes: &[u8]) -> Self {
        let (mtime_secs, mtime_nanos) = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or((0, 0), |d| (d.as_secs(), d.subsec_nanos()));
        Self {
            mtime_secs,
            mtime_nanos,
            len: meta.len(),
            content_hash: fnv1a_64(bytes),
        }
    }
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

pub struct ConfigManager {
    path: Option<PathBuf>,
    last_fp: Option<FileFingerprint>,
}

impl ConfigManager {
    pub fn new(data_dir: &str, mod_dir: &str) -> (Self, Settings, Option<String>) {
        let path = (!data_dir.is_empty()).then(|| Path::new(data_dir).join(CONFIG_FILENAME));
        let seed_path = (!mod_dir.is_empty()).then(|| Path::new(mod_dir).join(CONFIG_FILENAME));

        let mut mgr = Self {
            path,
            last_fp: None,
        };
        let (settings, notice) = mgr.load_initial(seed_path.as_deref());
        (mgr, settings, notice)
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    fn load_initial(&mut self, seed_path: Option<&Path>) -> (Settings, Option<String>) {
        let mut settings = Settings::default();
        let mut notice = None;

        if let Some(path) = self.path.clone() {
            if !path.exists()
                && let Some(seed) = seed_path
                && seed.is_file()
                && let Ok(text) = fs::read_to_string(seed)
            {
                if let Some(parent) = path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = fs::write(&path, text);
            }

            if path.is_file() {
                match fs::read(&path) {
                    Ok(bytes) => {
                        if let Ok(meta) = fs::metadata(&path) {
                            self.last_fp = Some(FileFingerprint::from_meta_and_bytes(&meta, &bytes));
                        }
                        let text = String::from_utf8_lossy(&bytes);
                        match toml::from_str::<Settings>(&text) {
                            Ok(mut parsed) => {
                                parsed.sanitize();
                                settings = parsed;
                            }
                            Err(e) => {
                                notice = Some(format!(
                                    "Failed to parse {}: {e} (using defaults)",
                                    path.display()
                                ));
                            }
                        }
                    }
                    Err(e) => {
                        notice = Some(format!("Failed to read {}: {e}", path.display()));
                    }
                }
            } else {
                // Write an initial commented config file so the user can immediately find and edit it.
                settings.sanitize();
                settings.force_startup_off();
                let _ = self.save(&settings);
            }
        }

        // Enforce startup safety: everything starts toggled off when opening the game.
        settings.sanitize();
        settings.force_startup_off();
        (settings, notice)
    }

    pub fn save(&mut self, settings: &Settings) -> Result<(), String> {
        let Some(path) = self.path.as_ref() else {
            return Err("No mod data directory available".into());
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Create dir failed: {e}"))?;
        }
        let mut clean = settings.clone();
        clean.sanitize();
        let text = clean.to_commented_toml()?;
        let tmp = path.with_extension("toml.tmp");
        fs::write(&tmp, text.as_bytes()).map_err(|e| format!("Write failed: {e}"))?;
        if let Err(e) = fs::rename(&tmp, path) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("Rename failed: {e}"));
        }
        if let Ok(meta) = fs::metadata(path) {
            self.last_fp = Some(FileFingerprint::from_meta_and_bytes(&meta, text.as_bytes()));
        }
        Ok(())
    }

    pub fn reload_now(&mut self) -> Result<Settings, String> {
        let Some(path) = self.path.as_ref() else {
            return Err("No config path".into());
        };
        let bytes = fs::read(path).map_err(|e| format!("Read failed: {e}"))?;
        if let Ok(meta) = fs::metadata(path) {
            self.last_fp = Some(FileFingerprint::from_meta_and_bytes(&meta, &bytes));
        }
        let text = String::from_utf8_lossy(&bytes);
        let mut parsed = toml::from_str::<Settings>(&text)
            .map_err(|e| format!("Parse error: {e}"))?;
        parsed.sanitize();
        Ok(parsed)
    }

    pub fn poll_changed(&mut self) -> Option<Result<Settings, String>> {
        let path = self.path.as_ref()?;
        let meta = fs::metadata(path).ok()?;
        if !meta.is_file() {
            return None;
        }
        let bytes = fs::read(path).ok()?;
        let fp = FileFingerprint::from_meta_and_bytes(&meta, &bytes);
        if self.last_fp == Some(fp) {
            return None;
        }
        self.last_fp = Some(fp);
        let text = String::from_utf8_lossy(&bytes);
        Some(match toml::from_str::<Settings>(&text) {
            Ok(mut parsed) => {
                parsed.sanitize();
                Ok(parsed)
            }
            Err(e) => Err(format!("Config reload error: {e}")),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "bbbb_cfg_{tag}_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn startup_always_forces_toggles_off() {
        let dir = temp_dir("startup_off");
        let cfg_path = dir.join(CONFIG_FILENAME);
        fs::write(
            &cfg_path,
            r#"
[general]
master_enabled = true
show_hud_indicator = true

[buttplug]
enabled = true
server_url = "ws://127.0.0.1:55555"

[openshock]
enabled = false
api_token = "tok_123"
death_intensity = 85
"#,
        )
        .unwrap();

        let (_, loaded, err) = ConfigManager::new(dir.to_str().unwrap(), "");
        assert!(err.is_none());
        // Master toggle always starts OFF at launch; individual service preferences persist.
        assert!(!loaded.general.master_enabled);
        assert!(loaded.buttplug.enabled);
        assert!(!loaded.openshock.enabled);
        // Fresh default config arms services behind an OFF master toggle.
        let fresh = Settings::default();
        assert!(!fresh.general.master_enabled);
        assert!(fresh.buttplug.enabled);
        assert!(fresh.openshock.enabled);
        // Other user settings are preserved.
        assert!(loaded.general.show_hud_indicator);
        assert_eq!(loaded.buttplug.server_url, "ws://127.0.0.1:55555");
        assert_eq!(loaded.openshock.api_token, "tok_123");
        assert_eq!(loaded.openshock.death_intensity, 85);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn live_reload_applies_runtime_edits() {
        let dir = temp_dir("reload");
        let (mut mgr, mut settings, _) = ConfigManager::new(dir.to_str().unwrap(), "");
        assert!(!settings.general.master_enabled);
        assert!(dir.join(CONFIG_FILENAME).is_file());
        assert!(mgr.poll_changed().is_none());

        settings.buttplug.max_intensity = 0.75;
        settings.openshock.hit_duration_ms = 500;
        let toml_text = settings.to_commented_toml().unwrap();
        fs::write(dir.join(CONFIG_FILENAME), toml_text).unwrap();

        let reloaded = mgr.poll_changed().unwrap().unwrap();
        assert!((reloaded.buttplug.max_intensity - 0.75).abs() < 1e-6);
        assert_eq!(reloaded.openshock.hit_duration_ms, 500);
        assert!(mgr.poll_changed().is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn event_output_mapping_and_legacy_config_compat() {
        let bp = ButtplugConfig {
            min_intensity: 0.2,
            max_intensity: 0.8,
            intensity_scale: 1.0,
            vehicle_damage_mode: HitMode::DamageScaled,
            vehicle_damage_min: 5.0,
            vehicle_damage_for_max: 45.0,
            vehicle_damage_intensity_min: 0.2,
            vehicle_damage_intensity_max: 1.0,
            ..Default::default()
        };
        assert_eq!(bp.apply_output_limits(0.0), 0.0);
        assert!((bp.apply_output_limits(1.0) - 0.8).abs() < 1e-5);
        assert!((bp.apply_output_limits(0.5) - 0.5).abs() < 1e-5);
        assert!((bp.compute_vehicle_damage_intensity(5.0) - 0.2).abs() < 1e-5);
        assert!((bp.compute_vehicle_damage_intensity(25.0) - 0.6).abs() < 1e-5);
        assert!((bp.compute_vehicle_damage_intensity(200.0) - 1.0).abs() < 1e-5);

        // Older config files with removed rumble keys still parse cleanly.
        let legacy = r#"
[buttplug]
enabled = true
motor_source = "high_only"
response_curve = 1.5
fallback_script_shake = false
shoot_intensity = 0.6
"#;
        let parsed: Settings = toml::from_str(legacy).unwrap();
        assert!((parsed.buttplug.shoot_intensity - 0.6).abs() < 1e-6);
    }

    #[test]
    fn openshock_hit_intensity_scales_with_damage() {
        let os = OpenShockConfig {
            hit_mode: HitMode::DamageScaled,
            hit_intensity_min: 10,
            hit_intensity_max: 50,
            hit_min_damage: 2.0,
            hit_damage_for_max: 42.0,
            ..Default::default()
        };
        assert_eq!(os.compute_hit_intensity(2.0), 10);
        assert_eq!(os.compute_hit_intensity(22.0), 30);
        assert_eq!(os.compute_hit_intensity(100.0), 50);
    }
}
