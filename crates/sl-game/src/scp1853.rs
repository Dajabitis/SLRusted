//! SCP-1853 performance enhancer: `Scp1853`'s stat formulas and the `DangerStackBase` trackers
//! (`IWeaponModifierPlayerEffect`, `ISearchTimeModifier`, `IUsableItemModifierEffect`,
//! `IHeavyItemPenaltyImmunity`).
//!
//! This module holds the pure math and the per-player danger bookkeeping. Enabling the item,
//! the cola <-> `Poisoned` conflict and the `Poisoned` tick live in `session/scp1853.rs`.

use std::collections::HashMap;

use sl_net::ConnectionId;

use crate::firearms::attachments::param;
use crate::inventory::item;

/// `Scp1853.DangerPerIntensity`.
pub const DANGER_PER_INTENSITY: f32 = 0.25;
/// `Scp1853.MinimumDanger` and `Scp1853.MaximumDanger`.
pub const MINIMUM_DANGER: f32 = 1.0;
pub const MAXIMUM_DANGER: f32 = 5.0;
/// `DangerStackBase.Duration`, also the lifetime of an `ExpiringDanger`.
pub const DANGER_DURATION: f64 = 20.0;
/// `Scp1853.SearchSpeed`.
const SEARCH_SPEED: f32 = 1.5;
/// `Scp1853.ItemUsageMaxMultiplier`.
const ITEM_USAGE_MAX_MULTIPLIER: f32 = 0.4;
/// `Scp1853.StatMultiplierPerDanger`.
const STAT_MULTIPLIER_PER_DANGER: f32 = 0.5;
/// `PlayerDamagedDanger.DangerStepThreshold` and `DangerPerThreshold`.
const DAMAGE_STEP_THRESHOLD: f32 = 10.0;
const DAMAGE_PER_THRESHOLD: f32 = 0.25;

/// `Scp1853.CurrentDanger`: `(int)Intensity * 0.25`.
pub fn current_danger(intensity: u8) -> f32 {
    f32::from(intensity) * DANGER_PER_INTENSITY
}

/// `Scp1853.StatMultiplier`: `1 + max(0, floor(CurrentDanger - 1)) * 0.5`.
pub fn stat_multiplier(intensity: u8) -> f32 {
    1.0 + (current_danger(intensity) - MINIMUM_DANGER)
        .floor()
        .max(0.0)
        * STAT_MULTIPLIER_PER_DANGER
}

/// A `Scp1853.SerializedStat` of `BaseWeaponModifiers`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct WeaponModifier {
    /// `BoostPercentage` before the stat multiplier.
    boost: f32,
    /// `MaxBoost`; `0` means no clamp.
    max: f32,
    /// `IsAdditive`: additive boosts raise the value, the rest lower it.
    additive: bool,
}

/// `Scp1853.BaseWeaponModifiers`, all of them `ParameterMixingMode.Percent`.
fn weapon_modifier(param: usize) -> Option<WeaponModifier> {
    let modifier = match param {
        param::ADS_SPEED_MULTIPLIER => WeaponModifier {
            boost: 0.2,
            max: 0.4,
            additive: true,
        },
        param::OVERALL_RECOIL_MULTIPLIER => WeaponModifier {
            boost: 0.2,
            max: 0.0,
            additive: false,
        },
        param::ADS_INACCURACY_MULTIPLIER => WeaponModifier {
            boost: 0.2,
            max: 0.0,
            additive: false,
        },
        param::HIP_INACCURACY_MULTIPLIER => WeaponModifier {
            boost: 0.2,
            max: 0.0,
            additive: false,
        },
        param::RELOAD_SPEED_MULTIPLIER => WeaponModifier {
            boost: 0.35,
            max: 0.0,
            additive: true,
        },
        param::DRAW_SPEED_MULTIPLIER => WeaponModifier {
            boost: 0.2,
            max: 0.0,
            additive: true,
        },
        _ => return None,
    };
    Some(modifier)
}

