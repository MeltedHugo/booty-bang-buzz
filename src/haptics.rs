//! Event-driven haptic detection and Buttplug.io pulse mixer.
//!
//! Instead of intercepting controller rumble, this module observes specific in-game
//! events on the title script thread:
//! - Firing a weapon (`PED::IS_PED_SHOOTING`)
//! - Landing a melee strike (`GET_MELEE_TARGET_FOR_PED` / `GET_PED_NEARBY_PEDS` + `HAS_ENTITY_BEEN_DAMAGED_BY_ENTITY`)
//! - Player's vehicle taking damage (`GET_VEHICLE_PED_IS_USING` + entity/body/engine health)
//! - Player receiving damage or dying (via `DamageTracker` in `damage.rs`)

use std::collections::HashMap;

use pengvin_mod::Host;

use crate::config::ButtplugConfig;
use crate::damage::Entity;

const N_IS_PED_SHOOTING: u64 = 0x32F8_0E5E_CB9E_97D7;
const N_IS_PED_IN_MELEE_COMBAT: u64 = 0xE152_AEA6_B1DF_64D3;
const N_IS_PED_PERFORMING_MELEE_ACTION: u64 = 0x0667_F028_2335_E6E2;
const N_GET_MELEE_TARGET_FOR_PED: u64 = 0xED68_02C6_E75C_1611;
const N_GET_PED_NEARBY_PEDS: u64 = 0x8173_B594_DC07_0A03;
const N_GET_VEHICLE_PED_IS_USING: u64 = 0xE5D1_5782_9F6B_52FE;
const N_GET_VEHICLE_BODY_HEALTH: u64 = 0x81CC_3E91_BDEE_C47A;
const N_GET_VEHICLE_ENGINE_HEALTH: u64 = 0xBC4D_DF7E_6F24_0053;
const N_DOES_ENTITY_EXIST: u64 = 0xD1F0_E988_2BD4_2914;
const N_IS_ENTITY_A_PED: u64 = 0xD225_B15A_307E_896E;
const N_GET_ENTITY_HEALTH: u64 = 0x158C_3F08_7DC9_7878;
const N_HAS_ENTITY_BEEN_DAMAGED_BY_ENTITY: u64 = 0xEEBC_5379_8491_8413;

const MAX_NEARBY_LIST: u64 = 128;
const MAX_NEARBY_EXAMINED: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HapticEventKind {
    Shoot,
    MeleeHit,
    VehicleDamage,
    PlayerDamage,
    PlayerDeath,
    TestPulse,
}

#[derive(Debug, Clone)]
struct ActivePulse {
    kind: HapticEventKind,
    intensity: f32,
    until_ms: u64,
}

/// Combines overlapping timed event pulses into a single current vibration target.
#[derive(Debug, Default)]
pub struct HapticMixer {
    pulses: Vec<ActivePulse>,
    last_trigger_ms: HashMap<HapticEventKind, u64>,
    last_event_summary: String,
}

impl HapticMixer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.pulses.clear();
    }

    pub fn last_event_summary(&self) -> &str {
        &self.last_event_summary
    }

    pub fn trigger(
        &mut self,
        kind: HapticEventKind,
        raw_intensity: f32,
        duration_ms: u64,
        cooldown_ms: u64,
        now_ms: u64,
        label: String,
    ) -> bool {
        if !raw_intensity.is_finite() || raw_intensity <= 0.001 || duration_ms == 0 {
            return false;
        }
        if cooldown_ms > 0
            && let Some(&prev) = self.last_trigger_ms.get(&kind)
            && now_ms.saturating_sub(prev) < cooldown_ms
        {
            return false;
        }

        let intensity = raw_intensity.clamp(0.0, 1.0);
        let until_ms = now_ms.saturating_add(duration_ms);
        self.last_trigger_ms.insert(kind, now_ms);
        self.last_event_summary = label;

        if let Some(existing) = self.pulses.iter_mut().find(|p| p.kind == kind) {
            existing.intensity = intensity;
            existing.until_ms = existing.until_ms.max(until_ms);
        } else {
            self.pulses.push(ActivePulse {
                kind,
                intensity,
                until_ms,
            });
        }
        true
    }

    /// Prunes expired pulses and returns `(raw_peak, mapped_output)` at `now_ms`.
    pub fn sample(&mut self, now_ms: u64, cfg: &ButtplugConfig) -> (f32, f32) {
        self.pulses.retain(|p| p.until_ms > now_ms);
        let raw = self
            .pulses
            .iter()
            .fold(0.0_f32, |acc, p| acc.max(p.intensity));
        let mapped = if self
            .pulses
            .iter()
            .any(|p| p.kind == HapticEventKind::TestPulse)
        {
            raw.clamp(0.0, 1.0)
        } else {
            cfg.apply_output_limits(raw)
        };
        (raw, mapped)
    }
}

