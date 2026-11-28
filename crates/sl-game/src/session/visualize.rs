//! `VisualizeCollidersCommand`: the box colliders of a room drawn as transient
//! `PrimitiveObjectToy` cubes. The transforms and layer colours come from the extracted
//! collision data, so the toys use exactly the geometry the server collides against.

use sl_net::{ConnectionId, MirrorServer, world::World};
use sl_physics::data::ShapeData;
use sl_physics::math::{Affine, q_from_affine};

use super::Session;
use crate::admin_toys::ToyKind;
use crate::geometry::Vec3;

/// `PrimitiveFlags.Visible`: the drawings must not add colliders to the physics world.
const PRIMITIVE_VISIBLE: u8 = 2;

/// `VisualizeCollidersCommand.LayerToColor`, with the command's fixed `0.7` alpha.
fn layer_color(layers: &[String], layer: u8) -> [f32; 4] {
    match layers.get(usize::from(layer)).map(String::as_str) {
        Some("Default") => [1.0, 0.0, 0.0, 0.7],
        Some("InvisibleCollider") => [0.0, 1.0, 0.0, 0.7],
        Some("Glass") => [0.0, 0.0, 1.0, 0.7],
        Some("Fence") => [0.0, 1.0, 1.0, 0.7],
        Some("TransparentFX") => [0.0, 0.0, 0.0, 0.7],
        _ => [1.0, 1.0, 1.0, 0.7],
    }
}

impl Session {
    /// `NetworkClient.prefabs` must contain a `PrimitiveObjectToy` before the command runs.
    pub fn has_admin_toy_kind(&self, kind: ToyKind) -> bool {
        self.admin_toys.has_template(kind)
    }

    /// The mapgen room key of a room, for its extracted collider entries.
    pub fn room_collider_key(&self, room: usize) -> Option<&str> {
        self.rooms.room_key(room)
    }

    /// The primitive toys currently visualizing a room, for the command's toggle and tests.
    pub fn visualized_collider_ids(&self, room: usize) -> &[u32] {
        self.visualized_colliders
            .get(&room)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    /// `ClearNullInstances` plus the per-room toggle of `VisualizeCollidersCommand`.
    pub fn clear_visualized_colliders(
        &mut self,
        room: usize,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        // `ClearNullInstances`: toys removed by a reset or another command leave no object.
        let rooms: Vec<usize> = self.visualized_colliders.keys().copied().collect();
        for other in rooms {
            let live: Vec<u32> = self
                .visualized_colliders
                .get(&other)
                .map(|ids| {
                    ids.iter()
                        .copied()
                        .filter(|id| world.get(*id).is_some() && self.admin_toy_handles(*id))
                        .collect()
                })
                .unwrap_or_default();
            self.visualized_colliders.insert(other, live);
        }
        self.visualized_colliders.retain(|_, ids| !ids.is_empty());
        let Some(ids) = self.visualized_colliders.remove(&room) else {
            return false;
        };
        for net_id in ids {
            self.destroy_admin_toy(net_id, world, server, now);
        }
        true
    }

    /// `GetComponentsInChildren<BoxCollider>` of the room, instantiated as visible cubes.
    /// Returns the number of spawned toys, zero when the room's collider data is unavailable.
    #[allow(clippy::too_many_arguments)]
    pub fn visualize_room_colliders(
        &mut self,
        room: usize,
        admin: ConnectionId,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> usize {
        let Some(cube) = self
            .schema
            .enum_value("PrimitiveType", "Cube")
            .and_then(|v| i32::try_from(v).ok())
        else {
            return 0;
        };
        // Clone the geometry before spawning: each toy mutates the session's physics world.
        let prepared: Vec<(Vec3, [f32; 4], Vec3, [f32; 4])> = {
            let Some(key) = self.rooms.room_key(room) else {
                return 0;
            };
            let Some(position) = self.rooms.room_position(room) else {
                return 0;
            };
            let Some(rotation) = self.rooms.room_rotation(room) else {
                return 0;
            };
            let Some(colliders) = self.admin_toys.colliders() else {
                return 0;
            };
            let Some(entries) = colliders.prefabs.get(&format!("room:{key}")) else {
                return 0;
            };
            let root = Affine::from_pose(position, rotation);
            entries
                .iter()
                .filter_map(|entry| {
                    let ShapeData::Box { center, size } = entry.shape else {
                        return None;
                    };
                    let transform = root.then(&Affine::from_rows(&entry.matrix));
                    // `Transform.TransformVector(center)` and `transform.lossyScale * size`.
                    let pose = transform.point(center);
                    let rotation = q_from_affine(&transform);
                    let scale = std::array::from_fn(|axis| {
                        let column = [
                            transform.0[0][axis],
                            transform.0[1][axis],
                            transform.0[2][axis],
                        ];
                        (column[0] * column[0] + column[1] * column[1] + column[2] * column[2])
                            .sqrt()
                            * size[axis].abs()
                    });
                    Some((
                        pose,
                        rotation,
                        scale,
                        layer_color(&colliders.layers, entry.layer),
                    ))
                })
                .collect()
        };
        let mut ids = Vec::with_capacity(prepared.len());
        for (position, rotation, scale, color) in prepared {
            let Ok(net_id) =
                self.spawn_admin_toy(admin, ToyKind::PrimitiveObject, &[], world, server, now)
            else {
                continue;
            };
            self.set_admin_toy_primitive_type(net_id, cube, world);
            self.set_admin_toy_primitive_flags(net_id, PRIMITIVE_VISIBLE, world);
            self.set_admin_toy_primitive_color(net_id, color, world);
            self.set_admin_toy_transform(
                net_id,
                Some(position),
                Some(rotation),
                Some(scale),
                world,
                server,
                now,
            );
            ids.push(net_id);
        }
        let count = ids.len();
        self.visualized_colliders
            .entry(room)
            .or_default()
            .extend(ids);
        count
    }
}
