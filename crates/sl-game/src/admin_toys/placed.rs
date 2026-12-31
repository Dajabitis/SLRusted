//! Toys placed by a plugin with an explicit pose and complete initial state, instead of the
//! `spawntoy` arguments and the spawning admin's camera.

use std::collections::HashSet;

use serde_json::{Value, json};
use sl_net::MirrorServer;
use sl_net::world::World;
use sl_physics::PhysicsWorld;
use sl_physics::body_batch::{BodyEdit, MAX_BODY_EDITS};

use super::{
    AdminToys, COLLIDER_SHAPES, HOST_CONNECTION, MAX_BOUNDS, PRIMITIVE_TYPES, Pose, Primitive,
    Searchable, ToyError, ToyKind, color_json, vec3_json,
};
use crate::geometry::Vec3;
use crate::waypoints::Waypoints;
pub use sl_map_editor::PlacedKind;

/// How the game makes a [`PlacedKind`].
trait Placeable {
    fn toy(&self) -> ToyKind;
    fn valid(&self) -> bool;
    fn sync_vars(&self) -> Vec<(&'static str, Value)>;
}

impl Placeable for PlacedKind {
    fn toy(&self) -> ToyKind {
        match self {
            Self::Primitive { .. } | Self::Blocker { .. } => ToyKind::PrimitiveObject,
            Self::Light { .. } => ToyKind::LightSource,
            Self::Text { .. } => ToyKind::Text,
            Self::Interactable { .. } => ToyKind::InvisibleInteractable,
            Self::Waypoint { .. } => ToyKind::Waypoint,
            Self::Capybara { .. } => ToyKind::Capybara,
            Self::Camera { variant, .. } => match variant {
                0 => ToyKind::LczCamera,
                1 => ToyKind::HczCamera,
                2 => ToyKind::EzCamera,
                3 => ToyKind::EzArmCamera,
                _ => ToyKind::SzCamera,
            },
            Self::SportTarget => ToyKind::SportTarget,
            Self::DboyTarget => ToyKind::DboyTarget,
            Self::BinaryTarget => ToyKind::BinaryTarget,
        }
    }

    fn valid(&self) -> bool {
        let finite = |v: &[f32]| v.iter().all(|v| v.is_finite());
        match self {
            Self::Primitive {
                shape,
                color,
                flags,
            } => (0..PRIMITIVE_TYPES.len() as i32).contains(shape) && finite(color) && *flags <= 3,
            Self::Blocker { shape, .. } => (0..PRIMITIVE_TYPES.len() as i32).contains(shape),
            Self::Light {
                color,
                intensity,
                range,
                shadow_strength,
                spot_angle,
                inner_spot_angle,
                ..
            } => {
                let numbers = [
                    *intensity,
                    *range,
                    *shadow_strength,
                    *spot_angle,
                    *inner_spot_angle,
                ];
                finite(color) && finite(&numbers)
            }
            Self::Text {
                format,
                display_size,
            } => format.len() <= mirror_proto::buffer::MAX_STRING_LENGTH && finite(display_size),
            Self::Interactable {
                shape, duration, ..
            } => (0..COLLIDER_SHAPES.len() as i32).contains(shape) && duration.is_finite(),
            Self::Waypoint { priority, .. } => priority.is_finite(),
            Self::Camera { variant, label } => {
                (0..=4).contains(variant) && label.len() <= mirror_proto::buffer::MAX_STRING_LENGTH
            }
            Self::Capybara { .. } | Self::SportTarget | Self::DboyTarget | Self::BinaryTarget => {
                true
            }
        }
    }