#[derive(Debug, Default)]
pub struct VehicleDamageTracker {
    last_veh: Entity,
    last_ent_hp: f32,
    last_body_hp: f32,
    last_engine_hp: f32,
}

impl VehicleDamageTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.last_veh = Entity::NONE;
        self.last_ent_hp = -1.0;
        self.last_body_hp = -1.0;
        self.last_engine_hp = -1.0;
    }

    pub fn step(
        &mut self,
        veh: Entity,
        ent_hp: f32,
        body_hp: f32,
        engine_hp: f32,
        min_damage: f32,
    ) -> Option<f32> {
        if !veh.is_valid() {
            self.reset();
            return None;
        }
        let ent_hp = sanitize_hp(ent_hp);
        let body_hp = sanitize_hp(body_hp);
        let engine_hp = sanitize_hp(engine_hp);

        if veh != self.last_veh {
            self.last_veh = veh;
            self.last_ent_hp = ent_hp;
            self.last_body_hp = body_hp;
            self.last_engine_hp = engine_hp;
            return None;
        }

        let ent_drop = hp_drop(self.last_ent_hp, ent_hp);
        let body_drop = hp_drop(self.last_body_hp, body_hp);
        let eng_drop = hp_drop(self.last_engine_hp, engine_hp);

        self.last_ent_hp = ent_hp;
        self.last_body_hp = body_hp;
        self.last_engine_hp = engine_hp;

        let peak_drop = ent_drop.max(body_drop).max(eng_drop);
        if peak_drop >= min_damage.max(0.1) {
            Some(peak_drop)
        } else {
            None
        }
    }
}

#[derive(Debug, Default)]
pub struct MeleeHitTracker {
    prev_hp: HashMap<(u64, u64), i32>,
    last_shot_ms: u64,
    last_melee_active_ms: u64,
}

impl MeleeHitTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.prev_hp.clear();
        self.last_shot_ms = 0;
        self.last_melee_active_ms = 0;
    }

    pub fn note_shooting(&mut self, shooting: bool, now_ms: u64) {
        if shooting {
            self.last_shot_ms = now_ms.max(1);
        }
    }

    pub fn note_melee_state(&mut self, active: bool, now_ms: u64) {
        if active {
            self.last_melee_active_ms = now_ms.max(1);
        }
    }
}

fn sanitize_hp(v: f32) -> f32 {
    if v.is_finite() && v >= 0.0 {
        v
    } else {
        -1.0
    }
}

fn hp_drop(prev: f32, cur: f32) -> f32 {
    if prev > 0.0 && cur >= 0.0 && cur < prev {
        prev - cur
    } else {
        0.0
    }
}

fn call_bool_ent(host: Host, hash: u64, ent: Entity) -> bool {
    unsafe { host.natives().call::<1>(hash, &[ent.a, ent.b]) }
        .is_some_and(|r| (r[0] & 1) != 0)
}

fn sample_entity_health_i32(host: Host, ent: Entity) -> Option<i32> {
    unsafe { host.natives().call::<1>(N_GET_ENTITY_HEALTH, &[ent.a, ent.b]) }
        .map(|r| (r[0] as u32) as i32)
}

fn has_been_damaged_by(host: Host, target: Entity, attacker: Entity) -> bool {
    unsafe {
        host.natives().call::<1>(
            N_HAS_ENTITY_BEEN_DAMAGED_BY_ENTITY,
            &[target.a, target.b, attacker.a, attacker.b, 1, 1],
        )
    }
    .is_some_and(|r| (r[0] & 1) != 0)
}

fn nearby_peds(host: Host, me: Entity) -> Vec<Entity> {
    #[repr(C, align(16))]
    struct NativeBuf([u64; 8]);
    let mut buf = NativeBuf([0; 8]);
    let ok = unsafe {
        host.natives().call::<0>(
            N_GET_PED_NEARBY_PEDS,
            &[me.a, me.b, buf.0.as_mut_ptr() as u64, 0xFFFF_FFFF],
        )
    }
    .is_some();
    if !ok {
        return Vec::new();
    }
    let arr = unsafe { std::ptr::read_volatile(buf.0.as_ptr()) } as usize;
    if arr < 0x10000 {
        return Vec::new();
    }
    let mem = host.memory();
    let Some(count) = (unsafe { mem.read_val::<u64>(arr + 0x10) }) else {
        return Vec::new();
    };
    if count == 0 || count > MAX_NEARBY_LIST {
        return Vec::new();
    }
    let n = (count as usize).min(MAX_NEARBY_EXAMINED);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let Some(a) = (unsafe { mem.read_val::<u64>(arr + 0x28 + i * 16) }) else {
            break;
        };
        let Some(b) = (unsafe { mem.read_val::<u64>(arr + 0x30 + i * 16) }) else {
            break;
        };
        let ent = Entity { a, b };
        if !ent.is_valid() || ent == me || out.contains(&ent) {
            continue;
        }
        if call_bool_ent(host, N_DOES_ENTITY_EXIST, ent)
            && call_bool_ent(host, N_IS_ENTITY_A_PED, ent)
        {
            out.push(ent);
        }
    }
    out
}

