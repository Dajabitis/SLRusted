//! Owner-thread collider edits. One stable id per operation; a call is all-or-nothing.
//! No networking, no second simulation, no solver steps inside a commit.
use super::{
    Affine, Body, ColliderPlacement, HashMap, HashSet, PhysicsWorld, Shape, Vec3, make_instance,
    posed, scaled_placement,
};

/// Bounds both command count and total affected placements, including rescaled bodies.
pub const MAX_BODY_EDITS: usize = 8192;

#[derive(Clone, Debug)]
pub enum BodyEdit {
    Create {
        id: u32,
        placements: Vec<ColliderPlacement>,
        position: Vec3,
        rotation: [f32; 4],
        scale: Option<Vec3>,
    },
    Move {
        id: u32,
        position: Vec3,
        rotation: [f32; 4],
        scale: Option<Vec3>,
    },
    Destroy(u32),
}

impl BodyEdit {
    pub fn id(&self) -> u32 {
        match self {
            Self::Create { id, .. } | Self::Move { id, .. } | Self::Destroy(id) => *id,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum BodyBatchError {
    #[error("batch or placement limit exceeded")]
    Limit,
    #[error("unable to reserve batch capacity")]
    Capacity,
    #[error("a body was edited twice in the same commit")]
    Duplicate,
    #[error("body id already occupied")]
    Conflict,
    #[error("unknown body id")]
    Missing,
    #[error("invalid pose or collider placement")]
    Invalid,
}

impl PhysicsWorld {
    /// Diagnostic counter at the actual full rebuild site, local to this world instance.
    pub fn dynamic_rebuild_count(&self) -> u64 {
        self.dynamic_rebuilds
    }

    /// Check local and world frames before allocating a body or touching the live solver.
    pub fn can_place_body(
        &self,
        placements: &[ColliderPlacement],
        position: Vec3,
        rotation: [f32; 4],
        scale: Vec3,
    ) -> bool {
        self.validate_placements(placements, position, rotation, scale, |_| true)
    }

    fn validate_placements(
        &self,
        placements: &[ColliderPlacement],
        position: Vec3,
        rotation: [f32; 4],
        scale: Vec3,
        mut accepts: impl FnMut(&super::Instance) -> bool,
    ) -> bool {
        if placements.is_empty()
            || placements.len() > MAX_BODY_EDITS
            || !position.into_iter().all(f32::is_finite)
            || !(0.999..=1.001).contains(&rotation.into_iter().map(|x| x * x).sum::<f32>())
            || !scale.into_iter().all(|v| v.is_finite() && v > 0.0)
        {
            return false;
        }
        let pose = Affine::from_pose(position, rotation);
        placements.iter().all(|p| {
            let (shape, local, layer, ..) = p.geometry;
            let m = p.material;
            if layer >= 32
                || !local.0.iter().flatten().all(|v| v.is_finite())
                || !m.friction.is_finite()
                || m.friction < 0.0
                || m.static_friction.is_some_and(|x| !x.is_finite() || x < 0.0)
                || !m.restitution.is_finite()
                || m.restitution < 0.0
            {
                return false;
            }
            match shape {
                Shape::Mesh(index)
                    if self
                        .meshes
                        .get(index as usize)
                        .is_none_or(|m| m.triangles.is_empty()) =>
                {
                    return false;
                }
                Shape::Sphere { radius, .. } | Shape::Capsule { radius, .. }
                    if !radius.is_finite() || radius <= 0.0 =>
                {
                    return false;
                }
                Shape::Sphere { center, .. } if !center.into_iter().all(f32::is_finite) => {
                    return false;
                }
                Shape::Capsule { a, b, .. } if !a.into_iter().chain(b).all(f32::is_finite) => {
                    return false;
                }
                _ => {}
            }
            let scaled = scaled_placement(scale, p);
            [&scaled, &posed(&pose, &scaled)]
                .into_iter()
                .enumerate()
                .all(|(index, frame)| {
                    make_instance(&self.meshes, frame).is_some_and(|i| {
                        i.inverse.0.iter().flatten().all(|v| v.is_finite())
                            && i.bounds
                                .min
                                .into_iter()
                                .zip(i.bounds.max)
                                .all(|(min, max)| min.is_finite() && max.is_finite() && min <= max)
                            && (index != 0 || accepts(&i))
                    })
                })
        })
    }

    /// Validates and reserves first. Rejection leaves ids, queries, Rapier, and revision intact.
    /// Moves use the usual pose/scale path. A structural commit compacts once, retaining survivor
    /// order, and appends new bodies in request order. Query stamps advance once per change.
    pub fn apply_body_batch(&mut self, edits: Vec<BodyEdit>) -> Result<(), BodyBatchError> {
        use BodyBatchError as Error;
        if edits.is_empty() {
            return Ok(());
        }
        if edits.len() > MAX_BODY_EDITS {
            return Err(Error::Limit);
        }
        let mut indices = HashMap::with_capacity(edits.len());
        for edit in &edits {
            if indices.insert(edit.id(), None).is_some() {
                return Err(Error::Duplicate);
            }
        }
        for (index, body) in self.bodies.iter().enumerate() {
            if let Some(slot) = indices.get_mut(&body.id) {
                *slot = Some(index);
            }
        }
        let mut additions = 0;
        let mut added_shapes = 0;
        let mut budget = MAX_BODY_EDITS;
        let mut removed = HashSet::new();
        let mut solver = self
            .dynamics
            .as_deref()
            .map(|d| d.chamber_preflight(&self.layers, &self.meshes));
        for edit in &edits {
            let found = indices[&edit.id()];
            let (local, position, rotation, scale) = match edit {
                BodyEdit::Create {
                    placements,
                    position,
                    rotation,
                    scale,
                    ..
                } => {
                    if found.is_some() {
                        return Err(Error::Conflict);
                    }
                    additions += 1;
                    added_shapes += placements.len();
                    (placements, *position, *rotation, scale.unwrap_or([1.0; 3]))
                }
                BodyEdit::Move {
                    position,
                    rotation,
                    scale,
                    ..
                } => {
                    let body = &self.bodies[found.ok_or(Error::Missing)?];
                    (
                        &body.local,
                        *position,
                        *rotation,
                        scale.unwrap_or(body.scale),
                    )
                }
                BodyEdit::Destroy(id) => {
                    let body = &self.bodies[found.ok_or(Error::Missing)?];
                    budget = budget.checked_sub(body.local.len()).ok_or(Error::Limit)?;
                    removed.insert(*id);
                    continue;
                }
            };
            budget = budget.checked_sub(local.len()).ok_or(Error::Limit)?;
            let rebuild_shape = found.is_none_or(|i| self.bodies[i].scale != scale);
            if !self.validate_placements(local, position, rotation, scale, |instance| {
                !rebuild_shape || solver.as_mut().is_none_or(|check| check(instance))
            }) {
                return Err(Error::Invalid);
            }
        }
        drop(solver);
        self.bodies
            .try_reserve(additions)
            .map_err(|_| Error::Capacity)?;
        self.body_bounds
            .try_reserve(additions)
            .map_err(|_| Error::Capacity)?;
        self.dynamic
            .try_reserve(added_shapes)
            .map_err(|_| Error::Capacity)?;
        // All fallible validations are complete. Poses use original offsets before compaction.
        let mut changed = false;
        for edit in &edits {
            if let BodyEdit::Move {
                id,
                position,
                rotation,
                scale,
            } = edit
            {
                let index = indices[id].expect("validated body index");
                changed |= self.move_body_at(index, *position, *rotation, *scale);
            }
        }
        if !removed.is_empty() {
            for edit in &edits {
                if let BodyEdit::Destroy(id) = edit {
                    self.open_to.remove(id);
                    let body = &self.bodies[indices[id].expect("validated body index")];
                    if self.panels.get(id).is_some_and(|p| p.body == Some(*id)) {
                        self.panels.remove(id);
                    }
                    if let Some(d) = self.dynamics.as_deref_mut() {
                        d.remove_chamber(body);
                    }
                }
            }
            self.bodies.retain(|b| !removed.contains(&b.id));
        }
        for edit in edits {
            if let BodyEdit::Create {
                id,
                placements,
                position,
                rotation,
                scale,
            } = edit
            {
                let body = Body {
                    id,
                    local: placements,
                    pose: (position, rotation),
                    scale: scale.unwrap_or([1.0; 3]),
                    first: 0,
                };
                if let Some(d) = self.dynamics.as_deref_mut() {
                    d.insert_chamber(
                        &body,
                        &self.layers,
                        &self.meshes,
                        &self.disabled,
                        &self.triggers,
                    );
                }
                self.bodies.push(body);
            }
        }
        if additions != 0 || !removed.is_empty() {
            self.rebuild_dynamic();
            changed = true;
        }
        if changed {
            Self::bump_revision(&mut self.world_id, &mut self.revision);
        }
        Ok(())
    }
}
