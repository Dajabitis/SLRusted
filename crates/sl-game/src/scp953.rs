//! SCP-953 (`Scp953Role` and its subroutines): the slash attack, fox hunt and pounce,
//! bewitch, the grapple/drag with its kill-or-disguise decision, the essence economy
//! and the polymorphic disguises.
//!
//! Terminal snapshots use the independent Rapier rig root. Its joint and contact
//! response is approximate and diverges from native PhysX after spawn.
//!
//! The server owner's gameplay config provides the equivalent of the stock
//! `LongerGrappleCommand.ExtraDecisionTime` value or the configured default.

use std::collections::HashMap;

pub mod pb2_attachment;
pub mod pb2_pose;
pub mod physics;
pub(crate) mod voice;

use mirror_proto::{NetworkReader, NetworkWriter, ReadError};
use rand::seq::SliceRandom;
use serde::Deserialize;
use sl_mapgen::data::AnimationCurveData;
use sl_net::ConnectionId;

use crate::damage::scp953_damage;
use crate::effects::Effect;
use crate::fpc::read_player_id;
use crate::geometry::{Camera, Vec3, add, normalized, rotate, scale, sqr_distance, sub};
use crate::roles::role;
use crate::scp173::Recipients;
use crate::scp939::{Context, Destructible, Me, attack_result};
use crate::spawnpoints::{HumanRoleData, base_role};
use crate::subroutines::AbilityCooldown;
use crate::waypoints::RelativePosition;

/// `Scp953PounceAbility` (`Scp953PounceState`).
pub mod pounce_state {
    pub const NONE: u8 = 0;
    pub const CHARGING: u8 = 1;
    pub const TRIGGERED: u8 = 2;
    pub const LAND_MISS: u8 = 3;
    pub const LAND_HIT_REGULAR: u8 = 4;
    pub const LAND_GRAPPLE: u8 = 5;
}

/// `Scp953GrappleHandler.RequestType`.
pub mod grapple_request {
    pub const DECISION_MADE: u8 = 0;
    pub const DECISION_ANIMATION_FINALIZED: u8 = 1;
    pub const HIT_REGULAR: u8 = 2;
    pub const HIT_GRAPPLE: u8 = 3;
    pub const GRAPPLE_FAIL: u8 = 4;
    pub const NEXT_SIMULATOR_SERIAL: u8 = 5;
}

/// `Scp953GrappleHandler.GrappleDecision`.
pub mod grapple_decision {
    pub const NOT_DECIDED: u8 = 0;
    pub const KILL: u8 = 1;
    pub const DISGUISE: u8 = 2;
}

/// `Scp953GrapplePhysicsSimulator.Fate`.
pub mod fate {
    pub const UNKNOWN: u8 = 0;
    pub const DRAGGED_ALIVE: u8 = 1;
    pub const DRAGGED_DEAD: u8 = 2;
    pub const DISGUISED: u8 = 3;
    pub const ABANDONED: u8 = 4;
}

/// `Scp953PolymorphicAbility.DisguiseChangeErrorCode`.
pub mod disguise_error {
    pub const NONE: u8 = 0;
    pub const NOT_ENOUGH_ESSENCE: u8 = 1;
    pub const COOLDOWN: u8 = 2;
    pub const PREVENTED: u8 = 3;
    pub const NOT_AVAILABLE: u8 = 4;
    pub const ALREADY_ACTIVE: u8 = 5;
}

/// `ClientDisguiseRequestType` (the polymorphic command tail byte).
pub mod disguise_request {
    pub const NORMAL: u8 = 0;
    pub const MENU_OTHER_PLAYER: u8 = 1;
    pub const MENU_SELF: u8 = 2;
}

/// `Scp953BewitchAbility` server tolerance (`ServerToleranceMs = 100`).
const SERVER_TOLERANCE: f64 = 0.1;
/// `Scp953SlashAbility` revealed-form base cooldown (C# getter; the 0.29 s
/// attack delay is client-side pacing of the two-step protocol).
const SLASH_BASE_COOLDOWN: f64 = 0.6;
/// `ZombieAttackAbility` (the zombie disguise's custom attack stats).
const ZOMBIE_DAMAGE: f32 = 40.0;
const ZOMBIE_COOLDOWN: f64 = 1.3;
/// `Scp953GrappleHandler` constants.
const GRAPPLE_REGULAR_HIT_DAMAGE: f32 = 60.0;
/// Stock PB2 FpcBacktracker target window and Scp953Motor owner velocity forecast.
pub(crate) const PB2_GRAPPLE_TARGET_HISTORY: f64 = 0.4;
const PB2_POUNCE_FORECAST: f32 = 0.15;
const TIME_TO_DECIDE: f32 = 6.0;
const SERVER_DECIDE_FALLBACK: f32 = 6.5;
const KILL_ANIMATION_TIME: f32 = 1.5;
const DISGUISE_ANIMATION_TIME: f32 = 2.0;
const KILL_MOVEMENT_BOOST_TIME: f64 = 8.0;
const KILL_ESSENCE_BONUS: f32 = 40.0;
const KILL_HUME_BONUS: f32 = 400.0;
const POUNCE_HIT_HUME_BONUS: f32 = 250.0;
const POUNCE_KILL_ESSENCE_BONUS: f32 = 25.0;
/// `Scp953FoxHuntAbility` constants.
const HUNT_HEX_DURATION: f32 = 12.0;
const HUNT_MANUAL_EXIT_COOLDOWN: f64 = 10.0;
const HUNT_GRAPPLE_EXIT_COOLDOWN: f64 = 8.0;
/// `EssenceStat.DefaultMaxValue`.
pub const ESSENCE_MAX: f32 = 100.0;
/// `Scp953EssenceController` constants.
const REGEN_CHECK_INTERVAL: f64 = 1.0;
const DECAY_COOLDOWN_ON_DAMAGE: f64 = 10.0;
/// `Scp953KillAssistTracker.AssistDuration`.
const ASSIST_DURATION: f64 = 5.0;
/// `Scp953Motor` pounce overlap radius.
pub const POUNCE_OVERLAP_RADIUS: f32 = 0.6;

/// One disguise asset (`disguises.json`, FastResources order = wire index).
#[derive(Clone, Debug, Deserialize)]
pub struct DisguiseData {
    pub script: String,
    pub name: String,
    pub target_role: i32,
    #[serde(default)]
    pub essence_cost: f32,
    #[serde(default)]
    pub min_essence_requirement: f32,
    #[serde(default)]
    pub is_default_option: bool,
    #[serde(default)]
    pub unlockable: bool,
    #[serde(default)]
    pub movement_package: Option<MovementPackageData>,
    #[serde(default)]
    pub slowdown_speed_multiplier: Option<f32>,
}

impl DisguiseData {
    /// `Scp953DisguiseBase.EssenceRequirement`.
    pub fn essence_requirement(&self) -> f32 {
        self.min_essence_requirement.max(self.essence_cost)
    }

    /// `Scp953RevealForm` is the reveal disguise (its serialized TargetRole is -1).
    pub fn is_reveal(&self) -> bool {
        self.script.ends_with("Scp953RevealForm")
    }

    /// Asset classes derived from `Scp953RoleDisguise`.
    pub(crate) fn is_role_disguise(&self) -> bool {
        [
            "Scp953RoleDisguise",
            "Scp953MilitaryDisguise",
            "StandardScpDisguise",
            "Scp096Disguise",
            "Scp106Disguise",
            "ZombieDisguise",
            "Scp953RevealForm",
        ]
        .iter()
        .any(|name| self.script.ends_with(name))
    }
}

/// `Scp953MovementOverride` as serialized on SCP disguise assets.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct MovementPackageData {
    #[serde(default)]
    pub sneak_speed: f32,
    #[serde(default)]
    pub walk_speed: f32,
    #[serde(default)]
    pub sprint_speed: f32,
    #[serde(default)]
    pub jump_speed: f32,
    #[serde(default)]
    pub stamina_usage_override: f32,
}

/// `Scp953EssenceController.RegenerationSettings`.
#[derive(Clone, Copy, Debug)]
pub struct RegenSettings {
    pub passive_cap: f32,
    pub passive_per_second: f32,
    pub near_armed_bonus: f32,
    pub near_unarmed_bonus: f32,
    pub max_per_second: f32,
    pub damage_conversion: f32,
}

/// Another player as SCP-953's abilities see it.
#[derive(Clone, Debug, PartialEq)]
pub struct Target953 {
    pub conn: ConnectionId,
    pub player_id: i32,
    pub team: i32,
    pub fpc: bool,
    pub alive: bool,
    pub position: Vec3,
    pub yaw: f32,
    pub radius: f32,
    pub height: f32,
    /// Whether the slash/pounce detection sphere overlaps this player's hitboxes
    /// (session-computed).
    pub hitbox_hit: bool,
    pub recent: crate::geometry::Bounds,
    /// `Hexed.IsEnabled` on the target.
    pub hexed: bool,
    /// `IsHumanArmed`: any held item with the `ItemFlags.Lethal` flag.
    pub armed: bool,
}

/// Separates the proximity rewind from the reported impact's ray origin.
struct PounceContact {
    near_origin: Vec3,
    impact_origin: Vec3,
    target: Vec3,
}

/// The identity a disguise steals (nickname/unit) for the disguise RPC.
#[derive(Clone, Debug, PartialEq)]
pub struct Identity {
    pub role: i32,
    pub nickname: String,
    pub unit: u8,
}

/// SCP-953's prefab data: subroutine sync indices, settings and the disguise registry.
#[derive(Clone, Debug)]
pub struct Scp953Params {
    pub(crate) grapple_extra_decision_time: f32,
    pub slash: u8,
    pub fox_hunt: u8,
    pub bewitch: u8,
    pub pounce: u8,
    pub grapple: u8,
    pub(crate) voice_index: Option<u8>,
    pub polymorphic: u8,
    pub disguise_controller: u8,
    pub essence_controller: u8,
    pub registry: u8,
    pub disguises: Vec<DisguiseData>,
    pub reveal_index: usize,
    /// `Scp953SlashAbility` fields.
    pub detection_radius: f32,
    pub detection_offset: f32,
    pub base_damage: f32,
    pub hexed_damage: f32,
    pub essence_gain_per_hit: f32,
    /// `ZombieAttackAbility` detection (the zombie disguise's custom attack).
    pub zombie_detection_radius: f32,
    pub zombie_detection_offset: f32,
    /// `Scp953FoxHuntAbility` (`SmoothBoolean` durations + speed multiplier).
    pub hunt_on_duration: f32,
    pub hunt_off_duration: f32,
    pub hunt_speed_multiplier: f32,
    /// `Scp953BewitchAbility` fields.
    pub bewitch_press_time: f32,
    pub bewitch_cooldown: f64,
    pub bewitch_range: f32,
    pub bewitch_essence_requirement: f32,
    pub bewitch_essence_cost: f32,
    pub bewitch_flashed: f32,
    pub bewitch_concussed: f32,
    pub bewitch_hexed: f32,
    pub bewitch_speed_limit: f32,
    /// `Scp953PounceAbility` fields.
    pub pounce_charge_duration: f32,
    pub pounce_charging_speed_multiplier: f32,
    pub pounce_recovery_speed_multiplier: f32,
    pub pounce_recovery_time: f32,
    pub pounce_jump_over_pitch: AnimationCurveData,
    pub pounce_forward_over_pitch: AnimationCurveData,
    /// `Scp953GrappleHandler` fields.
    pub grapple_overall_tolerance: f32,
    pub grapple_bottom_tolerance: f32,
    pub grapple_speed_multiplier: f32,
    /// `Scp953PolymorphicAbility._onDisguiseCooldown`.
    pub disguise_cooldown: f64,
    /// `Scp953DisguiseController` fields.
    pub disguise_transition: f32,
    pub reveal_transition: f32,
    pub disguise_speed_limit: f32,
    /// `Scp953EssenceController` fields.
    pub regen_activate_countdown: f64,
    pub normal_regen: RegenSettings,
    pub alone_regen: RegenSettings,
    pub revealed_decay: f32,
    pub hunting_decay: f32,
    pub idle_decay: f32,
    pub idle_decay_threshold: f32,
    pub last_standing_decay_cap: f32,
    pub human_detection_distance: f32,
    /// `Scp953KillAssistTracker` fields.
    pub hexed_kill_essence_gain: f32,
    pub hexed_kill_hume_gain: f32,
    /// `Scp953Role` disguised damage scales.
    pub disguised_damage_scale: f32,
    pub round_start_disguised_damage_scale: f32,
    /// `Scp953RoleDisguise` roles whose module uses unit names (NTF/Chaos families),
    /// for the stolen unit id.
    pub unit_named_roles: Vec<i32>,
}

