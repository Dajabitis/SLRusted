//! Admin toys (`AdminToys`): the objects `spawntoy` places in the world, their interactions,
//! their searches and the shooting targets' damage reports.
//!
//! Values come from the decompiled game: the prefabs of `spawnPrefabs` (in that order), the
//! SyncVars of every toy class and the arguments their `OnSpawned` parses. Settings the prefabs
//! carry (`_commandName`, `_targetName`, the cameras' constraints, the targets' bullseye and
//! collider) are read from the identity's `settings`.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use mirror_proto::component::ListChange;
use mirror_proto::{NetworkWriter, RemoteCall, function_hash, message_id, pack};
use serde_json::{Value, json};
use sl_map_editor::Transform;
use sl_net::server::RELIABLE;
use sl_net::world::{HOST_CONNECTION, NetObject, World};
use sl_net::{ConnectionId, MirrorServer};
use sl_physics::data::ColliderFile;
use sl_physics::{ColliderPlacement, Filter, PhysicsWorld, Shape};
use sl_proto::{ObjectTemplate, Schema, Templates};

use crate::damage::{Attacker, DamageHandler, Hitbox, Kind};
use crate::geometry::{Vec3, add, conjugate, euler, rotate, scale, sqr_distance};
use crate::objects::{ObjectError, instantiate, set_sync_var};
use crate::pickups::SearchMessage;
use crate::players::Players;
use crate::roles::PlayerRole;
use crate::waypoints::Waypoints;

mod physics_batch;
mod placed;
pub use physics_batch::{PhysicsBatchError, PhysicsColliderEdit};
pub use placed::{PlacedKind, PlacedToy};
mod private_point_light;
pub use private_point_light::PointLightSpec;

/// `WaypointToy.MaxBounds`.
const MAX_BOUNDS: f32 = 255.9961;
/// `SearchCoordinator.rayDistance` squared times `serverRayDistanceThreshold`.
const SEARCH_DISTANCE_SQR: f32 = 3.0 * 3.0 * 1.2;
/// `StandardDistanceVerification.DefaultMaxDistance * InteractLagCompensation`.
const INTERACT_DISTANCE: f32 = 2.42 * 1.4;
/// `AdminToys.ShootingTarget::RpcSendInfo(System.Int32,System.Int32)`.
const RPC_SEND_INFO: &str =
    "System.Void AdminToys.ShootingTarget::RpcSendInfo(System.Int32,System.Int32)";
/// `AdminToys.ShootingTarget::TargetRpcReceiveData(...)`.
const TARGET_RPC_RECEIVE_DATA: &str = "System.Void AdminToys.ShootingTarget::TargetRpcReceiveData(Mirror.NetworkConnection,System.Single,System.Single,UnityEngine.Vector3,PlayerStatsSystem.DamageHandlerBase)";
/// `AdminToys.AdminToyBase::RpcChangeParent(System.UInt32)`.
const RPC_CHANGE_PARENT: &str =
    "System.Void AdminToys.AdminToyBase::RpcChangeParent(System.UInt32)";
/// `VoiceChat.Networking.AudioMessage`: the speaker playback's Opus frames.
pub const AUDIO_MESSAGE: &str = "VoiceChat.Networking.AudioMessage";
/// `AudioMessageReadersWriters.ReceiveArray`.
const MAX_AUDIO_FRAME: usize = 512;
/// `AdminToyBase.SmoothingMultiplier`.
const SMOOTHING_MULTIPLIER: f32 = 0.3;

#[derive(Debug, thiserror::Error)]
pub enum ToyError {
    #[error("invalid toy placement")]
    InvalidPlacement,
    #[error("private visual rejected by recipient or capacity policy")]
    PrivateVisualRejected,
    #[error("no extracted prefab for {0}")]
    MissingPrefab(String),
    #[error("no free admin toy waypoint id")]
    NoWaypointId,
    #[error("missing built-in SCP-079 interactable counts; regenerate world/mapgen.json")]
    MissingCameraMapData,
    #[error("no free admin toy camera id")]
    NoCameraId,
    #[error(transparent)]
    Object(#[from] ObjectError),
}

/// The toys of `NetworkClient.prefabs`, in `spawnPrefabs` order (the objects that carry an
/// `AdminToyBase`; `CullableParentToy` does not).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToyKind {
    SportTarget,
    DboyTarget,
    BinaryTarget,
    PrimitiveObject,
    LightSource,
    Speaker,
    Capybara,
    InvisibleInteractable,
    EzArmCamera,
    EzCamera,
    HczCamera,
    LczCamera,
    SzCamera,
    Text,
    Waypoint,
}

impl ToyKind {
    pub const ALL: [ToyKind; 15] = [
        ToyKind::SportTarget,
        ToyKind::DboyTarget,
        ToyKind::BinaryTarget,
        ToyKind::PrimitiveObject,
        ToyKind::LightSource,
        ToyKind::Speaker,
        ToyKind::Capybara,
        ToyKind::InvisibleInteractable,
        ToyKind::EzArmCamera,
        ToyKind::EzCamera,
        ToyKind::HczCamera,
        ToyKind::LczCamera,
        ToyKind::SzCamera,
        ToyKind::Text,
        ToyKind::Waypoint,
    ];

    /// The prefab's name (`ObjectTemplate.object`).
    pub fn prefab(self) -> &'static str {
        match self {
            ToyKind::SportTarget => "sportTargetPrefab",
            ToyKind::DboyTarget => "dboyTargetPrefab",
            ToyKind::BinaryTarget => "binaryTargetPrefab",
            ToyKind::PrimitiveObject => "PrimitiveObjectToy",
            ToyKind::LightSource => "LightSourceToy",
            ToyKind::Speaker => "SpeakerToy",
            ToyKind::Capybara => "CapybaraToy",
            ToyKind::InvisibleInteractable => "InvisibleInteractableToy",
            ToyKind::EzArmCamera => "EzArmCameraToy",
            ToyKind::EzCamera => "EzCameraToy",
            ToyKind::HczCamera => "HczCameraToy",
            ToyKind::LczCamera => "LczCameraToy",
            ToyKind::SzCamera => "SzCameraToy",
            ToyKind::Text => "TextToy",
            ToyKind::Waypoint => "WaypointToy",
        }
    }

    /// The `AdminToyBase` subclass on the prefab.
    pub fn script(self) -> &'static str {
        match self {
            ToyKind::SportTarget | ToyKind::DboyTarget | ToyKind::BinaryTarget => {
                "AdminToys.ShootingTarget"
            }
            ToyKind::PrimitiveObject => "AdminToys.PrimitiveObjectToy",
            ToyKind::LightSource => "AdminToys.LightSourceToy",
            ToyKind::Speaker => "AdminToys.SpeakerToy",
            ToyKind::Capybara => "AdminToys.CapybaraToy",
            ToyKind::InvisibleInteractable => "AdminToys.InvisibleInteractableToy",
            ToyKind::EzArmCamera
            | ToyKind::EzCamera
            | ToyKind::HczCamera
            | ToyKind::LczCamera
            | ToyKind::SzCamera => "AdminToys.Scp079CameraToy",
            ToyKind::Text => "AdminToys.TextToy",
            ToyKind::Waypoint => "AdminToys.WaypointToy",
        }
    }

    pub fn is_target(self) -> bool {
        matches!(
            self,
            ToyKind::SportTarget | ToyKind::DboyTarget | ToyKind::BinaryTarget
        )
    }

    pub fn is_camera(self) -> bool {
        matches!(
            self,
            ToyKind::EzArmCamera
                | ToyKind::EzCamera
                | ToyKind::HczCamera
                | ToyKind::LczCamera
                | ToyKind::SzCamera
        )
    }

    /// The `CommandName` of the toys whose command name is a constant.
    fn fixed_command(self) -> Option<&'static str> {
        Some(match self {
            ToyKind::PrimitiveObject => "PrimitiveObject",
            ToyKind::LightSource => "LightSource",
            ToyKind::Speaker => "Speaker",
            ToyKind::Capybara => "Capybara",
            ToyKind::InvisibleInteractable => "Interactable",
            ToyKind::Text => "Text",
            ToyKind::Waypoint => "Waypoint",
            _ => return None,
        })
    }

    /// The `_targetName` fields of the target prefabs (their `CommandName` is `Target` + it).
    fn default_target_name(self) -> Option<&'static str> {
        Some(match self {
            ToyKind::SportTarget => "Sport",
            ToyKind::DboyTarget => "DBoy",
            ToyKind::BinaryTarget => "Binary",
            _ => return None,
        })
    }

    /// The `_commandName` fields of the camera prefabs (`Camera` + it).
    fn default_camera_name(self) -> Option<&'static str> {
        Some(match self {
            ToyKind::EzArmCamera => "EzArm",
            ToyKind::EzCamera => "Ez",
            ToyKind::HczCamera => "Hcz",
            ToyKind::LczCamera => "Lcz",
            ToyKind::SzCamera => "Sz",
            _ => return None,
        })
    }
}

/// A registered toy prefab.
#[derive(Clone)]
pub struct ToyTemplate {
    pub template: ObjectTemplate,
    /// The index of the toy's `AdminToyBase` component.
    pub component: usize,
    /// `AdminToyBase.CommandName`.
    pub command: String,
}

/// Typed plugin primitive parameters, independent of the admin's camera.
#[derive(Clone, Copy, Debug)]
pub struct PluginPrimitive {
    pub shape: i32,
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    pub color: [f32; 4],
    pub flags: u8,
}

impl PluginPrimitive {
    pub fn valid(self) -> bool {
        (0..PRIMITIVE_TYPES.len() as i32).contains(&self.shape)
            && self.flags <= 3
            && self
                .position
                .iter()
                .all(|v| v.is_finite() && v.abs() <= 100_000.0)
            && self.rotation.iter().all(|v| v.is_finite())
            && (self.rotation.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() <= 0.001
            && self.scale.iter().all(|v| (0.001..=100.0).contains(v))
            && self.color.iter().all(|v| (0.0..=1.0).contains(v))
    }
}

/// The pose `OnSpawned` reads from the spawning admin.
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    /// `PlayerCameraReference.position`.
    pub camera: Vec3,
    /// `PlayerCameraReference.rotation`.
    pub camera_rotation: [f32; 4],
    /// `Hub.transform.position` (the player's feet).
    pub feet: Vec3,
    /// `Hub.transform.rotation.eulerAngles.y`.
    pub yaw: f32,
    /// `roleManager.CurrentRole is IFpcRole`.
    pub fpc: bool,
    /// The `MainCoords` of the camera position, for camera toys.
    pub room: [i8; 3],
}

/// A spawned toy.
struct Toy {
    kind: ToyKind,
    /// The connection that spawned it (its `SpawnerFootprint` and the console it writes to).
    admin: ConnectionId,
    component: usize,
    /// The local pose (`AdminToyBase.Position/Rotation/Scale`); world pose when unparented.
    position: Vec3,
    rotation: [f32; 4],
    scale: Vec3,
    /// `AdminToyBase.MovementSmoothing`.
    smoothing: u8,
    /// `AdminToyBase.IsStatic`.
    is_static: bool,
    /// Clients are told it is static while it stands still, see [`REST_AFTER`].
    rests: bool,
    /// When it last moved, until it rests.
    moved: Option<f64>,
    /// The parent's net id (`AdminToyBase._clientParentId`'s server side), 0 for none.
    parent: u32,
    /// `WaypointToy._waypointId`.
    waypoint: Option<u8>,
    /// `WaypointToy.Priority`.
    waypoint_priority: f32,
    /// `WaypointToy.BoundsSize`.
    waypoint_size: Vec3,
    /// `InvisibleInteractableToy.InteractionDuration`/`IsLocked`.
    searchable: Option<Searchable>,
    /// `InvisibleInteractableToy.Shape`.
    searchable_shape: i32,
    target: Option<Target>,
    /// `PrimitiveObjectToy` state: the type and flags, for the collision body.
    primitive: Option<Primitive>,
    blocker: Option<Blocker>,
    /// `CapybaraToy.CollisionsEnabled`.
    capybara_collisions: bool,
    /// `SpeakerToy.ControllerId`.
    controller_id: u8,
    /// Whether a collision body exists in the physics world for this toy.
    body: bool,
    /// `Transform::shear` its body was made with.
    shear: Option<[Vec3; 3]>,
    /// `Scp079CameraToy.OnStartServer`: the claimed `Scp079InteractableBase` SyncId.
    camera_sync_id: u16,
    /// `Scp079CameraToy.Label` when it is not the prefab's.
    camera_label: Option<String>,
}

/// `PlayerBlockerObject`: who and what an invisible primitive lets through.
#[derive(Clone, Copy)]
struct Blocker {
    items_allowed: bool,
    bullets_allowed: bool,
    /// `1 << RoleTypeId` of every role that passes.
    roles: u64,
}

