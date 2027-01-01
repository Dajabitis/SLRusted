//! ProjectMER schematics: `<name>.json`, a block hierarchy exported from Unity.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use serde::Deserialize;
use serde_json::Value;

use crate::files::actions::{self, Event};
use crate::files::animator::Controller;
use crate::files::locker;
use crate::files::values::{self, BAD_COLOR};
use crate::math::transform::Transform;
use crate::math::{Vec3, euler};
use crate::object::placed::PlacedKind;
use crate::object::{self, Content, DoorSpec, GeneratorSpec, Placement, TeslaSpec};

#[derive(Clone, Copy, Debug, Default, Deserialize)]
struct Vector {
    #[serde(default)]
    x: f32,
    #[serde(default)]
    y: f32,
    #[serde(default)]
    z: f32,
}

impl From<Vector> for Vec3 {
    fn from(v: Vector) -> Self {
        [v.x, v.y, v.z]
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Block {
    object_id: i64,
    #[serde(default)]
    parent_id: i64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    animator_name: Option<String>,
    #[serde(default)]
    position: Vector,
    #[serde(default)]
    rotation: Vector,
    #[serde(default)]
    scale: Vector,
    block_type: i32,
    #[serde(default)]
    properties: Option<HashMap<String, Value>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Schematic {
    root_object_id: i64,
    blocks: Vec<Block>,
    /// Of its `-Animators.json`, by `AnimatorName`.
    #[serde(skip)]
    pub animators: HashMap<String, Arc<Controller>>,
}

/// A block of a schematic and where it goes.
pub struct Visit<'a> {
    pub id: i64,
    pub parent: i64,
    pub name: &'a str,
    pub block_type: i32,
    /// The local pose.
    pub position: Vec3,
    pub rotation: [f32; 4],
    pub scale: Vec3,
    /// What it spawns, in world space.
    pub placement: Option<Placement>,
    pub animator: Option<&'a Arc<Controller>>,
    /// A primitive whose shape needs its parents.
    pub sheared: bool,
    block: &'a Block,
}

/// Who may use an `Interactable` with actions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Access {
    /// `DoorPermissionFlags`.
    pub permissions: u16,
    pub require_all: bool,
}

/// A `CullingZone`.
#[derive(Clone, Debug, PartialEq)]
pub struct ZoneSpec {
    /// `InvisibleInteractableToy.ColliderShape`.
    pub shape: i32,
    pub size: Vec3,
    /// Of a box.
    pub center: Vec3,
    /// Blocks a player gets per tick; 0 leaves it to the server.
    pub per_tick: usize,
    pub connected: Vec<i64>,
}

impl Visit<'_> {
    pub fn zone(&self) -> Option<ZoneSpec> {
        let p = Properties(self.block.properties.as_ref());
        (self.block_type == block::CULLING_ZONE).then(|| ZoneSpec {
            shape: p
                .choice("ColliderShape", values::COLLIDER_SHAPES)
                .unwrap_or(1),
            size: p.vector("ColliderSize").unwrap_or([1.0; 3]),
            center: p.vector("ColliderCenter").unwrap_or_default(),
            per_tick: p.number("ObjectPerSpawn").unwrap_or(0.0) as usize,
            connected: p
                .list("ConnectedZones")
                .iter()
                .filter_map(|id| id.parse().ok())
                .collect(),
        })
    }

    pub fn events(&self) -> Vec<Event> {
        let events = self.block.properties.as_ref();
        let events = events.and_then(|p| p.get(ACTION_EVENTS));
        events.map(actions::events).unwrap_or_default()
    }

    pub fn access(&self) -> Access {
        let p = Properties(self.block.properties.as_ref());
        let permissions = p.text("Permissions");
        Access {
            permissions: permissions
                .and_then(|text| values::door_permissions(&text))
                .unwrap_or(0),
            require_all: p.boolean("RequireAll").unwrap_or(false),
        }
    }

