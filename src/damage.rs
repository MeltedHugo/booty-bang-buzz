use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use pengvin_mod::Host;
use pengvin_mod::native_watch::NativeWatchDesc;

use crate::config::{ButtplugConfig, OpenShockConfig};

const N_PLAYER_PED_ID: u64 = 0x6471_F11F_F69D_8A77;
const N_GET_ENTITY_HEALTH: u64 = 0x158C_3F08_7DC9_7878;
const N_SET_ENTITY_HEALTH: u64 = 0x7420_54EA_53D8_9812;
const N_VI_GET_PED_VITAL: u64 = 0x8A0D_0444_46E8_FB87;
const K_ARMOR_VITAL: i32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Entity {
    pub a: u64,
    pub b: u64,
}

impl Entity {
    pub const NONE: Self = Self { a: 0, b: 0 };

    pub const fn is_valid(self) -> bool {
        self.a != 0 || self.b != 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DamageEvent {
    Hit { damage: f32 },
    Death,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DamagePolicy {
    pub on_hit: bool,
    pub on_death: bool,
    pub min_damage: f32,
    pub hit_cooldown_ms: u64,
    pub death_cooldown_ms: u64,
    pub include_armor_hits: bool,
    pub ignore_script_health_set: bool,
}

impl From<&OpenShockConfig> for DamagePolicy {
    fn from(cfg: &OpenShockConfig) -> Self {
        Self {
            on_hit: cfg.shock_on_hit,
            on_death: cfg.shock_on_death,
            min_damage: cfg.hit_min_damage,
            hit_cooldown_ms: cfg.hit_cooldown_ms,
            death_cooldown_ms: cfg.death_cooldown_ms,
            include_armor_hits: cfg.include_armor_hits,
            ignore_script_health_set: cfg.ignore_script_health_set,
        }
    }
}

impl From<&ButtplugConfig> for DamagePolicy {
    fn from(cfg: &ButtplugConfig) -> Self {
        Self {
            on_hit: cfg.player_damage_enabled,
            on_death: cfg.player_death_enabled,
            min_damage: cfg.player_damage_min,
            hit_cooldown_ms: cfg.player_damage_cooldown_ms,
            death_cooldown_ms: cfg.player_damage_cooldown_ms.max(2000),
            include_armor_hits: cfg.player_include_armor_hits,
            ignore_script_health_set: true,
        }
    }
}

pub struct DamageTracker {
    last_ped: Entity,
    last_health: f32,
    last_armor: f32,
    dead_fired: bool,
    last_hit_ms: u64,
    last_death_ms: u64,
}

impl Default for DamageTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl DamageTracker {
    pub const fn new() -> Self {
        Self {
            last_ped: Entity::NONE,
            last_health: -1.0,
            last_armor: -1.0,
            dead_fired: false,
            last_hit_ms: 0,
            last_death_ms: 0,
        }
    }

    pub fn reset(&mut self) {
        self.last_ped = Entity::NONE;
        self.last_health = -1.0;
        self.last_armor = -1.0;
        self.dead_fired = false;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        ped: Entity,
        hp: f32,
        armor: f32,
        frame: u32,
        script_set_frame: u32,
        now_ms: u64,
        policy: &DamagePolicy,
    ) -> Option<DamageEvent> {
        if !ped.is_valid() {
            self.reset();
            return None;
        }
        let hp = if hp.is_finite() { hp } else { 0.0 };
        let armor = if armor.is_finite() { armor } else { -1.0 };

        if ped != self.last_ped {
            self.last_ped = ped;
            self.last_health = hp;
            self.last_armor = armor;
            self.dead_fired = hp <= 0.0;
            return None;
        }

        // Death transition: health drops to <= 0 while previously alive.
        if self.last_health > 0.0 && hp <= 0.0 {
            self.last_health = hp;
            self.last_armor = armor;
            if !self.dead_fired {
                self.dead_fired = true;
                if policy.on_death
                    && (self.last_death_ms == 0
                        || now_ms.saturating_sub(self.last_death_ms) >= policy.death_cooldown_ms)
                {
                    self.last_death_ms = now_ms.max(1);
                    return Some(DamageEvent::Death);
                }
            }
            return None;
        }

        // Respawn / revive while reusing the same ped handle.
        if hp > 0.0 && self.dead_fired {
            self.dead_fired = false;
            self.last_health = hp;
            self.last_armor = armor;
            return None;
        }

        if hp <= 0.0 {
            self.last_health = hp;
            self.last_armor = armor;
            return None;
        }

        let by_script = policy.ignore_script_health_set
            && script_set_frame != 0
            && frame.wrapping_sub(script_set_frame) <= 2;

        let hp_drop = if !by_script && self.last_health > 0.0 && hp < self.last_health {
            self.last_health - hp
        } else {
            0.0
        };
        let armor_drop = if policy.include_armor_hits
            && self.last_armor >= 0.0
            && armor >= 0.0
            && armor < self.last_armor
        {
            self.last_armor - armor
        } else {
            0.0
        };

        self.last_health = hp;
        self.last_armor = armor;

        let total_damage = hp_drop + armor_drop;
        if policy.on_hit
            && total_damage >= policy.min_damage
            && (self.last_hit_ms == 0
                || now_ms.saturating_sub(self.last_hit_ms) >= policy.hit_cooldown_ms)
        {
            self.last_hit_ms = now_ms.max(1);
            return Some(DamageEvent::Hit {
                damage: total_damage,
            });
        }

        None
    }
}

/// Lock-free native watch state tracking title-script `SET_ENTITY_HEALTH` calls on the player.
pub struct HealthWatch {
    me_a: AtomicU64,
    me_b: AtomicU64,
    frame: AtomicU32,
    script_set_frame: AtomicU32,
    watch_handle: AtomicU64,
}

impl HealthWatch {
    pub const fn new() -> Self {
        Self {
            me_a: AtomicU64::new(0),
            me_b: AtomicU64::new(0),
            frame: AtomicU32::new(0),
            script_set_frame: AtomicU32::new(0),
            watch_handle: AtomicU64::new(0),
        }
    }

    pub fn install(&self, host: Host) {
        let desc = NativeWatchDesc {
            size: NativeWatchDesc::SIZE_V1_6,
            hash: N_SET_ENTITY_HEALTH,
            pre: None,
            post: Some(on_set_entity_health_post),
            user: std::ptr::from_ref(self) as usize,
        };
        let nw = host.raw().native_watch;
        let handle = unsafe { (nw.watch)(nw.ctx, &desc) };
        if handle != 0 {
            self.watch_handle.store(handle, Ordering::Release);
        }
    }

    pub fn uninstall(&self, host: Host) {
        let handle = self.watch_handle.swap(0, Ordering::AcqRel);
        if handle != 0 {
            let nw = host.raw().native_watch;
            unsafe { (nw.unwatch)(nw.ctx, handle) };
        }
    }

    pub fn advance_frame(&self) -> u32 {
        let mut f = self.frame.load(Ordering::Relaxed).wrapping_add(1);
        if f == 0 {
            f = 1;
        }
        self.frame.store(f, Ordering::Relaxed);
        f
    }

    pub fn set_player(&self, ped: Entity) {
        self.me_a.store(ped.a, Ordering::Relaxed);
        self.me_b.store(ped.b, Ordering::Relaxed);
    }

    pub fn script_set_frame(&self) -> u32 {
        self.script_set_frame.load(Ordering::Acquire)
    }
}

unsafe extern "C" fn on_set_entity_health_post(
    user: usize,
    _hash: u64,
    args: *const u64,
    argc: u32,
    _results: *const u64,
) {
    if user == 0 || args.is_null() || argc < 2 {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let w = unsafe { &*(user as *const HealthWatch) };
        let me_a = w.me_a.load(Ordering::Relaxed);
        let me_b = w.me_b.load(Ordering::Relaxed);
        if me_a == 0 && me_b == 0 {
            return;
        }
        let slice = unsafe { std::slice::from_raw_parts(args, argc as usize) };
        if slice[0] == me_a && slice[1] == me_b {
            let f = w.frame.load(Ordering::Relaxed);
            w.script_set_frame.store(f, Ordering::Release);
        }
    }));
}

pub fn sample_player_vitals(host: Host) -> (Entity, f32, f32) {
    let natives = host.natives();
    let ped = unsafe { natives.call::<2>(N_PLAYER_PED_ID, &[]) }
        .map_or(Entity::NONE, |r| Entity { a: r[0], b: r[1] });
    if !ped.is_valid() {
        return (Entity::NONE, -1.0, -1.0);
    }
    let hp = unsafe { natives.call::<1>(N_GET_ENTITY_HEALTH, &[ped.a, ped.b]) }
        .map_or(-1.0, |r| ((r[0] as u32) as i32) as f32);
    let armor = unsafe {
        natives.call::<1>(
            N_VI_GET_PED_VITAL,
            &[ped.a, ped.b, (K_ARMOR_VITAL as u32) as u64],
        )
    }
    .map_or(-1.0, |r| f32::from_bits(r[0] as u32));
    (ped, hp, armor)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PED: Entity = Entity { a: 10, b: 20 };

    #[test]
    fn hit_and_death_transitions_fire_properly() {
        let cfg = OpenShockConfig {
            hit_min_damage: 2.0,
            hit_cooldown_ms: 500,
            death_cooldown_ms: 2000,
            ..Default::default()
        };
        let policy = DamagePolicy::from(&cfg);
        let mut tracker = DamageTracker::new();

        // Initial baseline frame: never shocks.
        assert_eq!(tracker.step(PED, 150.0, 50.0, 1, 0, 1000, &policy), None);

        // Small scrape < 2 HP: ignored.
        assert_eq!(tracker.step(PED, 149.0, 50.0, 2, 0, 1016, &policy), None);

        // Significant hit: shocks.
        assert_eq!(
            tracker.step(PED, 124.0, 50.0, 3, 0, 1100, &policy),
            Some(DamageEvent::Hit { damage: 25.0 })
        );

        // Cooldown prevents immediate second shock.
        assert_eq!(tracker.step(PED, 100.0, 50.0, 4, 0, 1200, &policy), None);

        // After cooldown, armor drop also triggers hit.
        assert_eq!(
            tracker.step(PED, 100.0, 30.0, 5, 0, 1700, &policy),
            Some(DamageEvent::Hit { damage: 20.0 })
        );

        // Death triggers Death event once, even if hp remains 0 on subsequent frames.
        assert_eq!(
            tracker.step(PED, 0.0, 0.0, 6, 0, 2000, &policy),
            Some(DamageEvent::Death)
        );
        assert_eq!(tracker.step(PED, 0.0, 0.0, 7, 0, 2500, &policy), None);
    }

    #[test]
    fn script_health_set_is_ignored_when_enabled() {
        let cfg = OpenShockConfig {
            ignore_script_health_set: true,
            ..Default::default()
        };
        let policy = DamagePolicy::from(&cfg);
        let mut tracker = DamageTracker::new();
        assert_eq!(tracker.step(PED, 150.0, 0.0, 10, 0, 1000, &policy), None);
        assert_eq!(tracker.step(PED, 100.0, 0.0, 11, 10, 1016, &policy), None);
    }
}