impl Blocker {
    /// `PlayerBlockerObject.UpdateState`: the layers of its colliders.
    fn layers(self) -> &'static [&'static str] {
        match (self.items_allowed, self.bullets_allowed) {
            (true, true) => &["InvisibleCollider"],
            (true, false) => &["InvisibleCollider", "Hitbox"],
            (false, true) => &["Fence"],
            (false, false) => &["Default"],
        }
    }
}

/// A role in a set of roles; players without one are in none.
pub fn role_bit(role: i8) -> u64 {
    let role = u32::try_from(role).ok();
    role.and_then(|r| 1u64.checked_shl(r)).unwrap_or(0)
}

/// Seconds after its last move until a toy that `rests` is static again. A client sets the
/// position, rotation and scale of every other toy in every frame (`AdminToyBase.LateUpdate`),
/// which thousands of blocks turn into lost frames. It needs this long to glide to the last pose
/// it was sent.
const REST_AFTER: f64 = 1.0;

/// `PrimitiveObjectToy`'s replicated shape state.
#[derive(Clone, Copy)]
struct Primitive {
    /// `PrimitiveType` (Unity's enum value).
    kind: i32,
    /// `PrimitiveFlags`.
    flags: u8,
}

#[derive(Clone, Copy)]
struct Searchable {
    duration: f32,
    locked: bool,
}

#[derive(Clone, Copy)]
struct Target {
    sync_mode: bool,
    max_hp: i32,
    auto_destroy_time: i32,
    bulls_eye: Vec3,
}

/// `TargetButton`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TargetButton {
    IncreaseHp,
    DecreaseHp,
    IncreaseResetTime,
    DecreaseResetTime,
    ManualReset,
    Remove,
    GlobalResults,
}

impl TargetButton {
    fn from_id(id: u8) -> Option<Self> {
        Some(match id {
            0 => TargetButton::IncreaseHp,
            1 => TargetButton::DecreaseHp,
            2 => TargetButton::IncreaseResetTime,
            3 => TargetButton::DecreaseResetTime,
            4 => TargetButton::ManualReset,
            5 => TargetButton::Remove,
            6 => TargetButton::GlobalResults,
            _ => return None,
        })
    }
}

/// A search of an `InvisibleInteractableToy`.
#[derive(Clone, Copy)]
struct ToySearch {
    id: u8,
    target: u32,
    finish: f64,
}

/// A line an `InvisibleInteractableToy` sends to its spawner's game console.
pub struct ToyEvent {
    pub toy: u32,
    /// `AdminToyBase.SpawnerFootprint.Hub`.
    pub admin: ConnectionId,
    /// The player that triggered the event.
    pub actor: ConnectionId,
    /// e.g. `OnSearching`.
    pub suffix: &'static str,
}

/// What an interaction with a toy did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interact {
    /// The toy has no such collider.
    NoCollider,
    /// The interaction was routed to the toy.
    Handled,
    /// The interaction destroyed the toy.
    Destroyed,
}

/// A spawned camera toy: net id, claimed SyncId, label, and the three axis constraints.
pub type CameraToyInfo = (u32, u16, String, (f32, f32), (f32, f32), (f32, f32));

/// First id of the physics-only collider id space. Net ids are monotonic from small values
/// and never reuse these ids, locker groups grow upward from `0x8000_0000` (bounded by the
/// locker count, far below 2^30), and the `0x4000_0000 | net_id` collision band stays below
/// `0x8000_0000` — so a handle can never alias a replicated object or a locker group.
const PHYSICS_ONLY_ID_BASE: u32 = 0xC000_0000;

// Body ids restart at PHYSICS_ONLY_ID_BASE in a replacement session. Scope the raw Rust
// handle as well as the SDK wrapper, so a stale batch cannot edit a new same-id body.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct PhysicsRegistryId(u64);

impl Default for PhysicsRegistryId {
    fn default() -> Self {
        Self(crate::resources::next_world_id())
    }
}

/// Handle of a physics-only collider: a server-side collision body with no replicated
/// NetObject (no template, no spawn message, nothing for late joiners to receive).
/// The id is also the body id, group and owner in queries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PhysicsColliderHandle {
    registry: PhysicsRegistryId,
    id: u32,
}

impl PhysicsColliderHandle {
    pub fn id(self) -> u32 {
        self.id
    }
}

struct PhysicsOnlyCollider {
    placements: Vec<ColliderPlacement>,
    position: Vec3,
    rotation: [f32; 4],
    scale: Option<Vec3>,
    attached: bool,
}

/// Validates a physics-only pose and returns the normalized rotation: finite position,
/// finite non-zero quaternion, and finite strictly-positive scale components (a zero or
/// negative scale makes placements singular and silently unplaceable).
fn valid_collider_pose(
    position: Vec3,
    rotation: [f32; 4],
    scale: Option<Vec3>,
) -> Option<[f32; 4]> {
    if !position.iter().all(|v| v.is_finite()) {
        return None;
    }
    let norm = rotation.iter().map(|v| v * v).sum::<f32>().sqrt();
    if !norm.is_finite() || norm <= 0.0 {
        return None;
    }
    if scale.is_some_and(|s| !s.iter().all(|v| v.is_finite() && *v > 0.0)) {
        return None;
    }
    Some(rotation.map(|v| v / norm))
}

#[derive(Default)]
pub struct AdminToys {
    schema: Option<Arc<Schema>>,
    templates: HashMap<ToyKind, ToyTemplate>,
    toys: HashMap<u32, Toy>,
    /// The player blockers among them, with the roles they let through.
    blockers: HashMap<u32, u64>,
    /// Toys that moved and do not rest yet.
    moving: Vec<u32>,
    /// Toys that have had a parent.
    parented: HashSet<u32>,
    /// Who has had children among them.
    parents: HashSet<u32>,
    /// Physics-only colliders by handle id, spawned before the physics world arrived included.
    physics_only: HashMap<u32, PhysicsOnlyCollider>,
    physics_registry: PhysicsRegistryId,
    next_physics_only: u32,
    searches: HashMap<ConnectionId, ToySearch>,
    /// `RateLimit` of the player's `SearchSessionPipe`.
    last_request: HashMap<ConnectionId, f64>,
    events: Vec<ToyEvent>,
    /// `Scp079InteractableBase.InstancesCount`, including the map's cameras and speakers.
    camera_ids: Option<u16>,
    /// The extracted collision geometry (`world/colliders.json`), for the toys' bodies.
    colliders: Option<Arc<ColliderFile>>,
    /// Toys whose local pose changed and need their world pose recomputed (parent moved).
    dirty_pose: Vec<u32>,
}

impl AdminToys {
    pub fn with_schema(schema: Arc<Schema>) -> Self {
        Self {
            schema: Some(schema),
            ..Default::default()
        }
    }

    pub fn set_camera_map_count(&mut self, count: Option<u16>) {
        self.camera_ids = count;
    }

    /// The extracted collision geometry, for the toys' server-side bodies.
    pub fn set_colliders(&mut self, colliders: Option<Arc<ColliderFile>>) {
        self.colliders = colliders;
    }

    /// The extracted collision geometry, for commands that place toys at collider transforms.
    pub fn colliders(&self) -> Option<&ColliderFile> {
        self.colliders.as_deref()
    }

    /// Whether a toy prefab of this kind was resolved by [`AdminToys::load`].
    pub fn has_template(&self, kind: ToyKind) -> bool {
        self.templates.contains_key(&kind)
    }

    /// Resolve the toy prefabs against the extracted identities; returns how many were found and
    /// which prefabs are missing.
    pub fn load(&mut self, templates: &Templates) -> (usize, Vec<String>) {
        let mut missing = Vec::new();
        for kind in ToyKind::ALL {
            let Some(template) = templates
                .prefabs
                .values()
                .find(|t| t.object == kind.prefab())
            else {
                missing.push(kind.prefab().to_owned());
                continue;
            };
            let Some(component) = template.behaviour_index(kind.script()) else {
                missing.push(kind.prefab().to_owned());
                continue;
            };
            let settings = &template.behaviours[component].settings;
            let required: &[&str] = if kind.is_target() {
                &["_bullsEyePosition", "_colliderCenter", "_colliderSize"]
            } else if kind.is_camera() {
                &[
                    "Label",
                    "VerticalConstraint",
                    "HorizontalConstraint",
                    "ZoomConstraint",
                ]
            } else {
                &[]
            };
            if required
                .iter()
                .any(|key| settings.get(*key).is_none_or(Value::is_null))
            {
                missing.push(kind.prefab().to_owned());
                continue;
            }
            let command = if kind.is_target() {
                let name = settings
                    .get("_targetName")
                    .and_then(Value::as_str)
                    .or_else(|| kind.default_target_name())
                    .unwrap_or("Target");
                format!("Target{name}")
            } else if kind.is_camera() {
                let name = settings
                    .get("_commandName")
                    .and_then(Value::as_str)
                    .or_else(|| kind.default_camera_name())
                    .unwrap_or("Camera");
                format!("Camera{name}")
            } else {
                kind.fixed_command().unwrap_or("Toy").to_owned()
            };
            self.templates.insert(
                kind,
                ToyTemplate {
                    template: template.clone(),
                    component,
                    command,
                },
            );
        }
        (self.templates.len(), missing)
    }

    /// Every available toy's `CommandName`, in prefab order.
    pub fn commands(&self) -> Vec<&str> {
        ToyKind::ALL
            .iter()
            .filter_map(|k| self.templates.get(k).map(|t| t.command.as_str()))
            .collect()
    }

    /// `string.Equals(name, CommandName, InvariantCultureIgnoreCase)`.
    pub fn kind_for_command(&self, name: &str) -> Option<ToyKind> {
        ToyKind::ALL.into_iter().find(|k| {
            self.templates
                .get(k)
                .is_some_and(|t| t.command.eq_ignore_ascii_case(name))
        })
    }

    pub fn contains(&self, net_id: u32) -> bool {
        self.toys.contains_key(&net_id)
    }

    pub fn command_of(&self, net_id: u32) -> Option<&str> {
        let toy = self.toys.get(&net_id)?;
        Some(self.templates.get(&toy.kind)?.command.as_str())
    }

    fn schema(&self) -> &Arc<Schema> {
        self.schema.as_ref().expect("admin toys have a schema")
    }