/// `Scp1853.CalculateStat`.
fn calculate_stat(boost: f32, max: f32, additive: bool) -> f32 {
    let boost = if max > 0.0 {
        boost.clamp(0.0, max)
    } else {
        boost
    };
    1.0 + if additive { boost } else { -boost }
}

/// `Scp1853.TryGetWeaponParam` mixed into `AttachmentsValue`'s `base` with
/// `MixValue(base, value, Percent) = base + value - 1`. Parameters outside the list are left
/// alone and an inactive effect changes nothing.
pub fn apply_weapon_param(intensity: u8, param: usize, base: f32) -> f32 {
    if intensity == 0 {
        return base;
    }
    let Some(modifier) = weapon_modifier(param) else {
        return base;
    };
    let value = calculate_stat(
        modifier.boost * stat_multiplier(intensity),
        modifier.max,
        modifier.additive,
    );
    base + value - 1.0
}

/// `Scp1853.ProcessSearchTime`: the search duration is divided by `1.5`, so the caller's
/// multiplier is its reciprocal.
pub fn search_time_multiplier(intensity: u8) -> f32 {
    if intensity == 0 {
        return 1.0;
    }
    1.0 / SEARCH_SPEED
}

/// `Scp1853.AffectedItems`: the usable items its speed multiplier applies to.
pub const AFFECTED_ITEMS: [i32; 8] = [
    item::SCP018,
    item::SCP500,
    item::SCP330,
    item::GRENADE_FLASH,
    item::GRENADE_HE,
    item::MEDKIT,
    item::PAINKILLERS,
    item::ADRENALINE,
];

/// `Scp1853.TryGetSpeed`: `ItemUsageSpeedMultiplier` for the affected items, `1` otherwise.
pub fn usable_speed_multiplier(intensity: u8, item_type: i32) -> f32 {
    if intensity == 0 || !AFFECTED_ITEMS.contains(&item_type) {
        return 1.0;
    }
    let boost = 0.2 * stat_multiplier(intensity);
    calculate_stat(boost, ITEM_USAGE_MAX_MULTIPLIER, true)
}

/// `IHeavyItemPenaltyImmunity.IsImmune`: whether the heavy-weapon penalties are bypassed.
pub fn heavy_item_immune(intensity: u8) -> bool {
    intensity > 0
}

/// `ExpiringDanger`: a fixed value that lasts `DANGER_DURATION` from `TimeTracker.Start`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExpiringDanger {
    pub value: f32,
    pub started: f64,
}

impl ExpiringDanger {
    pub fn is_active(&self, now: f64) -> bool {
        now - self.started <= DANGER_DURATION
    }
}

/// A `DangerStackBase` fed by a server flag (`WarheadDanger`, `CorrodingDanger`, and the two
/// dangers waiting for unported effects). `TimeTracker` only starts when the source stops,
/// which keeps the danger for `Duration` seconds after the fact.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LatchingDanger {
    active: bool,
    stopped_at: Option<f64>,
}

impl LatchingDanger {
    /// `UpdateState(sourceOn)`: a stop (`IsActive = false`) restarts the tracker.
    pub fn update(&mut self, source_on: bool, now: f64) {
        if source_on == self.active {
            return;
        }
        self.active = source_on;
        if !source_on {
            self.stopped_at = Some(now);
        }
    }

    pub fn is_active(&self, now: f64) -> bool {
        self.active
            || self
                .stopped_at
                .is_some_and(|stopped| now - stopped <= DANGER_DURATION)
    }

    /// `(int)(Duration - TimeTracker.Elapsed)` for `DangerCommand`.
    pub fn remaining(&self, now: f64) -> i32 {
        if self.active {
            return DANGER_DURATION as i32;
        }
        let elapsed = self.stopped_at.map_or(0.0, |stopped| now - stopped);
        (DANGER_DURATION - elapsed).max(0.0) as i32
    }
}