impl Scp953Params {
    pub fn from_roles(roles: &[HumanRoleData], disguises: Vec<DisguiseData>) -> Option<Self> {
        let data = base_role(roles, i32::from(role::SCP_953))?;
        let reveal_index = disguises.iter().position(|d| d.is_reveal())?;
        let index = |name: &str| {
            data.subroutines
                .iter()
                .position(|s| s.script.ends_with(name))
                .map(|i| i as u8 + 1)
        };
        let fields = |name: &str| {
            data.subroutines
                .iter()
                .find(|s| s.script.ends_with(name))
                .map(|s| &s.fields)
        };
        let float = |v: &serde_json::Value| v.as_f64().map(|f| f as f32);
        let curve = |v: &serde_json::Value| serde_json::from_value(v.clone()).ok();
        let slash = fields(".Scp953SlashAbility")?;
        let hunt = fields(".Scp953FoxHuntAbility")?;
        let hunt_smooth = &hunt["<IsHunting>k__BackingField"];
        let bewitch = fields(".Scp953BewitchAbility")?;
        let pounce = fields(".Scp953PounceAbility")?;
        let grapple = fields(".Scp953GrappleHandler")?;
        let polymorphic = fields(".Scp953PolymorphicAbility")?;
        let disguise_ctrl = fields(".Scp953DisguiseController")?;
        let essence = fields(".Scp953EssenceController")?;
        let regen = |name: &str| -> Option<RegenSettings> {
            let s = &essence[name];
            Some(RegenSettings {
                passive_cap: float(&s["<PassiveRegenerationCap>k__BackingField"])?,
                passive_per_second: float(&s["<PassiveRegenerationPerSecond>k__BackingField"])?,
                near_armed_bonus: float(&s["<NearArmedHumanRegenBonus>k__BackingField"])?,
                near_unarmed_bonus: float(&s["<NearUnarmedHumanRegenBonus>k__BackingField"])?,
                max_per_second: float(&s["<MaxRegenPerSecond>k__BackingField"])?,
                damage_conversion: float(&s["<DamagePercentageConversion>k__BackingField"])?,
            })
        };
        let zombie = base_role(roles, i32::from(role::SCP_049_2))
            .and_then(|z| {
                z.subroutines
                    .iter()
                    .find(|s| s.script.ends_with("ZombieAttackAbility"))
            })
            .map(|s| &s.fields);
        let kill_assist = fields(".Scp953KillAssistTracker");
        Some(Self {
            slash: index(".Scp953SlashAbility")?,
            fox_hunt: index(".Scp953FoxHuntAbility")?,
            bewitch: index(".Scp953BewitchAbility")?,
            pounce: index(".Scp953PounceAbility")?,
            grapple: index(".Scp953GrappleHandler")?,
            voice_index: index(".VoiceLineManagerSubroutine"),
            polymorphic: index(".Scp953PolymorphicAbility")?,
            disguise_controller: index(".Scp953DisguiseController")?,
            essence_controller: index(".Scp953EssenceController")?,
            registry: index(".Scp953DisguiseRegistry")?,
            grapple_extra_decision_time: 0.0,
            disguises,
            reveal_index,
            detection_radius: float(&slash["_detectionRadius"])?,
            detection_offset: float(&slash["_detectionOffset"])?,
            base_damage: float(&slash["<BaseDamage>k__BackingField"])?,
            hexed_damage: float(&slash["<HexedDamage>k__BackingField"])?,
            essence_gain_per_hit: float(&slash["<EssenceGainPerHit>k__BackingField"])?,
            zombie_detection_radius: zombie
                .and_then(|f| float(&f["_detectionRadius"]))
                .unwrap_or(0.7),
            zombie_detection_offset: zombie
                .and_then(|f| float(&f["_detectionOffset"]))
                .unwrap_or(0.5),
            hunt_on_duration: float(&hunt_smooth["<ToggleOnDuration>k__BackingField"])?,
            hunt_off_duration: float(&hunt_smooth["<ToggleOffDuration>k__BackingField"])?,
            hunt_speed_multiplier: float(&hunt["<MovementSpeedMultiplier>k__BackingField"])?,
            bewitch_press_time: float(&bewitch["<PressActivationTime>k__BackingField"])?,
            bewitch_cooldown: bewitch["<OnUsageCooldown>k__BackingField"].as_f64()?,
            bewitch_range: float(&bewitch["<AbilityRange>k__BackingField"])?,
            bewitch_essence_requirement: float(&bewitch["<EssenceRequirement>k__BackingField"])?,
            bewitch_essence_cost: float(&bewitch["<EssenceCost>k__BackingField"])?,
            bewitch_flashed: float(&bewitch["<FlashedEffectDuration>k__BackingField"])?,
            bewitch_concussed: float(&bewitch["<ConcussedEffectDuration>k__BackingField"])?,
            bewitch_hexed: float(&bewitch["<HexedEffectDuration>k__BackingField"])?,
            bewitch_speed_limit: float(&bewitch["<MovementSpeedLimit>k__BackingField"])?,
            pounce_charge_duration: float(&pounce["<ChargeUpDuration>k__BackingField"])?,
            pounce_charging_speed_multiplier: float(
                &pounce["<ChargingMoveSpeedMultiplier>k__BackingField"],
            )?,
            pounce_recovery_speed_multiplier: float(
                &pounce["<RecoveryMoveSpeedMultiplier>k__BackingField"],
            )?,
            pounce_recovery_time: float(&pounce["_recoveryTime"])?,
            pounce_jump_over_pitch: curve(&pounce["_jumpSpeedOverPitch"])?,
            pounce_forward_over_pitch: curve(&pounce["_forwardSpeedOverPitch"])?,
            grapple_overall_tolerance: float(&grapple["_overallTolerance"])?,
            grapple_bottom_tolerance: float(&grapple["_bottomTolerance"])?,
            grapple_speed_multiplier: float(&grapple["<MovementSpeedMultiplier>k__BackingField"])?,
            disguise_cooldown: polymorphic["_onDisguiseCooldown"].as_f64()?,
            disguise_transition: float(
                &disguise_ctrl["<DisguiseTransitionDuration>k__BackingField"],
            )?,
            reveal_transition: float(&disguise_ctrl["<RevealTransitionDuration>k__BackingField"])?,
            disguise_speed_limit: float(&disguise_ctrl["<MovementSpeedLimit>k__BackingField"])?,
            regen_activate_countdown: essence["<RegenerationActivateCountdown>k__BackingField"]
                .as_f64()?,
            normal_regen: regen("<NormalRegenerationSettings>k__BackingField")?,
            alone_regen: regen("<AloneRegenerationSettings>k__BackingField")?,
            revealed_decay: float(&essence["<RevealedDecayPerSecond>k__BackingField"])?,
            hunting_decay: float(&essence["<HuntingDecayPerSecond>k__BackingField"])?,
            idle_decay: float(&essence["<IdleDecayPerSecond>k__BackingField"])?,
            idle_decay_threshold: float(&essence["<IdleDecayTimeThreshold>k__BackingField"])?,
            last_standing_decay_cap: float(&essence["<LastStandingDecayCap>k__BackingField"])?,
            human_detection_distance: float(
                &essence["<HumanDetectionDistanceMeters>k__BackingField"],
            )?,
            hexed_kill_essence_gain: kill_assist
                .and_then(|f| float(&f["<HexedKillEssenceGain>k__BackingField"]))
                .unwrap_or(15.0),
            hexed_kill_hume_gain: kill_assist
                .and_then(|f| float(&f["<HexedKillHumeGain>k__BackingField"]))
                .unwrap_or(150.0),
            disguised_damage_scale: data.disguised_damage_scale?,
            round_start_disguised_damage_scale: data.round_start_disguised_damage_scale?,
            unit_named_roles: roles
                .iter()
                .filter(|r| {
                    r.movement
                        .as_ref()
                        .is_some_and(|m| m.script.ends_with("HumanMovementModule"))
                        && matches!(r.team, 1 | 2)
                })
                .map(|r| r.role)
                .collect(),
        })
    }

    pub fn disguise(&self, index: usize) -> Option<&DisguiseData> {
        self.disguises.get(index)
    }

    /// `Scp953DisguiseRegistry.GetRandomDefaultDisguiseRole` pool (indices).
    pub fn default_disguises(&self) -> Vec<usize> {
        self.disguises
            .iter()
            .enumerate()
            .filter(|(_, d)| d.is_default_option && !d.is_reveal())
            .map(|(i, _)| i)
            .collect()
    }

    /// `Scp953DisguiseRegistry.IsDisguiseAvailable` (unlock state is per-state).
    pub fn disguise_of_role(&self, role: i32) -> Option<usize> {
        self.disguises
            .iter()
            .position(|d| !d.is_reveal() && d.target_role == role)
    }

    /// Indices of every asset whose class derives from `Scp953RoleDisguise`
    /// (`GetRandomDisguiseRole(respectUnlocks: false)` pool): the plain, military,
    /// standard-SCP, 096, 106, zombie and reveal assets in the registry.
    pub fn role_disguises(&self) -> Vec<usize> {
        self.disguises
            .iter()
            .enumerate()
            .filter(|(_, d)| d.is_role_disguise())
            .map(|(i, _)| i)
            .collect()
    }
}

/// What the session does for SCP-953.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// StandardSubroutine.ServerSendRpcToView
    ViewRpc { index: u8, payload: Vec<u8> },
    Rpc {
        index: u8,
        payload: Vec<u8>,
        to: Recipients,
    },
    /// A new disguise replaces the model controller before its RPC is sent.
    DisguiseRpc { index: u8, payload: Vec<u8> },
    /// `DealDamage(Scp953DamageHandler)` (or the zombie handler for a zombie disguise slash).
    Damage {
        target: ConnectionId,
        damage: f32,
        damage_type: u8,
        hit_position: RelativePosition,
        zombie: bool,
    },
    DamageDestructible {
        net_id: u32,
        damage: f32,
        is_window: bool,
    },
    /// `Hitmarker.SendHitmarkerDirectly(owner, size)`.
    Hitmarker(f32),
    /// `EnableEffect<T>(duration)` on a target.
    EnableEffect {
        target: ConnectionId,
        effect: Effect,
        duration: f32,
    },
    /// `HumeShieldStat.AddAmount` on the owner.
    HumeGain(f32),
    /// The grapple initializes: the session drops the victim's inventory (recording the
    /// pickup ids in the grapple state), applies `Grappled` and spawns the simulator sync.
    GrappleInit { victim: ConnectionId },
    /// `FateChangedMessage` for a grapple simulator (session resolves the ragdoll serial).
    FateChanged {
        serial: u16,
        fate: u8,
        victim: ConnectionId,
    },
    /// `ServerDropEverything` on the owner (the new disguise has no inventory).
    DropSelfInventory,
    /// `InventoryItemProvider.ServerGrantLoadout` for the disguise's role.
    GrantLoadout(i32),
    /// A queued disguise change reached the front: the session resolves the stolen
    /// identity, then calls `apply_disguise_resolved` on the state.
    ApplyDisguise {
        index: usize,
        request_type: u8,
        identity: Option<Identity>,
        /// Tracked pickups of the matching completed victim-disguise decision.
        grapple_pickups: Vec<u32>,
        /// From the spawnpoint handler (first disguise): grant the target loadout.
        first: bool,
    },
}

/// An in-progress grapple (`Scp953GrappleHandler` + simulator fate).
#[derive(Clone, Debug)]
pub struct GrappleState {
    pub victim: ConnectionId,
    pub serial: u16,
    pub decision: u8,
    /// Accumulated frame deltas use the same precision as PB1's Unity timer.
    pub elapsed: f32,
    pub apply_delay: f64,
    pub dropped: Vec<u32>,
    pub victim_role: i32,
    pub victim_team: i32,
    pub victim_nickname: String,
    pub victim_unit: u8,
    pub fate_sent: u8,
    /// Set from the actual AutoHumanRagdoll spawned for this grapple, never a prior life.
    pub ragdoll_serial: u16,
}

/// One internally queued victim disguise, qualified by its exact terminal grapple.
#[derive(Clone, Debug)]
struct PendingGrappleDisguise {
    index: usize,
    serial: u16,
    victim: ConnectionId,
    identity: Identity,
    /// None until matching DISGUISED fate consumes the live grapple.
    terminal_pickups: Option<Vec<u32>>,
}

/// The server-side state of one SCP-953.
#[derive(Clone, Debug)]
pub struct Scp953 {
    // Essence (`EssenceStat` + `Scp953EssenceController`).
    pub essence: f32,
    last_gain_at: Option<f64>,
    drain_until: f64,
    override_time_check: bool,
    pub last_standing: bool,
    nearby_bonus: f32,
    regen_check_at: f64,
    /// Last essence floor sent to clients (dirty check on integer change).
    pub sent_essence: i32,
    // Disguise (`Scp953DisguiseController`).
    pub disguise: usize,
    queued: Option<(usize, u8)>,
    transition_end: f64,
    pub prev_disguise: Option<usize>,
    pub stolen_nickname: Option<String>,
    pub stolen_unit: u8,
    pub has_stolen_unit: bool,
    disguise_cooldown: AbilityCooldown,
    /// The spawn disguise still needs its loadout grant (set at spawn).
    pub spawn_loadout_pending: bool,
    // Fox hunt (`Scp953FoxHuntAbility` + `SmoothBoolean`).
    hunt_target: bool,
    hunt_progress: f32,
    hunt_cooldown: AbilityCooldown,
    hunt_sneak_held: bool,
    hunt_toggle_consumed: bool,
    // Pounce (`Scp953PounceAbility`).
    pub pounce_state: u8,
    pounce_held: bool,
    pounce_held_time: f32,
    pounce_requested: bool,
    pounce_airborne: bool,
    pounce_recovery: AbilityCooldown,
    pub pounce_pitch: f32,
    /// Previous position for the motor overlap detection (session-maintained).
    pub pounce_prev_pos: Vec3,
    // Bewitch (`Scp953BewitchAbility`).
    bewitch_held: bool,
    bewitch_held_time: f32,
    bewitch_cooldown: AbilityCooldown,
    // Slash (`ScpAttackAbilityBase`).
    slash_cooldown: AbilityCooldown,
    slash_triggered: bool,
    slash_result: u8,
    // Grapple (`Scp953GrappleHandler`).
    pub grapple: Option<GrappleState>,
    pub next_serial: Option<u16>,
    boost_until: f64,
    pub(crate) voice: voice::State,
    // Kill assist (`Scp953KillAssistTracker`): victim -> last slash damage time.
    slash_marks: HashMap<ConnectionId, f64>,
    /// Victim identity and pickup handoff to the queued disguise after fate.
    pending_grapple_disguise: Option<PendingGrappleDisguise>,
    // Disguise expiration (`Scp953DisguiseExpirationModule`): last role damaged/dealt.
    pub last_damaged_role: Option<i32>,
    // Unlockable (military) disguises, by disguise index.
    pub unlocked: Vec<bool>,
    /// `Scp106Disguise` slowdown amount (MoveTowards at 5.5/s toward the detected target).
    cur_slowdown: f32,
}

impl Scp953 {
    pub fn spawn(now: f64, disguise: usize) -> Self {
        Self {
            essence: 0.0,
            last_gain_at: None,
            drain_until: 0.0,
            override_time_check: false,
            last_standing: false,
            nearby_bonus: 0.0,
            regen_check_at: now,
            sent_essence: 0,
            disguise,
            queued: None,
            transition_end: now,
            prev_disguise: None,
            stolen_nickname: None,
            stolen_unit: 0,
            has_stolen_unit: false,
            disguise_cooldown: AbilityCooldown::default(),
            spawn_loadout_pending: true,
            hunt_target: false,
            hunt_progress: 0.0,
            hunt_cooldown: AbilityCooldown::default(),
            hunt_sneak_held: false,
            hunt_toggle_consumed: false,
            pounce_state: pounce_state::NONE,
            pounce_held: false,
            pounce_held_time: 0.0,
            pounce_requested: false,
            pounce_airborne: false,
            pounce_recovery: AbilityCooldown::default(),
            pounce_pitch: 0.0,
            pounce_prev_pos: [0.0, 0.0, 0.0],
            bewitch_held: false,
            bewitch_held_time: 0.0,
            bewitch_cooldown: AbilityCooldown::default(),
            slash_cooldown: AbilityCooldown::default(),
            slash_triggered: false,
            slash_result: attack_result::NONE,
            grapple: None,
            next_serial: None,
            boost_until: 0.0,
            voice: voice::State::default(),
            slash_marks: HashMap::new(),
            pending_grapple_disguise: None,
            last_damaged_role: None,
            unlocked: Vec::new(),
            cur_slowdown: 0.0,
        }
    }

