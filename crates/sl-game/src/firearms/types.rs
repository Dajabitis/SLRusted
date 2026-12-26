//! Shared types, raw asset deserializers (`data/world/items.json`), and effect/shot payloads
//! across all firearm archetypes and modules.

use mirror_proto::{NetworkReader, NetworkWriter, ReadError};
use serde::Deserialize;
use sl_net::ConnectionId;

use crate::fpc::read_player_id;
use crate::geometry::{Vec3, add, normalized, scale};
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
#[derive(Clone, Debug, Default)]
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
    /// `Owner.HasBlock(BlockedInteraction.ItemPrimaryAction)`: the primary action of the held
    /// item is blocked (a disguised SCP-3114, a stalking SCP-106, or `BlockedInteraction.All`
    /// from the grapple/rappelling effects). `TapeItem.ServerProcessCmd` reads this flag.
    pub item_primary_action_blocked: bool,
    pub asker: crate::session::plugins::decisions::Asker,
}

impl OwnerContext {
    /// Whether plugins let the owner shoot or reload.
    pub(crate) fn allows(&self, kind: i32, serial: u16, item: i32, detail: i32) -> bool {
        let subject = crate::session::plugins::decisions::Subject {
            serial,
            item,
            detail,
            ..Default::default()
        };
        self.asker.allows(kind, self.net_id, subject, [0.0; 3])
    }

    /// The new state as plugins leave it, or `None` when they refuse.
    pub(crate) fn acts(&self, action: u8, serial: u16, item: i32, detail: i32) -> Option<i32> {
        let subject = crate::session::plugins::decisions::Subject {
            serial,
            item,
            detail,
            action,
            ..Default::default()
        };
        self.asker.acts(self.net_id, subject).map(|s| s.detail)
    }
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

/// One `MultiBarrelHitscan.BarrelOffset` entry of the serialized `_barrels` array.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarrelOffset {
    /// `RightPosition`: offset along the player camera's right axis.
    pub right_position: f32,
    /// `TopPosition`: offset along the player camera's up axis.
    pub top_position: f32,
    /// `RightDirection`: direction offset along world `Vector3.right` (+X).
    pub right_direction: f32,
    /// `TopDirection`: direction offset along world `Vector3.up` (+Y).
    pub top_direction: f32,
}