/// `ParentDangerBase`: a list of expiring children whose values add up. The parent's own
/// `TimeTracker` never starts, so `DangerCommand` always prints the full duration for it.
#[derive(Clone, Debug, Default)]
pub struct ParentDanger {
    pub children: Vec<ExpiringDanger>,
    /// `PlayerDamagedDanger._leftoverDamage`: the health damage that did not reach a step yet.
    pub leftover: f32,
}

impl ParentDanger {
    /// `ParentDangerBase.ProcessChildren`: inactive children are dropped.
    pub fn prune(&mut self, now: f64) {
        self.children.retain(|child| child.is_active(now));
    }

    pub fn value(&self) -> f32 {
        self.children.iter().map(|child| child.value).sum()
    }

    pub fn is_active(&self) -> bool {
        !self.children.is_empty()
    }

    pub fn add(&mut self, value: f32, now: f64) {
        self.children.push(ExpiringDanger {
            value,
            started: now,
        });
    }

    /// `PlayerDamagedDanger.UpdateState` for a hit that passed its filters: one stack per full
    /// 10 health damage, with the remainder carried over.
    pub fn on_damaged(&mut self, health_damage: f32, now: f64) {
        if health_damage <= 0.0 {
            return;
        }
        let stacks = ((health_damage + self.leftover) / DAMAGE_STEP_THRESHOLD).floor()
            * DAMAGE_PER_THRESHOLD;
        if health_damage % DAMAGE_STEP_THRESHOLD + self.leftover >= DAMAGE_STEP_THRESHOLD {
            self.leftover = 0.0;
        }
        self.leftover += health_damage % DAMAGE_STEP_THRESHOLD;
        if stacks >= DAMAGE_PER_THRESHOLD {
            self.add(stacks, now);
        }
    }
}

/// `CachedEncounterDanger`: an encounter with one hub, restarted while it stays in view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Encounter {
    pub target: ConnectionId,
    pub value: f32,
    pub started: f64,
}

impl Encounter {
    pub fn is_active(&self, now: f64) -> bool {
        now - self.started <= DANGER_DURATION
    }
}

/// `EncounterDangerBase`: the first hub seen is worth `first`, every further one `additional`.
#[derive(Clone, Debug)]
pub struct EncounterDanger {
    pub first: f32,
    pub additional: f32,
    pub children: Vec<Encounter>,
}

impl EncounterDanger {
    pub fn new(first: f32, additional: f32) -> Self {
        Self {
            first,
            additional,
            children: Vec::new(),
        }
    }

    /// `IsActive`: `UpdateState` (restart every hub in view, register the new ones) and then
    /// `ProcessChildren` (drop the expired ones).
    pub fn update(&mut self, seen: &[ConnectionId], now: f64) {
        for &target in seen {
            // `WasEncounteredRecently` also matches an expired child, which is revived.
            if let Some(child) = self.children.iter_mut().find(|c| c.target == target) {
                child.started = now;
                continue;
            }
            let value = if self.children.is_empty() {
                self.first
            } else {
                self.additional
            };
            self.children.push(Encounter {
                target,
                value,
                started: now,
            });
        }
        self.children.retain(|child| child.is_active(now));
    }

    pub fn value(&self, now: f64) -> f32 {
        self.children
            .iter()
            .filter(|child| child.is_active(now))
            .map(|child| child.value)
            .sum()
    }

    pub fn is_active(&self, now: f64) -> bool {
        self.children.iter().any(|child| child.is_active(now))
    }
}

/// The eight entries of `Scp1853.Dangers`, in their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DangerKind {
    Warhead,
    CardiacArrest,
    RageTarget,
    PlayerDamaged,
    Corroding,
    ScpEncounter,
    ZombieEncounter,
    ArmedEnemy,
}