    /// Fully disguised in the given role's form.
    pub fn disguised_as(&self, p: &Scp953Params, now: f64, role: i32) -> bool {
        self.fully_disguised(p, now)
            && p.disguises
                .get(self.disguise)
                .is_some_and(|d| d.target_role == role)
    }

    /// Fully disguised as SCP-106 (`Scp106Disguise` collider processing applies).
    pub fn disguised_as_106(&self, p: &Scp953Params, now: f64) -> bool {
        self.disguised_as(p, now, i32::from(crate::roles::role::SCP_106))
    }

    /// `Scp106Disguise.ProcessColliders`: ease the current slowdown toward the
    /// detected target at the movement module's 5.5/s transition speed.
    pub fn note_disguise_slowdown(&mut self, target: f32, dt: f32) {
        self.cur_slowdown = crate::geometry::move_towards(self.cur_slowdown, target, dt * 5.5);
    }

    pub fn init_unlocks(&mut self, p: &Scp953Params) {
        // `SmoothBoolean.Reset`: the transition starts complete at the off duration.
        self.hunt_progress = p.hunt_off_duration;
        self.unlocked = p
            .disguises
            .iter()
            .map(|d| !d.unlockable)
            .collect::<Vec<_>>();
        if self.unlocked.len() != p.disguises.len() {
            self.unlocked.resize(p.disguises.len(), true);
        }
    }

    pub fn target_disguised(&self, p: &Scp953Params) -> bool {
        self.disguise != p.reveal_index
    }

    pub fn fully_disguised(&self, p: &Scp953Params, now: f64) -> bool {
        self.target_disguised(p) && now >= self.transition_end
    }

    pub fn fully_revealed(&self, p: &Scp953Params, now: f64) -> bool {
        !self.target_disguised(p) && now >= self.transition_end
    }

    /// `Scp953EssenceController.IsEssenceRegenerationAllowed`.
    pub fn regen_allowed(&self, p: &Scp953Params, now: f64, round_elapsed: f64) -> bool {
        self.fully_disguised(p, now)
            && (self.override_time_check || round_elapsed >= p.regen_activate_countdown)
    }

    pub fn add_essence(&mut self, amount: f32, now: f64) {
        if amount > 0.0 {
            self.last_gain_at = Some(now);
        }
        self.essence = (self.essence + amount).clamp(0.0, ESSENCE_MAX);
    }

    fn time_since_last_gain(&self, now: f64) -> f64 {
        self.last_gain_at.map_or(0.0, |t| now - t)
    }

    /// `Scp953FoxHuntAbility.IsHunting.FullyTrue`.
    pub fn hunting_fully(&self, p: &Scp953Params) -> bool {
        self.hunt_target && self.hunt_progress >= p.hunt_on_duration
    }

    pub fn hunting_fully_false(&self, p: &Scp953Params) -> bool {
        !self.hunt_target && self.hunt_progress >= p.hunt_off_duration
    }

    fn hunting_in_progress(&self, p: &Scp953Params) -> bool {
        if self.hunt_target {
            self.hunt_progress < p.hunt_on_duration
        } else {
            self.hunt_progress < p.hunt_off_duration
        }
    }

    /// Whether the current disguise can attack with the target role's own attack
    /// (`ICustomAttackDisguise`: only the zombie disguise).
    fn disguise_attack(&self, p: &Scp953Params) -> bool {
        p.disguise(self.disguise)
            .is_some_and(|d| d.script.ends_with("ZombieDisguise"))
    }

    /// Detection sphere parameters for the current slash form (zombie disguise or not).
    pub fn slash_detection(&self, p: &Scp953Params, now: f64) -> (f32, f32, bool) {
        if self.using_disguise_attack(p, now) {
            (p.zombie_detection_radius, p.zombie_detection_offset, true)
        } else {
            (p.detection_radius, p.detection_offset, false)
        }
    }

    fn using_disguise_attack(&self, p: &Scp953Params, now: f64) -> bool {
        self.fully_disguised(p, now) && self.disguise_attack(p)
    }

    /// `Scp953Role.ValidateDisguiseChange` over the preventers that run server-side
    /// (fox hunt may force itself off for an important change, then still refuse).
    fn validate_disguise_change(
        &mut self,
        p: &Scp953Params,
        important: bool,
        now: f64,
        out: &mut Vec<Action>,
    ) -> bool {
        // `Scp953PounceAbility.ValidateDisguiseChange`.
        if !matches!(
            self.pounce_state,
            pounce_state::NONE | pounce_state::CHARGING
        ) {
            return false;
        }
        // `Scp953FoxHuntAbility.ValidateDisguiseChange`.
        if !self.hunting_fully_false(p) {
            if !important {
                return false;
            }
            if self.pounce_state != pounce_state::NONE
                && self.pounce_state != pounce_state::CHARGING
            {
                return false;
            }
            if !self.hunting_fully(p) {
                return false;
            }
            self.set_hunt_target(p, false, now, out);
            self.hunt_cooldown.trigger(HUNT_MANUAL_EXIT_COOLDOWN, now);
            out.push(self.fox_rpc(p));
            return false;
        }
        true
    }

    fn set_hunt_target(
        &mut self,
        p: &Scp953Params,
        target: bool,
        _now: f64,
        _out: &mut Vec<Action>,
    ) {
        if self.hunt_target != target {
            self.hunt_target = target;
            self.hunt_progress = 0.0;
        }
        let _ = p;
    }

    fn rpc(&self, index: u8, payload: Vec<u8>, to: Recipients) -> Action {
        Action::Rpc { index, payload, to }
    }

    pub(crate) fn fox_hunt_rpc_payload(&self) -> Vec<u8> {
        let mut w = NetworkWriter::new();
        w.write_bool(self.hunt_target);
        self.hunt_cooldown.write(&mut w);
        w.into_bytes()
    }

    fn fox_rpc(&self, p: &Scp953Params) -> Action {
        self.rpc(p.fox_hunt, self.fox_hunt_rpc_payload(), Recipients::All)
    }

    fn pounce_rpc(&self, p: &Scp953Params) -> Action {
        let mut w = NetworkWriter::new();
        self.pounce_recovery.write(&mut w);
        w.write_bool(self.pounce_held).write_u8(self.pounce_state);
        self.rpc(p.pounce, w.into_bytes(), Recipients::All)
    }

    fn set_pounce_state(&mut self, p: &Scp953Params, state: u8, out: &mut Vec<Action>) {
        if self.pounce_state != state {
            self.pounce_state = state;
            out.push(self.pounce_rpc(p));
        }
    }

    /// `Scp953PolymorphicAbility.CanChangeDisguise`.
    fn can_change_disguise(
        &self,
        p: &Scp953Params,
        index: usize,
        now: f64,
        validate: bool,
    ) -> Result<(), u8> {
        let Some(disguise) = p.disguise(index) else {
            return Err(disguise_error::NOT_AVAILABLE);
        };
        if disguise.unlockable && !self.unlocked.get(index).copied().unwrap_or(false) {
            return Err(disguise_error::NOT_AVAILABLE);
        }
        if index == self.disguise {
            return Err(disguise_error::ALREADY_ACTIVE);
        }
        if self.essence < disguise.essence_requirement() {
            return Err(disguise_error::NOT_ENOUGH_ESSENCE);
        }
        if !self.disguise_cooldown.is_ready(now) {
            return Err(disguise_error::COOLDOWN);
        }
        if validate
            && !matches!(
                self.pounce_state,
                pounce_state::NONE | pounce_state::CHARGING
            )
        {
            return Err(disguise_error::PREVENTED);
        }
        if validate && !self.hunting_fully_false(p) {
            return Err(disguise_error::PREVENTED);
        }
        Ok(())
    }

    fn queue_disguise(&mut self, index: usize, request_type: u8) {
        // Any newer request replaces the old victim-specific handoff.
        self.pending_grapple_disguise = None;
        self.queued = Some((index, request_type));
    }

    /// Consume only the matching terminal grapple, retaining a decided victim's
    /// tracked pickups until its queued disguise can actually apply.
    pub(crate) fn take_terminal_grapple(
        &mut self,
        serial: u16,
        victim: ConnectionId,
        terminal_fate: u8,
    ) -> Option<GrappleState> {
        let mut grapple = self
            .grapple
            .take_if(|g| g.serial == serial && g.victim == victim)?;
        if let Some(pending) = self.pending_grapple_disguise.as_mut()
            && pending.serial == serial
            && pending.victim == victim
        {
            let matching_request = self.queued == Some((pending.index, disguise_request::NORMAL));
            if terminal_fate == fate::DISGUISED
                && grapple.decision == grapple_decision::DISGUISE
                && matching_request
            {
                pending.terminal_pickups = Some(std::mem::take(&mut grapple.dropped));
            } else {
                self.pending_grapple_disguise = None;
                if matching_request {
                    self.queued = None;
                }
            }
        }
        Some(grapple)
    }

    /// The disguise RPC payload for a late joiner (`ServerWriteRpc` shape).
    pub fn disguise_rpc_payload(&self) -> Vec<u8> {
        let mut w = NetworkWriter::new();
        w.write_i32(self.disguise as i32);
        w.write_bool(self.stolen_nickname.is_some());
        w.write_bool(self.has_stolen_unit);
        if let Some(nick) = &self.stolen_nickname {
            w.write_string(Some(nick));
        }
        if self.has_stolen_unit {
            w.write_u8(self.stolen_unit);
        }
        w.into_bytes()
    }

    pub fn essence_rpc_payload(&self) -> Vec<u8> {
        let mut w = NetworkWriter::new();
        w.write_bool(self.last_standing);
        w.into_bytes()
    }

    pub fn registry_rpc_payload(&self, p: &Scp953Params) -> Vec<u8> {
        let mut w = NetworkWriter::new();
        // `Misc.WriteBoolArray`: packed bits, no length prefix.
        let flags: Vec<bool> = p
            .disguises
            .iter()
            .enumerate()
            .filter(|(_, d)| d.unlockable)
            .map(|(i, _)| self.unlocked.get(i).copied().unwrap_or(false))
            .collect();
        let mut byte = 0u8;
        for (i, flag) in flags.iter().enumerate() {
            if *flag {
                byte |= 1 << (i % 8);
            }
            if i % 8 == 7 || i + 1 == flags.len() {
                w.write_u8(byte);
                byte = 0;
            }
        }
        w.into_bytes()
    }

    fn polymorphic_rpc(&self, p: &Scp953Params, error: u8) -> Action {
        let mut w = NetworkWriter::new();
        w.write_u8(error);
        self.disguise_cooldown.write(&mut w);
        Action::ViewRpc {
            index: p.polymorphic,
            payload: w.into_bytes(),
        }
    }

    fn bewitch_rpc(&self, p: &Scp953Params, jumpscare_only: bool) -> Action {
        let mut w = NetworkWriter::new();
        if jumpscare_only {
            w.write_u8(1);
        } else {
            w.write_u8(0);
            self.bewitch_cooldown.write(&mut w);
        }
        self.rpc(p.bewitch, w.into_bytes(), Recipients::All)
    }

    fn slash_rpc(&self, p: &Scp953Params) -> Action {
        let mut w = NetworkWriter::new();
        if !self.slash_triggered {
            w.write_u8(self.slash_result);
        }
        self.rpc(p.slash, w.into_bytes(), Recipients::All)
    }