/// `MultiBarrelHitscan.ShootOffset`: one `(origin, direction)` ray per bullet from
/// the single shared randomized ray. Origins offset along the camera axes, while
/// direction offsets use the world axes (as the original does). A bullet whose
/// index has no barrel entry falls back to the unoffset shared ray.
pub fn barrel_rays(
    origin: Vec3,
    camera_right: Vec3,
    camera_up: Vec3,
    shared_dir: Vec3,
    bullets: i32,
    barrels: &[BarrelOffset],
) -> Vec<(Vec3, Vec3)> {
    (0..bullets.max(1))
        .map(|i| match barrels.get(i as usize) {
            Some(barrel) => {
                let origin = add(
                    add(origin, scale(camera_right, barrel.right_position)),
                    scale(camera_up, barrel.top_position),
                );
                let dir = normalized(add(
                    shared_dir,
                    [barrel.right_direction, barrel.top_direction, 0.0],
                ));
                (origin, dir)
            }
            None => (origin, shared_dir),
        })
        .collect()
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
    /// `MultiBarrelHitscan`: one shared randomized ray, offset per barrel.
    MultiBarrel {
        use_hitbox_multipliers: bool,
        barrels: Vec<BarrelOffset>,
    },
    /// `DisruptorHitregModule` penetrating `SphereCastAll` beam.
    Disruptor {
        firing_state: u8,
        radius: f32,
        range: f32,
        explosion: Option<DisruptorExplosion>,
        /// `_singleShotDivisionPerTarget`: every target takes damage / this^(targets-1).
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
    Rpc {
        to: To,
        payload: Vec<u8>,
    },
    /// An Autosync RPC carrying its explicit `(serial, item_type)` (usable even when dropped!).
    SerialRpc {
        serial: u16,
        item_type: i32,
        to: To,
        payload: Vec<u8>,
    },
    /// Cosmetic magazine drop, resolved against the owning player's pose in the Session.
    DropMagazineClutter {
        sync_id: u8,
    },
    /// `AttachmentCodeSync.ServerSetCode`.
    AttachmentCode(u32),
    /// The owner's reserve ammo changed.
    AmmoChanged,
    /// Something worth a line in the server log.
    Log(String),
    /// Hitreg execution request.
    Shot(Shot),
    /// Observational only: the held firearm's native ADS target transitioned.
    AdsChanged(bool),
    /// The trigger was pulled with no live round (dry-fire click played).
    DryFired,
    /// The map editor's ToolGun: its trigger, and its reload key.
    ToolShot,
    ToolReload,
    /// A reload lifecycle transition (phase: 0 started, 1 completed, 2 cancelled).
    ReloadPhase {
        phase: i32,
        unloading: bool,
    },
    /// `AudioModule` clip broadcast.
    Audio(AudioRequest),
    /// `A7BurnEffectModule.OnFired`: apply `Burned` inside a sphere centred
    /// `forward_offset` ahead of the shooter, adding at most `per_shot_duration`
    /// seconds up to the `max_duration` cap.
    BurnNearby {
        forward_offset: f32,
        radius: f32,
        per_shot_duration: f32,
        max_duration: f32,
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

#[cfg(test)]
mod tests {
    use super::{BarrelOffset, barrel_rays};

    fn barrel(right_position: f32, top_position: f32) -> BarrelOffset {
        BarrelOffset {
            right_position,
            top_position,
            right_direction: 0.0,
            top_direction: 0.0,
        }
    }

    #[test]
    fn barrel_rays_offset_origins_along_camera_axes_and_share_the_direction() {
        // The COM-45 prefab values: three barrels at -0.02/0/+0.02 m to the right.
        let barrels = [barrel(-0.02, 0.0), barrel(0.0, 0.0), barrel(0.02, 0.0)];
        let rays = barrel_rays(
            [1.0, 2.0, 3.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            3,
            &barrels,
        );
        assert_eq!(rays.len(), 3);
        for (ray, expected_x) in rays.iter().zip([0.98, 1.0, 1.02]) {
            assert!((ray.0[0] - expected_x).abs() < 1e-6, "origin {ray:?}");
            assert_eq!(ray.0[1], 2.0);
            assert_eq!(ray.0[2], 3.0);
            assert_eq!(ray.1, [0.0, 0.0, 1.0], "shared direction is kept");
        }
    }

    #[test]
    fn barrel_rays_apply_direction_offsets_on_world_axes_and_fall_back_past_the_end() {
        let barrels = [BarrelOffset {
            right_position: 0.25,
            top_position: 0.5,
            right_direction: 1.0,
            top_direction: 0.0,
        }];
        // Camera axes deliberately differ from world axes: right = -Z, up = +X.
        let rays = barrel_rays(
            [0.0, 0.0, 0.0],
            [0.0, 0.0, -1.0],
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            2,
            &barrels,
        );
        // Origin: 0.25 along camera right (-Z) + 0.5 along camera up (+X);
        // the direction still turns toward world +X.
        assert_eq!(rays[0].0, [0.5, 0.0, -0.25]);
        let inv_sqrt2 = std::f32::consts::FRAC_1_SQRT_2;
        assert!((rays[0].1[0] - inv_sqrt2).abs() < 1e-6);
        assert!((rays[0].1[2] - inv_sqrt2).abs() < 1e-6);
        // Bullet index 1 has no barrel: the unoffset shared ray.
        assert_eq!(rays[1], ([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]));
    }
}