impl DangerKind {
    pub const ALL: [DangerKind; 8] = [
        DangerKind::Warhead,
        DangerKind::CardiacArrest,
        DangerKind::RageTarget,
        DangerKind::Corroding,
        DangerKind::PlayerDamaged,
        DangerKind::ScpEncounter,
        DangerKind::ZombieEncounter,
        DangerKind::ArmedEnemy,
    ];

    /// The C# class name `DangerCommand` prints.
    pub fn name(self) -> &'static str {
        match self {
            Self::Warhead => "WarheadDanger",
            Self::CardiacArrest => "CardiacArrestDanger",
            Self::RageTarget => "RageTargetDanger",
            Self::PlayerDamaged => "PlayerDamagedDanger",
            Self::Corroding => "CorrodingDanger",
            Self::ScpEncounter => "ScpEncounterDanger",
            Self::ZombieEncounter => "ZombieEncounterDanger",
            Self::ArmedEnemy => "ArmedEnemyDanger",
        }
    }
}

/// `WarheadDanger.DangerValue`, `CardiacArrestDanger`, `RageTargetDanger`, `CorrodingDanger`.
const WARHEAD_DANGER: f32 = 1.0;
const CARDIAC_ARREST_DANGER: f32 = 2.0;
const RAGE_TARGET_DANGER: f32 = 2.0;
const CORRODING_DANGER: f32 = 1.0;

/// The `Dangers` of one player's `Scp1853`.
#[derive(Clone, Debug)]
pub struct PlayerDanger {
    pub warhead: LatchingDanger,
    pub cardiac_arrest: LatchingDanger,
    pub rage_target: LatchingDanger,
    pub corroding: LatchingDanger,
    pub damaged: ParentDanger,
    pub scp_encounter: EncounterDanger,
    pub zombie_encounter: EncounterDanger,
    pub armed_enemy: EncounterDanger,
}

impl Default for PlayerDanger {
    fn default() -> Self {
        Self {
            warhead: LatchingDanger::default(),
            cardiac_arrest: LatchingDanger::default(),
            rage_target: LatchingDanger::default(),
            corroding: LatchingDanger::default(),
            damaged: ParentDanger::default(),
            scp_encounter: EncounterDanger::new(1.0, 0.5),
            zombie_encounter: EncounterDanger::new(0.25, 0.25),
            armed_enemy: EncounterDanger::new(1.0, 0.25),
        }
    }
}

impl PlayerDanger {
    /// `Scp1853.Update`: `1 + sum(active)`, clamped to `[1, 5]`.
    pub fn current_danger(&self, now: f64) -> f32 {
        let mut danger = MINIMUM_DANGER;
        for (_, value, _) in self.active(now) {
            danger += value;
        }
        danger.clamp(MINIMUM_DANGER, MAXIMUM_DANGER)
    }

    /// `Scp1853.Update`: `(byte)(danger / 0.25)`.
    pub fn intensity(&self, now: f64) -> u8 {
        (self.current_danger(now) / DANGER_PER_INTENSITY) as u8
    }

    /// `DangerCommand`: the active dangers with their value and the seconds left that its
    /// `TimeTracker` reports.
    pub fn active(&self, now: f64) -> Vec<(DangerKind, f32, i32)> {
        let mut out = Vec::new();
        if self.warhead.is_active(now) {
            out.push((
                DangerKind::Warhead,
                WARHEAD_DANGER,
                self.warhead.remaining(now),
            ));
        }
        if self.cardiac_arrest.is_active(now) {
            out.push((
                DangerKind::CardiacArrest,
                CARDIAC_ARREST_DANGER,
                self.cardiac_arrest.remaining(now),
            ));
        }
        if self.rage_target.is_active(now) {
            out.push((
                DangerKind::RageTarget,
                RAGE_TARGET_DANGER,
                self.rage_target.remaining(now),
            ));
        }
        if self.corroding.is_active(now) {
            out.push((
                DangerKind::Corroding,
                CORRODING_DANGER,
                self.corroding.remaining(now),
            ));
        }
        if self.damaged.is_active() {
            out.push((
                DangerKind::PlayerDamaged,
                self.damaged.value(),
                DANGER_DURATION as i32,
            ));
        }
        if self.scp_encounter.is_active(now) {
            out.push((
                DangerKind::ScpEncounter,
                self.scp_encounter.value(now),
                DANGER_DURATION as i32,
            ));
        }
        if self.zombie_encounter.is_active(now) {
            out.push((
                DangerKind::ZombieEncounter,
                self.zombie_encounter.value(now),
                DANGER_DURATION as i32,
            ));
        }
        if self.armed_enemy.is_active(now) {
            out.push((
                DangerKind::ArmedEnemy,
                self.armed_enemy.value(now),
                DANGER_DURATION as i32,
            ));
        }
        out
    }
}