/// Samples shooting, melee hits, and player vehicle damage for one script tick.
pub struct GameplayEventDetector {
    vehicle_tracker: VehicleDamageTracker,
    melee_tracker: MeleeHitTracker,
}

impl Default for GameplayEventDetector {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct GameplaySample {
    pub shot_fired: bool,
    pub melee_hit: bool,
    pub vehicle_damage: Option<f32>,
}

impl GameplayEventDetector {
    pub fn new() -> Self {
        Self {
            vehicle_tracker: VehicleDamageTracker::new(),
            melee_tracker: MeleeHitTracker::new(),
        }
    }

    pub fn reset(&mut self) {
        self.vehicle_tracker.reset();
        self.melee_tracker.reset();
    }

    pub fn sample(
        &mut self,
        host: Host,
        ped: Entity,
        now_ms: u64,
        cfg: &ButtplugConfig,
    ) -> GameplaySample {
        if !ped.is_valid() {
            self.reset();
            return GameplaySample::default();
        }
        let natives = host.natives();

        // 1) Shooting a gun
        let shooting = call_bool_ent(host, N_IS_PED_SHOOTING, ped);
        self.melee_tracker.note_shooting(shooting, now_ms);

        // 2) Vehicle receiving damage
        let veh = unsafe {
            natives.call::<2>(N_GET_VEHICLE_PED_IS_USING, &[ped.a, ped.b, 0])
        }
        .map_or(Entity::NONE, |r| Entity { a: r[0], b: r[1] });

        let mut vehicle_damage = None;
        let in_vehicle = veh.is_valid() && call_bool_ent(host, N_DOES_ENTITY_EXIST, veh);
        if in_vehicle {
            if cfg.vehicle_damage_enabled {
                let ent_hp = sample_entity_health_i32(host, veh).map_or(-1.0, |v| v as f32);
                let body_hp =
                    unsafe { natives.call::<1>(N_GET_VEHICLE_BODY_HEALTH, &[veh.a, veh.b]) }
                        .map_or(-1.0, |r| f32::from_bits(r[0] as u32));
                let engine_hp =
                    unsafe { natives.call::<1>(N_GET_VEHICLE_ENGINE_HEALTH, &[veh.a, veh.b]) }
                        .map_or(-1.0, |r| f32::from_bits(r[0] as u32));
                vehicle_damage = self.vehicle_tracker.step(
                    veh,
                    ent_hp,
                    body_hp,
                    engine_hp,
                    cfg.vehicle_damage_min,
                );
            } else {
                self.vehicle_tracker.reset();
            }
        } else {
            self.vehicle_tracker.reset();
        }

        // 3) Landing a melee attack (skip expensive nearby scan while driving)
        let mut melee_hit = false;
        if cfg.melee_enabled && !in_vehicle {
            let in_melee = call_bool_ent(host, N_IS_PED_IN_MELEE_COMBAT, ped);
            let performing_melee = unsafe {
                natives.call::<1>(N_IS_PED_PERFORMING_MELEE_ACTION, &[ped.a, ped.b, 1, 0])
            }
            .is_some_and(|r| (r[0] & 1) != 0);
            let melee_target = unsafe {
                natives.call::<2>(N_GET_MELEE_TARGET_FOR_PED, &[ped.a, ped.b])
            }
            .map_or(Entity::NONE, |r| Entity { a: r[0], b: r[1] });
            let melee_target_valid =
                melee_target.is_valid() && call_bool_ent(host, N_DOES_ENTITY_EXIST, melee_target);

            self.melee_tracker
                .note_melee_state(in_melee || performing_melee || melee_target_valid, now_ms);

            let mut list = nearby_peds(host, ped);
            if melee_target_valid && !list.contains(&melee_target) {
                list.push(melee_target);
            }

            let mut entries = Vec::with_capacity(list.len());
            for cand in list {
                if let Some(hp) = sample_entity_health_i32(host, cand) {
                    entries.push((cand, hp, cand == melee_target));
                }
            }

            melee_hit = evaluate_melee_entries(&mut self.melee_tracker, now_ms, &entries, |cand| {
                has_been_damaged_by(host, cand, ped)
            });
        } else if !in_vehicle {
            self.melee_tracker.reset();
        }

        GameplaySample {
            shot_fired: shooting,
            melee_hit,
            vehicle_damage,
        }
    }
}

fn evaluate_melee_entries<F>(
    tracker: &mut MeleeHitTracker,
    now_ms: u64,
    entries: &[(Entity, i32, bool)],
    mut check_damaged: F,
) -> bool
where
    F: FnMut(Entity) -> bool,
{
    let mut next_hp = HashMap::new();
    let mut hit = false;
    let melee_recent = tracker.last_melee_active_ms != 0
        && now_ms.saturating_sub(tracker.last_melee_active_ms) <= 600;
    let shot_recent = tracker.last_shot_ms != 0
        && now_ms.saturating_sub(tracker.last_shot_ms) <= 450;

    for &(ent, hp, is_melee_target) in entries {
        if !ent.is_valid() {
            continue;
        }
        let key = (ent.a, ent.b);
        let prev = tracker.prev_hp.get(&key).copied().unwrap_or(hp);
        next_hp.insert(key, hp);

        if hp >= prev {
            continue;
        }
        if !is_melee_target && (!melee_recent || shot_recent) {
            continue;
        }
        if check_damaged(ent) {
            hit = true;
        }
    }

    tracker.prev_hp = next_hp;
    hit
}

#[cfg(test)]
mod tests {
    use super::*;

