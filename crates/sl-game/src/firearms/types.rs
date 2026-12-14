//! Shared types, raw asset deserializers (`data/world/items.json`), and effect/shot payloads
//! across all firearm archetypes and modules.

use mirror_proto::{NetworkReader, NetworkWriter, ReadError};
use serde::Deserialize;
use sl_net::ConnectionId;

use crate::fpc::read_player_id;
use crate::waypoints::RelativePosition;

/// `ItemAddReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddReason {
    AdminCommand,
    StartingItem,
    MapPickup,
    Scp914,
    /// `ItemAddReason.Scp2536` (the Christmas tree's gifts).
    Scp2536,
}

/// Drop behavior hook before a held/inventory item becomes a world pickup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropAction {
    /// Spawn a normal pickup in the world.
    SpawnPickup,
    /// Destroy the item without spawning a pickup (`ParticleDisruptor` at 0 ammo, broken `Jailbird`).
    Destroy,
}

/// Reserve ammo of a firearm's owner.
pub trait AmmoBank {
    fn ammo(&self, item_type: i32) -> u16;
    fn add_ammo(&mut self, item_type: i32, delta: i32);
}

/// Per-owner runtime context passed into firearm commands and frame updates (`Inaccuracy`,
/// `Scp1853`, `Scp127` kill/leveling, movement state).
#[derive(Clone, Copy, Debug, Default)]
pub struct OwnerContext {
    pub conn: Option<ConnectionId>,
    /// `ReferenceHub.netId`: the tier record and SCP-127 friendship identity.
    pub net_id: u32,
    /// `ReferenceHub.PlayerId.Value`: `WriteReferenceHub` in SCP-127 voice RPCs.
    pub player_id: i32,
    pub role: i8,
    pub movement_state: u8,
    pub grounded: bool,
    pub velocity: [f32; 3],
    /// Raw `FirstPersonMovementModule` speeds used by `MovementInaccuracyModule`.
    pub sneak_speed: f32,
    pub sprint_speed: f32,
    pub scp1853_intensity: u8,
    /// `Scp559Effect.TryGetWeaponParam` applies while the Christmas effect is enabled.
    pub scp559_active: bool,
    pub cold_weapon: ColdWeaponModifiers,
    /// `AttachmentsServerHandler.AnyWorkstationsNearby`: an online workstation within reach.
    pub near_workstation: bool,
    /// `ModularAutosyncItem.ItemUsageBlocked`: `Owner.HasBlock(BlockedInteraction.ItemUsage)`
    /// (the `Strangled` status effect).
    pub item_usage_blocked: bool,
}

/// `InstantStatusSubEffect` percent deltas for weapon parameters used by the server.
#[derive(Clone, Copy, Debug, Default)]
pub struct ColdWeaponModifiers {
    pub draw: f32,
    pub reload: f32,
    pub ads: f32,
    pub hip_inaccuracy: f32,
    pub ads_inaccuracy: f32,
}

/// `ShotBacktrackData` of a shot request.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Backtrack {
    pub owner_position: RelativePosition,
    /// The camera rotation (relative to the waypoint, which net id waypoints do not rotate).
    pub owner_rotation: [f32; 4],
    /// The player id of the primary target, 0 for none.
    pub target: i32,
    pub target_position: RelativePosition,
    pub created: f64,
}

impl Backtrack {
    /// Reads `ShotBacktrackData` from a `NetworkReader`, validating finite quaternion components.
    pub fn read(r: &mut NetworkReader, now: f64) -> Result<Self, ReadError> {
        let owner_position = RelativePosition::read(r)?;
        let owner_rotation = [r.read_f32()?, r.read_f32()?, r.read_f32()?, r.read_f32()?];
        if !owner_rotation.iter().all(|v| v.is_finite()) {
            return Err(ReadError::InvalidData("non-finite shot backtrack rotation"));
        }
        let has_primary = !owner_position.out_of_range;
        let _ = has_primary;
        let target = read_player_id(r)?;
        let target_position = RelativePosition::read(r)?;
        Ok(Self {
            owner_position,
            owner_rotation,
            target,
            target_position,
            created: now,
        })
    }
}

/// `ImpactEffectsModule.ImpactEffectsSettings`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImpactSettings {
    /// `DecalPoolType` of bullet holes and of glass cracks.
    pub bullethole: u8,
    pub glass_crack: u8,
    pub disable_bleeding: bool,
    /// Whether a `TracerPrefab` is set (all are `HitscanBulletTracer`s).
    pub tracer: bool,
}