    /// `Instantiate` + `OnSpawned`.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn(
        &mut self,
        kind: ToyKind,
        admin: ConnectionId,
        args: &[&str],
        pose: Pose,
        physics: Option<&mut PhysicsWorld>,
        world: &mut World,
        waypoints: &mut Waypoints,
        server: &mut MirrorServer,
        now: f64,
    ) -> Result<u32, ToyError> {
        self.spawn_inner(
            kind, admin, args, pose, physics, world, waypoints, server, now, None, None,
        )
    }

    /// Uses the same template, initial SyncVars and parent tail as the vanilla spawn path.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_plugin_primitive(
        &mut self,
        spec: PluginPrimitive,
        recipient: Option<ConnectionId>,
        physics: Option<&mut PhysicsWorld>,
        world: &mut World,
        waypoints: &mut Waypoints,
        server: &mut MirrorServer,
        now: f64,
    ) -> Option<u32> {
        if !spec.valid() || recipient.is_some() && spec.flags != 2 {
            return None;
        }
        // Public primitives are ordinary admin toys. Private ones are visual-only and are
        // deliberately never added to AdminToys or the physics registry.
        self.spawn_inner(
            ToyKind::PrimitiveObject,
            HOST_CONNECTION,
            &[],
            Pose {
                camera: spec.position,
                camera_rotation: spec.rotation,
                feet: spec.position,
                yaw: 0.0,
                fpc: false,
                room: [0; 3],
            },
            physics,
            world,
            waypoints,
            server,
            now,
            Some((spec, recipient)),
            None,
        )
        .ok()
    }

    /// Spawns many public primitives in one call (the per-object path above, in order).
    /// Invalid specs are skipped; the returned ids are the successful spawns, in order.
    /// Each spawn still replicates immediately — callers building large worlds should
    /// batch by tick (one batch per owner drain) rather than one object per callback.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_primitives_batch(
        &mut self,
        specs: impl IntoIterator<Item = PluginPrimitive>,
        physics: Option<&mut PhysicsWorld>,
        world: &mut World,
        waypoints: &mut Waypoints,
        server: &mut MirrorServer,
        now: f64,
    ) -> Vec<u32> {
        // Replication still runs in input order. Attach only collidable primitives, once per
        // bounded physics chunk instead of rebuilding all bodies inside each spawn.
        let ids: Vec<_> = specs
            .into_iter()
            .filter_map(|spec| {
                self.spawn_plugin_primitive(spec, None, None, world, waypoints, server, now)
            })
            .collect();
        if let Some(physics) = physics {
            self.attach_toy_bodies(&ids, physics, world);
        }
        ids
    }

    /// Spawns many private (per-recipient, visual-only) primitives in one call.
    /// Recipient and capacity policy is the single-spawn one; failures are skipped.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_private_primitives_batch(
        &mut self,
        specs: impl IntoIterator<Item = PluginPrimitive>,
        recipient: ConnectionId,
        physics: Option<&mut PhysicsWorld>,
        world: &mut World,
        waypoints: &mut Waypoints,
        server: &mut MirrorServer,
        now: f64,
    ) -> Vec<u32> {
        let mut physics = physics;
        specs
            .into_iter()
            .filter_map(|spec| {
                self.spawn_plugin_primitive(
                    spec,
                    Some(recipient),
                    physics.as_deref_mut(),
                    world,
                    waypoints,
                    server,
                    now,
                )
            })
            .collect()
    }

    /// Applies many private-primitive updates in one call; returns how many were
    /// accepted. Accepted updates stage into their objects and dirty for the next send
    /// tick when their bytes actually change (one EntityState wave).
    pub fn update_private_primitives_batch(
        &mut self,
        updates: &[(u32, PluginPrimitive)],
        world: &mut World,
    ) -> usize {
        updates
            .iter()
            .filter(|(id, spec)| self.update_private_primitive(*id, *spec, world))
            .count()
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_inner(
        &mut self,
        kind: ToyKind,
        admin: ConnectionId,
        args: &[&str],
        pose: Pose,
        physics: Option<&mut PhysicsWorld>,
        world: &mut World,
        waypoints: &mut Waypoints,
        server: &mut MirrorServer,
        now: f64,
        plugin: Option<(PluginPrimitive, Option<ConnectionId>)>,
        placed: Option<&PlacedToy>,
    ) -> Result<u32, ToyError> {
        let Some(template) = self.templates.get(&kind).cloned() else {
            return Err(ToyError::MissingPrefab(kind.prefab().to_owned()));
        };
        let schema = self.schema().clone();
        let mut object = instantiate(&template.template);

        let mut toy_scale = [1.0f32; 3];
        let mut camera_sync_id = 0u16;
        let mut searchable = None;
        let mut searchable_shape = 0;
        let mut target = None;
        let mut primitive = None;
        let mut blocker = None;
        let mut capybara_collisions = true;
        let mut waypoint_priority = 0.0;
        let mut waypoint_size = [MAX_BOUNDS; 3];
        let (position, rotation) = match kind {
            ToyKind::PrimitiveObject => {
                let factor = parse_number(args.get(3).copied()).unwrap_or(1.0);
                toy_scale = [factor; 3];
                (pose.camera, pose.camera_rotation)
            }
            ToyKind::EzArmCamera
            | ToyKind::EzCamera
            | ToyKind::HczCamera
            | ToyKind::LczCamera
            | ToyKind::SzCamera => {
                let factor = parse_number(args.get(1).copied()).unwrap_or(1.0);
                toy_scale = [factor; 3];
                (pose.camera, pose.camera_rotation)
            }
            ToyKind::InvisibleInteractable => {
                let factor = parse_number(args.get(3).copied()).unwrap_or(1.0);
                toy_scale = [factor; 3];
                searchable = Some(Searchable {
                    duration: parse_number(args.get(2).copied()).unwrap_or(0.0),
                    locked: false,
                });
                (pose.camera, pose.camera_rotation)
            }
            ToyKind::LightSource | ToyKind::Speaker => (pose.camera, [0.0, 0.0, 0.0, 1.0]),
            ToyKind::Capybara => {
                let position = if pose.fpc {
                    down_raycast(pose.feet, physics.as_deref()).unwrap_or(pose.feet)
                } else {
                    pose.feet
                };
                (position, euler(0.0, pose.yaw, 0.0))
            }
            ToyKind::Text => (pose.feet, euler(0.0, pose.yaw, 0.0)),
            ToyKind::Waypoint => (pose.camera, pose.camera_rotation),
            ToyKind::SportTarget | ToyKind::DboyTarget | ToyKind::BinaryTarget => {
                let forward = rotate(euler(0.0, pose.yaw, 0.0), [0.0, 0.0, 1.0]);
                let origin = add(pose.feet, scale(forward, -1.0));
                match down_raycast(origin, physics.as_deref()) {
                    Some(position) => {
                        let snapped = ((pose.yaw + 90.0) / 10.0).round_ties_even() * 10.0;
                        (position, euler(0.0, snapped, 0.0))
                    }
                    // `Instantiate` keeps the prefab's own transform.
                    None => (
                        template.template.local_position,
                        template.template.local_rotation,
                    ),
                }
            }
        };

        let (position, rotation) = if let Some((spec, _)) = plugin {
            toy_scale = spec.scale;
            (spec.position, spec.rotation)
        } else if let Some(toy) = placed {
            toy_scale = toy.spawn_scale();
            (toy.position, toy.rotation)
        } else {
            (position, rotation)
        };

        // `AdminToyBase.OnStartServer` syncs the transform.
        set_var(
            &schema,
            &template.template,
            &mut object,
            kind.script(),
            "Position",
            vec3_json(position),
        )?;
        set_var(
            &schema,
            &template.template,
            &mut object,
            kind.script(),
            "Rotation",
            quat_json(rotation),
        )?;
        set_var(
            &schema,
            &template.template,
            &mut object,
            kind.script(),
            "Scale",
            vec3_json(toy_scale),
        )?;

        // `AdminToyBase.OnSerialize` writes the parent's net id first.
        let mut tail = vec![0u8; 4];
        let mut waypoint = None;
        match kind {
            ToyKind::PrimitiveObject => {
                let primitive_type =
                    parse_enum(args.get(1).copied(), &PRIMITIVE_TYPES).unwrap_or(0);
                let color = args
                    .get(2)
                    .and_then(|t| sl_map_editor::parse_html_color(t))
                    .unwrap_or([0.5, 0.5, 0.5, 1.0]);
                let flags = args.get(4).copied().and_then(parse_flags).unwrap_or(255);
                let (primitive_type, color, flags) = plugin
                    .map_or((primitive_type, color, flags), |(spec, _)| {
                        (spec.shape, spec.color, spec.flags)
                    });
                primitive = Some(Primitive {
                    kind: primitive_type,
                    flags,
                });
                set_var(
                    &schema,
                    &template.template,
                    &mut object,
                    kind.script(),
                    "PrimitiveType",
                    json!(primitive_type),
                )?;
                set_var(
                    &schema,
                    &template.template,
                    &mut object,
                    kind.script(),
                    "MaterialColor",
                    color_json(color),
                )?;
                set_var(
                    &schema,
                    &template.template,
                    &mut object,
                    kind.script(),
                    "PrimitiveFlags",
                    json!(flags),
                )?;
            }
            ToyKind::InvisibleInteractable => {
                let shape = parse_enum(args.get(1).copied(), &COLLIDER_SHAPES).unwrap_or(0);
                searchable_shape = shape;
                set_var(
                    &schema,
                    &template.template,
                    &mut object,
                    kind.script(),
                    "Shape",
                    json!(shape),
                )?;
                set_var(
                    &schema,
                    &template.template,
                    &mut object,
                    kind.script(),
                    "InteractionDuration",
                    json!(searchable.map_or(0.0, |s| s.duration)),
                )?;
            }
            ToyKind::Capybara => {
                let collisions = args.get(1).copied().and_then(parse_bool).unwrap_or(true);
                capybara_collisions = collisions;
                set_var(
                    &schema,
                    &template.template,
                    &mut object,
                    kind.script(),
                    "CollisionsEnabled",
                    json!(collisions),
                )?;
            }
            ToyKind::Text => {
                set_var(
                    &schema,
                    &template.template,
                    &mut object,
                    kind.script(),
                    "_displaySize",
                    json!({"x": 200.0, "y": 50.0}),
                )?;
                let text = (args.len() > 1).then(|| args[1..].join(" "));
                set_var(
                    &schema,
                    &template.template,
                    &mut object,
                    kind.script(),
                    "_textFormat",
                    text.map_or(Value::Null, Value::String),
                )?;
            }
            ToyKind::Waypoint => {
                let size = [1, 2, 3].map(|i| {
                    parse_number(args.get(i).copied())
                        .unwrap_or(MAX_BOUNDS)
                        .min(MAX_BOUNDS)
                        .abs()
                });
                let size = placed.map_or(size, PlacedToy::bounds);
                let priority = match placed.map(|toy| &toy.kind) {
                    Some(PlacedKind::Waypoint { priority, .. }) => *priority,
                    _ => parse_number(args.get(4).copied()).unwrap_or(0.0),
                };
                let visualize = args.get(5).copied().and_then(parse_bool).unwrap_or(false);
                waypoint_priority = priority;
                waypoint_size = size;
                set_var(
                    &schema,
                    &template.template,
                    &mut object,
                    kind.script(),
                    "BoundsSize",
                    vec3_json(size),
                )?;
                set_var(
                    &schema,
                    &template.template,
                    &mut object,
                    kind.script(),
                    "Priority",
                    json!(priority),
                )?;
                set_var(
                    &schema,
                    &template.template,
                    &mut object,
                    kind.script(),
                    "VisualizeBounds",
                    json!(visualize),
                )?;
                let id = waypoints
                    .add_toy_waypoint(position, rotation, size, priority, false)
                    .ok_or(ToyError::NoWaypointId)?;
                waypoint = Some(id);
                tail.push(id);
            }
            ToyKind::EzArmCamera
            | ToyKind::EzCamera
            | ToyKind::HczCamera
            | ToyKind::LczCamera
            | ToyKind::SzCamera => {
                let id = self
                    .camera_ids
                    .ok_or(ToyError::MissingCameraMapData)?
                    .checked_add(1)
                    .ok_or(ToyError::NoCameraId)?;
                let settings = &template.template.behaviours[template.component].settings;
                let label = settings
                    .get("Label")
                    .and_then(Value::as_str)
                    .unwrap_or(kind.prefab());
                let constraint = |key: &str| {
                    settings
                        .get(key)
                        .cloned()
                        .unwrap_or(json!({"x": 0.0, "y": 0.0}))
                };
                set_var(
                    &schema,
                    &template.template,
                    &mut object,
                    kind.script(),
                    "Label",
                    json!(label),
                )?;
                set_var(
                    &schema,
                    &template.template,
                    &mut object,
                    kind.script(),
                    "Room",
                    json!(pose.room.to_vec()),
                )?;
                set_var(
                    &schema,
                    &template.template,
                    &mut object,
                    kind.script(),
                    "VerticalConstraint",
                    constraint("VerticalConstraint"),
                )?;
                set_var(
                    &schema,
                    &template.template,
                    &mut object,
                    kind.script(),
                    "HorizontalConstraint",
                    constraint("HorizontalConstraint"),
                )?;
                set_var(
                    &schema,
                    &template.template,
                    &mut object,
                    kind.script(),
                    "ZoomConstraint",
                    constraint("ZoomConstraint"),
                )?;
                tail.extend_from_slice(&id.to_le_bytes());
                self.camera_ids = Some(id);
                camera_sync_id = id;
            }
            ToyKind::SportTarget | ToyKind::DboyTarget | ToyKind::BinaryTarget => {
                let settings = &template.template.behaviours[template.component].settings;
                let bulls_eye = settings
                    .get("_bullsEyePosition")
                    .and_then(|v| v.get("local_position"))
                    .and_then(json_vec3)
                    .unwrap_or([0.0; 3]);
                target = Some(Target {
                    sync_mode: false,
                    max_hp: 10,
                    auto_destroy_time: 0,
                    bulls_eye,
                });
                set_var(
                    &schema,
                    &template.template,
                    &mut object,
                    kind.script(),
                    "_syncMode",
                    json!(false),
                )?;
            }
            ToyKind::LightSource | ToyKind::Speaker => {}
        }
        if let Some(toy) = placed {
            for (name, value) in toy.sync_vars() {
                set_var(
                    &schema,
                    &template.template,
                    &mut object,
                    kind.script(),
                    name,
                    value,
                )?;
            }
            match toy.kind {
                PlacedKind::Primitive { shape, flags, .. } => {
                    primitive = Some(Primitive { kind: shape, flags });
                }
                PlacedKind::Blocker {
                    shape,
                    items_allowed,
                    bullets_allowed,
                    ref roles,
                } => {
                    primitive = Some(Primitive {
                        kind: shape,
                        flags: PRIMITIVE_COLLIDABLE,
                    });
                    let role = |name: &String| {
                        let named = schema.enum_value("RoleTypeId", name);
                        named.or_else(|| name.parse().ok())
                    };
                    blocker = Some(Blocker {
                        items_allowed,
                        bullets_allowed,
                        roles: roles
                            .iter()
                            .filter_map(role)
                            .filter_map(|role| i8::try_from(role).ok())
                            .fold(0, |all, role| all | role_bit(role)),
                    });
                }
                PlacedKind::Interactable {
                    shape,
                    duration,
                    locked,
                } => {
                    searchable = Some(Searchable { duration, locked });
                    searchable_shape = shape;
                }
                PlacedKind::Capybara { collisions } => capybara_collisions = collisions,
                _ => {}
            }
        }
        object.components[template.component]
            .state_mut()
            .initial_tail = tail;
        let (mut local_rotation, mut local_scale) = (rotation, toy_scale);
        let parent = placed.map_or(0, |toy| toy.parent);
        let mut local = position;
        if let Some(origin) = world.get(parent).map(|parent| parent.position) {
            // A culling parent is neither turned nor scaled, so only the place differs.
            local = std::array::from_fn(|i| position[i] - origin[i]);
            if let Some(pose) = placed.and_then(|toy| toy.local) {
                local = pose.position;
                (local_rotation, local_scale) = (pose.rotation, pose.scale);
                for (name, value) in [
                    ("Rotation", quat_json(local_rotation)),
                    ("Scale", vec3_json(local_scale)),
                ] {
                    set_var(
                        &schema,
                        &template.template,
                        &mut object,
                        kind.script(),
                        name,
                        value,
                    )?;
                }
            }
            set_var(
                &schema,
                &template.template,
                &mut object,
                kind.script(),
                "Position",
                vec3_json(local),
            )?;
            // `AdminToyBase.OnSerialize` writes the parent first.
            let tail = &mut object.components[template.component]
                .state_mut()
                .initial_tail;
            tail[..4].copy_from_slice(&parent.to_le_bytes());
        }
        object.force_hidden = placed.is_some_and(|toy| toy.hidden);
        object.position = position;
        object.rotation = rotation;
        object.scale = toy_scale;

        if let Some((_, Some(conn))) = plugin {
            return world
                .spawn_private_visual(server, object, conn, now)
                .ok_or(ToyError::PrivateVisualRejected);
        }
        let net_id = world.spawn(server, object, None, now);
        let mut toy = Toy {
            kind,
            admin,
            component: template.component,
            position: local,
            rotation: local_rotation,
            scale: local_scale,
            smoothing: placed.map_or(0, |toy| toy.smoothing),
            is_static: placed.is_some_and(|toy| toy.is_static),
            rests: placed.is_some_and(PlacedToy::rests),
            moved: None,
            parent,
            waypoint,
            waypoint_priority,
            waypoint_size,
            searchable,
            searchable_shape,
            target,
            primitive,
            blocker,
            capybara_collisions,
            controller_id: 0,
            body: false,
            shear: None,
            camera_sync_id,
            camera_label: placed.and_then(|toy| match &toy.kind {
                PlacedKind::Camera { label, .. } => Some(label.clone()),
                _ => None,
            }),
        };
        // The server-side collision body (`SetPrimitive`/`SetCollider`/the prefab's colliders).
        if let Some(physics) = physics {
            toy.shear = self.world_transform(&toy, world).shear();
            toy.body = self.add_body(physics, net_id, &toy, world);
        }
        if let Some(blocker) = toy.blocker {
            self.blockers.insert(net_id, blocker.roles);
        }
        self.toys.insert(net_id, toy);
        Ok(net_id)
    }

    /// Destroy only a private PrimitiveObjectToy. Other private prefab types have
    /// their own typed ownership and retirement path.
    pub(crate) fn destroy_private_primitive(
        &self,
        id: u32,
        recipient: ConnectionId,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let Some(template) = self.templates.get(&ToyKind::PrimitiveObject) else {
            return false;
        };
        if !world
            .get(id)
            .is_some_and(|object| object.asset_id == template.template.asset_id)
        {
            return false;
        }
        world.destroy_private_visual(server, id, recipient, now)
    }

    /// Private primitive transforms and color are replicated by World, without a physics body.
    /// All encoding is staged first so a missing field does not partially mutate live state.
    pub fn update_private_primitive(
        &self,
        id: u32,
        spec: PluginPrimitive,
        world: &mut World,
    ) -> bool {
        if !spec.valid() || spec.flags != 2 || world.private_visual_recipient(id).is_none() {
            return false;
        }
        let kind = ToyKind::PrimitiveObject;
        let Some(template) = self.templates.get(&kind) else {
            return false;
        };
        let Some(object) = world.get_mut(id) else {
            return false;
        };
        if object.asset_id != template.template.asset_id {
            return false;
        }
        let mut candidate = instantiate(&template.template);
        let fields = [
            ("Position", vec3_json(spec.position)),
            ("Rotation", quat_json(spec.rotation)),
            ("Scale", vec3_json(spec.scale)),
            ("MaterialColor", color_json(spec.color)),
        ];
        let Some(component) = object.components.get_mut(template.component) else {
            return false;
        };
        let behaviour = &template.template.behaviours[template.component];
        let mut changes = Vec::with_capacity(fields.len());
        for (field, value) in fields {
            let Some(index) = behaviour.sync_var_index(field) else {
                return false;
            };
            if set_var(
                self.schema(),
                &template.template,
                &mut candidate,
                kind.script(),
                field,
                value,
            )
            .is_err()
            {
                return false;
            }
            changes.push((
                index,
                candidate.components[template.component]
                    .state()
                    .sync_vars
                    .get(index)
                    .to_vec(),
            ));
        }
        for (index, bytes) in changes {
            component.state_mut().sync_vars.set(index, bytes);
        }
        object.position = spec.position;
        object.rotation = spec.rotation;
        object.scale = spec.scale;
        true
    }

    /// Places the toy's collision body in the physics world. Returns whether one was added.
    fn add_body(&self, physics: &mut PhysicsWorld, net_id: u32, toy: &Toy, world: &World) -> bool {
        let placements = self.body_placements(physics, net_id, toy);
        if placements.is_empty() {
            return false;
        }
        let (position, rotation, scale) = self.body_pose(toy, world);
        physics.add_body_placements(net_id, placements);
        physics.set_body_transform(net_id, position, rotation, Some(scale));
        physics.open_to_roles(net_id, toy.blocker.map_or(0, |b| b.roles));
        true
    }

    /// Adds collision bodies for toys spawned before the physics world arrived.
    pub fn attach_physics(&mut self, physics: &mut PhysicsWorld, world: &World) {
        let (mut primitives, others): (Vec<_>, Vec<_>) = self
            .toys
            .iter()
            .filter(|(_, t)| !t.body)
            .map(|(&id, _)| id)
            .partition(|id| self.toys[id].kind == ToyKind::PrimitiveObject);
        primitives.sort_unstable();
        self.attach_toy_bodies(&primitives, physics, world);
        // Keep prefab/vanilla toys on their established attachment path.
        for net_id in others {
            let added = self
                .toys
                .get(&net_id)
                .is_some_and(|toy| self.add_body(physics, net_id, toy, world));
            if added && let Some(toy) = self.toys.get_mut(&net_id) {
                toy.body = true;
            }
        }
        self.attach_pending_colliders(physics);
    }

    /// Spawns a physics-only collider: a server-side body created directly in the physics
    /// world, with **no replicated object** (nothing is sent to any client, however they
    /// join). Placements are body-local; their group and owner are rewritten to the new
    /// handle's id. Without a physics world yet the collider registers pending and attaches
    /// in [`AdminToys::attach_physics`].
    pub fn spawn_physics_collider(
        &mut self,
        placements: Vec<ColliderPlacement>,
        position: Vec3,
        rotation: [f32; 4],
        scale: Option<Vec3>,
        physics: Option<&mut PhysicsWorld>,
    ) -> Option<PhysicsColliderHandle> {
        let rotation = valid_collider_pose(position, rotation, scale)?;
        if placements.is_empty() {
            return None;
        }
        let id = PHYSICS_ONLY_ID_BASE.checked_add(self.next_physics_only)?;
        self.next_physics_only = self.next_physics_only.checked_add(1)?;
        let placements: Vec<ColliderPlacement> = placements
            .into_iter()
            .map(|p| p.with_group_owner(id, id))
            .collect();
        let attached = if let Some(physics) = physics {
            let placed = physics.add_body_placements(id, placements.clone());
            if placed == 0 {
                physics.remove_body(id);
                return None;
            }
            physics.set_body_transform(id, position, rotation, scale);
            true
        } else {
            false
        };
        self.physics_only.insert(
            id,
            PhysicsOnlyCollider {
                placements,
                position,
                rotation,
                scale,
                attached,
            },
        );
        Some(PhysicsColliderHandle {
            registry: self.physics_registry,
            id,
        })
    }

    /// Moves a physics-only collider (stored pending poses move too, unattached ones included).
    pub fn set_physics_collider_transform(
        &mut self,
        handle: PhysicsColliderHandle,
        position: Vec3,
        rotation: [f32; 4],
        scale: Option<Vec3>,
        physics: Option<&mut PhysicsWorld>,
    ) -> bool {
        if handle.registry != self.physics_registry {
            return false;
        }
        let rotation = match valid_collider_pose(position, rotation, scale) {
            Some(rotation) => rotation,
            None => return false,
        };
        let Some(entry) = self.physics_only.get_mut(&handle.id) else {
            return false;
        };
        entry.position = position;
        entry.rotation = rotation;
        entry.scale = scale;
        if entry.attached
            && let Some(physics) = physics
        {
            physics.set_body_transform(handle.id, position, rotation, scale);
        }
        true
    }

    /// Removes a physics-only collider's body and registry entry.
    pub fn destroy_physics_collider(
        &mut self,
        handle: PhysicsColliderHandle,
        physics: Option<&mut PhysicsWorld>,
    ) -> bool {
        if handle.registry != self.physics_registry {
            return false;
        }
        let Some(entry) = self.physics_only.remove(&handle.id) else {
            return false;
        };
        if entry.attached
            && let Some(physics) = physics
        {
            physics.remove_body(handle.id);
        }
        true
    }

    /// Removes every physics-only collider (round restart removes the whole custom world).
    pub fn clear_physics_colliders(&mut self, physics: Option<&mut PhysicsWorld>) -> usize {
        let count = self.physics_only.len();
        if let Some(physics) = physics {
            self.remove_attached_colliders(physics);
        }
        self.physics_only.clear();
        count
    }

    pub fn physics_collider_count(&self) -> usize {
        self.physics_only.len()
    }

    pub fn has_physics_collider(&self, handle: PhysicsColliderHandle) -> bool {
        handle.registry == self.physics_registry && self.physics_only.contains_key(&handle.id)
    }

    /// The toy's colliders in its own space, or none when it has no server-side collision.
    fn body_placements(
        &self,
        physics: &mut PhysicsWorld,
        net_id: u32,
        toy: &Toy,
    ) -> Vec<ColliderPlacement> {
        let layer = |name: &str| {
            self.colliders
                .as_ref()
                .and_then(|c| c.layers.iter().position(|l| l == name))
                .map(|i| i as u8)
                .unwrap_or(0)
        };
        match toy.kind {
            ToyKind::PrimitiveObject => {
                let Some(p) = toy.primitive else {
                    return Vec::new();
                };
                // `SetFlags`: the collider exists only while `Collidable` is set.
                if p.flags & PRIMITIVE_COLLIDABLE == 0 {
                    return Vec::new();
                }
                let Some(name) = PRIMITIVE_TYPES.get(p.kind as usize) else {
                    return Vec::new();
                };
                let layers = toy.blocker.map_or(&["Default"][..], Blocker::layers);
                let bodies = |shape: Shape| {
                    let body = |name: &&str| {
                        let placement = ColliderPlacement::new((
                            shape,
                            sl_physics::math::Affine::IDENTITY,
                            layer(name),
                            false,
                            net_id,
                            net_id,
                        ));
                        match toy.shear {
                            Some([x, y, z]) => {
                                placement.transformed(&sl_physics::math::Affine::from_rows(&[
                                    x[0], y[0], z[0], 0.0, //
                                    x[1], y[1], z[1], 0.0, //
                                    x[2], y[2], z[2], 0.0,
                                ]))
                            }
                            None => placement,
                        }
                    };
                    layers.iter().map(body).collect()
                };
                // Cube uses a BoxCollider; the rest a MeshCollider of Unity's primitive mesh.
                if *name == "Cube" {
                    return bodies(Shape::Box);
                }
                let Some(file) = &self.colliders else {
                    return Vec::new();
                };
                let Some(&index) = file.primitive_meshes.get(*name) else {
                    return Vec::new();
                };
                let Some(mesh) = physics.shared_mesh(file, index) else {
                    return Vec::new();
                };
                bodies(Shape::Mesh(mesh))
            }
            ToyKind::Capybara => {
                if !toy.capybara_collisions {
                    return Vec::new();
                }
                let Some(file) = &self.colliders else {
                    return Vec::new();
                };
                physics
                    .body_placements_with_metadata(file, "toy:CapybaraToy", net_id, net_id)
                    .unwrap_or_default()
            }
            ToyKind::SportTarget
            | ToyKind::DboyTarget
            | ToyKind::BinaryTarget
            | ToyKind::EzArmCamera
            | ToyKind::EzCamera
            | ToyKind::HczCamera
            | ToyKind::LczCamera
            | ToyKind::SzCamera => {
                let Some(file) = &self.colliders else {
                    return Vec::new();
                };
                physics
                    .body_placements_with_metadata(
                        file,
                        &format!("toy:{}", toy.kind.prefab()),
                        net_id,
                        net_id,
                    )
                    .unwrap_or_default()
            }
            ToyKind::InvisibleInteractable => {
                // `SetCollider` builds the shape at runtime on layer
                // `InteractableNoPlayerCollision` (9): players pass through, but the
                // interaction raycast and searches still find it.
                if toy.searchable.is_none() {
                    return Vec::new();
                }
                let layer = layer("InteractableNoPlayerCollision");
                let shape = self.interactable_shape(toy);
                vec![ColliderPlacement::new((
                    shape,
                    sl_physics::math::Affine::IDENTITY,
                    layer,
                    false,
                    net_id,
                    net_id,
                ))]
            }
            _ => Vec::new(),
        }
    }

    /// `InvisibleInteractableToy.SetCollider`'s runtime shape, from the `Shape` SyncVar.
    fn interactable_shape(&self, toy: &Toy) -> Shape {
        // The Shape SyncVar is read back from the object; the spawn argument set it.
        match toy.searchable_shape {
            1 => Shape::Sphere {
                center: [0.0; 3],
                radius: 0.5,
            },
            2 => Shape::Capsule {
                a: [0.0, -0.5, 0.0],
                b: [0.0, 0.5, 0.0],
                radius: 0.5,
            },
            _ => Shape::Box,
        }
    }

    /// `NetworkServer.Destroy` of a toy. Returns its `CommandName`.
    pub fn destroy(
        &mut self,
        net_id: u32,
        world: &mut World,
        waypoints: &mut Waypoints,
        server: &mut MirrorServer,
        now: f64,
    ) -> Option<String> {
        self.destroy_with_physics(net_id, world, waypoints, None, server, now)
    }

    /// `NetworkServer.Destroy`, also removing the toy's collision body.
    pub fn destroy_with_physics(
        &mut self,
        net_id: u32,
        world: &mut World,
        waypoints: &mut Waypoints,
        physics: Option<&mut PhysicsWorld>,
        server: &mut MirrorServer,
        now: f64,
    ) -> Option<String> {
        let toy = self.toys.remove(&net_id)?;
        if let Some(id) = toy.waypoint {
            waypoints.remove_toy_waypoint(id);
        }
        if toy.body
            && let Some(physics) = physics
        {
            physics.remove_body(net_id);
        }
        // Children unparent when their parent is destroyed (`UpdateParent` on the client).
        let children: Vec<u32> = self
            .toys
            .iter()
            .filter(|(_, t)| t.parent == net_id)
            .map(|(id, _)| *id)
            .collect();
        for child in children {
            self.set_parent(child, 0, world, waypoints, None, server, now);
        }
        let abandoned: Vec<ConnectionId> = self
            .searches
            .iter()
            .filter(|(_, s)| s.target == net_id)
            .map(|(c, _)| *c)
            .collect();
        for conn in abandoned {
            self.cancel(conn, world, server, now);
        }
        let command = self
            .templates
            .get(&toy.kind)
            .map(|t| t.command.clone())
            .unwrap_or_default();
        world.destroy(server, net_id, now);
        Some(command)
    }

    /// The toy's world pose: its local pose under its parent's world pose, or its own. A parent
    /// that is not a toy (a door, an elevator chamber, a player) contributes the pose its
    /// networked object carries in `world`.
    pub fn world_pose(&self, net_id: u32, world: &World) -> Option<(Vec3, [f32; 4], Vec3)> {
        let toy = self.toys.get(&net_id)?;
        Some(self.resolve_pose(toy, world))
    }

    fn resolve_pose(&self, toy: &Toy, world: &World) -> (Vec3, [f32; 4], Vec3) {
        if toy.parent == 0 {
            return (toy.position, toy.rotation, toy.scale);
        }
        let transform = self.world_transform(toy, world);
        (
            transform.position,
            transform.rotation,
            transform.lossy_scale(),
        )
    }

    /// The toy's transform under its parents (`SetParent` with `worldPositionStays: false`).
    fn world_transform(&self, toy: &Toy, world: &World) -> Transform {
        // A parent chain; guard against cycles (the game forbids them, but be safe).
        let mut poses = vec![(toy.position, toy.rotation, toy.scale)];
        let mut parent = toy.parent;
        while parent != 0 && poses.len() <= 32 {
            let (pose, next) = match self.toys.get(&parent) {
                Some(p) => ((p.position, p.rotation, p.scale), p.parent),
                // `ServerParentId` names any NetworkIdentity; a non-toy parent's pose is the
                // object's own (the map's objects do not move, chambers are posed by elevators).
                None => match world.get(parent) {
                    Some(object) => ((object.position, object.rotation, object.scale), 0),
                    None => break,
                },
            };
            poses.push(pose);
            parent = next;
        }
        let (position, rotation, scale) = poses.pop().expect("the toy's own");
        poses.into_iter().rev().fold(
            Transform::new(position, rotation, scale),
            |parent, (position, rotation, scale)| parent.turned_child(position, rotation, scale),
        )
    }

    /// Where its body goes. The shape of a sheared one already has its scale.
    fn body_pose(&self, toy: &Toy, world: &World) -> (Vec3, [f32; 4], Vec3) {
        let (position, rotation, scale) = self.resolve_pose(toy, world);
        let scale = if toy.shear.is_some() { [1.0; 3] } else { scale };
        (position, rotation, scale)
    }

    /// Moves a toy's body to where the toy is now, or makes a new one when its shape is not the
    /// same any more.
    fn move_body(&mut self, net_id: u32, world: &World, physics: &mut PhysicsWorld) {
        let Some(toy) = self.toys.get(&net_id).filter(|toy| toy.body) else {
            return;
        };
        let shear = (toy.parent != 0)
            .then(|| self.world_transform(toy, world).shear())
            .flatten();
        let same = match (toy.shear, shear) {
            (None, None) => true,
            (Some(old), Some(new)) => old
                .iter()
                .flatten()
                .zip(new.iter().flatten())
                .all(|(a, b)| (a - b).abs() <= a.abs().max(1.0) * 1e-4),
            _ => false,
        };
        if same {
            let (position, rotation, scale) = self.body_pose(toy, world);
            physics.set_body_transform(net_id, position, rotation, Some(scale));
        } else {
            self.rebuild_body(net_id, world, Some(physics));
        }
    }

    /// The world point distance checks measure to for one of the toy's colliders.
    pub fn collider_point(&self, net_id: u32, collider_id: u8, world: &World) -> Option<Vec3> {
        let toy = self.toys.get(&net_id)?;
        let template = self.templates.get(&toy.kind)?;
        let collider = template
            .template
            .colliders
            .iter()
            .find(|c| c.collider_id == collider_id)?;
        let (position, rotation, _) = self.resolve_pose(toy, world);
        Some(add(position, rotate(rotation, collider.point)))
    }

    /// `StandardDistanceVerification.ServerCanInteract`'s distance check.
    pub fn in_interact_range(
        &self,
        net_id: u32,
        collider_id: u8,
        feet: Vec3,
        world: &World,
    ) -> bool {
        self.collider_point(net_id, collider_id, world)
            .is_some_and(|p| sqr_distance(feet, p) <= INTERACT_DISTANCE * INTERACT_DISTANCE)
    }

    /// `ShootingTarget.ServerInteract` and `InvisibleInteractableToy.ServerInteract`.
    #[allow(clippy::too_many_arguments)]
    pub fn interact(
        &mut self,
        conn: ConnectionId,
        net_id: u32,
        collider_id: u8,
        permitted: bool,
        world: &mut World,
        waypoints: &mut Waypoints,
        physics: Option<&mut PhysicsWorld>,
        server: &mut MirrorServer,
        now: f64,
    ) -> Interact {
        let Some(toy) = self.toys.get(&net_id) else {
            return Interact::NoCollider;
        };
        let (kind, admin, searchable, mut target, component) = (
            toy.kind,
            toy.admin,
            toy.searchable,
            toy.target,
            toy.component,
        );
        let Some(template) = self.templates.get(&kind) else {
            return Interact::NoCollider;
        };
        if !template
            .template
            .colliders
            .iter()
            .any(|c| c.collider_id == collider_id)
        {
            return Interact::NoCollider;
        }
        if let Some(searchable) = searchable {
            if searchable.duration <= 0.0 {
                self.events.push(ToyEvent {
                    toy: net_id,
                    admin,
                    actor: conn,
                    suffix: "OnInteraction",
                });
            }
            return Interact::Handled;
        }
        let Some(button) = TargetButton::from_id(collider_id) else {
            return Interact::Handled;
        };
        let Some(target) = target.as_mut() else {
            return Interact::Handled;
        };
        if !permitted {
            return Interact::Handled;
        }
        match button {
            TargetButton::Remove => {
                self.destroy_with_physics(net_id, world, waypoints, physics, server, now);
                return Interact::Destroyed;
            }
            TargetButton::GlobalResults => {
                target.sync_mode = !target.sync_mode;
                if let Some(toy) = self.toys.get_mut(&net_id) {
                    toy.target = Some(*target);
                }
                // `Network_syncMode` is a SyncVar; `TargetRpcSendInfo` is only sent by the other
                // buttons.
                self.set_target_var(net_id, "_syncMode", json!(target.sync_mode), world);
                return Interact::Handled;
            }
            _ => {}
        }
        // `if (_syncMode && !ply.isLocalPlayer)`.
        if !target.sync_mode || conn == HOST_CONNECTION {
            return Interact::Handled;
        }
        match button {
            TargetButton::IncreaseHp => target.max_hp = (target.max_hp * 2).clamp(1, 256),
            TargetButton::DecreaseHp => target.max_hp /= 2,
            TargetButton::IncreaseResetTime => {
                target.auto_destroy_time = (target.auto_destroy_time + 1).min(10)
            }
            TargetButton::DecreaseResetTime => {
                target.auto_destroy_time = (target.auto_destroy_time - 1).max(0)
            }
            // `ClearTarget` only clears the client's visual hits.
            TargetButton::ManualReset | TargetButton::Remove | TargetButton::GlobalResults => {}
        }
        if let Some(toy) = self.toys.get_mut(&net_id) {
            toy.target = Some(*target);
        }
        self.rpc_send_info(
            net_id,
            component,
            target.max_hp,
            target.auto_destroy_time,
            world,
            server,
            now,
        );
        Interact::Handled
    }

    fn set_target_var(&self, net_id: u32, name: &str, value: Value, world: &mut World) {
        self.set_var(net_id, name, value, world);
    }

    /// Sets a SyncVar on the toy's `AdminToyBase` component by name.
    fn set_var(&self, net_id: u32, name: &str, value: Value, world: &mut World) -> bool {
        let Some(toy) = self.toys.get(&net_id) else {
            return false;
        };
        let Some(template) = self.templates.get(&toy.kind) else {
            return false;
        };
        let Some(object) = world.get_mut(net_id) else {
            return false;
        };
        set_sync_var(
            self.schema(),
            &template.template,
            object,
            toy.kind.script(),
            name,
            value,
        )
        .unwrap_or(false)
    }

    /// `AdminToyBase.NetworkPosition/NetworkRotation/NetworkScale`: the local pose, synced and
    /// applied to the collision body. The world pose follows the parent chain.
    #[allow(clippy::too_many_arguments)]
    pub fn set_transform(
        &mut self,
        net_id: u32,
        position: Option<Vec3>,
        rotation: Option<[f32; 4]>,
        scale: Option<Vec3>,
        world: &mut World,
        waypoints: &mut Waypoints,
        physics: Option<&mut PhysicsWorld>,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let mut physics = physics;
        let Some(toy) = self.toys.get_mut(&net_id) else {
            return false;
        };
        if let Some(p) = position {
            if !p.iter().all(|v| v.is_finite()) {
                return false;
            }
            toy.position = p;
        }
        if let Some(r) = rotation {
            if !r.iter().all(|v| v.is_finite()) {
                return false;
            }
            toy.rotation = crate::geometry::normalize_quaternion(r);
        }
        if let Some(s) = scale {
            if !s.iter().all(|v| v.is_finite()) {
                return false;
            }
            toy.scale = s;
        }
        let (position, rotation, scale) = (toy.position, toy.rotation, toy.scale);
        let wakes = toy.rests && toy.moved.replace(now).is_none();
        let waypoint = toy.waypoint;
        let is_static = toy.is_static;
        let priority = self.waypoint_priority(net_id);
        let size = self.waypoint_size(net_id);
        if wakes {
            self.moving.push(net_id);
            self.set_var(net_id, "IsStatic", json!(false), world);
        }
        self.set_var(net_id, "Position", vec3_json(position), world);
        self.set_var(net_id, "Rotation", quat_json(rotation), world);
        self.set_var(net_id, "Scale", vec3_json(scale), world);
        // The world pose for the collision body and the waypoint.
        let (world_pos, world_rot, world_scale) = self
            .toys
            .get(&net_id)
            .map(|t| self.resolve_pose(t, world))
            .unwrap_or((position, rotation, scale));
        if let Some(object) = world.get_mut(net_id) {
            object.position = world_pos;
            object.rotation = world_rot;
            object.scale = world_scale;
        }
        if let Some(physics) = physics.as_deref_mut() {
            self.move_body(net_id, world, physics);
        }
        if let Some(id) = waypoint {
            waypoints.set_toy_waypoint_params(id, priority, is_static);
            waypoints.set_toy_waypoint_size(id, size);
            waypoints.move_toy_waypoint(id, world_pos, world_rot);
        }
        // Children follow the parent's new world pose.
        self.mark_children_dirty(net_id);
        self.refresh_dirty_poses(world, waypoints, physics, server, now);
        true
    }

    /// Where a placed toy has to go, as [`Self::set_transform`] wants it.
    pub fn local_position(&self, net_id: u32, position: Vec3, world: &World) -> Vec3 {
        let parent = self.toys.get(&net_id).map_or(0, |toy| toy.parent);
        // One that is sheared is told its pose under the other toy.
        if self.toys.contains_key(&parent) {
            return position;
        }
        let origin = world.get(parent).map_or([0.0; 3], |parent| parent.position);
        std::array::from_fn(|i| position[i] - origin[i])
    }

    /// `AdminToyBase.NetworkMovementSmoothing`.
    pub fn set_smoothing(&mut self, net_id: u32, smoothing: u8, world: &mut World) -> bool {
        let Some(toy) = self.toys.get_mut(&net_id) else {
            return false;
        };
        toy.smoothing = smoothing;
        self.set_var(net_id, "MovementSmoothing", json!(smoothing), world)
    }

    /// `AdminToyBase.NetworkIsStatic`.
    pub fn set_static(
        &mut self,
        net_id: u32,
        is_static: bool,
        world: &mut World,
        waypoints: &mut Waypoints,
    ) -> bool {
        let Some(toy) = self.toys.get_mut(&net_id) else {
            return false;
        };
        toy.is_static = is_static;
        toy.rests = false;
        if let Some(id) = toy.waypoint {
            let priority = self.waypoint_priority(net_id);
            waypoints.set_toy_waypoint_params(id, priority, is_static);
        }
        self.set_var(net_id, "IsStatic", json!(is_static), world)
    }

    /// `AdminToyBase.OnTransformParentChanged` → `RpcChangeParent`. The toy keeps its local pose
    /// (`worldPositionStays: false`); its world pose follows the new parent.
    #[allow(clippy::too_many_arguments)]
    pub fn set_parent(
        &mut self,
        net_id: u32,
        parent: u32,
        world: &mut World,
        waypoints: &mut Waypoints,
        physics: Option<&mut PhysicsWorld>,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let mut physics = physics;
        // `ServerParentId` names any NetworkIdentity (a toy, a door, a chamber, a player);
        // an unknown id or self-parenting is refused.
        if parent != 0 && (world.get(parent).is_none() || parent == net_id) {
            return false;
        }
        // Reject cycles: the new parent must not descend from this toy.
        let mut ancestor = parent;
        let mut depth = 0;
        while ancestor != 0 && depth < 32 {
            if ancestor == net_id {
                return false;
            }
            ancestor = self.toys.get(&ancestor).map_or(0, |t| t.parent);
            depth += 1;
        }
        let Some(toy) = self.toys.get_mut(&net_id) else {
            return false;
        };
        if toy.parent == parent {
            return true;
        }
        toy.parent = parent;
        self.parented.insert(net_id);
        self.parents.insert(parent);
        let component = toy.component;
        // The initial-state tail carries the parent id for late joiners.
        if let Some(object) = world.get_mut(net_id)
            && let Some(state) = object.components.get_mut(component)
        {
            let tail = &mut state.state_mut().initial_tail;
            if tail.len() >= 4 {
                tail[..4].copy_from_slice(&parent.to_le_bytes());
            }
        }
        let mut payload = NetworkWriter::new();
        payload.write_u32(parent);
        world.send_rpc(
            server,
            RemoteCall {
                net_id,
                component_index: component as u8,
                function_hash: function_hash(RPC_CHANGE_PARENT),
                payload: payload.into_bytes(),
            },
            true,
            RELIABLE,
            now,
        );
        // Re-apply the world pose under the new parent.
        let (position, rotation, scale) = self
            .toys
            .get(&net_id)
            .map(|t| self.resolve_pose(t, world))
            .unwrap_or(([0.0; 3], [0.0, 0.0, 0.0, 1.0], [1.0; 3]));
        if let Some(object) = world.get_mut(net_id) {
            object.position = position;
            object.rotation = rotation;
            object.scale = scale;
        }
        if let Some(physics) = physics.as_deref_mut() {
            self.move_body(net_id, world, physics);
        }
        if let Some(id) = self.toys.get(&net_id).and_then(|t| t.waypoint) {
            waypoints.move_toy_waypoint(id, position, rotation);
        }
        self.mark_children_dirty(net_id);
        self.refresh_dirty_poses(world, waypoints, physics, server, now);
        true
    }

    fn mark_children_dirty(&mut self, parent: u32) {
        if !self.parents.contains(&parent) {
            return;
        }
        for &id in &self.parented {
            let child = self.toys.get(&id).is_some_and(|toy| toy.parent == parent);
            if child && !self.dirty_pose.contains(&id) {
                self.dirty_pose.push(id);
            }
        }
    }

    /// Recomputes the world poses of toys whose parent moved, updating their bodies and waypoints.
    fn refresh_dirty_poses(
        &mut self,
        world: &mut World,
        waypoints: &mut Waypoints,
        mut physics: Option<&mut PhysicsWorld>,
        _server: &mut MirrorServer,
        _now: f64,
    ) {
        let dirty = std::mem::take(&mut self.dirty_pose);
        for net_id in dirty {
            let Some(toy) = self.toys.get(&net_id) else {
                continue;
            };
            let (position, rotation, scale) = self.resolve_pose(toy, world);
            let waypoint = toy.waypoint;
            if let Some(object) = world.get_mut(net_id) {
                object.position = position;
                object.rotation = rotation;
                object.scale = scale;
            }
            if let Some(physics) = physics.as_deref_mut() {
                self.move_body(net_id, world, physics);
            }
            if let Some(id) = waypoint {
                waypoints.move_toy_waypoint(id, position, rotation);
            }
            self.mark_children_dirty(net_id);
        }
    }

    fn waypoint_priority(&self, net_id: u32) -> f32 {
        self.toys.get(&net_id).map_or(0.0, |t| t.waypoint_priority)
    }

    fn waypoint_size(&self, net_id: u32) -> Vec3 {
        self.toys
            .get(&net_id)
            .map_or([MAX_BOUNDS; 3], |t| t.waypoint_size)
    }

    #[allow(clippy::too_many_arguments)]
    fn rpc_send_info(
        &self,
        net_id: u32,
        component: usize,
        max_hp: i32,
        auto_destroy_time: i32,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let mut payload = NetworkWriter::new();
        payload.write_i32(max_hp).write_i32(auto_destroy_time);
        world.send_rpc(
            server,
            RemoteCall {
                net_id,
                component_index: component as u8,
                function_hash: function_hash(RPC_SEND_INFO),
                payload: payload.into_bytes(),
            },
            true,
            RELIABLE,
            now,
        );
    }

    /// The nearest shooting target along the ray (its root `BoxCollider`).
    pub fn raycast_target(
        &self,
        origin: Vec3,
        dir: Vec3,
        max: f32,
        world: &World,
    ) -> Option<(u32, f32, Vec3)> {
        let mut best: Option<(u32, f32)> = None;
        for (&net_id, toy) in &self.toys {
            if toy.target.is_none() {
                continue;
            }
            let Some(template) = self.templates.get(&toy.kind) else {
                continue;
            };
            let settings = &template.template.behaviours[toy.component].settings;
            let center = settings
                .get("_colliderCenter")
                .and_then(json_vec3)
                .unwrap_or([0.0; 3]);
            let size = settings
                .get("_colliderSize")
                .and_then(json_vec3)
                .unwrap_or([0.0; 3]);
            if size.iter().all(|v| *v <= 0.0) {
                continue;
            }
            let (position, rotation, toy_scale) = self.resolve_pose(toy, world);
            let center = add(position, rotate(rotation, center));
            let half = scale(
                [
                    size[0] * toy_scale[0],
                    size[1] * toy_scale[1],
                    size[2] * toy_scale[2],
                ],
                0.5,
            );
            if let Some(distance) = ray_obb(origin, dir, center, half, rotation, max)
                && best.is_none_or(|b| distance < b.1)
            {
                best = Some((net_id, distance));
            }
        }
        best.map(|(net_id, distance)| (net_id, distance, add(origin, scale(dir, distance))))
    }

    /// `ShootingTarget.Damage`: the bullseye distance report, sent before the damage is applied.
    #[allow(clippy::too_many_arguments)]
    pub fn damage_target(
        &self,
        net_id: u32,
        damage: f32,
        exact_hit: Vec3,
        attacker_feet: Vec3,
        attacker: ConnectionId,
        handler: &DamageHandler,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let Some(toy) = self.toys.get(&net_id) else {
            return false;
        };
        let Some(target) = toy.target else {
            return false;
        };
        let (position, rotation, _) = self.resolve_pose(toy, world);
        let bulls_eye = add(position, rotate(rotation, target.bulls_eye));
        let distance = sqr_distance(attacker_feet, bulls_eye).sqrt();
        let mut w = NetworkWriter::new();
        w.write_f32(damage).write_f32(distance);
        w.write_f32(exact_hit[0])
            .write_f32(exact_hit[1])
            .write_f32(exact_hit[2]);
        handler.write_handler(&mut w, [0.0; 3]);
        let payload = w.into_bytes();
        for conn in players.connections() {
            if conn == HOST_CONNECTION {
                continue;
            }
            if !target.sync_mode && conn != attacker {
                continue;
            }
            world.send_target_rpc(
                server,
                RemoteCall {
                    net_id,
                    component_index: toy.component as u8,
                    function_hash: function_hash(TARGET_RPC_RECEIVE_DATA),
                    payload: payload.clone(),
                },
                Some(conn),
                RELIABLE,
                now,
            );
        }
        true
    }

    /// Whether the net id is an `InvisibleInteractableToy` (`ISearchable`).
    pub fn is_searchable_toy(&self, net_id: u32) -> bool {
        self.toys
            .get(&net_id)
            .is_some_and(|t| t.searchable.is_some())
    }

    /// `ISearchable.CanSearch`.
    pub fn can_search(&self, net_id: u32) -> bool {
        self.toys
            .get(&net_id)
            .and_then(|t| t.searchable)
            .is_some_and(|s| s.duration > 0.0 && !s.locked)
    }

    pub fn active_id(&self, conn: ConnectionId) -> Option<u8> {
        self.searches.get(&conn).map(|s| s.id)
    }

    /// `SearchSessionPipe.ReceiveRequest` for an `InvisibleInteractableToy`; returns whether a
    /// search started. Without `allowed` only the toy's owner hears of it.
    #[allow(clippy::too_many_arguments)]
    pub fn start_search(
        &mut self,
        conn: ConnectionId,
        request_id: u8,
        target: u32,
        allowed: bool,
        roles: &HashMap<ConnectionId, PlayerRole>,
        world: &World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let Some(searchable) = self.toys.get(&target).and_then(|t| t.searchable) else {
            SearchMessage::invalidate(server, conn, request_id, now);
            return false;
        };
        // `InvisibleInteractableToy.ServerValidateRequest`: `CanSearch`, before the rate limiter.
        if searchable.duration <= 0.0 || searchable.locked {
            SearchMessage::invalidate(server, conn, request_id, now);
            return false;
        }
        if self
            .last_request
            .get(&conn)
            .is_some_and(|last| now - last < 0.1)
        {
            SearchMessage::invalidate(server, conn, request_id, now);
            return false;
        }
        self.last_request.insert(conn, now);
        let Some(toy) = self.toys.get(&target) else {
            SearchMessage::invalidate(server, conn, request_id, now);
            return false;
        };
        let (admin, position) = (toy.admin, self.resolve_pose(toy, world).0);
        let in_range = roles
            .get(&conn)
            .is_some_and(|r| sqr_distance(r.position, position) <= SEARCH_DISTANCE_SQR);
        if !allowed {
            if in_range {
                self.events.push(ToyEvent {
                    toy: target,
                    admin,
                    actor: conn,
                    suffix: "OnAccessDenied",
                });
            }
            SearchMessage::invalidate(server, conn, request_id, now);
            return false;
        }
        self.events.push(ToyEvent {
            toy: target,
            admin,
            actor: conn,
            suffix: "OnSearching",
        });
        if !in_range {
            // `ValidateStart` failed: `SearchSessionPipe.Invalidate` aborts the request it still
            // holds and tells the client.
            SearchMessage::invalidate(server, conn, request_id, now);
            self.abort_event(target, conn);
            return false;
        }
        if let Some(previous) = self.searches.remove(&conn) {
            SearchMessage::invalidate(server, conn, previous.id, now);
            self.abort_event(previous.target, conn);
        }
        let finish = now + f64::from(searchable.duration);
        self.searches.insert(
            conn,
            ToySearch {
                id: request_id,
                target,
                finish,
            },
        );
        SearchMessage::promise(server, conn, target, now, finish);
        true
    }

    /// `SearchSessionPipe.HandleAbort` for a toy search.
    pub fn on_invalidation(
        &mut self,
        conn: ConnectionId,
        id: u8,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        if self.searches.get(&conn).is_some_and(|s| s.id == id) {
            self.cancel(conn, world, server, now);
        }
    }

    /// `SessionPipe.Invalidate`: abort the active search and tell the client.
    pub fn cancel(
        &mut self,
        conn: ConnectionId,
        _world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        if let Some(search) = self.searches.remove(&conn) {
            SearchMessage::invalidate(server, conn, search.id, now);
            self.abort_event(search.target, conn);
        }
    }

    /// `OnSearchAborted` for a target that still exists.
    fn abort_event(&mut self, target: u32, actor: ConnectionId) {
        if let Some(toy) = self.toys.get(&target) {
            self.events.push(ToyEvent {
                toy: target,
                admin: toy.admin,
                actor,
                suffix: "OnSearchAborted",
            });
        }
    }

    /// `SearchCoordinator.Update` for toy searches: distance checks, then completion.
    pub fn update(
        &mut self,
        roles: &HashMap<ConnectionId, PlayerRole>,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let pending: Vec<(ConnectionId, ToySearch)> =
            self.searches.iter().map(|(&c, &s)| (c, s)).collect();
        for (conn, search) in pending {
            let Some(toy) = self.toys.get(&search.target) else {
                self.searches.remove(&conn);
                continue;
            };
            let position = self.resolve_pose(toy, world).0;
            let in_range = roles
                .get(&conn)
                .is_some_and(|r| sqr_distance(r.position, position) <= SEARCH_DISTANCE_SQR);
            if !in_range {
                self.cancel(conn, world, server, now);
                continue;
            }
            if now < search.finish {
                continue;
            }
            self.searches.remove(&conn);
            let admin = toy.admin;
            self.events.push(ToyEvent {
                toy: search.target,
                admin,
                actor: conn,
                suffix: "OnSearched",
            });
        }
    }

    /// Drop the connection's search state without notifying it.
    pub fn forget(&mut self, conn: ConnectionId) {
        self.last_request.remove(&conn);
        self.searches.remove(&conn);
    }

    pub fn take_events(&mut self) -> Vec<ToyEvent> {
        std::mem::take(&mut self.events)
    }

    /// Every spawned toy's net id, for round-restart cleanup.
    pub fn ids(&self) -> Vec<u32> {
        self.toys.keys().copied().collect()
    }

    /// `Scp079InteractableBase.SyncId` of a camera toy.
    pub fn camera_sync_id(&self, net_id: u32) -> Option<u16> {
        let toy = self.toys.get(&net_id)?;
        toy.kind.is_camera().then_some(toy.camera_sync_id)
    }

    /// `Scp079CameraToy.NetworkRoom`, by the room's `MainCoords`.
    pub fn set_camera_room(&self, net_id: u32, room: [i8; 3], world: &mut World) -> bool {
        self.camera_sync_id(net_id).is_some()
            && self.set_var(net_id, "Room", json!(room.to_vec()), world)
    }

    /// Every spawned camera toy: its net id, claimed SyncId, label and axis constraints.
    pub fn camera_toys(&self) -> Vec<CameraToyInfo> {
        let mut out = Vec::new();
        for (&net_id, toy) in &self.toys {
            if !toy.kind.is_camera() {
                continue;
            }
            let Some(template) = self.templates.get(&toy.kind) else {
                continue;
            };
            let settings = &template.template.behaviours[template.component].settings;
            let label = toy.camera_label.clone().unwrap_or_else(|| {
                let own = settings.get("Label").and_then(Value::as_str);
                own.unwrap_or_default().to_owned()
            });
            let constraint = |key: &str| {
                let v = settings.get(key);
                (
                    v.and_then(|v| v.get("x"))
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0) as f32,
                    v.and_then(|v| v.get("y"))
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0) as f32,
                )
            };
            out.push((
                net_id,
                toy.camera_sync_id,
                label,
                constraint("VerticalConstraint"),
                constraint("HorizontalConstraint"),
                constraint("ZoomConstraint"),
            ));
        }
        out.sort_unstable_by_key(|(id, ..)| *id);
        out
    }

    /// Whether the toy is a `PrimitiveObjectToy`.
    pub fn is_primitive(&self, net_id: u32) -> bool {
        self.toys
            .get(&net_id)
            .is_some_and(|t| t.kind == ToyKind::PrimitiveObject)
    }

    /// Whether the toy is a `LightSourceToy`.
    pub fn is_light(&self, net_id: u32) -> bool {
        self.toys
            .get(&net_id)
            .is_some_and(|t| t.kind == ToyKind::LightSource)
    }

    /// `PrimitiveObjectToy.NetworkPrimitiveType`: the shape, rebuilt as a collision body.
    pub fn set_primitive_type(
        &mut self,
        net_id: u32,
        primitive_type: i32,
        world: &mut World,
        physics: Option<&mut PhysicsWorld>,
    ) -> bool {
        if !(0..PRIMITIVE_TYPES.len() as i32).contains(&primitive_type) {
            return false;
        }
        let Some(toy) = self.toys.get_mut(&net_id) else {
            return false;
        };
        let Some(p) = toy.primitive.as_mut() else {
            return false;
        };
        p.kind = primitive_type;
        self.set_var(net_id, "PrimitiveType", json!(primitive_type), world);
        self.rebuild_body(net_id, world, physics);
        true
    }

    /// `PrimitiveObjectToy.NetworkMaterialColor`.
    pub fn set_primitive_color(&mut self, net_id: u32, color: [f32; 4], world: &mut World) -> bool {
        if !color.iter().all(|v| v.is_finite()) {
            return false;
        }
        if !self.is_primitive(net_id) {
            return false;
        }
        self.set_var(net_id, "MaterialColor", color_json(color), world)
    }

    /// `PrimitiveObjectToy.NetworkPrimitiveFlags`: visibility and collision are independent.
    pub fn set_primitive_flags(
        &mut self,
        net_id: u32,
        flags: u8,
        world: &mut World,
        physics: Option<&mut PhysicsWorld>,
    ) -> bool {
        let Some(toy) = self.toys.get_mut(&net_id) else {
            return false;
        };
        let Some(p) = toy.primitive.as_mut() else {
            return false;
        };
        p.flags = flags;
        self.set_var(net_id, "PrimitiveFlags", json!(flags), world);
        self.rebuild_body(net_id, world, physics);
        true
    }

    /// Makes toys static again that have stood still for [`REST_AFTER`].
    pub fn rest(&mut self, world: &mut World, now: f64) {
        let mut moving = std::mem::take(&mut self.moving);
        moving.retain(|&id| {
            let Some(toy) = self.toys.get_mut(&id).filter(|toy| toy.rests) else {
                return false;
            };
            if toy.moved.is_some_and(|moved| now - moved < REST_AFTER) {
                return true;
            }
            toy.moved = None;
            self.set_var(id, "IsStatic", json!(true), world);
            false
        });
        self.moving = moving;
    }

    /// `PlayerBlockerObject.UpdateVisibility`: a client predicts its own movement, so a blocker
    /// that lets its role through must not exist there.
    pub fn update_blockers(
        &mut self,
        roles: &HashMap<ConnectionId, PlayerRole>,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        self.blockers.retain(|id, _| self.toys.contains_key(id));
        for (&id, &open) in &self.blockers {
            for (&conn, role) in roles {
                if conn != HOST_CONNECTION {
                    let hidden = open & role_bit(role.role) != 0;
                    world.set_hidden_from(server, id, conn, hidden, now);
                }
            }
        }
    }

    /// Re-creates the toy's collision body after its shape or flags changed.
    fn rebuild_body(&mut self, net_id: u32, world: &World, physics: Option<&mut PhysicsWorld>) {
        let shear = self
            .toys
            .get(&net_id)
            .and_then(|toy| self.world_transform(toy, world).shear());
        let Some(toy) = self.toys.get_mut(&net_id) else {
            return;
        };
        toy.shear = shear;
        let toy = &self.toys[&net_id];
        let had_body = toy.body;
        let (position, rotation, scale) = self.body_pose(toy, world);
        let Some(physics) = physics else {
            return;
        };
        if had_body {
            physics.remove_body(net_id);
        }
        let placements = self.body_placements(physics, net_id, toy);
        let has_body = !placements.is_empty();
        if has_body {
            physics.add_body_placements(net_id, placements);
            physics.set_body_transform(net_id, position, rotation, Some(scale));
            physics.open_to_roles(net_id, toy.blocker.map_or(0, |b| b.roles));
        }
        if let Some(toy) = self.toys.get_mut(&net_id) {
            toy.body = has_body;
        }
    }

    /// `LightSourceToy`'s nine SyncVars. `field` is the SyncVar name; the value is validated by
    /// the caller's type. Returns false for an unknown toy or field.
    pub fn set_light_var(
        &mut self,
        net_id: u32,
        field: &str,
        value: Value,
        world: &mut World,
    ) -> bool {
        if !self.is_light(net_id) {
            return false;
        }
        const FIELDS: [&str; 9] = [
            "LightIntensity",
            "LightRange",
            "LightColor",
            "ShadowType",
            "ShadowStrength",
            "LightType",
            "LightShape",
            "SpotAngle",
            "InnerSpotAngle",
        ];
        if !FIELDS.contains(&field) {
            return false;
        }
        self.set_var(net_id, field, value, world)
    }

    /// `TextToy.Network_textFormat`.
    pub fn set_text(&mut self, net_id: u32, text: Option<&str>, world: &mut World) -> bool {
        if !self
            .toys
            .get(&net_id)
            .is_some_and(|t| t.kind == ToyKind::Text)
        {
            return false;
        }
        // Mirror's WriteString bound; the game has no shorter limit on the format string.
        if text.is_some_and(|t| t.len() > mirror_proto::buffer::MAX_STRING_LENGTH) {
            return false;
        }
        self.set_var(
            net_id,
            "_textFormat",
            text.map_or(Value::Null, |t| Value::String(t.to_owned())),
            world,
        )
    }

    /// `TextToy.Network_displaySize`.
    pub fn set_text_size(&mut self, net_id: u32, size: [f32; 2], world: &mut World) -> bool {
        if !self
            .toys
            .get(&net_id)
            .is_some_and(|t| t.kind == ToyKind::Text)
        {
            return false;
        }
        if !size.iter().all(|v| v.is_finite()) {
            return false;
        }
        self.set_var(
            net_id,
            "_displaySize",
            json!({"x": size[0], "y": size[1]}),
            world,
        )
    }

    /// `TextToy.Arguments` (the SyncList<string> the format string substitutes).
    pub fn set_text_arguments(
        &mut self,
        net_id: u32,
        arguments: &[String],
        world: &mut World,
    ) -> bool {
        let Some(toy) = self.toys.get(&net_id) else {
            return false;
        };
        if toy.kind != ToyKind::Text {
            return false;
        }
        if arguments
            .iter()
            .any(|a| a.len() > mirror_proto::buffer::MAX_STRING_LENGTH)
        {
            return false;
        }
        let component = toy.component;
        let Some(object) = world.get_mut(net_id) else {
            return false;
        };
        let Some(state) = object.components.get_mut(component) else {
            return false;
        };
        let state = state.state_mut();
        let Some(list) = state.lists.first_mut() else {
            return false;
        };
        // Replace the list: clear, then add each argument (the delta the observers receive).
        if !list.items().is_empty() {
            list.apply(ListChange::Clear);
        }
        for arg in arguments {
            let mut w = NetworkWriter::new();
            w.write_string(Some(arg));
            list.apply(ListChange::Add(w.into_bytes()));
        }
        true
    }

    /// `CapybaraToy.NetworkCollisionsEnabled`.
    pub fn set_capybara_collisions(
        &mut self,
        net_id: u32,
        enabled: bool,
        world: &mut World,
        physics: Option<&mut PhysicsWorld>,
    ) -> bool {
        let Some(toy) = self.toys.get_mut(&net_id) else {
            return false;
        };
        if toy.kind != ToyKind::Capybara {
            return false;
        }
        toy.capybara_collisions = enabled;
        self.set_var(net_id, "CollisionsEnabled", json!(enabled), world);
        self.rebuild_body(net_id, world, physics);
        true
    }

    /// `InvisibleInteractableToy.NetworkIsLocked`.
    pub fn set_interactable_locked(
        &mut self,
        net_id: u32,
        locked: bool,
        world: &mut World,
    ) -> bool {
        let Some(toy) = self.toys.get_mut(&net_id) else {
            return false;
        };
        let Some(searchable) = toy.searchable.as_mut() else {
            return false;
        };
        searchable.locked = locked;
        self.set_var(net_id, "IsLocked", json!(locked), world)
    }

    /// `InvisibleInteractableToy.NetworkInteractionDuration`.
    pub fn set_interactable_duration(
        &mut self,
        net_id: u32,
        duration: f32,
        world: &mut World,
    ) -> bool {
        if !duration.is_finite() {
            return false;
        }
        let Some(toy) = self.toys.get_mut(&net_id) else {
            return false;
        };
        let Some(searchable) = toy.searchable.as_mut() else {
            return false;
        };
        searchable.duration = duration;
        self.set_var(net_id, "InteractionDuration", json!(duration), world)
    }

    /// `InvisibleInteractableToy.NetworkShape`.
    pub(crate) fn set_interactable_shape(
        &mut self,
        net_id: u32,
        shape: i32,
        world: &mut World,
    ) -> bool {
        let Some(toy) = self.toys.get_mut(&net_id) else {
            return false;
        };
        if toy.searchable.is_none() || !(0..COLLIDER_SHAPES.len() as i32).contains(&shape) {
            return false;
        }
        toy.searchable_shape = shape;
        self.set_var(net_id, "Shape", json!(shape), world)
    }

    /// The kind and parent of a toy, for plugins.
    pub(crate) fn plugin_facts(&self, net_id: u32) -> Option<(ToyKind, u32)> {
        self.toys.get(&net_id).map(|toy| (toy.kind, toy.parent))
    }

    /// `SpeakerToy.NetworkControllerId`: the audio channel the playback listens to.
    pub fn set_speaker_controller(
        &mut self,
        net_id: u32,
        controller_id: u8,
        world: &mut World,
    ) -> bool {
        let Some(toy) = self.toys.get_mut(&net_id) else {
            return false;
        };
        if toy.kind != ToyKind::Speaker {
            return false;
        }
        toy.controller_id = controller_id;
        self.set_var(net_id, "ControllerId", json!(controller_id), world)
    }

    /// `SpeakerToy`'s other SyncVars (`IsSpatial`, `Volume`, `MinDistance`, `MaxDistance`).
    pub fn set_speaker_var(
        &mut self,
        net_id: u32,
        field: &str,
        value: Value,
        world: &mut World,
    ) -> bool {
        if !self
            .toys
            .get(&net_id)
            .is_some_and(|t| t.kind == ToyKind::Speaker)
        {
            return false;
        }
        const FIELDS: [&str; 4] = ["IsSpatial", "Volume", "MinDistance", "MaxDistance"];
        if !FIELDS.contains(&field) {
            return false;
        }
        self.set_var(net_id, field, value, world)
    }

    /// `WaypointToy.NetworkBoundsSize` (clamped to `MaxBounds`, absolute).
    pub fn set_waypoint_bounds(
        &mut self,
        net_id: u32,
        size: Vec3,
        world: &mut World,
        waypoints: &mut Waypoints,
    ) -> bool {
        if !size.iter().all(|v| v.is_finite()) {
            return false;
        }
        let Some(toy) = self.toys.get_mut(&net_id) else {
            return false;
        };
        let Some(id) = toy.waypoint else {
            return false;
        };
        let size = size.map(|v| v.min(MAX_BOUNDS).abs());
        toy.waypoint_size = size;
        waypoints.set_toy_waypoint_size(id, size);
        self.set_var(net_id, "BoundsSize", vec3_json(size), world)
    }

    /// `WaypointToy.NetworkPriority`.
    pub fn set_waypoint_priority(
        &mut self,
        net_id: u32,
        priority: f32,
        world: &mut World,
        waypoints: &mut Waypoints,
    ) -> bool {
        if !priority.is_finite() {
            return false;
        }
        let Some(toy) = self.toys.get_mut(&net_id) else {
            return false;
        };
        let Some(id) = toy.waypoint else {
            return false;
        };
        toy.waypoint_priority = priority;
        let is_static = toy.is_static;
        waypoints.set_toy_waypoint_params(id, priority, is_static);
        self.set_var(net_id, "Priority", json!(priority), world)
    }

    /// `WaypointToy.NetworkVisualizeBounds`.
    pub fn set_waypoint_visualize(
        &mut self,
        net_id: u32,
        visualize: bool,
        world: &mut World,
    ) -> bool {
        if !self.toys.get(&net_id).is_some_and(|t| t.waypoint.is_some()) {
            return false;
        }
        self.set_var(net_id, "VisualizeBounds", json!(visualize), world)
    }

    /// `AudioTransmitter`: an Opus frame to every authenticated client whose speaker playback
    /// listens to `controller_id` (`AudioTransceiver.ClientReceiveMessage` culls by distance).
    pub fn send_audio(
        &self,
        controller_id: u8,
        opus: &[u8],
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        if opus.len() > MAX_AUDIO_FRAME || opus.len() <= 2 {
            return false;
        }
        // Only send when a speaker with this controller exists.
        if !self
            .toys
            .values()
            .any(|t| t.kind == ToyKind::Speaker && t.controller_id == controller_id)
        {
            return false;
        }
        let mut w = NetworkWriter::new();
        w.write_u8(controller_id)
            .write_u16(opus.len() as u16)
            .write_bytes(opus);
        let packet = pack(message_id(AUDIO_MESSAGE), w.as_bytes());
        for conn in players.connections() {
            if conn != HOST_CONNECTION && server.is_ready(conn) {
                server.send_packed(conn, &packet, RELIABLE, now);
            }
        }
        true
    }

    /// The `AdminToyBase.MovementSmoothing` value, for the client's interpolation.
    pub fn smoothing(&self, net_id: u32) -> u8 {
        self.toys.get(&net_id).map_or(0, |t| t.smoothing)
    }

    /// The `AdminToyBase.IsStatic` value.
    pub fn is_static(&self, net_id: u32) -> bool {
        self.toys.get(&net_id).is_some_and(|t| t.is_static)
    }

    /// The smoothing lerp factor the client applies (`Time.deltaTime * smoothing * 0.3`).
    pub fn smoothing_factor(smoothing: u8, delta_time: f32) -> f32 {
        delta_time * f32::from(smoothing) * SMOOTHING_MULTIPLIER
    }
}

