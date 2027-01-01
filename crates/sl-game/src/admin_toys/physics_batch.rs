//! Owner-thread world edits. Keep handle allocation and the physics registry in the same commit.
use super::{
    AdminToys, PHYSICS_ONLY_ID_BASE, PhysicsColliderHandle, PhysicsOnlyCollider,
    valid_collider_pose,
};
use crate::geometry::Vec3;
use sl_net::world::World;
use sl_physics::body_batch::{BodyBatchError, BodyEdit, MAX_BODY_EDITS};
use sl_physics::{ColliderPlacement, PhysicsWorld};

/// Physics-only operations. One operation per handle per batch; None keeps a body's current scale.
#[derive(Clone, Debug)]
pub enum PhysicsColliderEdit {
    Spawn {
        placements: Vec<ColliderPlacement>,
        position: Vec3,
        rotation: [f32; 4],
        scale: Option<Vec3>,
    },
    Move {
        handle: PhysicsColliderHandle,
        position: Vec3,
        rotation: [f32; 4],
        scale: Option<Vec3>,
    },
    Destroy(PhysicsColliderHandle),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum PhysicsBatchError {
    #[error("physics world not installed")]
    WorldUnavailable,
    #[error("unknown, removed or pending collider handle")]
    InactiveHandle,
    #[error("collider id space exhausted")]
    IdExhausted,
    #[error(transparent)]
    Body(#[from] BodyBatchError),
}

impl crate::session::Session {
    /// Atomically edit physics-only colliders in this installed world. Returns only newly
    /// allocated handles, in Spawn order. Errors leave the world and handle sequence intact.
    pub fn apply_physics_batch(
        &mut self,
        edits: Vec<PhysicsColliderEdit>,
    ) -> Result<Vec<PhysicsColliderHandle>, PhysicsBatchError> {
        let physics = self
            .physics
            .as_mut()
            .ok_or(PhysicsBatchError::WorldUnavailable)?;
        self.admin_toys.apply_physics_batch(edits, physics)
    }
}

impl AdminToys {
    /// At most MAX_BODY_EDITS operations and affected placements. Nothing is replicated.
    pub fn apply_physics_batch(
        &mut self,
        edits: Vec<PhysicsColliderEdit>,
        physics: &mut PhysicsWorld,
    ) -> Result<Vec<PhysicsColliderHandle>, PhysicsBatchError> {
        if edits.len() > MAX_BODY_EDITS {
            return Err(BodyBatchError::Limit.into());
        }
        let mut next = self.next_physics_only;
        let mut bodies = Vec::with_capacity(edits.len());
        let mut creates = Vec::new();
        let mut moves = Vec::new();
        let mut destroys = Vec::new();
        let mut handles = Vec::new();
        let mut budget = MAX_BODY_EDITS;
        let attached = |h: PhysicsColliderHandle| {
            h.registry == self.physics_registry
                && self
                    .physics_only
                    .get(&h.id)
                    .is_some_and(|entry| entry.attached)
        };
        for edit in edits {
            match edit {
                PhysicsColliderEdit::Spawn {
                    mut placements,
                    position,
                    rotation,
                    scale,
                } => {
                    // Bound staging before cloning input. The world also accounts for moved
                    // and removed placements, and validates every shape, not just the first.
                    budget = budget
                        .checked_sub(placements.len())
                        .ok_or(BodyBatchError::Limit)?;
                    let rotation = valid_collider_pose(position, rotation, scale)
                        .ok_or(BodyBatchError::Invalid)?;
                    let id = PHYSICS_ONLY_ID_BASE
                        .checked_add(next)
                        .ok_or(PhysicsBatchError::IdExhausted)?;
                    next += 1;
                    placements = placements
                        .into_iter()
                        .map(|p| p.with_group_owner(id, id))
                        .collect();
                    bodies.push(BodyEdit::Create {
                        id,
                        placements: placements.clone(),
                        position,
                        rotation,
                        scale,
                    });
                    creates.push((
                        id,
                        PhysicsOnlyCollider {
                            placements,
                            position,
                            rotation,
                            scale,
                            attached: true,
                        },
                    ));
                    handles.push(PhysicsColliderHandle {
                        registry: self.physics_registry,
                        id,
                    });
                }
                PhysicsColliderEdit::Move {
                    handle,
                    position,
                    rotation,
                    scale,
                } => {
                    let id = handle.id;
                    if !attached(handle) {
                        return Err(PhysicsBatchError::InactiveHandle);
                    }
                    let rotation = valid_collider_pose(position, rotation, scale)
                        .ok_or(BodyBatchError::Invalid)?;
                    bodies.push(BodyEdit::Move {
                        id,
                        position,
                        rotation,
                        scale,
                    });
                    moves.push((id, position, rotation, scale));
                }
                PhysicsColliderEdit::Destroy(handle) => {
                    if !attached(handle) {
                        return Err(PhysicsBatchError::InactiveHandle);
                    }
                    bodies.push(BodyEdit::Destroy(handle.id));
                    destroys.push(handle.id);
                }
            }
        }
        self.physics_only
            .try_reserve(creates.len())
            .map_err(|_| BodyBatchError::Capacity)?;
        physics.apply_body_batch(bodies)?;
        // No callbacks, fallible validation or allocation between commit and publication.
        for id in destroys {
            self.physics_only.remove(&id);
        }
        for (id, position, rotation, scale) in moves {
            let entry = self
                .physics_only
                .get_mut(&id)
                .expect("validated single edit per id");
            entry.position = position;
            entry.rotation = rotation;
            entry.scale = scale.or(entry.scale);
        }
        self.physics_only.extend(creates);
        self.next_physics_only = next;
        Ok(handles)
    }

    /// The older replication API is best-effort. Keep its semantics distinct from the
    /// strict API above, while committing a whole chunk of valid primitive shapes at once.
    pub(super) fn attach_toy_bodies(
        &mut self,
        ids: &[u32],
        physics: &mut PhysicsWorld,
        world: &World,
    ) {
        for &id in ids {
            let shear = self
                .toys
                .get(&id)
                .filter(|toy| toy.parent != 0)
                .and_then(|toy| self.world_transform(toy, world).shear());
            if let Some(toy) = self.toys.get_mut(&id) {
                toy.shear = shear;
            }
        }
        for chunk in ids.chunks(MAX_BODY_EDITS) {
            let mut edits = Vec::new();
            for &id in chunk {
                let Some(toy) = self.toys.get(&id) else {
                    continue;
                };
                let placements = self.body_placements(physics, id, toy);
                if placements.is_empty() {
                    continue;
                }
                let (position, rotation, scale) = self.body_pose(toy, world);
                edits.push(BodyEdit::Create {
                    id,
                    placements,
                    position,
                    rotation,
                    scale: Some(scale),
                });
            }
            let staged: Vec<_> = edits.iter().map(BodyEdit::id).collect();
            let ok = physics.apply_body_batch(edits).is_ok();
            for id in staged {
                if ok || self.add_body(physics, id, &self.toys[&id], world) {
                    let toy = self.toys.get_mut(&id).expect("staged toy");
                    toy.body = true;
                    physics.open_to_roles(id, toy.blocker.map_or(0, |b| b.roles));
                }
            }
        }
    }

    /// Legacy pending colliders can include missing meshes: filter those independently,
    /// avoiding a bad sibling poisoning the valid chunk. They stay pending if unplaceable.
    pub(super) fn attach_pending_colliders(&mut self, physics: &mut PhysicsWorld) {
        let mut ids: Vec<_> = self
            .physics_only
            .iter()
            .filter(|(_, e)| !e.attached)
            .map(|(&id, _)| id)
            .collect();
        ids.sort_unstable();
        for chunk in self.physics_chunks(&ids) {
            let mut edits = Vec::new();
            for &id in chunk {
                let e = &self.physics_only[&id];
                let placements: Vec<_> = e
                    .placements
                    .iter()
                    .filter(|p| {
                        physics.can_place_body(
                            std::slice::from_ref(*p),
                            e.position,
                            e.rotation,
                            e.scale.unwrap_or([1.0; 3]),
                        )
                    })
                    .cloned()
                    .collect();
                if !placements.is_empty() {
                    edits.push(BodyEdit::Create {
                        id,
                        placements,
                        position: e.position,
                        rotation: e.rotation,
                        scale: e.scale,
                    });
                }
            }
            let staged: Vec<_> = edits.iter().map(BodyEdit::id).collect();
            let ok = physics.apply_body_batch(edits).is_ok();
            for id in staged {
                let e = self.physics_only.get_mut(&id).expect("staged collider");
                // Single-object compatibility for an oversized legacy body or an id collision.
                if !ok {
                    if physics.add_body_placements(id, e.placements.clone()) == 0 {
                        physics.remove_body(id);
                        continue;
                    }
                    physics.set_body_transform(id, e.position, e.rotation, e.scale);
                }
                e.attached = true;
            }
        }
    }

    pub(super) fn remove_attached_colliders(&self, physics: &mut PhysicsWorld) {
        let mut ids: Vec<_> = self
            .physics_only
            .iter()
            .filter(|(_, e)| e.attached)
            .map(|(&id, _)| id)
            .collect();
        ids.sort_unstable();
        for chunk in self.physics_chunks(&ids) {
            let edits = chunk.iter().copied().map(BodyEdit::Destroy).collect();
            if physics.apply_body_batch(edits).is_err() {
                // A missing legacy body must not prevent the rest of the cleanup.
                for &id in chunk {
                    physics.remove_body(id);
                }
            }
        }
    }

    fn physics_chunks<'a>(&self, ids: &'a [u32]) -> Vec<&'a [u32]> {
        let mut chunks = Vec::new();
        let mut start = 0;
        let mut count = 0;
        for (i, id) in ids.iter().enumerate() {
            let cost = self.physics_only[id].placements.len().max(1);
            if i != start && count + cost > MAX_BODY_EDITS {
                chunks.push(&ids[start..i]);
                start = i;
                count = 0;
            }
            count += cost;
        }
        if start < ids.len() {
            chunks.push(&ids[start..]);
        }
        chunks
    }
}
