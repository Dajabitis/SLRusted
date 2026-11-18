//! `CharacterModel` hitboxes (`HitboxIdentity`): the colliders a role's model carries for shots,
//! in the model's default pose. The original server moves them with the animated skeleton; here
//! they stand as in the prefab, turned with the player's horizontal look.

use std::collections::HashMap;

use serde::Deserialize;
use sl_physics::PhysicsWorld;
use sl_physics::data::{ColliderData, ColliderFile, ShapeData, WorldBuilder};

use crate::geometry::{Vec3, add, multiply, rotate, sub};

/// A role's model as `roles.json` has it (`movement.model`).
#[derive(Clone, Debug, Deserialize)]
pub struct ModelData {
    /// The model root under the player (`CharacterModel.Setup` keeps the template's pose).
    pub local_position: Vec3,
    pub local_rotation: [f32; 4],
    pub colliders: Vec<HitboxColliderData>,
}

/// A collider of a hitbox, from the model root (3x4 rows).
#[derive(Clone, Debug, Deserialize)]
pub struct HitboxColliderData {
    /// The index in `CharacterModel.Hitboxes`.
    pub hitbox: usize,
    /// `HitboxType`.
    #[serde(rename = "type")]
    pub kind: u8,
    pub matrix: [f32; 12],
    #[serde(flatten)]
    pub shape: ShapeData,
}

/// What a ray hit of a model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModelHit {
    pub distance: f32,
    /// The index in `CharacterModel.Hitboxes`.
    pub index: u8,
    /// `HitboxType`.
    pub kind: u8,
}

/// A role's hitboxes in model space.
#[derive(Clone, Debug)]
pub struct ModelHitboxes {
    world: PhysicsWorld,
    local_position: Vec3,
    local_rotation: [f32; 4],
    kinds: HashMap<usize, u8>,
}

/// The rotation of a player turned `yaw` degrees (`Quaternion.Euler(0, yaw, 0)`).
fn yaw_rotation(yaw: f32) -> [f32; 4] {
    let half = yaw.to_radians() / 2.0;
    [0.0, half.sin(), 0.0, half.cos()]
}

fn conjugate(q: [f32; 4]) -> [f32; 4] {
    [-q[0], -q[1], -q[2], q[3]]
}

impl ModelHitboxes {
    /// `None` for a model without hitbox colliders.
    pub fn new(data: &ModelData) -> Option<Self> {
        if data.colliders.is_empty() {
            return None;
        }
        let mut prefabs: HashMap<String, Vec<ColliderData>> = HashMap::new();
        let mut kinds = HashMap::new();
        for c in &data.colliders {
            kinds.insert(c.hitbox, c.kind);
            prefabs
                .entry(c.hitbox.to_string())
                .or_default()
                .push(ColliderData {
                    material: Default::default(),
                    attachments: Vec::new(),
                    layer: 0,
                    trigger: false,
                    matrix: c.matrix,
                    identity: None,
                    path: String::new(),
                    shape: c.shape.clone(),
                });
        }
        let file = ColliderFile {
            dynamics: None,
            layers: vec!["Hitbox".into()],
            collision_matrix: vec![1],
            meshes: Vec::new(),
            terrains: Vec::new(),
            prefabs,
        };
        let mut builder = WorldBuilder::new(&file);
        for &index in kinds.keys() {
            // The owner is the hitbox index + 1.
            builder
                .add_prefab(
                    &index.to_string(),
                    [0.0; 3],
                    [0.0, 0.0, 0.0, 1.0],
                    index as u32 + 1,
                    |_| 0,
                )
                .ok()?;
        }
        Some(Self {
            world: builder.build(),
            local_position: data.local_position,
            local_rotation: data.local_rotation,
            kinds,
        })
    }

    /// The first hitbox along a ray within `max`, for a player whose capsule is centered at
    /// `center` and who looks `yaw` degrees around.
    pub fn raycast(
        &self,
        center: Vec3,
        yaw: f32,
        origin: Vec3,
        dir: Vec3,
        max: f32,
    ) -> Option<ModelHit> {
        let body = yaw_rotation(yaw);
        let root_position = add(center, rotate(body, self.local_position));
        let root_rotation = multiply(body, self.local_rotation);
        let inverse = conjugate(root_rotation);
        let local_origin = rotate(inverse, sub(origin, root_position));
        let local_dir = rotate(inverse, dir);
        let hit = self.world.raycast(local_origin, local_dir, max, 1)?;
        let index = hit.owner.checked_sub(1)? as usize;
        Some(ModelHit {
            distance: hit.distance,
            index: index as u8,
            kind: self.kinds.get(&index).copied().unwrap_or(0),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A body box (hitbox 0) and a head sphere (hitbox 1) on a model whose root is 1 m below the
    /// player's center.
    fn model() -> ModelHitboxes {
        let identity = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        ModelHitboxes::new(&ModelData {
            local_position: [0.0, -1.0, 0.0],
            local_rotation: [0.0, 0.0, 0.0, 1.0],
            colliders: vec![
                HitboxColliderData {
                    hitbox: 0,
                    kind: 0,
                    matrix: identity,
                    shape: ShapeData::Box {
                        center: [0.0, 1.0, 0.0],
                        size: [0.6, 0.8, 0.2],
                    },
                },
                HitboxColliderData {
                    hitbox: 1,
                    kind: 2,
                    matrix: identity,
                    shape: ShapeData::Sphere {
                        center: [0.0, 1.7, 0.0],
                        radius: 0.12,
                    },
                },
            ],
        })
        .unwrap()
    }

    #[test]
    fn rays_find_the_hitbox_in_the_players_pose() {
        let m = model();
        let center = [10.0, 5.0, 0.0];
        // From the front (-z) at chest and head height.
        let body = m
            .raycast(center, 0.0, [10.0, 5.0, -5.0], [0.0, 0.0, 1.0], 10.0)
            .unwrap();
        assert_eq!((body.index, body.kind), (0, 0));
        assert!((body.distance - 4.9).abs() < 1e-4);
        let head = m
            .raycast(center, 0.0, [10.0, 5.7, -5.0], [0.0, 0.0, 1.0], 10.0)
            .unwrap();
        assert_eq!((head.index, head.kind), (1, 2));
        // Beside the body: 0.25 m off the center hits the 0.6 m wide box facing front, but not
        // once the player turned 90 degrees (the box is 0.2 m deep).
        let side = [10.25, 5.0, -5.0];
        assert!(
            m.raycast(center, 0.0, side, [0.0, 0.0, 1.0], 10.0)
                .is_some()
        );
        assert!(
            m.raycast(center, 90.0, side, [0.0, 0.0, 1.0], 10.0)
                .is_none()
        );
        // Out of reach.
        assert!(
            m.raycast(center, 0.0, [10.0, 5.0, -5.0], [0.0, 0.0, 1.0], 4.0)
                .is_none()
        );
    }
}
