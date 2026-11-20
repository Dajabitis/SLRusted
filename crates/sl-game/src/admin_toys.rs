//! Admin toys (`AdminToys`): the objects `spawntoy` places in the world, their interactions,
//! their searches and the shooting targets' damage reports.
//!
//! Values come from the decompiled game: the prefabs of `spawnPrefabs` (in that order), the
//! SyncVars of every toy class and the arguments their `OnSpawned` parses. Settings the prefabs
//! carry (`_commandName`, `_targetName`, the cameras' constraints, the targets' bullseye and
//! collider) are read from the identity's `settings`.

use std::collections::HashMap;
use std::sync::Arc;

use mirror_proto::{NetworkWriter, RemoteCall, function_hash};
use serde_json::{Value, json};
use sl_net::server::RELIABLE;
use sl_net::world::{HOST_CONNECTION, NetObject, World};
use sl_net::{ConnectionId, MirrorServer};
use sl_physics::{Filter, PhysicsWorld};
use sl_proto::{ObjectTemplate, Schema, Templates};

use crate::damage::{Attacker, DamageHandler, Hitbox, Kind};
use crate::geometry::{Vec3, add, conjugate, euler, rotate, scale, sqr_distance};
use crate::objects::{ObjectError, instantiate, set_sync_var};
use crate::pickups::SearchMessage;
use crate::players::Players;
use crate::roles::PlayerRole;
use crate::waypoints::Waypoints;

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

#[derive(Debug, thiserror::Error)]
pub enum ToyError {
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
    position: Vec3,
    rotation: [f32; 4],
    /// `WaypointToy._waypointId`.
    waypoint: Option<u8>,
    /// `InvisibleInteractableToy.InteractionDuration`/`IsLocked`.
    searchable: Option<Searchable>,
    target: Option<Target>,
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

#[derive(Default)]
pub struct AdminToys {
    schema: Option<Arc<Schema>>,
    templates: HashMap<ToyKind, ToyTemplate>,
    toys: HashMap<u32, Toy>,
    searches: HashMap<ConnectionId, ToySearch>,
    /// `RateLimit` of the player's `SearchSessionPipe`.
    last_request: HashMap<ConnectionId, f64>,
    events: Vec<ToyEvent>,
    /// `Scp079InteractableBase.InstancesCount`, including the map's cameras and speakers.
    camera_ids: Option<u16>,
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

    fn schema(&self) -> &Schema {
        self.schema.as_deref().expect("admin toys have a schema")
    }