    /// `ScpAttackAbilityBase` two-step slash (mirrors the SCP-939 claw protocol).
    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::too_many_arguments)]
    fn on_slash(
        &mut self,
        p: &Scp953Params,
        ctx: &Context,
        r: &mut NetworkReader,
        me: &Me,
        targets: &[Target953],
        destructibles: &[Destructible],
        out: &mut Vec<Action>,
    ) -> Result<(), ReadError> {
        let now = ctx.now;
        if !self.hunting_fully_false(p) {
            return Ok(());
        }
        let using_disguise = self.using_disguise_attack(p, now);
        if !self.fully_revealed(p, now) && !using_disguise {
            return Ok(());
        }
        let position = RelativePosition::read(r)?;
        if position.waypoint == 0 {
            self.slash_triggered = true;
            out.push(self.slash_rpc(p));
            return Ok(());
        }
        let cooldown = if using_disguise {
            ZOMBIE_COOLDOWN
        } else {
            SLASH_BASE_COOLDOWN
        };
        if now < self.slash_cooldown.next_use - SERVER_TOLERANCE {
            return Ok(());
        }
        self.slash_triggered = false;
        let (radius, offset) = if using_disguise {
            (p.zombie_detection_radius, p.zombie_detection_offset)
        } else {
            (p.detection_radius, p.detection_offset)
        };
        let claimed = ctx.waypoints.world(&position);
        let rotation = crate::geometry::read_low_precision_quaternion(r)?;
        let forward = normalized(rotate(rotation, [0.0, 0.0, 1.0]));
        let mut claims: Vec<(i32, Vec3)> = Vec::new();
        while r.remaining() > 0 {
            let id = read_player_id(r)?;
            let rel = RelativePosition::read(r)?;
            claims.push((id, ctx.waypoints.world(&rel)));
        }
        let owner_position = me.recent.closest_point(claimed);
        let camera = add(
            owner_position,
            [0.0, me.camera.position[1] - me.position[1], 0.0],
        );
        let origin = add(camera, scale(forward, offset));
        self.slash_result = attack_result::NONE;
        let base_damage = if using_disguise {
            ZOMBIE_DAMAGE
        } else {
            p.base_damage
        };
        for d in destructibles {
            if sqr_distance(origin, d.center) > radius * radius {
                continue;
            }
            let blocked = ctx
                .collisions
                .is_some_and(|c| c.world.linecast(camera, d.center, c.attack));
            if blocked {
                continue;
            }
            out.push(Action::DamageDestructible {
                net_id: d.net_id,
                damage: base_damage,
                is_window: d.is_window,
            });
            self.slash_result |= attack_result::ATTACKED_OBJECT;
        }
        // `Scp953SlashAbility.DamagePlayers`: only the primary target is damaged.
        let mut detected: Vec<(&Target953, Vec3)> = Vec::new();
        for t in targets {
            if !t.fpc || !t.alive || t.team == 0 || !t.hitbox_hit {
                continue;
            }
            let claim = claims
                .iter()
                .find(|(id, _)| *id == t.player_id)
                .map(|(_, pos)| *pos);
            let center = match claim {
                Some(c) => t.recent.closest_point(c),
                None => t.position,
            };
            detected.push((t, center));
        }
        if let Some((primary, _)) = detected.iter().copied().max_by(|a, b| {
            let da = get_dot(&me.camera, a.1, a.0.radius, a.0.height);
            let db = get_dot(&me.camera, b.1, b.0.radius, b.0.height);
            da.total_cmp(&db)
        }) {
            let damage = if primary.hexed {
                p.hexed_damage
            } else {
                base_damage
            };
            out.push(Action::Damage {
                target: primary.conn,
                damage,
                damage_type: scp953_damage::SLASH,
                hit_position: position,
                zombie: using_disguise,
            });
            self.slash_result |= attack_result::ATTACKED_PLAYER;
            if !using_disguise {
                self.add_essence(p.essence_gain_per_hit, now);
            }
            self.slash_marks.insert(primary.conn, now);
        }
        if self.slash_cooldown.is_ready(now) {
            self.slash_cooldown.trigger(cooldown, now);
        } else {
            self.slash_cooldown.next_use += cooldown;
        }
        out.push(self.slash_rpc(p));
        if self.slash_result != attack_result::NONE {
            out.push(Action::Hitmarker(1.0));
        }
        Ok(())
    }

    /// Fox Hunt uses the same key as Sneak. Read its raw input before the motor
    /// normalizes unsupported movement states to Walking.
    pub(crate) fn on_movement_input(&mut self, movement_state: u8) {
        let sneaking = movement_state == crate::motor::state::SNEAKING;
        if self.hunt_sneak_held && !sneaking {
            self.hunt_toggle_consumed = false;
        }
        self.hunt_sneak_held = sneaking;
    }

    /// `Scp953FoxHuntAbility.ServerProcessCmd` (empty key payload: toggle).
    fn on_fox_hunt(&mut self, p: &Scp953Params, now: f64, out: &mut Vec<Action>) {
        // KeySubroutine can emit another key-down once the transition becomes
        // pressable again, even if the player is still holding the same key.
        if self.hunt_sneak_held && self.hunt_toggle_consumed {
            return;
        }
        if self.fully_revealed(p, now)
            && self.hunt_cooldown.is_ready(now)
            && matches!(
                self.pounce_state,
                pounce_state::NONE | pounce_state::CHARGING
            )
            && !self.hunting_in_progress(p)
        {
            self.hunt_toggle_consumed = true;
            let target = !self.hunt_target;
            if !target {
                self.hunt_cooldown.trigger(HUNT_MANUAL_EXIT_COOLDOWN, now);
            }
            self.set_hunt_target(p, target, now, out);
            out.push(self.fox_rpc(p));
        }
    }

    /// `Scp953PounceAbility.ServerProcessCmd`: `[held, requested]`.
    fn on_pounce_cmd(
        &mut self,
        p: &Scp953Params,
        r: &mut NetworkReader,
        now: f64,
        out: &mut Vec<Action>,
    ) -> Result<(), ReadError> {
        self.pounce_held = r.read_bool()?;
        let requested = r.read_bool()?;
        if requested && self.pounce_recovery.is_ready(now) {
            self.pounce_requested = true;
        }
        out.push(self.pounce_rpc(p));
        Ok(())
    }

    /// Whether the pounce can trigger now (`IsTriggerReady` + recovery ready).
    pub fn pounce_trigger_ready(&self, p: &Scp953Params, now: f64) -> bool {
        self.pounce_state == pounce_state::CHARGING
            && self.pounce_held_time >= p.pounce_charge_duration - SERVER_TOLERANCE as f32
            && self.pounce_recovery.is_ready(now)
    }

    pub fn pounce_charge_normalized(&self, p: &Scp953Params) -> f32 {
        if p.pounce_charge_duration > 0.0 {
            (self.pounce_held_time / p.pounce_charge_duration).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// The motor asks to trigger the pounce (grounded jump or the shoot request).
    /// Returns the jump speed when the pounce actually triggers.
    pub fn try_trigger_pounce(
        &mut self,
        p: &Scp953Params,
        vertical: &mut crate::motor::Vertical,
        pitch: f32,
        now: f64,
        out: &mut Vec<Action>,
    ) -> Option<f32> {
        if vertical.grounded
            && (vertical.wants_jump || self.pounce_requested)
            && self.pounce_trigger_ready(p, now)
        {
            vertical.wants_jump = true;
            self.pounce_airborne = false;
            self.pounce_pitch = pitch;
            self.pounce_requested = false;
            self.set_pounce_state(p, pounce_state::TRIGGERED, out);
            return Some(curve_eval(&p.pounce_jump_over_pitch, pitch));
        }
        None
    }

    pub fn pounce_forward_speed(&self, p: &Scp953Params) -> f32 {
        curve_eval(&p.pounce_forward_over_pitch, self.pounce_pitch)
    }

    pub fn pounce_jump_speed(&self, p: &Scp953Params) -> f32 {
        curve_eval(&p.pounce_jump_over_pitch, self.pounce_pitch)
    }

    /// Server-owned motor overlap, and the original legacy command path.
    #[allow(clippy::too_many_arguments)]
    pub fn process_pounce_hit(
        &mut self,
        p: &Scp953Params,
        ctx: &Context,
        me: &Me,
        victim: &Target953,
        wants_grapple: bool,
        next_serial: u16,
        out: &mut Vec<Action>,
    ) -> bool {
        self.process_pounce_contact(
            p,
            ctx,
            me,
            victim,
            PounceContact {
                near_origin: me.recent.closest_point(me.position),
                impact_origin: me.recent.closest_point(me.position),
                target: victim.recent.closest_point(victim.position),
            },
            wants_grapple,
            next_serial,
            out,
        )
    }

    /// Stock PB2 `ServerProcessHit`: the victim's command pose is capped by
    /// authoritative history. The owner is separately backtracked toward that
    /// victim for the range check, and toward the command pose for the ray.
    fn pb2_pounce_contact(
        &self,
        p: &Scp953Params,
        ctx: &Context,
        me: &Me,
        victim: &Target953,
        owner_claim: RelativePosition,
        victim_claim: RelativePosition,
    ) -> Option<PounceContact> {
        if !ctx.waypoints.has(owner_claim.waypoint) || !ctx.waypoints.has(victim_claim.waypoint) {
            return None;
        }
        let owner_claim = ctx.waypoints.world(&owner_claim);
        let victim_claim = ctx.waypoints.world(&victim_claim);
        if !owner_claim
            .into_iter()
            .chain(victim_claim)
            .all(f32::is_finite)
        {
            return None;
        }
        let target = victim.recent.closest_point(victim_claim);
        let forecast = add(
            me.position,
            scale(
                me.camera.body_forward(),
                self.pounce_forward_speed(p) * PB2_POUNCE_FORECAST,
            ),
        );
        let owner_nearest = |claim: Vec3| {
            let Some(c) = ctx.collisions else {
                // Before the collision world is loaded, never forecast unverified motion.
                return me.recent.closest_point(claim);
            };
            let vision = c.world.layers().mask(&["Door", "Default"]);
            let mut bounds = me.recent;
            if forecast.into_iter().all(f32::is_finite)
                && !c.world.linecast(me.camera.position, claim, vision)
            {
                bounds.encapsulate(forecast);
            }
            let point = bounds.closest_point(claim);
            // No rewind or forecast may put the attack origin through a solid collider.
            if c.world.linecast(me.position, point, c.attack) {
                me.position
            } else {
                point
            }
        };
        Some(PounceContact {
            near_origin: owner_nearest(target),
            impact_origin: owner_nearest(owner_claim),
            target,
        })
    }

    pub(crate) fn start_grapple(
        &mut self,
        p: &Scp953Params,
        owner: ConnectionId,
        victim: ConnectionId,
        next_serial: u16,
        out: &mut Vec<Action>,
    ) {
        self.next_serial = None;
        self.grapple = Some(GrappleState {
            victim,
            serial: next_serial,
            decision: grapple_decision::NOT_DECIDED,
            elapsed: 0.0,
            apply_delay: 0.0,
            dropped: Vec::new(),
            victim_role: 0,
            victim_team: 0,
            victim_nickname: String::new(),
            victim_unit: 0,
            fate_sent: fate::DRAGGED_ALIVE,
            ragdoll_serial: 0,
        });
        self.set_pounce_state(p, pounce_state::LAND_GRAPPLE, out);
        out.push(Action::GrappleInit { victim });
        let mut w = NetworkWriter::new();
        w.write_u8(grapple_request::HIT_GRAPPLE)
            .write_u16(next_serial)
            .write_f32(TIME_TO_DECIDE + p.grapple_extra_decision_time);
        out.push(self.rpc(p.grapple, w.into_bytes(), Recipients::Only(vec![owner])));
    }

    #[allow(clippy::too_many_arguments)]
    fn process_pounce_contact(
        &mut self,
        p: &Scp953Params,
        ctx: &Context,
        me: &Me,
        victim: &Target953,
        contact: PounceContact,
        wants_grapple: bool,
        next_serial: u16,
        out: &mut Vec<Action>,
    ) -> bool {
        if self.pounce_state != pounce_state::TRIGGERED {
            return false;
        }
        let v = sub(contact.target, contact.near_origin);
        let flat2 = v[0] * v[0] + v[2] * v[2];
        if flat2 > p.grapple_overall_tolerance * p.grapple_overall_tolerance {
            return false;
        }
        if v[1] > p.grapple_overall_tolerance || v[1] < -p.grapple_bottom_tolerance {
            return false;
        }
        let blocked = ctx.collisions.is_some_and(|c| {
            c.world
                .linecast(contact.impact_origin, contact.target, c.attack)
        });
        if blocked {
            return false;
        }
        // The advertised reservation belongs to this pounce until a hit is accepted.
        // A rejected overlap must not spend it, and an accepted hit must not reuse it.
        self.next_serial = None;
        let grapple_ok = wants_grapple && victim.hexed && victim.alive && victim.fpc;
        if grapple_ok {
            self.start_grapple(p, me.conn, victim.conn, next_serial, out);
            true
        } else {
            out.push(Action::HumeGain(POUNCE_HIT_HUME_BONUS));
            out.push(Action::Damage {
                target: victim.conn,
                damage: GRAPPLE_REGULAR_HIT_DAMAGE,
                damage_type: scp953_damage::POUNCE,
                hit_position: ctx.waypoints.relative(contact.impact_origin),
                zombie: false,
            });
            out.push(Action::Hitmarker(1.0));
            self.set_pounce_state(p, pounce_state::LAND_HIT_REGULAR, out);
            false
        }
    }

    /// A pounce regular-hit kill by this 953 (session damage outcome hook).
    pub fn on_pounce_kill(&mut self, now: f64) {
        self.add_essence(POUNCE_KILL_ESSENCE_BONUS, now);
    }

    /// `Scp953GrappleHandler.ServerProcessDecision`.
    fn server_process_decision(
        &mut self,
        p: &Scp953Params,
        decision: u8,
        now: f64,
        out: &mut Vec<Action>,
    ) {
        if self.pounce_state != pounce_state::LAND_GRAPPLE {
            return;
        }
        let Some(mut g) = self.grapple.take() else {
            return;
        };
        if g.decision != grapple_decision::NOT_DECIDED {
            self.grapple = Some(g);
            return;
        }
        match decision {
            grapple_decision::DISGUISE => {
                g.apply_delay = f64::from(DISGUISE_ANIMATION_TIME);
                // `Scp953DisguiseController.ApplyDisguise(in Footprint)`: the victim's
                // own role disguise (first exact match), else the *last* same-team
                // disguise in registry order (the C# loop keeps overwriting), else a
                // random role disguise ignoring unlocks.
                let victim_role = g.victim_role;
                let victim_team = g.victim_team;
                let index = p.disguise_of_role(victim_role).or_else(|| {
                    p.disguises.iter().rposition(|d| {
                        !d.is_reveal()
                            && d.target_role >= 0
                            && team_of_role(d.target_role) == victim_team
                    })
                });
                let index = index.or_else(|| {
                    let pool = p.role_disguises();
                    pool.choose(&mut rand::thread_rng()).copied()
                });
                if let Some(index) = index {
                    self.queue_disguise(index, disguise_request::NORMAL);
                    self.pending_grapple_disguise = Some(PendingGrappleDisguise {
                        index,
                        serial: g.serial,
                        victim: g.victim,
                        identity: Identity {
                            role: victim_role,
                            nickname: g.victim_nickname.clone(),
                            unit: g.victim_unit,
                        },
                        terminal_pickups: None,
                    });
                }
            }
            grapple_decision::KILL => {
                g.apply_delay = f64::from(KILL_ANIMATION_TIME);
                self.add_essence(KILL_ESSENCE_BONUS, now);
                out.push(Action::HumeGain(KILL_HUME_BONUS));
                g.dropped.clear();
            }
            _ => {
                self.grapple = Some(g);
                return;
            }
        }
        g.decision = decision;
        self.grapple = Some(g);
        let mut w = NetworkWriter::new();
        w.write_u8(grapple_request::DECISION_MADE)
            .write_u8(decision);
        out.push(self.rpc(p.grapple, w.into_bytes(), Recipients::All));
        // `Scp953FoxHuntAbility.OnGrappleDecisionMade`.
        self.hunt_cooldown.trigger(HUNT_GRAPPLE_EXIT_COOLDOWN, now);
        self.set_hunt_target(p, false, now, out);
        out.push(self.fox_rpc(p));
    }

    /// A remote PB2 owner reports a predicted contact, rather than an
    /// authoritative server motor hit. Use the PB2 rewind for this action only.
    pub(crate) fn on_pb2_grapple_command(
        &mut self,
        p: &Scp953Params,
        ctx: &Context,
        payload: &[u8],
        me: &Me,
        targets: &[Target953],
        out: &mut Vec<Action>,
    ) -> Result<(), ReadError> {
        self.on_grapple_cmd(
            p,
            ctx,
            &mut NetworkReader::new(payload),
            me,
            targets,
            true,
            out,
        )
    }

    /// `Scp953GrappleHandler.ServerProcessCmd`.
    #[allow(clippy::too_many_arguments)]
    fn on_grapple_cmd(
        &mut self,
        p: &Scp953Params,
        ctx: &Context,
        r: &mut NetworkReader,
        me: &Me,
        targets: &[Target953],
        pb2_remote: bool,
        out: &mut Vec<Action>,
    ) -> Result<(), ReadError> {
        let now = ctx.now;
        match r.read_u8()? {
            grapple_request::HIT_REGULAR => {
                self.on_grapple_hit_cmd(p, ctx, r, me, targets, false, pb2_remote, out)?;
            }
            grapple_request::HIT_GRAPPLE => {
                let ok = self.on_grapple_hit_cmd(p, ctx, r, me, targets, true, pb2_remote, out)?;
                if !ok {
                    let mut w = NetworkWriter::new();
                    w.write_u8(grapple_request::GRAPPLE_FAIL);
                    out.push(self.rpc(p.grapple, w.into_bytes(), Recipients::Only(vec![me.conn])));
                }
            }
            grapple_request::DECISION_MADE => {
                let decision = r.read_u8()?;
                if !matches!(
                    decision,
                    grapple_decision::KILL | grapple_decision::DISGUISE
                ) {
                    return Err(ReadError::EndOfStream {
                        needed: 1,
                        remaining: 0,
                    });
                }
                self.server_process_decision(p, decision, now, out);
            }
            grapple_request::DECISION_ANIMATION_FINALIZED => {}
            _ => {
                return Err(ReadError::EndOfStream {
                    needed: 1,
                    remaining: 0,
                });
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::too_many_arguments)]
    fn on_grapple_hit_cmd(
        &mut self,
        p: &Scp953Params,
        ctx: &Context,
        r: &mut NetworkReader,
        me: &Me,
        targets: &[Target953],
        wants_grapple: bool,
        pb2_remote: bool,
        out: &mut Vec<Action>,
    ) -> Result<bool, ReadError> {
        let claimed_owner = RelativePosition::read(r)?;
        let victim_id = read_player_id(r)?;
        let claimed_victim = RelativePosition::read(r)?;
        let Some(victim) = targets.iter().find(|t| t.player_id == victim_id) else {
            return Ok(false);
        };
        if self.pounce_state != pounce_state::TRIGGERED {
            // A same-victim retry cannot create a new hit. Do not send a false
            // GrappleFail either: the owner would destroy the matching simulator.
            return Ok(wants_grapple
                && self.pounce_state == pounce_state::LAND_GRAPPLE
                && self.grapple_victim() == Some(victim.conn));
        }
        if victim.team == 0 || !victim.fpc {
            return Ok(false);
        }
        let serial = self.next_serial.unwrap_or(0);
        if pb2_remote {
            if !victim.alive || (wants_grapple && serial == 0) {
                return Ok(false);
            }
            let Some(contact) =
                self.pb2_pounce_contact(p, ctx, me, victim, claimed_owner, claimed_victim)
            else {
                return Ok(false);
            };
            Ok(
                self.process_pounce_contact(
                    p,
                    ctx,
                    me,
                    victim,
                    contact,
                    wants_grapple,
                    serial,
                    out,
                ),
            )
        } else {
            Ok(self.process_pounce_hit(p, ctx, me, victim, wants_grapple, serial, out))
        }
    }

    /// `Scp953PolymorphicAbility.ServerProcessCmd`: `[disguise i32, request byte]`.
    fn on_polymorphic(
        &mut self,
        p: &Scp953Params,
        r: &mut NetworkReader,
        now: f64,
        out: &mut Vec<Action>,
    ) -> Result<(), ReadError> {
        let index = r.read_i32()?;
        let request_type = r.read_u8()?;
        if index < 0 || index as usize >= p.disguises.len() {
            return Err(ReadError::EndOfStream {
                needed: 1,
                remaining: 0,
            });
        }
        match self.can_change_disguise(p, index as usize, now, true) {
            Ok(()) => {
                let cost = p.disguises[index as usize].essence_cost;
                self.add_essence(-cost, now);
                self.queue_disguise(index as usize, request_type);
            }
            Err(error) => {
                out.push(self.polymorphic_rpc(p, error));
            }
        }
        Ok(())
    }

    /// A `SubroutineMessage` from SCP-953's owner.
    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::too_many_arguments)]
    pub fn on_command(
        &mut self,
        p: &Scp953Params,
        ctx: &Context,
        index: u8,
        payload: &[u8],
        me: &Me,
        targets: &[Target953],
        destructibles: &[Destructible],
        out: &mut Vec<Action>,
    ) -> Result<(), ReadError> {
        let now = ctx.now;
        let mut r = NetworkReader::new(payload);
        if index == p.slash {
            self.on_slash(p, ctx, &mut r, me, targets, destructibles, out)?;
        } else if index == p.fox_hunt {
            self.on_fox_hunt(p, now, out);
        } else if index == p.bewitch {
            self.bewitch_held = r.read_bool()?;
        } else if index == p.pounce {
            self.on_pounce_cmd(p, &mut r, now, out)?;
        } else if index == p.grapple {
            self.on_grapple_cmd(p, ctx, &mut r, me, targets, false, out)?;
        } else if index == p.polymorphic {
            self.on_polymorphic(p, &mut r, now, out)?;
        }
        Ok(())
    }

    /// The per-frame update (essence, fox hunt, pounce, bewitch, grapple, queue).
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        p: &Scp953Params,
        ctx: &Context,
        me: &Me,
        targets: &[Target953],
        round_elapsed: f64,
        dt: f32,
        out: &mut Vec<Action>,
    ) {
        self.update_with_essence_override(p, ctx, me, targets, round_elapsed, dt, false, out);
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn update_with_essence_override(
        &mut self,
        p: &Scp953Params,
        ctx: &Context,
        me: &Me,
        targets: &[Target953],
        round_elapsed: f64,
        dt: f32,
        infinite_essence: bool,
        out: &mut Vec<Action>,
    ) {
        let now = ctx.now;
        let dt64 = f64::from(dt);
        // Fox hunt smooth-boolean transition (+ hex on completion).
        let was_in_progress = self.hunting_in_progress(p);
        self.hunt_progress += dt;
        if was_in_progress && self.hunting_fully(p) {
            // `ServerTriggerEffects`: hex enemies within 15 m with line of sight.
            for t in targets {
                if t.team == 0 || !t.alive || !t.fpc {
                    continue;
                }
                if sqr_distance(me.position, t.position) > 225.0 {
                    continue;
                }
                let blocked = ctx
                    .collisions
                    .is_some_and(|c| c.world.linecast(me.position, t.position, c.attack));
                if !blocked {
                    out.push(Action::EnableEffect {
                        target: t.conn,
                        effect: Effect::Hexed,
                        duration: HUNT_HEX_DURATION,
                    });
                }
            }
        }
        // The launch frame may still report ground contact. Only a return
        // from flight without a hit counts as a miss.
        if self.is_pouncing() {
            if !me.grounded {
                self.pounce_airborne = true;
            } else if self.pounce_airborne {
                self.set_pounce_state(p, pounce_state::LAND_MISS, out);
            }
        }
        // Recovery releases the held input; charging starts with a fresh hold.
        if !self.pounce_recovery.is_ready(now) {
            self.pounce_held = false;
        }
        // Pounce key time and state machine.
        if self.pounce_held {
            self.pounce_held_time += dt;
        } else {
            self.pounce_held_time = 0.0;
        }
        match self.pounce_state {
            pounce_state::NONE => {
                if self.pounce_held_time > 0.0 {
                    self.set_pounce_state(p, pounce_state::CHARGING, out);
                }
            }
            pounce_state::CHARGING => {
                if self.pounce_held_time <= 0.0 {
                    self.set_pounce_state(p, pounce_state::NONE, out);
                }
            }
            pounce_state::LAND_MISS | pounce_state::LAND_HIT_REGULAR => {
                self.pounce_recovery
                    .trigger(f64::from(p.pounce_recovery_time), now);
                self.pounce_held = false;
                self.pounce_held_time = 0.0;
                self.set_pounce_state(p, pounce_state::NONE, out);
            }
            _ => {}
        }
        if !me.grounded || !self.pounce_trigger_ready(p, now) {
            self.pounce_requested = false;
        }
        // Bewitch hold activation.
        let can_bewitch = self.fully_disguised(p, now)
            && self.bewitch_cooldown.is_ready(now)
            && self.essence >= p.bewitch_essence_requirement;
        if can_bewitch && self.bewitch_held {
            self.bewitch_held_time += dt;
        } else {
            self.bewitch_held_time = 0.0;
        }
        if can_bewitch && self.bewitch_held_time >= p.bewitch_press_time - SERVER_TOLERANCE as f32 {
            self.add_essence(-p.bewitch_essence_cost, now);
            self.bewitch_cooldown.trigger(p.bewitch_cooldown, now);
            out.push(self.bewitch_rpc(p, false));
            let range2 = p.bewitch_range * p.bewitch_range;
            let mut affected: Vec<ConnectionId> = vec![me.conn];
            for t in targets {
                if t.team == 0 || !t.alive || !t.fpc {
                    continue;
                }
                if sqr_distance(me.position, t.position) >= range2 {
                    continue;
                }
                for (effect, duration) in [
                    (Effect::Flashed, p.bewitch_flashed),
                    (Effect::Concussed, p.bewitch_concussed),
                    (Effect::Hexed, p.bewitch_hexed),
                ] {
                    out.push(Action::EnableEffect {
                        target: t.conn,
                        effect,
                        duration,
                    });
                }
                affected.push(t.conn);
            }
            // Reveal without essence, then the jumpscare to the filtered set.
            self.queue_disguise(p.reveal_index, disguise_request::NORMAL);
            let mut w = NetworkWriter::new();
            w.write_u8(1);
            out.push(self.rpc(p.bewitch, w.into_bytes(), Recipients::Only(affected)));
            self.bewitch_held_time = 0.0;
        }
        // Disguise queue: hand the change to the session (it resolves the stolen
        // identity and runs the inventory effects, then calls `apply_disguise_resolved`).
        if let Some((index, request_type)) = self.queued
            && self
                .pending_grapple_disguise
                .as_ref()
                .is_none_or(|pending| {
                    pending.index == index
                        && request_type == disguise_request::NORMAL
                        && pending.terminal_pickups.is_some()
                })
            && self.validate_disguise_change(p, true, now, out)
        {
            self.queued = None;
            let (identity, grapple_pickups) = self.pending_grapple_disguise.take().map_or_else(
                || (None, Vec::new()),
                |pending| {
                    (
                        Some(pending.identity),
                        pending.terminal_pickups.unwrap_or_default(),
                    )
                },
            );
            out.push(Action::ApplyDisguise {
                index,
                request_type,
                identity,
                grapple_pickups,
                first: false,
            });
        }
        // Grapple decision timers.
        if let Some(g) = self.grapple.as_mut() {
            g.elapsed += dt;
        }
        let undecided_timed_out = self.grapple.as_ref().is_some_and(|g| {
            g.decision == grapple_decision::NOT_DECIDED
                && g.elapsed >= SERVER_DECIDE_FALLBACK + p.grapple_extra_decision_time
        });
        if undecided_timed_out {
            self.server_process_decision(p, grapple_decision::KILL, now, out);
        } else if let Some(g) = self.grapple.as_mut() {
            {
                g.apply_delay -= dt64;
                if g.decision != grapple_decision::NOT_DECIDED && g.apply_delay <= 0.0 {
                    let decision = g.decision;
                    let victim = g.victim;
                    let serial = g.serial;
                    // Keep the grapple alive while death spawns the ragdoll. The
                    // session records its serial before consuming the grapple for the final fate.
                    out.push(Action::Damage {
                        target: victim,
                        damage: -1.0,
                        damage_type: scp953_damage::GRAPPLED,
                        hit_position: RelativePosition::NONE,
                        zombie: false,
                    });
                    out.push(Action::FateChanged {
                        serial,
                        fate: if decision == grapple_decision::DISGUISE {
                            fate::DISGUISED
                        } else {
                            fate::ABANDONED
                        },
                        victim,
                    });
                    self.set_pounce_state(p, pounce_state::NONE, out);
                    self.boost_until = if decision == grapple_decision::KILL {
                        now + KILL_MOVEMENT_BOOST_TIME
                    } else {
                        0.0
                    };
                    let mut w = NetworkWriter::new();
                    w.write_u8(grapple_request::DECISION_ANIMATION_FINALIZED)
                        .write_f64(self.boost_until);
                    out.push(self.rpc(p.grapple, w.into_bytes(), Recipients::All));
                }
            }
        }
        self.update_essence(
            p,
            me,
            targets,
            round_elapsed,
            now,
            dt,
            infinite_essence,
            out,
        );
        // Disguise expiration: at zero essence while revealed (and not last
        // standing), take a disguise again without paying essence.
        if self.essence <= 0.0
            && !self.target_disguised(p)
            && !self.last_standing
            && self.queued.is_none()
            && self.validate_disguise_change(p, true, now, out)
        {
            let chosen = self
                .last_damaged_role
                .and_then(|r| p.disguise_of_role(r))
                .filter(|&i| {
                    let d = &p.disguises[i];
                    !d.unlockable || self.unlocked.get(i).copied().unwrap_or(false)
                })
                .or_else(|| self.prev_disguise.filter(|&i| i != p.reveal_index))
                .or_else(|| p.default_disguises().into_iter().next());
            if let Some(index) = chosen {
                self.queue_disguise(index, disguise_request::NORMAL);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn update_essence(
        &mut self,
        p: &Scp953Params,
        me: &Me,
        targets: &[Target953],
        round_elapsed: f64,
        now: f64,
        dt: f32,
        infinite_essence: bool,
        out: &mut Vec<Action>,
    ) {
        // Scp953EssenceController.Update sets CurValue directly and returns
        // before range checks or decay; unrelated SCP-953 updates still run.
        if infinite_essence {
            self.essence = ESSENCE_MAX;
            let dt = f64::from(dt);
            if self.regen_check_at > now - dt {
                self.regen_check_at += dt;
            }
            return;
        }
        // Essence regen checks (1 s cadence) and regen/decay.
        if now >= self.regen_check_at {
            self.regen_check_at = now + REGEN_CHECK_INTERVAL;
            // `UpdateRangeCalculations`.
            let mut last_standing = true;
            let (mut armed_n, mut unarmed_n) = (0, 0);
            let det2 = p.human_detection_distance * p.human_detection_distance;
            for t in targets {
                if t.alive && t.team == 0 {
                    last_standing = false;
                }
                if t.alive && t.fpc && t.team != 0 && sqr_distance(me.position, t.position) <= det2
                {
                    if t.armed {
                        armed_n += 1;
                    } else {
                        unarmed_n += 1;
                    }
                }
            }
            if self.last_standing != last_standing {
                self.last_standing = last_standing;
                let mut w = NetworkWriter::new();
                w.write_bool(last_standing);
                out.push(self.rpc(p.essence_controller, w.into_bytes(), Recipients::All));
            }
            let settings = if self.last_standing {
                &p.alone_regen
            } else {
                &p.normal_regen
            };
            self.nearby_bonus = settings.near_unarmed_bonus * unarmed_n as f32
                + settings.near_armed_bonus * armed_n as f32;
        }
        let settings = if self.last_standing {
            &p.alone_regen
        } else {
            &p.normal_regen
        };
        if self.regen_allowed(p, now, round_elapsed) {
            let mut gain = dt * self.nearby_bonus;
            let headroom = settings.passive_cap - self.essence;
            if headroom > 0.0 {
                gain += (settings.passive_per_second * dt).min(headroom);
            }
            gain = gain.min(settings.max_per_second * dt);
            if gain > 0.0 {
                self.add_essence(gain, now);
            }
        }
        if now >= self.drain_until {
            if self.target_disguised(p) {
                if self.time_since_last_gain(now) >= f64::from(p.idle_decay_threshold) {
                    let over = self.essence - settings.passive_cap;
                    if over > 0.0 {
                        self.add_essence(-(p.idle_decay * dt).min(over), now);
                    }
                }
            } else if self.pounce_state != pounce_state::LAND_GRAPPLE
                && !self.hunting_in_progress(p)
            {
                let rate = if self.hunt_target {
                    p.hunting_decay
                } else {
                    p.revealed_decay
                };
                let mut next = self.essence - rate * dt;
                if self.last_standing {
                    next = next.max(p.last_standing_decay_cap * ESSENCE_MAX);
                }
                self.essence = next.clamp(0.0, ESSENCE_MAX);
            }
        }
    }

    /// Applies a queued/spawn disguise after the session resolved the stolen
    /// identity: state transition, stolen nickname/unit, the disguise RPC and
    /// the inventory side-effect actions for the session to run.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_disguise_resolved(
        &mut self,
        p: &Scp953Params,
        index: usize,
        request_type: u8,
        identity: Option<Identity>,
        first: bool,
        now: f64,
        out: &mut Vec<Action>,
    ) {
        if index == self.disguise && !first {
            return;
        }
        let Some(disguise) = p.disguise(index).cloned() else {
            return;
        };
        let prev = self.disguise;
        self.prev_disguise = Some(prev);
        let duration = if index == p.reveal_index {
            p.reveal_transition
        } else {
            p.disguise_transition
        };
        self.disguise = index;
        self.transition_end = if first {
            now
        } else {
            now + f64::from(duration)
        };
        self.queued = None;
        self.pending_grapple_disguise = None;
        if index == p.reveal_index {
            self.override_time_check = true;
            self.stolen_nickname = None;
            self.stolen_unit = 0;
            self.has_stolen_unit = false;
        } else if !first {
            if request_type != disguise_request::MENU_SELF
                && let Some(id) = &identity
            {
                self.stolen_nickname = Some(id.nickname.clone());
            }
            if p.unit_named_roles.contains(&disguise.target_role)
                && let Some(id) = &identity
            {
                self.stolen_unit = id.unit;
                self.has_stolen_unit = true;
            }
        }
        out.push(Action::DisguiseRpc {
            index: p.disguise_controller,
            payload: self.disguise_rpc_payload(),
        });
        if !disguise_inventory_enabled(p, &disguise) {
            out.push(Action::DropSelfInventory);
        }
        // `ServerSaveCustomDisguiseData`: the first disguise grants its target
        // role's loadout; the reveal form returns before the grant.
        if first && disguise.target_role >= 0 {
            out.push(Action::GrantLoadout(disguise.target_role));
        }
        // `Scp953PolymorphicAbility.OnDisguiseChanged`: the disguise cooldown.
        self.disguise_cooldown.trigger(p.disguise_cooldown, now);
        out.push(self.polymorphic_rpc(p, disguise_error::NONE));
    }

    /// `Scp953EssenceController.OnDamaged`.
    pub fn on_damaged(&mut self, p: &Scp953Params, damage: f32, standard: bool, now: f64) {
        if !self.target_disguised(p) {
            self.drain_until = now + DECAY_COOLDOWN_ON_DAMAGE;
        } else if standard {
            let settings = if self.last_standing {
                &p.alone_regen
            } else {
                &p.normal_regen
            };
            self.add_essence(damage * settings.damage_conversion, now);
        }
    }

    /// Records an attacker-role sighting for the expiration module and tracks the
    /// kill-assist window (slash damage dealt by this 953).
    pub fn note_slash_damage(&mut self, victim: ConnectionId, now: f64) {
        self.slash_marks.insert(victim, now);
    }

    pub fn note_damaged_by(&mut self, attacker_role: i32) {
        if self.last_damaged_role.is_none() {
            self.last_damaged_role = Some(attacker_role);
        }
    }

    pub fn note_dealt_damage(&mut self, victim_role: i32) {
        if self.last_damaged_role.is_none() {
            self.last_damaged_role = Some(victim_role);
        }
    }

    /// Kill-assist check on a victim's death: returns the grants when due.
    pub fn kill_assist(
        &mut self,
        p: &Scp953Params,
        victim: ConnectionId,
        victim_hexed: bool,
        now: f64,
    ) -> Option<(f32, f32)> {
        let at = self.slash_marks.get(&victim).copied()?;
        if now - at > ASSIST_DURATION {
            self.slash_marks.remove(&victim);
            return None;
        }
        if victim_hexed {
            Some((p.hexed_kill_essence_gain, p.hexed_kill_hume_gain))
        } else {
            None
        }
    }

    /// Movement speed multiplier product and limit (`Scp953MovementModule.Update`).
    pub fn speed_modifiers(&self, p: &Scp953Params, now: f64) -> (f32, f32) {
        let mut mul = 1.0f32;
        let mut limit = f32::MAX;
        if self.hunting_fully(p) {
            mul *= p.hunt_speed_multiplier;
        }
        if !self.pounce_recovery.is_ready(now) {
            mul *= p.pounce_recovery_speed_multiplier;
        } else if self.pounce_state == pounce_state::CHARGING {
            mul *=
                1.0 + (p.pounce_charging_speed_multiplier - 1.0) * self.pounce_charge_normalized(p);
        }
        if now < self.boost_until {
            mul *= p.grapple_speed_multiplier;
        }
        // `Scp106Disguise.GetSpeedModifierForInstance`: Lerp(1, multiplier, slowdown).
        if self.disguised_as_106(p, now)
            && let Some(m) = p
                .disguises
                .get(self.disguise)
                .and_then(|d| d.slowdown_speed_multiplier)
        {
            mul *= 1.0 + (m - 1.0) * self.cur_slowdown;
        }
        if now < self.transition_end {
            limit = limit.min(p.disguise_speed_limit);
        }
        if self.bewitch_held
            && self.fully_disguised(p, now)
            && self.bewitch_cooldown.is_ready(now)
            && self.essence >= p.bewitch_essence_requirement
        {
            limit = limit.min(p.bewitch_speed_limit);
        }
        (mul, limit)
    }

    pub fn pounce_held_time_value(&self) -> f32 {
        self.pounce_held_time
    }

    pub fn is_pouncing(&self) -> bool {
        self.pounce_state == pounce_state::TRIGGERED
    }

    pub fn grapple_victim(&self) -> Option<ConnectionId> {
        self.grapple.as_ref().map(|g| g.victim)
    }
}

/// `RoleTypeId.GetTeam` for the human/SCP families the disguises cover.
fn team_of_role(role: i32) -> i32 {
    match role {
        1 | 6 | 14 => 3,
        4 | 11 | 12 | 13 | 15 => 1,
        8 | 18 | 19 | 20 => 2,
        0 | 3 | 5 | 7 | 9 | 10 | 16 | 23 | 30 => 0,
        _ => -1,
    }
}

/// `Scp953DisguiseBase.InventoryEnabled`: the target role is an inventory role
/// (humans, and the zombie whose module carries an inventory).
pub(crate) fn disguise_inventory_enabled(_p: &Scp953Params, disguise: &DisguiseData) -> bool {
    !disguise.is_reveal()
        && (crate::roles::is_human(disguise.target_role as i8)
            || disguise.target_role == i32::from(role::SCP_049_2))
}

fn curve_eval(curve: &AnimationCurveData, t: f32) -> f32 {
    sl_mapgen::curve::AnimationCurve::new(curve).map_or(t, |c| c.evaluate(t))
}

/// `FpcExtensionMethods.GetDot` (same helper as SCP-939's claw).
fn get_dot(camera: &Camera, target: Vec3, radius: f32, height: f32) -> f32 {
    let mut local = camera.inverse_transform_point(target);
    local[0] = crate::geometry::move_towards(local[0], 0.0, radius * 0.5);
    local[1] = crate::geometry::move_towards(local[1], 0.0, height * 0.5);
    normalized(local)[2]
}

/// Fixture-free SCP-953 parameters for session tests that do not need extracted game data.
#[cfg(test)]
pub(crate) fn test_params() -> Scp953Params {
    tests::params()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scp939::Context;

    fn curve(keys: Vec<(f32, f32)>) -> AnimationCurveData {
        AnimationCurveData {
            keys: keys
                .into_iter()
                .map(|(time, value)| sl_mapgen::data::KeyframeData {
                    time,
                    value,
                    in_slope: 0.0,
                    out_slope: 0.0,
                    weighted_mode: 0,
                    in_weight: 0.0,
                    out_weight: 0.0,
                })
                .collect(),
            pre_infinity: 2,
            post_infinity: 2,
        }
    }

    fn disguise(name: &str, role: i32, cost: f32) -> DisguiseData {
        DisguiseData {
            script: name.to_string(),
            name: name.to_string(),
            target_role: role,
            essence_cost: cost,
            min_essence_requirement: 0.0,
            is_default_option: false,
            unlockable: false,
            movement_package: None,
            slowdown_speed_multiplier: None,
        }
    }

    pub(super) fn params() -> Scp953Params {
        Scp953Params {
            slash: 1,
            fox_hunt: 2,
            bewitch: 3,
            pounce: 4,
            grapple: 5,
            voice_index: None,
            polymorphic: 7,
            disguise_controller: 10,
            essence_controller: 9,
            registry: 11,
            grapple_extra_decision_time: 0.0,
            disguises: vec![
                disguise("ClassD", 1, 5.0),
                DisguiseData {
                    script: "PlayerRoles.PlayableScps.Scp953.Disguises.Scp953RevealForm".into(),
                    name: "Reveal".into(),
                    target_role: -1,
                    essence_cost: 0.0,
                    min_essence_requirement: 50.0,
                    is_default_option: false,
                    unlockable: false,
                    movement_package: None,
                    slowdown_speed_multiplier: None,
                },
            ],
            reveal_index: 1,
            detection_radius: 1.0,
            detection_offset: 0.8,
            base_damage: 30.0,
            hexed_damage: 40.0,
            essence_gain_per_hit: 5.0,
            zombie_detection_radius: 0.7,
            zombie_detection_offset: 0.5,
            hunt_on_duration: 1.0,
            hunt_off_duration: 0.5,
            hunt_speed_multiplier: 1.3,
            bewitch_press_time: 2.0,
            bewitch_cooldown: 20.0,
            bewitch_range: 7.5,
            bewitch_essence_requirement: 75.0,
            bewitch_essence_cost: 25.0,
            bewitch_flashed: 0.7,
            bewitch_concussed: 4.0,
            bewitch_hexed: 23.0,
            bewitch_speed_limit: 4.2,
            pounce_charge_duration: 1.5,
            pounce_charging_speed_multiplier: 0.7,
            pounce_recovery_speed_multiplier: 0.3,
            pounce_recovery_time: 0.8,
            pounce_jump_over_pitch: curve(vec![(-13.0, 4.5), (13.0, 4.5)]),
            pounce_forward_over_pitch: curve(vec![(-13.0, 15.0), (13.0, 15.0)]),
            grapple_overall_tolerance: 0.8,
            grapple_bottom_tolerance: 1.7,
            grapple_speed_multiplier: 1.175,
            disguise_cooldown: 1.0,
            disguise_transition: 2.0,
            reveal_transition: 0.8,
            disguise_speed_limit: 4.2,
            regen_activate_countdown: 90.0,
            normal_regen: RegenSettings {
                passive_cap: 50.0,
                passive_per_second: 1.0,
                near_armed_bonus: 1.0,
                near_unarmed_bonus: 0.5,
                max_per_second: 2.0,
                damage_conversion: 0.25,
            },
            alone_regen: RegenSettings {
                passive_cap: 100.0,
                passive_per_second: 5.0,
                near_armed_bonus: 2.0,
                near_unarmed_bonus: 1.0,
                max_per_second: 10.0,
                damage_conversion: 0.25,
            },
            revealed_decay: 3.0,
            hunting_decay: 5.0,
            idle_decay: 1.0,
            idle_decay_threshold: 25.0,
            last_standing_decay_cap: 0.1,
            human_detection_distance: 7.5,
            hexed_kill_essence_gain: 15.0,
            hexed_kill_hume_gain: 150.0,
            disguised_damage_scale: 0.75,
            round_start_disguised_damage_scale: 0.5,
            unit_named_roles: vec![4, 11, 12, 13, 18, 19, 20],
        }
    }

    #[test]
    fn pb2_shoot_launches_once_and_landing_starts_recovery() {
        let p = params();
        let mut s = Scp953::spawn(0.0, p.reveal_index);
        let mut out = Vec::new();
        let mut v = crate::motor::Vertical::default();
        s.pounce_held = true;
        s.update(
            &p,
            &ctx(3.0),
            &me(),
            &[],
            0.0,
            p.pounce_charge_duration,
            &mut out,
        );
        s.pounce_requested = true;
        assert_eq!(s.try_trigger_pounce(&p, &mut v, 0.0, 3.0, &mut out), None);
        v.grounded = true;
        assert_eq!(
            s.try_trigger_pounce(&p, &mut v, 0.0, 3.0, &mut out),
            Some(4.5)
        );
        assert!(v.wants_jump);
        assert_eq!(s.try_trigger_pounce(&p, &mut v, 0.0, 3.0, &mut out), None);
        s.pounce_held = false;
        s.update(&p, &ctx(3.1), &me(), &[], 0.0, 0.1, &mut out);
        assert!(s.is_pouncing());
        let mut actor = me();
        actor.grounded = false;
        s.update(&p, &ctx(3.2), &actor, &[], 0.0, 0.1, &mut out);
        s.update(&p, &ctx(3.3), &me(), &[], 0.0, 0.1, &mut out);
        assert_eq!(s.pounce_state, pounce_state::NONE);
        assert!(!s.pounce_recovery.is_ready(3.4));
        assert!(s.pounce_recovery.is_ready(4.2));
    }

    #[test]
    fn pounce_recovery_clears_charge_after_both_landing_outcomes() {
        let p = params();
        for land in [pounce_state::LAND_MISS, pounce_state::LAND_HIT_REGULAR] {
            let mut s = Scp953::spawn(0.0, p.reveal_index);
            s.init_unlocks(&p);
            s.pounce_state = land;
            s.pounce_held = true;
            s.pounce_held_time = p.pounce_charge_duration;
            let mut out = Vec::new();
            s.update(&p, &ctx(2.0), &me(), &[], 0.0, 0.1, &mut out);
            assert_eq!(s.pounce_state, pounce_state::NONE);
            assert!(!s.pounce_held);
            assert_eq!(s.pounce_held_time_value(), 0.0);
            let recovery_end = s.pounce_recovery.next_use;
            assert!(!s.pounce_recovery.is_ready(2.2));
            s.pounce_held = true;
            s.update(&p, &ctx(2.2), &me(), &[], 0.0, 0.2, &mut out);
            assert_eq!(s.pounce_state, pounce_state::NONE);
            assert!(!s.pounce_held);
            assert_eq!(s.pounce_held_time_value(), 0.0);
            s.update(&p, &ctx(recovery_end), &me(), &[], 0.0, 0.1, &mut out);
            assert_eq!(s.pounce_state, pounce_state::NONE);
            assert_eq!(s.pounce_held_time_value(), 0.0);
            s.pounce_held = true;
            s.update(
                &p,
                &ctx(recovery_end + 0.25),
                &me(),
                &[],
                0.0,
                0.25,
                &mut out,
            );
            assert_eq!(s.pounce_state, pounce_state::CHARGING);
            assert_eq!(s.pounce_held_time_value(), 0.25);
            assert!(!s.pounce_trigger_ready(&p, recovery_end + 0.25));
        }
    }

    fn me() -> Me {
        Me {
            conn: 1,
            player_id: 1,
            position: [0.0, 0.0, 0.0],
            camera: Camera {
                position: [0.0, 0.628, 0.0],
                yaw: 0.0,
                pitch: 0.0,
            },
            grounded: true,
            yaw: 0.0,
            recent: crate::geometry::Bounds::point([0.0, 0.0, 0.0]),
            health: 2500.0,
            hume_shield: 800.0,
            max_health: 2500.0,
        }
    }

    static W: std::sync::LazyLock<crate::waypoints::Waypoints> =
        std::sync::LazyLock::new(crate::waypoints::Waypoints::default);

    fn ctx(now: f64) -> Context<'static> {
        Context {
            waypoints: &W,
            collisions: None,
            now,
            simulation_now: now,
        }
    }

    #[test]
    fn pb2_scp953_authored_ordinary_transition_lifecycle() {
        use sha2::{Digest, Sha256};

        let root = std::path::PathBuf::from(
            std::env::var_os("SLRUSTED_PB2_SESSION_DATA_ROOT")
                .expect("explicit local PB2 session fixture root required"),
        );
        let verify = |relative: &str, digest: &str| {
            let bytes = std::fs::read(root.join(relative)).expect("PB2 session fixture file");
            assert_eq!(
                format!("{:x}", Sha256::digest(&bytes)),
                digest,
                "{relative}"
            );
            bytes
        };
        let _ = verify(
            "local-receipt.json",
            "4ff277bf5c8e1d8acb42b09d1363c88ef6f3090b77d3a98a226eab9959875a2d",
        );
        let roles = verify(
            "world/roles.json",
            "99c56d6cecf7a888056937663ba627be7a42fbdc40ef0fb7159166ff64ffeb3c",
        );
        let disguises = verify(
            "world/disguises.json",
            "d473f74cae94f82a0cbb4f13e2c5e948cafe4609eac9433316c7e6f2671ecace",
        );
        let roles: Vec<HumanRoleData> = serde_json::from_slice(&roles).unwrap();
        let disguises: serde_json::Value = serde_json::from_slice(&disguises).unwrap();
        let disguises = serde_json::from_value(disguises["disguises"].clone()).unwrap();
        let params = Scp953Params::from_roles(&roles, disguises).expect("PB2 SCP953 params");
        assert_eq!(params.hunt_on_duration, 1.0);
        assert_eq!(params.hunt_off_duration, 0.5);
        assert_eq!(params.hunt_speed_multiplier, 1.3077);
        assert_eq!(params.disguise_transition, 2.0);
        assert_eq!(params.disguise_cooldown, 5.0);
        assert_eq!(params.reveal_transition, 0.8);
        assert_eq!(params.disguise_speed_limit, 4.2);

        let mut state = Scp953::spawn(2.0, params.reveal_index);
        state.init_unlocks(&params);
        state.essence = ESSENCE_MAX;
        let actor = me();
        let mut actions = Vec::new();
        assert!(state.hunting_fully_false(&params));
        state.on_fox_hunt(&params, 2.0, &mut actions);
        assert!(state.hunt_target);
        state.update(&params, &ctx(2.25), &actor, &[], 2.25, 0.25, &mut actions);
        assert!(!state.hunting_fully(&params));
        assert_eq!(state.speed_modifiers(&params, 2.25).0, 1.0);
        state.update(&params, &ctx(3.0), &actor, &[], 3.0, 0.75, &mut actions);
        assert!(state.hunting_fully(&params));
        assert_eq!(
            state.speed_modifiers(&params, 3.0).0,
            params.hunt_speed_multiplier
        );
        state.update(&params, &ctx(3.25), &actor, &[], 3.25, 0.25, &mut actions);
        assert!(state.hunting_fully(&params));
        state.on_fox_hunt(&params, 3.25, &mut actions);
        assert!(!state.hunt_target);
        state.update(&params, &ctx(3.5), &actor, &[], 3.5, 0.25, &mut actions);
        assert!(!state.hunting_fully_false(&params));
        assert_eq!(state.speed_modifiers(&params, 3.5).0, 1.0);
        state.update(&params, &ctx(3.75), &actor, &[], 3.75, 0.25, &mut actions);
        assert!(state.hunting_fully_false(&params));
        assert!(!state.hunt_cooldown.is_ready(3.75));
        assert_eq!(state.speed_modifiers(&params, 3.75).0, 1.0);

        let mut state = Scp953::spawn(10.0, params.reveal_index);
        state.init_unlocks(&params);
        state.essence = ESSENCE_MAX;
        let index = params
            .disguise_of_role(i32::from(role::CLASS_D))
            .expect("authored Class-D disguise");
        assert!(params.default_disguises().contains(&index));
        assert!(!params.disguise(index).unwrap().unlockable);
        state.apply_disguise_resolved(
            &params,
            index,
            disguise_request::NORMAL,
            None,
            false,
            10.0,
            &mut actions,
        );
        assert!(state.target_disguised(&params));
        assert!(!state.fully_disguised(&params, 11.99));
        assert_eq!(
            state.speed_modifiers(&params, 11.99).1,
            params.disguise_speed_limit
        );
        assert!(state.fully_disguised(&params, 12.0));
        assert_eq!(state.speed_modifiers(&params, 12.0).1, f32::MAX);
        let reveal_start = state.disguise_cooldown.next_use.max(13.0);
        assert!(state.disguise_cooldown.is_ready(reveal_start));
        state.apply_disguise_resolved(
            &params,
            params.reveal_index,
            disguise_request::NORMAL,
            None,
            false,
            reveal_start,
            &mut actions,
        );
        let reveal_end = reveal_start + f64::from(params.reveal_transition);
        assert!(!state.target_disguised(&params));
        assert!(!state.fully_revealed(&params, reveal_end - 0.01));
        assert_eq!(
            state.speed_modifiers(&params, reveal_end - 0.01).1,
            params.disguise_speed_limit
        );
        assert!(state.fully_revealed(&params, reveal_end));
        assert_eq!(state.speed_modifiers(&params, reveal_end).1, f32::MAX);
    }

    #[test]
    #[ignore = "requires explicitly pinned private PB2 role and disguise assets"]
    fn pb2_scp953_authored_ordinary_pounce_outcomes() {
        use sha2::{Digest, Sha256};

        let read = |key: &str, digest: &str| {
            let path = std::env::var_os(key).expect("explicit PB2 fixture path required");
            let bytes = std::fs::read(path).expect("PB2 fixture file");
            assert_eq!(format!("{:x}", Sha256::digest(&bytes)), digest);
            bytes
        };
        let roles = read(
            "SLRUSTED_PB2_ROLES_FIXTURE",
            "99c56d6cecf7a888056937663ba627be7a42fbdc40ef0fb7159166ff64ffeb3c",
        );
        let disguises = read(
            "SLRUSTED_PB2_DISGUISES_FIXTURE",
            "a41c1090c3855d0aa4499628a9ecc2ae96e1ba99fa428ed6e114c8ed5fab7d05",
        );
        let roles: Vec<HumanRoleData> = serde_json::from_slice(&roles).unwrap();
        let disguises: serde_json::Value = serde_json::from_slice(&disguises).unwrap();
        let disguises = serde_json::from_value(disguises["disguises"].clone()).unwrap();
        let params = Scp953Params::from_roles(&roles, disguises).expect("PB2 SCP953 params");
        assert_eq!(params.disguises.len(), 16);
        assert!(params.disguises[params.reveal_index].is_reveal());
        assert_eq!(params.base_damage, 30.0);
        assert_eq!(params.hexed_damage, 40.0);
        assert!((params.pounce_charge_duration - 1.5).abs() < 1e-6);
        assert!((params.pounce_recovery_time - 0.8).abs() < 1e-6);
        assert!((params.pounce_recovery_speed_multiplier - 0.3).abs() < 1e-6);

        let target_position = [0.0, 0.0, 0.5];
        let mut target = Target953 {
            conn: 2,
            player_id: 2,
            team: i32::from(crate::roles::team::CLASS_D),
            fpc: true,
            alive: true,
            position: target_position,
            yaw: 0.0,
            radius: 0.3,
            height: 1.8,
            hitbox_hit: true,
            recent: crate::geometry::Bounds::point(target_position),
            hexed: false,
            armed: false,
        };
        for (wants_grapple, hexed, expect_grapple) in [
            (false, false, false),
            (false, true, false),
            (true, false, false),
            (true, true, true),
        ] {
            target.hexed = hexed;
            let mut state = Scp953::spawn(0.0, params.reveal_index);
            let mut actions = Vec::new();
            state.pounce_state = pounce_state::TRIGGERED;
            let grappled = state.process_pounce_hit(
                &params,
                &ctx(1.0),
                &me(),
                &target,
                wants_grapple,
                1,
                &mut actions,
            );
            assert_eq!(grappled, expect_grapple);
            assert_eq!(state.grapple.is_some(), expect_grapple);
            if expect_grapple {
                assert_eq!(state.pounce_state, pounce_state::LAND_GRAPPLE);
                assert_eq!(
                    actions
                        .iter()
                        .filter(|action| matches!(action, Action::GrappleInit { victim: 2 }))
                        .count(),
                    1
                );
                assert!(!actions.iter().any(|action| matches!(
                    action,
                    Action::Damage { .. } | Action::HumeGain(_) | Action::Hitmarker(_)
                )));
                assert_eq!(state.essence, 0.0);
            } else {
                assert_eq!(state.pounce_state, pounce_state::LAND_HIT_REGULAR);
                assert_eq!(
                    actions
                        .iter()
                        .filter(|action| matches!(action, Action::Damage { .. }))
                        .count(),
                    1
                );
                assert!(actions.iter().any(|action| matches!(action, Action::Damage { target: 2, damage, damage_type: scp953_damage::POUNCE, zombie: false, .. } if *damage == 60.0)));
                assert_eq!(
                    actions
                        .iter()
                        .filter(|action| matches!(action, Action::HumeGain(_)))
                        .count(),
                    1
                );
                assert!(
                    actions.iter().any(
                        |action| matches!(action, Action::HumeGain(amount) if *amount == 250.0)
                    )
                );
                assert_eq!(
                    actions
                        .iter()
                        .filter(|action| matches!(action, Action::Hitmarker(_)))
                        .count(),
                    1
                );
                assert!(
                    actions
                        .iter()
                        .any(|action| matches!(action, Action::Hitmarker(size) if *size == 1.0))
                );
                assert!(
                    !actions
                        .iter()
                        .any(|action| matches!(action, Action::GrappleInit { .. }))
                );
                assert_eq!(state.essence, 0.0);
                // The session calls this hook only after a confirmed regular pounce kill.
                state.on_pounce_kill(2.0);
                assert_eq!(state.essence, 25.0);
            }
        }
    }

    #[test]
    fn pb1_infinite_essence_overrides_only_the_essence_controller() {
        let p = params();
        let mut s = Scp953::spawn(0.0, p.reveal_index);
        s.init_unlocks(&p);
        s.essence = 50.0;
        s.last_gain_at = Some(0.0);
        s.regen_check_at = 0.75;
        s.hunt_progress = 0.0;
        let mut out = Vec::new();

        s.update_with_essence_override(&p, &ctx(0.5), &me(), &[], 0.0, 0.5, true, &mut out);
        assert_eq!(s.essence, ESSENCE_MAX);
        assert_eq!(
            s.last_gain_at,
            Some(0.0),
            "does not count as a natural gain"
        );
        assert_eq!(
            s.regen_check_at, 1.25,
            "remaining range check time is paused"
        );
        assert_eq!(s.hunt_progress, 0.5, "unrelated abilities still advance");
        s.essence = 14.0;
        s.update_with_essence_override(&p, &ctx(1.0), &me(), &[], 0.0, 0.5, true, &mut out);
        assert_eq!(s.essence, ESSENCE_MAX);

        s.update(&p, &ctx(2.0), &me(), &[], 0.0, 1.0, &mut out);
        assert_eq!(s.essence, ESSENCE_MAX - p.revealed_decay);
    }

    #[test]
    fn essence_decays_while_revealed_and_regens_while_disguised() {
        let p = params();
        let mut s = Scp953::spawn(0.0, p.reveal_index);
        s.init_unlocks(&p);
        s.essence = 50.0;
        let mut out = Vec::new();
        s.update(&p, &ctx(1.0), &me(), &[], 100.0, 1.0, &mut out);
        assert!(
            (s.essence - 47.0).abs() < 1e-4,
            "revealed decay: {}",
            s.essence
        );
        // Disguised past the regen countdown: passive regen to the cap. A second
        // alive SCP keeps the normal (not alone) regeneration settings in play.
        s.disguise = 0;
        s.transition_end = 0.0;
        let scp = Target953 {
            conn: 9,
            player_id: 9,
            team: 0,
            fpc: true,
            alive: true,
            position: [30.0, 0.0, 0.0],
            yaw: 0.0,
            radius: 0.36,
            height: 1.8,
            hitbox_hit: false,
            recent: crate::geometry::Bounds::point([30.0, 0.0, 0.0]),
            hexed: false,
            armed: false,
        };
        s.update(&p, &ctx(2.0), &me(), &[scp], 100.0, 1.0, &mut out);
        assert!(
            (s.essence - 48.0).abs() < 1e-4,
            "passive regen: {}",
            s.essence
        );
    }

    #[test]
    fn fox_hunt_transition_accumulates_frame_deltas_at_authored_precision() {
        let p = params();
        let mut s = Scp953::spawn(0.0, p.reveal_index);
        s.init_unlocks(&p);
        s.essence = ESSENCE_MAX;
        let mut out = Vec::new();
        let dt = 1.0_f32 / 60.0;
        let mut now = 2.0;
        s.set_hunt_target(&p, true, now, &mut out);
        for _ in 0..60 {
            now += f64::from(dt);
            s.update(&p, &ctx(now), &me(), &[], 0.0, dt, &mut out);
            assert!(!s.hunting_fully(&p));
            assert_eq!(s.speed_modifiers(&p, now).0, 1.0);
        }
        now += f64::from(dt);
        s.update(&p, &ctx(now), &me(), &[], 0.0, dt, &mut out);
        assert!(s.hunting_fully(&p));
        assert_eq!(s.speed_modifiers(&p, now).0, p.hunt_speed_multiplier);

        s.set_hunt_target(&p, false, now, &mut out);
        for _ in 0..29 {
            now += f64::from(dt);
            s.update(&p, &ctx(now), &me(), &[], 0.0, dt, &mut out);
            assert!(!s.hunting_fully_false(&p));
        }
        now += f64::from(dt);
        s.update(&p, &ctx(now), &me(), &[], 0.0, dt, &mut out);
        assert!(s.hunting_fully_false(&p));
    }

    #[test]
    fn fox_hunt_hexes_on_transition_end() {
        let p = params();
        let mut s = Scp953::spawn(0.0, p.reveal_index);
        s.init_unlocks(&p);
        let mut out = Vec::new();
        s.on_fox_hunt(&p, 2.0, &mut out);
        assert!(s.hunt_target);
        let targets = vec![Target953 {
            conn: 2,
            player_id: 2,
            team: 4,
            fpc: true,
            alive: true,
            position: [3.0, 0.0, 0.0],
            yaw: 0.0,
            radius: 0.36,
            height: 1.8,
            hitbox_hit: false,
            recent: crate::geometry::Bounds::point([3.0, 0.0, 0.0]),
            hexed: false,
            armed: false,
        }];
        s.update(&p, &ctx(2.5), &me(), &targets, 0.0, 0.5, &mut out);
        assert!(out.iter().all(|a| !matches!(
            a,
            Action::EnableEffect {
                effect: Effect::Hexed,
                ..
            }
        )));
        s.update(&p, &ctx(3.0), &me(), &targets, 0.0, 0.5, &mut out);
        assert!(out.iter().any(|a| matches!(
            a,
            Action::EnableEffect {
                effect: Effect::Hexed,
                duration,
                ..
            } if *duration == 12.0
        )));
    }

    #[test]
    fn accepted_pounce_consumes_reserved_serial_but_rejected_hit_does_not() {
        let p = params();
        let owner = me();
        let mut victim = Target953 {
            conn: 2,
            player_id: 2,
            team: 4,
            fpc: true,
            alive: true,
            position: owner.position,
            yaw: 0.0,
            radius: 0.36,
            height: 1.8,
            hitbox_hit: true,
            recent: crate::geometry::Bounds::point(owner.position),
            hexed: true,
            armed: false,
        };
        let valid = victim.clone();
        victim.position[0] += p.grapple_overall_tolerance + 1.0;
        victim.recent = crate::geometry::Bounds::point(victim.position);
        for wants_grapple in [true, false] {
            let mut s = Scp953::spawn(0.0, p.reveal_index);
            s.pounce_state = pounce_state::TRIGGERED;
            s.next_serial = Some(7);
            let mut out = Vec::new();
            // Rejection in the shared path used by server-side overlap detection.
            assert!(!s.process_pounce_hit(
                &p,
                &ctx(0.0),
                &owner,
                &victim,
                wants_grapple,
                7,
                &mut out
            ));
            assert!(out.is_empty());
            assert_eq!(s.pounce_state, pounce_state::TRIGGERED);
            assert_eq!(s.next_serial, Some(7));
            // Exercise the existing command handler and codec for the accepted hit.
            let mut claim = NetworkWriter::new();
            RelativePosition::NONE.write(&mut claim);
            crate::fpc::write_player_id(&mut claim, valid.player_id);
            RelativePosition::NONE.write(&mut claim);
            let data = claim.into_bytes();
            let mut reader = NetworkReader::new(&data);
            assert_eq!(
                s.on_grapple_hit_cmd(
                    &p,
                    &ctx(0.1),
                    &mut reader,
                    &owner,
                    std::slice::from_ref(&valid),
                    wants_grapple,
                    false,
                    &mut out
                )
                .unwrap(),
                wants_grapple
            );
            assert_eq!(reader.remaining(), 0);
            assert_eq!(s.next_serial, None);
            if wants_grapple {
                assert_eq!(s.pounce_state, pounce_state::LAND_GRAPPLE);
                assert_eq!(s.grapple.as_ref().map(|g| g.serial), Some(7));
                assert!(
                    out.iter()
                        .any(|a| matches!(a, Action::GrappleInit { victim: 2 }))
                );
            } else {
                assert_eq!(s.pounce_state, pounce_state::LAND_HIT_REGULAR);
                assert!(s.grapple.is_none());
                assert!(
                    out.iter()
                        .any(|a| matches!(a, Action::Damage { target: 2, .. }))
                );
            }
        }
    }

    #[test]
    fn grapple_wire_duration_and_owner_timeout_share_the_stock_offset() {
        let owner = me();
        let victim = Target953 {
            conn: 2,
            player_id: 2,
            team: 4,
            fpc: true,
            alive: true,
            position: owner.position,
            yaw: 0.0,
            radius: 0.36,
            height: 1.8,
            hitbox_hit: false,
            recent: crate::geometry::Bounds::point(owner.position),
            hexed: true,
            armed: false,
        };
        for (extra, client_duration, deadline) in
            [(0.0, 6.0, 6.5), (2.25, 8.25, 8.75), (-2.25, 3.75, 4.25)]
        {
            let mut p = params();
            p.grapple_extra_decision_time = extra;
            let mut s = Scp953::spawn(0.0, p.reveal_index);
            s.init_unlocks(&p);
            s.pounce_state = pounce_state::TRIGGERED;
            let mut out = Vec::new();
            assert!(s.process_pounce_hit(&p, &ctx(0.0), &owner, &victim, true, 7, &mut out));
            let (payload, recipients) = out
                .iter()
                .find_map(|action| match action {
                    Action::Rpc { index, payload, to } if *index == p.grapple => {
                        Some((payload, to))
                    }
                    _ => None,
                })
                .expect("grapple init must send the decision timer to its owner");
            assert!(matches!(recipients, Recipients::Only(peers) if peers == &[owner.conn]));
            let mut reader = NetworkReader::new(payload);
            assert_eq!(reader.read_u8().unwrap(), grapple_request::HIT_GRAPPLE);
            assert_eq!(reader.read_u16().unwrap(), 7);
            assert_eq!(reader.read_f32().unwrap(), client_duration);

            let just_before = deadline - 0.125;
            out.clear();
            s.update(
                &p,
                &ctx(f64::from(just_before)),
                &owner,
                &[],
                120.0,
                just_before,
                &mut out,
            );
            assert_eq!(
                s.grapple.as_ref().unwrap().decision,
                grapple_decision::NOT_DECIDED
            );
            s.update(
                &p,
                &ctx(f64::from(deadline)),
                &owner,
                &[],
                120.0,
                0.125,
                &mut out,
            );
            assert_eq!(s.grapple.as_ref().unwrap().decision, grapple_decision::KILL);
            assert_eq!(
                out.iter()
                    .filter(|action| matches!(action, Action::Rpc { index, payload, .. }
                        if *index == p.grapple
                        && payload == &[grapple_request::DECISION_MADE, grapple_decision::KILL]))
                    .count(),
                1
            );
        }
    }

    #[test]
    fn grapple_decision_applies_kill_after_delay() {
        let p = params();
        let mut s = Scp953::spawn(0.0, p.reveal_index);
        s.init_unlocks(&p);
        s.pounce_state = pounce_state::LAND_GRAPPLE;
        s.grapple = Some(GrappleState {
            victim: 2,
            serial: 7,
            decision: grapple_decision::NOT_DECIDED,
            elapsed: 0.0,
            apply_delay: 0.0,
            dropped: Vec::new(),
            victim_role: 1,
            victim_team: 4,
            victim_nickname: String::new(),
            victim_unit: 0,
            fate_sent: fate::DRAGGED_ALIVE,
            ragdoll_serial: 0,
        });
        let mut out = Vec::new();
        s.server_process_decision(&p, grapple_decision::KILL, 1.0, &mut out);
        assert!((s.essence - 40.0).abs() < 1e-4);
        assert!(
            out.iter()
                .any(|a| matches!(a, Action::HumeGain(v) if *v == 400.0))
        );
        s.update(&p, &ctx(2.0), &me(), &[], 0.0, 1.4, &mut out);
        assert!(s.grapple.is_some(), "still applying");
        s.update(&p, &ctx(2.6), &me(), &[], 0.0, 0.2, &mut out);
        // The session consumes the grapple only after the actual ragdoll is available.
        let damage = out.iter().position(|a| matches!(
            a, Action::Damage { target: 2, damage_type, .. } if *damage_type == scp953_damage::GRAPPLED
        )).unwrap();
        let fate = out
            .iter()
            .position(|a| {
                matches!(
                    a,
                    Action::FateChanged {
                        serial: 7,
                        fate: fate::ABANDONED,
                        victim: 2
                    }
                )
            })
            .unwrap();
        assert!(damage < fate);
    }

    #[test]
    fn grapple_disguise_decision_uses_last_same_team_then_random_role_disguise() {
        // `Scp953DisguiseController.ApplyDisguise(in Footprint)`: exact role first,
        // then the last same-team role disguise in registry order, then
        // `GetRandomDisguiseRole(respectUnlocks: false)` over every role disguise.
        let mut p = params();
        let mut military = disguise(
            "PlayerRoles.PlayableScps.Scp953.Disguises.Scp953MilitaryDisguise",
            13,
            5.0,
        );
        military.unlockable = true;
        p.disguises = vec![
            military,
            disguise(
                "PlayerRoles.PlayableScps.Scp953.Disguises.Scp953RoleDisguise",
                15,
                5.0,
            ),
            disguise(
                "PlayerRoles.PlayableScps.Scp953.Disguises.Scp953MilitaryDisguise",
                11,
                5.0,
            ),
            disguise(
                "PlayerRoles.PlayableScps.Scp953.Disguises.Scp953RevealForm",
                -1,
                0.0,
            ),
        ];
        p.reveal_index = 3;
        let grappled = |p: &Scp953Params, victim_role: i32| {
            let mut s = Scp953::spawn(0.0, p.reveal_index);
            s.init_unlocks(p);
            s.pounce_state = pounce_state::LAND_GRAPPLE;
            s.grapple = Some(GrappleState {
                victim: 2,
                serial: 7,
                decision: grapple_decision::NOT_DECIDED,
                elapsed: 0.0,
                apply_delay: 0.0,
                dropped: Vec::new(),
                victim_role,
                victim_team: team_of_role(victim_role),
                victim_nickname: String::new(),
                victim_unit: 0,
                fate_sent: fate::DRAGGED_ALIVE,
                ragdoll_serial: 0,
            });
            let mut out = Vec::new();
            s.server_process_decision(p, grapple_decision::DISGUISE, 1.0, &mut out);
            s
        };
        // NTF Specialist (4) has no exact disguise; all three military/guard
        // disguises share its team, so the last in registry order (11) wins.
        let s = grappled(&p, 4);
        assert_eq!(s.queued.map(|(i, _)| i), Some(2), "last same-team disguise");
        // Class-D (1): no exact and no same-team disguise in the pool, so the
        // choice is random over every role disguise, unlockable ones included.
        let pool = p.role_disguises();
        assert_eq!(pool, vec![0, 1, 2, 3]);
        let mut chosen = std::collections::HashSet::new();
        for _ in 0..40 {
            let s = grappled(&p, 1);
            let index = s.queued.expect("a disguise is queued").0;
            assert!(
                pool.contains(&index),
                "fallback outside the role pool: {index}"
            );
            chosen.insert(index);
        }
        assert!(
            chosen.len() > 1,
            "fallback disguise must be random, got {chosen:?}"
        );
    }

    #[test]
    fn disguise_change_checks_essence_and_cooldown() {
        let p = params();
        let mut s = Scp953::spawn(0.0, p.reveal_index);
        s.init_unlocks(&p);
        assert_eq!(
            s.can_change_disguise(&p, 0, 0.0, true),
            Err(disguise_error::NOT_ENOUGH_ESSENCE)
        );
        s.essence = 10.0;
        assert!(s.can_change_disguise(&p, 0, 2.0, true).is_ok());
        assert_eq!(disguise_error::ALREADY_ACTIVE, 5);
    }

    #[test]
    fn pb1_scp953_disguise_model_updates_only_after_a_change() {
        let p = params();
        let mut state = Scp953::spawn(0.0, 0);
        let mut events = Vec::new();
        state.apply_disguise_resolved(
            &p,
            0,
            disguise_request::NORMAL,
            None,
            true,
            0.0,
            &mut events,
        );
        assert_eq!(
            events[0],
            Action::DisguiseRpc {
                index: p.disguise_controller,
                payload: state.disguise_rpc_payload(),
            }
        );
        events.clear();
        state.apply_disguise_resolved(
            &p,
            0,
            disguise_request::NORMAL,
            None,
            false,
            1.0,
            &mut events,
        );
        assert!(events.is_empty());
        state.apply_disguise_resolved(
            &p,
            p.reveal_index,
            disguise_request::NORMAL,
            None,
            false,
            2.0,
            &mut events,
        );
        assert_eq!(
            events[0],
            Action::DisguiseRpc {
                index: p.disguise_controller,
                payload: state.disguise_rpc_payload(),
            }
        );
        // The native model swap arms its visual immediately, before the blend completes.
        assert!(!state.fully_revealed(&p, 2.0));
    }

    #[test]
    fn disguise_as_106_gates_on_the_transition_and_eases_the_slowdown() {
        // `Scp106Disguise`: only a fully disguised 953 is SCP-106 for colliders,
        // and its speed multiplier lerps toward the detected slowdown at 5.5/s.
        let mut p = params();
        let mut d106 = disguise("Scp106", i32::from(crate::roles::role::SCP_106), 0.0);
        d106.slowdown_speed_multiplier = Some(0.5);
        p.disguises[0] = d106;

        let mut s = Scp953::spawn(10.0, 0);
        s.transition_end = 11.0;
        assert!(
            !s.disguised_as_106(&p, 10.5),
            "mid-transition is not disguised"
        );
        assert!(s.disguised_as_106(&p, 11.0));

        s.note_disguise_slowdown(1.0, 0.1);
        let (mul, _) = s.speed_modifiers(&p, 11.0);
        assert!(
            (mul - 0.725).abs() < 1e-6,
            "partial slowdown lerps halfway: {mul}"
        );

        s.note_disguise_slowdown(1.0, 1.0);
        let (mul, _) = s.speed_modifiers(&p, 11.0);
        assert!(
            (mul - 0.5).abs() < 1e-6,
            "full slowdown reaches the multiplier: {mul}"
        );
    }
}