    /// The `PrimitiveType` and `TriggerTargetType` of a trigger.
    pub fn trigger(&self) -> Option<(i32, i32)> {
        let p = Properties(self.block.properties.as_ref());
        (self.block_type == block::TRIGGER).then(|| {
            let shape = p.choice("PrimitiveType", values::PRIMITIVE_TYPES);
            let target = p.choice("TargetType", values::TRIGGER_TARGETS);
            (shape.unwrap_or(3), target.unwrap_or(1))
        })
    }
}

const ACTION_EVENTS: &str = "ActionEvents";

/// `BlockType`.
pub(crate) mod block {
    pub const EMPTY: i32 = 0;
    pub const PRIMITIVE: i32 = 1;
    pub const LIGHT: i32 = 2;
    pub const PICKUP: i32 = 3;
    pub const WORKSTATION: i32 = 4;
    pub const SCHEMATIC: i32 = 5;
    pub const LOCKER: i32 = 7;
    pub const TEXT: i32 = 8;
    pub const INTERACTABLE: i32 = 9;
    pub const WAYPOINT: i32 = 10;
    pub const DOOR: i32 = 30;
    pub const CAMERA: i32 = 31;
    pub const SHOOTING_TARGET: i32 = 32;
    pub const CAPYBARA: i32 = 34;
    pub const PLAYER_BLOCKER: i32 = 35;
    pub const CULLING_PARENT: i32 = 36;
    pub const MIRROR_PREFAB: i32 = 37;
    pub const CLUTTER: i32 = 38;
    pub const TRIGGER: i32 = 39;
    pub const CULLING_ZONE: i32 = 41;
    pub const GENERATOR: i32 = 42;
    pub const TESLA_GATE: i32 = 44;

    pub fn name(kind: i32) -> &'static str {
        match kind {
            5 => "Schematic",
            6 => "Teleport",
            7 => "Locker",
            33 => "PlayerSpawnPoint",
            40 => "AudioPlayer",
            43 => "CameraTransfer",
            _ => "unknown block",
        }
    }
}

/// A block's properties, whatever JSON type the exporter gave them.
struct Properties<'a>(Option<&'a HashMap<String, Value>>);

impl Properties<'_> {
    fn text(&self, key: &str) -> Option<String> {
        match self.0?.get(key)? {
            Value::String(text) => Some(text.clone()),
            Value::Null | Value::Array(_) | Value::Object(_) => None,
            other => Some(other.to_string()),
        }
    }

    fn list(&self, key: &str) -> Vec<String> {
        let list = self.0.and_then(|p| p.get(key)?.as_array());
        let text = |value: &Value| match value {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        list.into_iter().flatten().map(text).collect()
    }

    fn vector(&self, key: &str) -> Option<Vec3> {
        let vector = Vector::deserialize(self.0?.get(key)?).ok()?;
        Some(vector.into())
    }

    fn number(&self, key: &str) -> Option<f32> {
        values::number(&self.text(key)?)
    }

    fn boolean(&self, key: &str) -> Option<bool> {
        values::boolean(&self.text(key)?)
    }

    fn choice(&self, key: &str, names: &[(&str, i32)]) -> Option<i32> {
        values::enum_value(&self.text(key)?, names)
    }

    fn color(&self) -> [f32; 4] {
        self.text("Color")
            .and_then(|text| values::color(&text))
            .unwrap_or(BAD_COLOR)
    }
}

impl Schematic {
    pub fn parse(json: &str) -> Result<Self, String> {
        serde_json::from_str(json.strip_prefix('\u{feff}').unwrap_or(json))
            .map_err(|e| e.to_string())
    }

    /// Whether its blocks can move, hide or do something after they spawned.
    pub fn is_lively(&self, actions: bool) -> bool {
        self.blocks.iter().any(|block| {
            let properties = block.properties.as_ref();
            self.animator(block).is_some()
                || matches!(
                    block.block_type,
                    block::CULLING_PARENT | block::CULLING_ZONE
                )
                || actions && properties.is_some_and(|p| p.contains_key(ACTION_EVENTS))
        })
    }