fn set_var(
    schema: &Schema,
    template: &ObjectTemplate,
    object: &mut NetObject,
    script: &str,
    name: &str,
    value: Value,
) -> Result<(), ToyError> {
    set_sync_var(schema, template, object, script, name, value)?;
    Ok(())
}

fn vec3_json(v: Vec3) -> Value {
    json!({"x": v[0], "y": v[1], "z": v[2]})
}

fn quat_json(q: [f32; 4]) -> Value {
    json!({"x": q[0], "y": q[1], "z": q[2], "w": q[3]})
}

fn color_json(c: [f32; 4]) -> Value {
    json!({"r": c[0], "g": c[1], "b": c[2], "a": c[3]})
}

/// A vector from either of the two shapes the extractor writes: `{x, y, z}` or `[x, y, z]`.
fn json_vec3(v: &Value) -> Option<Vec3> {
    if let Some(items) = v.as_array() {
        return Some([
            items.first()?.as_f64()? as f32,
            items.get(1)?.as_f64()? as f32,
            items.get(2)?.as_f64()? as f32,
        ]);
    }
    Some([
        v.get("x")?.as_f64()? as f32,
        v.get("y")?.as_f64()? as f32,
        v.get("z")?.as_f64()? as f32,
    ])
}

fn parse_number(text: Option<&str>) -> Option<f32> {
    text?.trim().parse::<f32>().ok().filter(|v| v.is_finite())
}