/// `DisruptorHitregModule` single-shot impact explosion parameters
/// (`_singleShotExplosionSettings`, an `ExplosionGrenade` prefab).
#[derive(Clone, Debug)]
pub struct DisruptorExplosion {
    pub max_radius: f32,
    pub scp_damage_multiplier: f32,
    pub shield_multiplier: f32,
    pub force: f32,
    pub lift: f32,
    pub detection_mask: u32,
    pub burned_duration: f32,
    pub deafened_duration: f32,
    pub concussed_duration: f32,
    pub min_duration: f32,
    pub damage_curve: sl_mapgen::data::AnimationCurveData,
    pub duration_curve: sl_mapgen::data::AnimationCurveData,
    pub door_curve: Option<sl_mapgen::data::AnimationCurveData>,
}

/// Hitreg archetype of an emitted `Shot`.
#[derive(Clone, Debug)]
pub enum ShotKind {
    /// `SingleBulletHitscan` / `MultiBarrelHitscan` / `AttachmentDependentHitreg` single-ray.
    Single {
        use_hitbox_multipliers: bool,
        /// `Some(DeathTranslations.Scp127Bullets)` for `GunSCP127`.
        custom_death_translation: Option<u8>,
        /// Camera-local `(right, up)` barrel offset (`MultiBarrelHitscan`).
        local_offset: [f32; 2],
    },
    /// `BuckshotHitreg` multi-pellet pattern.
    Buckshot(super::buckshot::ShotSpec),
    /// `DisruptorHitregModule` penetrating `SphereCastAll` beam.
    Disruptor {
        firing_state: u8,
        radius: f32,
        range: f32,
        explosion: Option<DisruptorExplosion>,
        /// `_singleShotDivisionPerTarget`: each further target takes damage / this^index.
        division_per_target: f32,
    },
}

impl Default for ShotKind {
    fn default() -> Self {
        Self::Single {
            use_hitbox_multipliers: true,
            custom_death_translation: None,
            local_offset: [0.0, 0.0],
        }
    }
}

/// A shot the server fired: the hitscan runs `bullets` times from the backtracked camera.
#[derive(Clone, Debug)]
pub struct Shot {
    pub serial: u16,
    pub item_type: i32,
    pub ammo_type: i32,
    pub bullets: i32,
    pub backtrack: Backtrack,
    /// Effective damage, penetration and inaccuracy (degrees) with attachments & modifiers.
    pub damage: f32,
    pub penetration: f32,
    pub full_damage_distance: f32,
    pub falloff_distance: f32,
    pub inaccuracy: f32,
    pub kind: ShotKind,
}

/// `AudioModule.ServerSend`: a third-person clip broadcast (index, mixer channel, audible
/// range in metres, pitch). Receivers are everyone but the owner within `range + 20`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AudioRequest {
    pub sync_id: u8,
    pub clip_index: u8,
    /// `AudioPooling.MixerChannel`.
    pub channel: u8,
    pub range: f32,
    pub pitch: f32,
}

/// Who an Autosync RPC goes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    All,
    Owner,
    AllButOwner,
    Specific(ConnectionId),
    /// The players spectating the owner (`IsSpectatedBy`).
    Spectators,
    /// The owner and the players spectating it.
    OwnerAndSpectators,
}

/// What a firearm asks `Session` / `Inventories` to do.
#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant)]
pub enum Effect {
    /// An Autosync RPC of the owner's firearm: the subcomponent's sync id and bytes.
    Rpc { to: To, payload: Vec<u8> },
    /// An Autosync RPC carrying its explicit `(serial, item_type)` (usable even when dropped!).
    SerialRpc {
        serial: u16,
        item_type: i32,
        to: To,
        payload: Vec<u8>,
    },
    /// `AttachmentCodeSync.ServerSetCode`.
    AttachmentCode(u32),
    /// The owner's reserve ammo changed.
    AmmoChanged,
    /// Something worth a line in the server log.
    Log(String),
    /// Hitreg execution request.
    Shot(Shot),
    /// The trigger was pulled with no live round (dry-fire click played).
    DryFired,
    /// A reload lifecycle transition (phase: 0 started, 1 completed, 2 cancelled).
    ReloadPhase { phase: i32, unloading: bool },
    /// `AudioModule` clip broadcast.
    Audio(AudioRequest),
    /// `A7BurnEffectModule`: apply `Burned` status effect to enemies in front cone.
    BurnNearby {
        radius: f32,
        angle_deg: f32,
        duration: f32,
    },
    /// `ParticleDisruptor`: destroy this firearm instance when its last round finishes firing.
    DestroyItem,
}