    fn animator(&self, block: &Block) -> Option<&Arc<Controller>> {
        // ProjectMER animates no lights by themselves.
        let name = block.animator_name.as_ref();
        name.filter(|_| block.block_type != block::LIGHT)
            .and_then(|name| self.animators.get(name))
    }

    /// Whether one of its primitives is sheared when its root is here.
    pub fn is_sheared(&self, root: Transform) -> bool {
        let mut found = false;
        self.place(
            root,
            0,
            |visit| found |= visit.sheared,
            &mut BTreeMap::new(),
        );
        found
    }

    pub fn ids(&self) -> impl Iterator<Item = i64> {
        self.blocks.iter().map(|block| block.object_id)
    }

    /// Hands `out` the blocks under `root`, parents before their children. `seed` decides which
    /// `Clutter` is there. Blocks this server cannot make are counted in
    /// `skipped`; their children still appear where they belong.
    pub fn place(
        &self,
        root: Transform,
        seed: u64,
        mut out: impl FnMut(Visit),
        skipped: &mut BTreeMap<&'static str, usize>,
    ) {
        let mut children: HashMap<i64, Vec<&Block>> = HashMap::new();
        for block in &self.blocks {
            children.entry(block.parent_id).or_default().push(block);
        }
        let mut placed = HashSet::from([self.root_object_id]);
        let mut open = vec![(self.root_object_id, root)];
        while let Some((id, parent)) = open.pop() {
            for block in children.get(&id).into_iter().flatten() {
                // A malformed file can repeat an id or loop back to an ancestor.
                if !placed.insert(block.object_id) {
                    continue;
                }
                if block.block_type == block::CLUTTER {
                    let p = Properties(block.properties.as_ref());
                    let chance = p.number("SpawnChance").unwrap_or(100.0);
                    let mut rng = StdRng::seed_from_u64(seed ^ block.object_id as u64);
                    if rng.gen_range(0.0..100.0) >= chance {
                        continue;
                    }
                }
                let mut scale = Vec3::from(block.scale);
                if matches!(
                    block.block_type,
                    block::EMPTY
                        | block::CAMERA
                        | block::TRIGGER
                        | block::CLUTTER
                        | block::CULLING_PARENT
                        | block::CULLING_ZONE
                ) && scale == [0.0; 3]
                {
                    scale = [1.0; 3];
                }
                let transform = parent.child(block.position.into(), block.rotation.into(), scale);
                let animator = self.animator(block);
                let named = block
                    .animator_name
                    .as_deref()
                    .is_some_and(|n| !n.is_empty());
                if named && animator.is_none() {
                    *skipped.entry("animation").or_default() += 1;
                }
                let placement = match block.content() {
                    Some(Some(content)) => {
                        let properties = Properties(block.properties.as_ref());
                        let is_static = properties.boolean("Static").unwrap_or(false);
                        let smoothing = properties
                            .number("MovementSmoothing")
                            .map_or(object::SMOOTHING, |v| v.clamp(0.0, 255.0) as u8);
                        Some(Placement {
                            content,
                            position: transform.position,
                            rotation: transform.rotation,
                            // `WaypointToy.BoundsSize` is the block's own scale.
                            scale: if block.block_type == block::WAYPOINT {
                                scale
                            } else {
                                transform.lossy_scale()
                            },
                            smoothing: if is_static { 0 } else { smoothing },
                            is_static,
                            hidden: false,
                            parent: None,
                            local: None,
                        })
                    }
                    Some(None) => None,
                    None => {
                        *skipped.entry(block::name(block.block_type)).or_default() += 1;
                        None
                    }
                };
                let sheared = block.block_type == block::PRIMITIVE
                    && placement.is_some()
                    && transform.shear().is_some();
                let [x, y, z] = block.rotation.into();
                out(Visit {
                    id: block.object_id,
                    parent: id,
                    name: &block.name,
                    block_type: block.block_type,
                    position: block.position.into(),
                    rotation: euler(x, y, z),
                    scale,
                    placement,
                    animator,
                    sheared,
                    block,
                });
                // A nested schematic's blocks are not spawned twice.
                if block.block_type != block::SCHEMATIC {
                    open.push((block.object_id, transform));
                }
            }
        }
    }
}