    fn sync_vars(&self) -> Vec<(&'static str, Value)> {
        match self {
            Self::Primitive {
                shape,
                color,
                flags,
            } => vec![
                ("PrimitiveType", json!(shape)),
                ("MaterialColor", color_json(*color)),
                ("PrimitiveFlags", json!(flags)),
            ],
            Self::Blocker { shape, .. } => vec![
                ("PrimitiveType", json!(shape)),
                ("PrimitiveFlags", json!(super::PRIMITIVE_COLLIDABLE)),
            ],
            Self::Light {
                color,
                intensity,
                range,
                shadow_type,
                shadow_strength,
                light_type,
                shape,
                spot_angle,
                inner_spot_angle,
            } => vec![
                ("LightColor", color_json(*color)),
                ("LightIntensity", json!(intensity)),
                ("LightRange", json!(range)),
                ("ShadowType", json!(shadow_type)),
                ("ShadowStrength", json!(shadow_strength)),
                ("LightType", json!(light_type)),
                ("LightShape", json!(shape)),
                ("SpotAngle", json!(spot_angle)),
                ("InnerSpotAngle", json!(inner_spot_angle)),
            ],
            Self::Text {
                format,
                display_size: [x, y],
            } => vec![
                ("_textFormat", json!(format)),
                ("_displaySize", json!({"x": x, "y": y})),
            ],
            Self::Interactable {
                shape,
                duration,
                locked,
            } => vec![
                ("Shape", json!(shape)),
                ("InteractionDuration", json!(duration)),
                ("IsLocked", json!(locked)),
            ],
            Self::Waypoint {
                priority,
                visualize,
            } => vec![
                ("Priority", json!(priority)),
                ("VisualizeBounds", json!(visualize)),
            ],
            Self::Capybara { collisions } => vec![("CollisionsEnabled", json!(collisions))],
            Self::Camera { label, .. } => vec![("Label", json!(label))],
            Self::SportTarget | Self::DboyTarget | Self::BinaryTarget => Vec::new(),
        }
    }
}

/// A toy in world space.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedToy {
    pub kind: PlacedKind,
    pub position: Vec3,
    /// A unit quaternion (x, y, z, w).
    pub rotation: [f32; 4],
    /// May be negative (mirrored) on any axis.
    pub scale: Vec3,
    /// `AdminToyBase.MovementSmoothing`.
    pub smoothing: u8,
    /// `AdminToyBase.IsStatic`.
    pub is_static: bool,
    /// The `MainCoords` of the room it is in, which only cameras report.
    pub room: [i8; 3],
    /// Spawned hidden from everyone, see [`World::set_shown_to`].
    pub hidden: bool,
    /// The net id of the `SpawnableCullingParent` that switches it off, of the toy that shears
    /// it, or 0.
    pub parent: u32,
    /// The place of its parent among the toys spawned with it, which comes before it.
    pub parent_toy: Option<usize>,
    /// Its pose under the toy that shears it.
    pub local: Option<sl_map_editor::Pose>,
}

impl PlacedToy {
    pub fn valid(&self) -> bool {
        self.position
            .iter()
            .chain(&self.scale)
            .chain(
                self.local
                    .iter()
                    .flat_map(|l| l.position.iter().chain(&l.scale)),
            )
            .all(|v| v.is_finite() && v.abs() <= 100_000.0)
            && [Some(self.rotation), self.local.map(|l| l.rotation)]
                .iter()
                .flatten()
                .all(|r| (r.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() <= 0.001)
            && self.kind.valid()
    }

    /// Whether it can be static while it stands still. A waypoint uses the flag itself, and a
    /// camera turns.
    pub(super) fn rests(&self) -> bool {
        !self.is_static
            && !matches!(
                self.kind,
                PlacedKind::Waypoint { .. } | PlacedKind::Camera { .. }
            )
    }

    /// A zero axis is a legal Unity scale but has no invertible collider transform.
    pub(super) fn spawn_scale(&self) -> Vec3 {
        match self.kind {
            PlacedKind::Waypoint { .. } => [1.0; 3],
            _ => self.scale.map(|v| {
                if v.abs() < 1e-4 {
                    1e-4f32.copysign(v)
                } else {
                    v
                }
            }),
        }
    }

    /// `WaypointToy.BoundsSize`, clamped as the vanilla command does.
    pub(super) fn bounds(&self) -> Vec3 {
        self.scale.map(|v| v.abs().min(MAX_BOUNDS))
    }

    /// Every SyncVar beyond the transform. They go out in the first spawn message, not as
    /// later deltas.
    pub(super) fn sync_vars(&self) -> Vec<(&'static str, Value)> {
        let mut vars = self.kind.sync_vars();
        vars.push(("MovementSmoothing", json!(self.smoothing)));
        vars.push(("IsStatic", json!(self.is_static || self.rests())));
        if matches!(self.kind, PlacedKind::Waypoint { .. }) {
            vars.push(("BoundsSize", vec3_json(self.bounds())));
        }
        vars
    }
}

impl AdminToys {
    /// Spawns toys in order; each result is the net id or why that toy was refused. Collision
    /// bodies are attached together afterwards, so a large batch rebuilds the world once.
    pub fn spawn_placed(
        &mut self,
        toys: &[PlacedToy],
        physics: Option<&mut PhysicsWorld>,
        world: &mut World,
        waypoints: &mut Waypoints,
        server: &mut MirrorServer,
        now: f64,
    ) -> Vec<Result<u32, ToyError>> {
        let mut children = Vec::new();
        let mut results: Vec<Result<u32, ToyError>> = Vec::with_capacity(toys.len());
        for toy in toys {
            let parent = toy.parent_toy.and_then(|at| results.get(at)?.as_ref().ok());
            let parent = parent.copied().unwrap_or(toy.parent);
            let resolved;
            let toy = if toy.parent_toy.is_none() && (toy.local.is_none() || parent != 0) {
                toy
            } else {
                resolved = PlacedToy {
                    parent,
                    local: toy.local.filter(|_| parent != 0),
                    ..toy.clone()
                };
                &resolved
            };
            results.push(if toy.valid() {
                let pose = Pose {
                    camera: toy.position,
                    camera_rotation: toy.rotation,
                    feet: toy.position,
                    yaw: 0.0,
                    fpc: false,
                    room: toy.room,
                };
                let result = self.spawn_inner(
                    toy.kind.toy(),
                    HOST_CONNECTION,
                    &[],
                    pose,
                    None,
                    world,
                    waypoints,
                    server,
                    now,
                    None,
                    Some(toy),
                );
                if let (Ok(id), true) = (&result, toy.parent != 0) {
                    children.push((*id, toy.parent));
                }
                result
            } else {
                Err(ToyError::InvalidPlacement)
            });
        }
        self.parented.extend(children.iter().map(|(id, _)| *id));
        self.parents
            .extend(children.iter().map(|(_, parent)| *parent));
        if let Some(physics) = physics {
            let ids: Vec<u32> = results
                .iter()
                .filter_map(|r| r.as_ref().ok().copied())
                .collect();
            self.attach_toy_bodies(&ids, physics, world);
        }
        results
    }