fn parse_bool(text: &str) -> Option<bool> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("true") {
        Some(true)
    } else if text.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

/// `PrimitiveToyType`.
const PRIMITIVE_TYPES: [&str; 11] = [
    "Sphere",
    "Capsule",
    "Cylinder",
    "Cube",
    "Plane",
    "Quad",
    "Cone",
    "Triangle",
    "TriangleSolid",
    "Triangle90",
    "Triangle90Solid",
];
/// `InvisibleInteractableToy.ColliderShape`.
const COLLIDER_SHAPES: [&str; 3] = ["Box", "Sphere", "Capsule"];
/// `PrimitiveFlags`, with their values.
const PRIMITIVE_FLAGS: [(&str, u8); 3] = [("None", 0), ("Collidable", 1), ("Visible", 2)];
/// `PrimitiveFlags.Collidable`.
const PRIMITIVE_COLLIDABLE: u8 = 1;

/// `Enum.TryParse` with an enum's names: a number is taken as the value, names are
/// case-insensitive.
fn parse_enum(text: Option<&str>, names: &[&str]) -> Option<i32> {
    let text = text?.trim();
    if let Ok(v) = text.parse::<i32>() {
        return names.get(usize::try_from(v).ok()?).map(|_| v);
    }
    names
        .iter()
        .position(|n| n.eq_ignore_ascii_case(text))
        .map(|i| i as i32)
}