impl Block {
    /// The object to spawn, `Some(None)` for a block that is only a transform, or `None` for a
    /// block this server does not support.
    fn content(&self) -> Option<Option<Content>> {
        let p = Properties(self.properties.as_ref());
        let kind = match self.block_type {
            block::EMPTY | block::TRIGGER | block::CLUTTER | block::CULLING_ZONE => {
                return Some(None);
            }
            block::CULLING_PARENT => {
                // The block's own scale is part of its transform, but not of `BoundsSize`.
                let scale = Vec3::from(self.scale);
                let size = p.vector("BoundsSize").map_or([1.0; 3], |size| {
                    std::array::from_fn(|i| {
                        if scale[i] == 0.0 {
                            size[i]
                        } else {
                            size[i] / scale[i]
                        }
                    })
                });
                return Some(Some(Content::CullingParent { size }));
            }
            block::PRIMITIVE => {
                let flags = p
                    .text("PrimitiveFlags")
                    .and_then(|text| values::primitive_flags(&text))
                    // Older exports mark a primitive without collision by a negative scale.
                    .unwrap_or(if self.scale.x >= 0.0 { 3 } else { 2 });
                if flags == 0 {
                    return Some(None);
                }
                PlacedKind::Primitive {
                    shape: p.choice("PrimitiveType", values::PRIMITIVE_TYPES)?,
                    color: p.color(),
                    flags,
                }
            }
            block::LIGHT => {
                let shadow_type = match p.boolean("Shadows") {
                    Some(soft) => i32::from(soft) * 2,
                    None => p.choice("ShadowType", values::LIGHT_SHADOWS).unwrap_or(0),
                };
                PlacedKind::Light {
                    color: p.color(),
                    intensity: p.number("Intensity").unwrap_or(1.0),
                    range: p.number("Range").unwrap_or(1.0),
                    shadow_type,
                    shadow_strength: p.number("ShadowStrength").unwrap_or(0.0),
                    light_type: p.choice("LightType", values::LIGHT_TYPES).unwrap_or(2),
                    shape: p.choice("Shape", values::LIGHT_SHAPES).unwrap_or(0),
                    spot_angle: p.number("SpotAngle").unwrap_or(30.0),
                    inner_spot_angle: p.number("InnerSpotAngle").unwrap_or(0.0),
                }
            }
            block::PICKUP => {
                return Some(Some(Content::Pickup {
                    item: p.text("ItemType")?,
                    chance: p.number("Chance").unwrap_or(100.0),
                    locked: p.0.is_some_and(|p| p.contains_key("Locked")),
                }));
            }
            block::DOOR => {
                return Some(Some(Content::Door(DoorSpec {
                    kind: p
                        .text("DoorType")
                        .and_then(|text| values::door_type(&text))
                        .unwrap_or(0),
                    open: p.boolean("IsOpen").unwrap_or(false),
                    locked: p.boolean("IsLocked").unwrap_or(false),
                    permissions: p
                        .text("RequiredPermissions")
                        .and_then(|text| values::door_permissions(&text))
                        .unwrap_or(0),
                    require_all: p.boolean("RequireAll").unwrap_or(true),
                })));
            }
            block::WORKSTATION => {
                return Some(Some(Content::Workstation {
                    interactable: p.boolean("IsInteractable").unwrap_or(false),
                }));
            }
            block::LOCKER => {
                let kind = values::locker_type(&p.text("LockerType")?)?;
                let spec = locker::from_schematic(kind, |key| p.0?.get(key).cloned()).ok()?;
                return Some(Some(Content::Locker(spec)));
            }
            block::MIRROR_PREFAB => {
                let kind = p.choice("MirrorType", values::PREFAB_TYPES)?;
                return (kind < values::FIRST_GAME_PREFAB).then_some(Some(Content::Prefab(kind)));
            }
            block::TESLA_GATE => return Some(Some(Content::Tesla(TeslaSpec::default()))),
            block::GENERATOR => {
                // `GeneratorBase.GeneratorFlags`.
                let flags = p.number("GeneratorFlags").unwrap_or(0.0) as u8;
                let default = GeneratorSpec::default();
                return Some(Some(Content::Generator(GeneratorSpec {
                    activation_time: p
                        .number("TotalActivationTime")
                        .unwrap_or(default.activation_time),
                    deactivation_time: p
                        .number("TotalDeactivationTime")
                        .unwrap_or(default.deactivation_time),
                    unlocked: flags & 2 != 0,
                    open: flags & 4 != 0,
                    activating: flags & 8 != 0,
                    engaged: flags & 16 != 0,
                    permissions: p
                        .text("RequiredPermissions")
                        .and_then(|text| values::door_permissions(&text))
                        .unwrap_or(default.permissions),
                })));
            }
            block::CAMERA => PlacedKind::Camera {
                variant: p.choice("CameraType", values::CAMERA_TYPES)?,
                label: p.text("Label").unwrap_or_default(),
            },
            block::TEXT => {
                let size = p.0.and_then(|p| p.get("DisplaySize"));
                let axis = |key: &str| {
                    size.and_then(|v| v.get(key)?.as_f64())
                        .map(|v| v as f32 * 20.0)
                };
                let [x, y] = object::TEXT_SIZE;
                PlacedKind::Text {
                    format: p.text("Text").unwrap_or_default(),
                    display_size: [axis("x").unwrap_or(x), axis("y").unwrap_or(y)],
                }
            }
            block::INTERACTABLE => PlacedKind::Interactable {
                shape: p.choice("Shape", values::COLLIDER_SHAPES).unwrap_or(0),
                duration: p.number("InteractionDuration").unwrap_or(0.0),
                locked: p.boolean("IsLocked").unwrap_or(false),
            },
            block::PLAYER_BLOCKER => PlacedKind::Blocker {
                shape: p.choice("PrimitiveType", values::PRIMITIVE_TYPES)?,
                items_allowed: p.boolean("ItemsAllowed").unwrap_or(true),
                bullets_allowed: p.boolean("BulletsAllowed").unwrap_or(true),
                roles: p.list("Roles"),
            },
            block::WAYPOINT => PlacedKind::Waypoint {
                priority: p.number("Priority").unwrap_or(0.0),
                visualize: false,
            },
            block::SHOOTING_TARGET => object::target(p.choice("TargetType", values::TARGET_TYPES)?),
            block::CAPYBARA => PlacedKind::Capybara {
                collisions: p.boolean("Collidable").unwrap_or(true),
            },
            _ => return None,
        };
        Some(Some(Content::Toy(kind)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::{LockerChamber, LockerLoot, LockerSpec};

    const JSON: &str = r##"{
        "RootObjectId": 100,
        "Blocks": [
            {"Name":"g","ObjectId":1,"ParentId":100,"Position":{"x":0,"y":1,"z":0},
             "Rotation":{"x":0,"y":90,"z":0},"Scale":{"x":2,"y":2,"z":2},"BlockType":0},
            {"Name":"cube","ObjectId":2,"ParentId":1,"Position":{"x":0,"y":0,"z":1},
             "Rotation":{"x":0,"y":0,"z":0},"Scale":{"x":1,"y":1,"z":1},"BlockType":1,
             "Properties":{"PrimitiveType":3,"Color":"510:0:0:1","PrimitiveFlags":2,"Static":true}},
            {"Name":"old","ObjectId":3,"ParentId":100,"Scale":{"x":-1,"y":1,"z":1},"BlockType":1,
             "Properties":{"PrimitiveType":"Quad","Color":"00FF00FF"}},
            {"Name":"locker","ObjectId":4,"ParentId":100,"Scale":{"x":1,"y":1,"z":1},"BlockType":40,
             "Properties":{}},
            {"Name":"door","ObjectId":7,"ParentId":100,"Scale":{"x":1,"y":1,"z":1},"BlockType":30,
             "Properties":{"DoorType":4,"IsLocked":true,"RequiredPermissions":2}},
            {"Name":"text","ObjectId":5,"ParentId":4,"Scale":{"x":1,"y":1,"z":1},"BlockType":8,
             "Properties":{"Text":"hi","DisplaySize":{"x":10,"y":2.5}}},
            {"Name":"item","ObjectId":6,"ParentId":100,"Scale":{"x":1,"y":1,"z":1},"BlockType":3,
             "Properties":{"ItemType":5,"Chance":50}},
            {"Name":"gen","ObjectId":8,"ParentId":100,"Scale":{"x":1,"y":1,"z":1},"BlockType":42,
             "Properties":{"GeneratorFlags":6,"TotalActivationTime":20,"RequiredPermissions":0}},
            {"Name":"tesla","ObjectId":9,"ParentId":100,"Scale":{"x":1,"y":1,"z":1},"BlockType":44},
            {"Name":"cam","ObjectId":10,"ParentId":100,"Scale":{"x":0,"y":0,"z":0},"BlockType":31,
             "Properties":{"CameraType":1,"Label":"Lab"}},
            {"Name":"bench","ObjectId":11,"ParentId":100,"Scale":{"x":1,"y":1,"z":1},"BlockType":4,
             "Properties":{"IsInteractable":true}},
            {"Name":"rack","ObjectId":12,"ParentId":100,"Scale":{"x":1,"y":1,"z":1},"BlockType":7,
             "Properties":{"LockerType":2,
              "Chambers":["{\"AcceptableItems\":[20],\"IsOpen\":true,\"RequiredPermissions\":256}"],
              "Loot":["{\"TargetItem\":20,\"RemainingUses\":1,\"MaxPerChamber\":1,\"ProbabilityPoints\":0,\"MinPerChamber\":1}"]}},
            {"Name":"pipes","ObjectId":13,"ParentId":100,"Scale":{"x":1,"y":1,"z":1},"BlockType":37,
             "Properties":{"MirrorType":7}},
            {"Name":"loop","ObjectId":100,"ParentId":6,"BlockType":0}
        ]
    }"##;

    #[test]
    fn blocks_land_in_world_space_and_unsupported_ones_are_counted() {
        let schematic = Schematic::parse(JSON).unwrap();
        let root = Transform::new([10.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0], [1.0; 3]);
        let (mut out, mut skipped) = (Vec::new(), BTreeMap::new());
        schematic.place(root, 0, |v| out.extend(v.placement), &mut skipped);
        assert_eq!(skipped, BTreeMap::from([("AudioPlayer", 1)]));
        assert_eq!(out.len(), 11);
        for content in [
            Content::Generator(GeneratorSpec {
                activation_time: 20.0,
                unlocked: true,
                open: true,
                permissions: 0,
                ..GeneratorSpec::default()
            }),
            Content::Tesla(TeslaSpec::default()),
            Content::Prefab(7),
            Content::Workstation { interactable: true },
            Content::Locker(LockerSpec {
                kind: 2,
                loot: Some(vec![LockerLoot::new("20".into(), 1, 0, 1, 1)]),
                chambers: Some(vec![LockerChamber {
                    items: vec!["20".into()],
                    open: true,
                    permissions: 256,
                }]),
            }),
        ] {
            assert!(out.iter().any(|p| p.content == content), "{content:?}");
        }
        let camera = out.iter().find(|p| {
            p.content
                == Content::Toy(PlacedKind::Camera {
                    variant: 1,
                    label: "Lab".into(),
                })
        });
        assert_eq!(camera.unwrap().scale, [1.0; 3]);
        assert!(out.iter().any(|p| p.content
            == Content::Door(DoorSpec {
                kind: 4,
                open: false,
                locked: true,
                permissions: 2,
                require_all: true
            })));
        let toy = |pick: fn(&PlacedKind) -> bool| {
            out.iter()
                .find(|p| matches!(&p.content, Content::Toy(k) if pick(k)))
                .unwrap()
        };
        let cube = toy(|k| matches!(k, PlacedKind::Primitive { shape: 3, .. }));
        // One unit along the turned parent's local Z, doubled by its scale.
        for (a, b) in cube.position.iter().zip([12.0, 1.0, 0.0]) {
            assert!((a - b).abs() < 1e-4, "{:?}", cube.position);
        }
        assert!(cube.is_static);
        assert_eq!(
            cube.content,
            Content::Toy(PlacedKind::Primitive {
                shape: 3,
                color: [2.0, 0.0, 0.0, 1.0],
                flags: 2
            })
        );
        let quad = toy(|k| matches!(k, PlacedKind::Primitive { shape: 5, .. }));
        assert_eq!(quad.scale, [-1.0, 1.0, 1.0]);
        assert!(matches!(
            quad.content,
            Content::Toy(PlacedKind::Primitive { flags: 2, .. })
        ));
        assert_eq!(quad.smoothing, object::SMOOTHING);
        let text = toy(|k| matches!(k, PlacedKind::Text { .. }));
        assert_eq!(
            text.content,
            Content::Toy(PlacedKind::Text {
                format: "hi".into(),
                display_size: [200.0, 50.0]
            })
        );
        assert!(out.iter().any(|p| p.content
            == Content::Pickup {
                item: "5".into(),
                chance: 50.0,
                locked: false
            }));
    }

    #[test]
    fn broken_json_is_an_error() {
        assert!(Schematic::parse("{").is_err());
        assert!(Schematic::parse("{\"Blocks\": 3}").is_err());
    }

    #[test]
    fn clutter_is_there_or_not_with_everything_below_it() {
        let json = r#"{"RootObjectId":1,"Blocks":[
            {"Name":"never","ObjectId":2,"ParentId":1,"BlockType":38,"Properties":{"SpawnChance":0}},
            {"Name":"x","ObjectId":3,"ParentId":2,"BlockType":44},
            {"Name":"always","ObjectId":4,"ParentId":1,"BlockType":38,"Properties":{"SpawnChance":100}},
            {"Name":"y","ObjectId":5,"ParentId":4,"BlockType":44},
            {"Name":"half","ObjectId":6,"ParentId":1,"BlockType":38,"Properties":{"SpawnChance":50}},
            {"Name":"z","ObjectId":7,"ParentId":6,"BlockType":44}]}"#;
        let schematic = Schematic::parse(json).unwrap();
        let root = Transform::new([0.0; 3], [0.0, 0.0, 0.0, 1.0], [1.0; 3]);
        let names = |seed| {
            let mut names = Vec::new();
            schematic.place(
                root,
                seed,
                |v| names.extend(v.placement.map(|_| v.name.to_owned())),
                &mut BTreeMap::new(),
            );
            names.sort_unstable();
            names
        };
        let mut halves = 0;
        for seed in 0..200 {
            let there = names(seed);
            assert_eq!(there, names(seed));
            assert_eq!(there[0], "y");
            assert!(!there.contains(&"x".to_owned()));
            halves += there.len() - 1;
        }
        assert!((60..140).contains(&halves), "{halves}");
    }
}