pub(crate) fn sub(w: &mut NetworkWriter, sync_id: u8, header: u8) {
    w.write_u8(sync_id).write_u8(header);
}

pub(crate) fn float(v: &serde_json::Value) -> Option<f32> {
    v.as_f64().map(|f| f as f32)
}

/// A serialized auto-property (`<Name>k__BackingField`) or field.
pub(crate) fn field<'a>(fields: &'a serde_json::Value, name: &str) -> &'a serde_json::Value {
    let backing = &fields[format!("<{name}>k__BackingField")];
    if backing.is_null() {
        &fields[name]
    } else {
        backing
    }
}

pub(crate) fn impact_settings(v: &serde_json::Value) -> ImpactSettings {
    ImpactSettings {
        bullethole: v["BulletholeDecal"].as_u64().unwrap_or(0) as u8,
        glass_crack: v["GlassCrackDecal"].as_u64().unwrap_or(0) as u8,
        disable_bleeding: v["DisableBleeding"].as_i64().unwrap_or(0) != 0,
        tracer: v["tracer"].is_string(),
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RawItems {
    pub(crate) items: Vec<RawItem>,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RawItem {
    pub(crate) item_type: i32,
    #[serde(default)]
    pub(crate) category: i32,
    #[serde(default)]
    pub(crate) fields: serde_json::Value,
    #[serde(default)]
    pub(crate) firearm: Option<RawFirearm>,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub(crate) struct RawFirearm {
    #[serde(default)]
    pub(crate) subcomponents: Vec<RawSubcomponent>,
    #[serde(default)]
    pub(crate) events: Vec<RawEvent>,
    #[serde(default)]
    pub(crate) affected_layers: i64,
    #[serde(default)]
    pub(crate) animator: Option<super::animator::RawAnimator>,
    #[serde(default)]
    pub(crate) worldmodel: Option<RawWorldmodel>,
}

impl RawFirearm {
    pub(crate) fn subcomponent_index(&self, suffix: &str) -> Option<usize> {
        self.subcomponents
            .iter()
            .position(|s| s.script.ends_with(suffix))
    }
}

#[allow(dead_code)]
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RawSubcomponent {
    pub(crate) script: String,
    #[serde(default)]
    pub(crate) path: String,
    #[serde(default)]
    pub(crate) fields: serde_json::Value,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RawEvent {
    pub(crate) state: i64,
    pub(crate) frame: f32,
    #[serde(default)]
    pub(crate) length_frames: f32,
    pub(crate) clip: Option<RawClip>,
    #[serde(default)]
    pub(crate) calls: Vec<RawCall>,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RawClip {
    #[serde(default)]
    pub(crate) name: String,
    pub(crate) sample_rate: f32,
    pub(crate) length: f32,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RawCall {
    pub(crate) method: String,
    #[serde(default)]
    pub(crate) int: i64,
    #[serde(default)]
    pub(crate) float: f32,
    #[serde(default)]
    pub(crate) bool: bool,
    #[serde(default, rename = "string")]
    pub(crate) string_arg: String,
    #[serde(default)]
    pub(crate) mode: i64,
    #[serde(default)]
    pub(crate) target: Option<RawCallTarget>,
    #[serde(default)]
    pub(crate) object: Option<serde_json::Value>,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RawCallTarget {
    #[serde(default)]
    pub(crate) index: Option<i64>,
    #[serde(default)]
    pub(crate) script: String,
    #[serde(default)]
    pub(crate) id: Option<i64>,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub(crate) struct RawWorldmodel {
    #[serde(default)]
    pub(crate) action_extension: Option<serde_json::Value>,
    #[serde(default)]
    pub(crate) barrel_tip: Option<RawBarrelTip>,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
pub(crate) struct RawBarrelTip {
    #[serde(default)]
    pub(crate) local_position: [f32; 3],
    #[serde(default)]
    pub(crate) local_direction: [f32; 3],
    #[serde(default)]
    pub(crate) baseline_offset: [f32; 3],
}