    /// Makes a placed toy look and work like `kind`, which is of the same kind as it was.
    pub fn update_placed(
        &mut self,
        net_id: u32,
        kind: &PlacedKind,
        smoothing: u8,
        world: &mut World,
        physics: Option<&mut PhysicsWorld>,
    ) -> bool {
        let Some(toy) = self.toys.get_mut(&net_id) else {
            return false;
        };
        if toy.kind != kind.toy() || !kind.valid() {
            return false;
        }
        let rebuild = match *kind {
            PlacedKind::Primitive { shape, flags, .. } => {
                let old = toy.primitive.replace(Primitive { kind: shape, flags });
                old.is_none_or(|old| (old.kind, old.flags) != (shape, flags))
            }
            PlacedKind::Interactable {
                shape,
                duration,
                locked,
            } => {
                toy.searchable = Some(Searchable { duration, locked });
                std::mem::replace(&mut toy.searchable_shape, shape) != shape
            }
            _ => false,
        };
        for (name, value) in kind.sync_vars() {
            self.set_var(net_id, name, value, world);
        }
        self.set_smoothing(net_id, smoothing, world);
        if rebuild {
            self.rebuild_body(net_id, world, physics);
        }
        true
    }

    /// Destroys many toys at once. One at a time, each removal would rebuild the collision
    /// world and scan every other toy for children.
    pub fn destroy_placed(
        &mut self,
        ids: &[u32],
        physics: Option<&mut PhysicsWorld>,
        world: &mut World,
        waypoints: &mut Waypoints,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let ids: HashSet<u32> = ids
            .iter()
            .copied()
            .filter(|id| self.toys.contains_key(id))
            .collect();
        if let Some(physics) = physics {
            let mut bodies: Vec<u32> = ids
                .iter()
                .copied()
                .filter(|id| self.toys[id].body)
                .collect();
            bodies.sort_unstable();
            for chunk in bodies.chunks(MAX_BODY_EDITS) {
                let edits = chunk.iter().copied().map(BodyEdit::Destroy).collect();
                if physics.apply_body_batch(edits).is_err() {
                    for &id in chunk {
                        physics.remove_body(id);
                    }
                }
            }
        }
        // Children outlive their parent, as in `destroy`.
        let orphans: Vec<u32> = self
            .toys
            .iter()
            .filter(|(id, toy)| ids.contains(&toy.parent) && !ids.contains(id))
            .map(|(&id, _)| id)
            .collect();
        for id in orphans {
            self.set_parent(id, 0, world, waypoints, None, server, now);
        }
        let abandoned: Vec<_> = self
            .searches
            .iter()
            .filter(|(_, search)| ids.contains(&search.target))
            .map(|(&conn, _)| conn)
            .collect();
        for conn in abandoned {
            self.cancel(conn, world, server, now);
        }
        for id in ids {
            if let Some(waypoint) = self.toys.remove(&id).and_then(|toy| toy.waypoint) {
                waypoints.remove_toy_waypoint(waypoint);
            }
            world.destroy(server, id, now);
        }
    }
}