    /// `Instantiate` + `OnSpawned`.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn(
        &mut self,
        kind: ToyKind,
        admin: ConnectionId,
        args: &[&str],
        pose: Pose,
        physics: Option<&PhysicsWorld>,
        world: &mut World,
        waypoints: &mut Waypoints,
        server: &mut MirrorServer,
        now: f64,
    ) -> Result<u32, ToyError> {
        let Some(template) = self.templates.get(&kind).cloned() else {
            return Err(ToyError::MissingPrefab(kind.prefab().to_owned()));
        };
        let schema = self.schema().clone();
        let mut object = instantiate(&template.template);

        let mut toy_scale = [1.0f32; 3];
        let mut searchable = None;
        let mut target = None;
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
                    down_raycast(pose.feet, physics).unwrap_or(pose.feet)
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
                match down_raycast(origin, physics) {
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
                let primitive = parse_enum(args.get(1).copied(), &PRIMITIVE_TYPES).unwrap_or(0);
                let color = args
                    .get(2)
                    .and_then(|t| parse_html_color(t))
                    .unwrap_or([0.5, 0.5, 0.5, 1.0]);
                let flags = args.get(4).copied().and_then(parse_flags).unwrap_or(255);
                set_var(
                    &schema,
                    &template.template,
                    &mut object,
                    kind.script(),
                    "PrimitiveType",
                    json!(primitive),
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
                let priority = parse_number(args.get(4).copied()).unwrap_or(0.0);
                let visualize = args.get(5).copied().and_then(parse_bool).unwrap_or(false);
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
        object.components[template.component]
            .state_mut()
            .initial_tail = tail;
        object.position = position;
        object.rotation = rotation;
        object.scale = toy_scale;

        let net_id = world.spawn(server, object, None, now);
        self.toys.insert(
            net_id,
            Toy {
                kind,
                admin,
                component: template.component,
                position,
                rotation,
                waypoint,
                searchable,
                target,
            },
        );
        Ok(net_id)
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
        let toy = self.toys.remove(&net_id)?;
        if let Some(id) = toy.waypoint {
            waypoints.remove_toy_waypoint(id);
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

    /// The world point distance checks measure to for one of the toy's colliders.
    pub fn collider_point(&self, net_id: u32, collider_id: u8) -> Option<Vec3> {
        let toy = self.toys.get(&net_id)?;
        let template = self.templates.get(&toy.kind)?;
        let collider = template
            .template
            .colliders
            .iter()
            .find(|c| c.collider_id == collider_id)?;
        Some(add(toy.position, rotate(toy.rotation, collider.point)))
    }

    /// `StandardDistanceVerification.ServerCanInteract`'s distance check.
    pub fn in_interact_range(&self, net_id: u32, collider_id: u8, feet: Vec3) -> bool {
        self.collider_point(net_id, collider_id)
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
                self.destroy(net_id, world, waypoints, server, now);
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
        let Some(toy) = self.toys.get(&net_id) else {
            return;
        };
        let Some(template) = self.templates.get(&toy.kind) else {
            return;
        };
        let Some(object) = world.get_mut(net_id) else {
            return;
        };
        let _ = set_sync_var(
            self.schema(),
            &template.template,
            object,
            toy.kind.script(),
            name,
            value,
        );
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
    pub fn raycast_target(&self, origin: Vec3, dir: Vec3, max: f32) -> Option<(u32, f32, Vec3)> {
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
            let center = add(toy.position, rotate(toy.rotation, center));
            let half = scale(size, 0.5);
            if let Some(distance) = ray_obb(origin, dir, center, half, toy.rotation, max)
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
        let bulls_eye = add(toy.position, rotate(toy.rotation, target.bulls_eye));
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
    /// search started.
    #[allow(clippy::too_many_arguments)]
    pub fn start_search(
        &mut self,
        conn: ConnectionId,
        request_id: u8,
        target: u32,
        roles: &HashMap<ConnectionId, PlayerRole>,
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
        let (admin, position) = (toy.admin, toy.position);
        self.events.push(ToyEvent {
            admin,
            actor: conn,
            suffix: "OnSearching",
        });
        if roles
            .get(&conn)
            .is_none_or(|r| sqr_distance(r.position, position) > SEARCH_DISTANCE_SQR)
        {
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
            let position = toy.position;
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

/// `PrimitiveType` of Unity.
const PRIMITIVE_TYPES: [&str; 6] = ["Sphere", "Capsule", "Cylinder", "Cube", "Plane", "Quad"];
/// `InvisibleInteractableToy.ColliderShape`.
const COLLIDER_SHAPES: [&str; 3] = ["Box", "Sphere", "Capsule"];
/// `PrimitiveFlags`, with their values.
const PRIMITIVE_FLAGS: [(&str, u8); 3] = [("None", 0), ("Collidable", 1), ("Visible", 2)];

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

/// `ColorUtility.TryParseHtmlString` for the `#RGB`, `#RGBA`, `#RRGGBB` and `#RRGGBBAA`
/// forms; named colours are not ported.
fn parse_html_color(text: &str) -> Option<[f32; 4]> {
    let hex = text.trim().strip_prefix('#')?;
    let digit = |c: char| c.to_digit(16).map(|d| d as f32 / 15.0);
    let byte = |a: char, b: char| {
        let hi = a.to_digit(16)?;
        let lo = b.to_digit(16)?;
        Some((hi * 16 + lo) as f32 / 255.0)
    };
    let chars: Vec<char> = hex.chars().collect();
    match chars.len() {
        3 => Some([digit(chars[0])?, digit(chars[1])?, digit(chars[2])?, 1.0]),
        4 => Some([
            digit(chars[0])?,
            digit(chars[1])?,
            digit(chars[2])?,
            digit(chars[3])?,
        ]),
        6 => Some([
            byte(chars[0], chars[1])?,
            byte(chars[2], chars[3])?,
            byte(chars[4], chars[5])?,
            1.0,
        ]),
        8 => Some([
            byte(chars[0], chars[1])?,
            byte(chars[2], chars[3])?,
            byte(chars[4], chars[5])?,
            byte(chars[6], chars[7])?,
        ]),
        _ => None,
    }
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