/// `Enum.TryParse<PrimitiveFlags>`: numbers or comma-separated flag names.
fn parse_flags(text: &str) -> Option<u8> {
    let text = text.trim();
    if let Ok(v) = text.parse::<i32>() {
        return u8::try_from(v).ok();
    }
    let mut flags = 0u8;
    for part in text.split(',') {
        let part = part.trim();
        let value = PRIMITIVE_FLAGS
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(part))?
            .1;
        flags |= value;
    }
    Some(flags)
}

/// `Physics.Raycast` straight down, ignoring the "Ignore Raycast" layer.
fn down_raycast(origin: Vec3, physics: Option<&PhysicsWorld>) -> Option<Vec3> {
    let physics = physics?;
    physics
        .raycast(
            origin,
            [0.0, -1.0, 0.0],
            2.0,
            // `DefaultRaycastLayers`: everything but "Ignore Raycast".
            Filter::solid(!(1 << 2)),
        )
        .map(|hit| hit.point)
}

/// A ray against an oriented box; returns the entry distance when it is within `max`.
fn ray_obb(
    origin: Vec3,
    dir: Vec3,
    center: Vec3,
    half: Vec3,
    rotation: [f32; 4],
    max: f32,
) -> Option<f32> {
    let inverse = conjugate(rotation);
    let local_origin = rotate(inverse, add(origin, scale(center, -1.0)));
    let local_dir = rotate(inverse, dir);
    let mut enter = 0.0f32;
    let mut exit = f32::INFINITY;
    for axis in 0..3 {
        if local_dir[axis].abs() < 1e-6 {
            if local_origin[axis].abs() > half[axis] {
                return None;
            }
            continue;
        }
        let inv = 1.0 / local_dir[axis];
        let mut t1 = (-half[axis] - local_origin[axis]) * inv;
        let mut t2 = (half[axis] - local_origin[axis]) * inv;
        if t1 > t2 {
            std::mem::swap(&mut t1, &mut t2);
        }
        enter = enter.max(t1);
        exit = exit.min(t2);
        if enter > exit {
            return None;
        }
    }
    (exit >= 0.0 && enter <= max).then_some(enter)
}

/// `GetHandler` of a bullet that hits a shooting target: a firearm handler with a body hitbox.
#[allow(clippy::too_many_arguments)]
pub fn firearm_handler(
    attacker: Attacker,
    damage: f32,
    weapon: i32,
    ammo: i32,
    direction: [i8; 2],
    penetration: f32,
    use_hitbox_multipliers: bool,
    custom_death_translation: Option<u8>,
) -> DamageHandler {
    let kind = match custom_death_translation {
        Some(translation) => Kind::CustomReasonFirearm {
            translation,
            weapon,
            ammo,
            hitbox: Hitbox::Body,
            direction,
            penetration,
            use_hitbox_multipliers,
        },
        None => Kind::Firearm {
            weapon,
            ammo,
            hitbox: Hitbox::Body,
            direction,
            penetration,
            use_hitbox_multipliers,
        },
    };
    DamageHandler {
        attacker: Some(attacker),
        damage,
        kind,
    }
}