/// The danger state of every player with `Scp1853` on.
#[derive(Clone, Debug, Default)]
pub struct Scp1853s {
    pub players: HashMap<ConnectionId, PlayerDanger>,
}

impl Scp1853s {
    pub fn reset(&mut self, conn: ConnectionId) {
        self.players.remove(&conn);
    }

    /// `Scp1853.Enabled`: every stack gets a fresh `Initialize`.
    pub fn enable(&mut self, conn: ConnectionId) {
        self.players.insert(conn, PlayerDanger::default());
    }

    pub fn get(&self, conn: ConnectionId) -> Option<&PlayerDanger> {
        self.players.get(&conn)
    }

    pub fn get_mut(&mut self, conn: ConnectionId) -> &mut PlayerDanger {
        self.players.entry(conn).or_default()
    }

    pub fn retain_enabled(&mut self, enabled: &[ConnectionId]) {
        self.players.retain(|conn, _| enabled.contains(conn));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn param_value(intensity: u8, param: usize) -> f32 {
        apply_weapon_param(intensity, param, 1.0)
    }

    #[test]
    fn danger_and_stat_curves_match_scp1853() {
        assert_eq!(current_danger(0), 0.0);
        assert_eq!(current_danger(4), 1.0);
        assert_eq!(current_danger(7), 1.75);
        assert_eq!(current_danger(20), 5.0);

        // StatMultiplier stays at 1 until the danger passes 1.
        assert_eq!(stat_multiplier(4), 1.0);
        assert_eq!(stat_multiplier(7), 1.0);
        assert_eq!(stat_multiplier(8), 1.5);
        assert_eq!(stat_multiplier(12), 2.0);
        assert_eq!(stat_multiplier(20), 3.0);
    }

    #[test]
    fn weapon_parameters_follow_the_serialized_modifiers() {
        // `CalculateStat(0.2 * stat, 0.4, additive)` for ADS speed.
        assert!((param_value(8, param::ADS_SPEED_MULTIPLIER) - 1.3).abs() < 1e-6);
        // Capped at 0.4 of the base value.
        assert!((param_value(20, param::ADS_SPEED_MULTIPLIER) - 1.4).abs() < 1e-6);
        // Non-additive parameters lower the value.
        assert!((param_value(8, param::OVERALL_RECOIL_MULTIPLIER) - 0.7).abs() < 1e-6);
        assert!((param_value(8, param::ADS_INACCURACY_MULTIPLIER) - 0.7).abs() < 1e-6);
        assert!((param_value(8, param::HIP_INACCURACY_MULTIPLIER) - 0.7).abs() < 1e-6);
        assert!((param_value(20, param::OVERALL_RECOIL_MULTIPLIER) - 0.4).abs() < 1e-6);
        // Additive ones raise it.
        assert!((param_value(8, param::RELOAD_SPEED_MULTIPLIER) - 1.525).abs() < 1e-6);
        assert!((param_value(20, param::RELOAD_SPEED_MULTIPLIER) - 2.05).abs() < 1e-6);
        assert!((param_value(8, param::DRAW_SPEED_MULTIPLIER) - 1.3).abs() < 1e-6);
        // Parameters outside the list and an inactive effect leave the value alone.
        assert_eq!(param_value(20, param::DAMAGE_MULTIPLIER), 1.0);
        assert_eq!(param_value(0, param::ADS_SPEED_MULTIPLIER), 1.0);
    }

    #[test]
    fn search_and_usable_item_speeds() {
        assert_eq!(search_time_multiplier(0), 1.0);
        assert!((search_time_multiplier(4) - 1.0 / 1.5).abs() < 1e-6);

        // `CalculateStat(0.2 * stat, 0.4)`.
        assert!((usable_speed_multiplier(4, item::MEDKIT) - 1.2).abs() < 1e-6);
        assert!((usable_speed_multiplier(8, item::MEDKIT) - 1.3).abs() < 1e-6);
        assert!((usable_speed_multiplier(20, item::MEDKIT) - 1.4).abs() < 1e-6);
        // Items outside `AffectedItems` keep their own speed.
        assert_eq!(usable_speed_multiplier(20, item::KEYCARD_JANITOR), 1.0);
        assert_eq!(usable_speed_multiplier(0, item::MEDKIT), 1.0);
        assert!(heavy_item_immune(1));
        assert!(!heavy_item_immune(0));
    }

    #[test]
    fn player_damage_stacks_carry_the_remainder() {
        let mut danger = ParentDanger::default();
        danger.on_damaged(9.0, 0.0);
        assert_eq!(danger.value(), 0.0);
        // 9 + 9 = 18 reaches one step; the leftover resets and keeps the new remainder.
        danger.on_damaged(9.0, 0.0);
        assert_eq!(danger.value(), 0.25);

        let mut danger = ParentDanger::default();
        danger.on_damaged(25.0, 0.0);
        assert_eq!(danger.value(), 0.5);
        danger.on_damaged(10.0, 0.0);
        assert_eq!(danger.value(), 0.75);
        // The children expire after `DANGER_DURATION`.
        danger.prune(20.0);
        assert_eq!(danger.value(), 0.75);
        danger.prune(20.5);
        assert_eq!(danger.value(), 0.0);
    }

    #[test]
    fn encounters_use_the_first_and_additional_values() {
        let mut danger = EncounterDanger::new(1.0, 0.5);
        danger.update(&[1], 0.0);
        assert_eq!(danger.value(0.0), 1.0);
        danger.update(&[1, 2], 0.5);
        assert_eq!(danger.value(0.5), 1.5);
        // Seeing the first hub again restarts it and keeps its value.
        danger.update(&[1], 19.0);
        assert_eq!(danger.value(19.0), 1.5);
        // The second hub expires after 20 s, so only the restarted one is left at 20.6.
        danger.update(&[], 20.6);
        assert_eq!(danger.value(20.6), 1.0);
        danger.update(&[], 40.1);
        assert_eq!(danger.value(40.1), 0.0);
    }

    #[test]
    fn danger_is_clamped_and_latches_linger() {
        let mut danger = PlayerDanger::default();
        assert_eq!(danger.current_danger(0.0), 1.0);
        assert_eq!(danger.intensity(0.0), 4);

        let mut latch = LatchingDanger::default();
        latch.update(true, 0.0);
        assert!(latch.is_active(0.0));
        assert_eq!(latch.remaining(0.0), 20);
        latch.update(false, 1.0);
        assert!(latch.is_active(20.0));
        assert_eq!(latch.remaining(11.0), 10);
        assert!(!latch.is_active(21.1));

        danger.damaged.on_damaged(400.0, 0.0);
        assert_eq!(danger.current_danger(0.0), 5.0);
        assert_eq!(danger.intensity(0.0), 20);
        assert_eq!(danger.active(0.0)[0].0, DangerKind::PlayerDamaged);
    }
}