    const VEH: Entity = Entity { a: 1, b: 2 };
    const NPC: Entity = Entity { a: 3, b: 4 };

    #[test]
    fn mixer_tracks_pulses_cooldowns_and_expiry() {
        let mut mixer = HapticMixer::new();
        let cfg = ButtplugConfig {
            min_intensity: 0.1,
            max_intensity: 0.9,
            intensity_scale: 1.0,
            ..Default::default()
        };

        assert!(mixer.trigger(
            HapticEventKind::Shoot,
            0.5,
            150,
            80,
            1000,
            "Shoot".into(),
        ));
        // Cooldown blocks immediate re-trigger
        assert!(!mixer.trigger(
            HapticEventKind::Shoot,
            0.5,
            150,
            80,
            1050,
            "Shoot".into(),
        ));
        // Higher event overrides peak while both active
        assert!(mixer.trigger(
            HapticEventKind::MeleeHit,
            1.0,
            200,
            100,
            1060,
            "Melee".into(),
        ));

        let (raw, mapped) = mixer.sample(1100, &cfg);
        assert!((raw - 1.0).abs() < 1e-6);
        assert!((mapped - 0.9).abs() < 1e-6);

        // Shoot expires at 1150, Melee remains at 1200
        let (raw2, _) = mixer.sample(1200, &cfg);
        assert!((raw2 - 1.0).abs() < 1e-6);

        // All expired at 1300
        let (raw3, mapped3) = mixer.sample(1300, &cfg);
        assert_eq!(raw3, 0.0);
        assert_eq!(mapped3, 0.0);
    }

    #[test]
    fn vehicle_damage_detects_wall_crash_after_baseline() {
        let mut vt = VehicleDamageTracker::new();
        // Baseline entry never fires
        assert_eq!(vt.step(VEH, 1000.0, 1000.0, 1000.0, 2.0), None);
        // Sub-threshold bump ignored
        assert_eq!(vt.step(VEH, 1000.0, 999.0, 1000.0, 2.0), None);
        // Wall crash drops body health by 45
        assert_eq!(vt.step(VEH, 1000.0, 954.0, 1000.0, 2.0), Some(45.0));
        // Repair increase does not fire
        assert_eq!(vt.step(VEH, 1000.0, 1000.0, 1000.0, 2.0), None);
    }

    #[test]
    fn melee_tracker_requires_hp_drop_and_melee_context() {
        let mut mt = MeleeHitTracker::new();
        // Baseline frame sees NPC at 150 HP
        assert!(!evaluate_melee_entries(&mut mt, 1000, &[(NPC, 150, false)], |_| true));

        // Shooting happened at 1050, NPC took damage not as melee target -> rejected
        mt.note_shooting(true, 1050);
        assert!(!evaluate_melee_entries(&mut mt, 1100, &[(NPC, 120, false)], |_| true));

        // Later, melee strike active & NPC takes damage by player -> triggers
        mt.note_melee_state(true, 2000);
        assert!(evaluate_melee_entries(&mut mt, 2016, &[(NPC, 95, true)], |_| true));
    }
}
