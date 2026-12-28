//! `CharacterModel` hitboxes (`HitboxIdentity`), posed in the model's coordinate system and
//! turned with the player's model root.

use std::collections::HashMap;

use serde::Deserialize;
use sl_physics::data::{ShapeData, raycast_primitive};
use sl_physics::math::Affine;

use crate::geometry::{Vec3, add, dot, length, multiply, rotate, scale, sub};

pub mod locomotion;

/// A role's model as `roles.json` has it (`movement.model`).
#[derive(Clone, Debug, Deserialize)]
pub struct ModelData {
    #[serde(default)]
    pub prefab: String,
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

/// One hitbox in world space (see `ModelHitboxes::hitboxes_world`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HitboxPose {
    /// `HitboxIdentity` index.
    pub index: u8,
    /// `HitboxType` value.
    pub kind: u8,
    pub center: Vec3,
    /// Full size along model axes, scaled.
    pub size: Vec3,
}

fn shape_center_size(shape: &ShapeData) -> (Vec3, Vec3) {
    match shape {
        ShapeData::Box { center, size } => (*center, *size),
        ShapeData::Sphere { center, radius } => (*center, [*radius * 2.0; 3]),
        ShapeData::Capsule {
            center,
            radius,
            height,
            direction,
        } => {
            // Physics treats `height` as the total capsule length.
            let mut size = [*radius * 2.0; 3];
            let axis = (*direction as usize).min(2);
            size[axis] = *height;
            (*center, size)
        }
        ShapeData::Mesh { .. } | ShapeData::Terrain { .. } => ([0.0; 3], [0.0; 3]),
    }
}

/// A role's hitboxes in model space.
#[derive(Clone, Debug)]
pub struct ModelHitboxes {
    local_position: Vec3,
    local_rotation: [f32; 4],
    kinds: HashMap<usize, u8>,
    colliders: Vec<HitboxColliderData>,
    prefab: String,
    /// No collider reaches further than this from the model root at scale 1.
    reach: f32,
}

/// The farthest a collider can be from the model root; unbounded for a mesh.
fn collider_reach(collider: &HitboxColliderData) -> f32 {
    if matches!(
        collider.shape,
        ShapeData::Mesh { .. } | ShapeData::Terrain { .. }
    ) {
        return f32::INFINITY;
    }
    let affine = Affine::from_rows(&collider.matrix);
    let (center, size) = shape_center_size(&collider.shape);
    let axis = |i: usize| {
        let mut half = [0.0; 3];
        half[i] = size[i] / 2.0;
        length(affine.vector(half))
    };
    // Physics scales a sphere or capsule radius by the largest axis.
    let largest = (0..3)
        .map(|i| {
            let mut unit = [0.0; 3];
            unit[i] = 1.0;
            length(affine.vector(unit))
        })
        .fold(0.0, f32::max);
    let round = size.into_iter().fold(0.0, f32::max) / 2.0 * largest;
    length(affine.point(center)) + (axis(0) + axis(1) + axis(2)).max(round)
}

/// The rotation of a player turned `yaw` degrees (`Quaternion.Euler(0, yaw, 0)`).
fn yaw_rotation(yaw: f32) -> [f32; 4] {
    let half = yaw.to_radians() / 2.0;
    [0.0, half.sin(), 0.0, half.cos()]
}

fn conjugate(q: [f32; 4]) -> [f32; 4] {
    [-q[0], -q[1], -q[2], q[3]]
}

/// Rounding must not make [`ModelHitboxes::overlap_capsule`] skip a player it would hit.
const REACH_SLACK: f32 = 0.01;

/// `AntiWallclipSubcontroller` copy radius: the offset sphere is always 0.22 m.
pub const ANTIWALLCLIP_RADIUS: f32 = 0.22;

/// `AntiWallclipSubcontroller.FindTargetOffset` with its corridor rule, from the
/// forward/back sphere-cast distances (`None` = no hit within fwd+back range).
/// The result is the signed local +Z offset the whole model shifts by.
pub fn antiwallclip_target(
    forward: f32,
    back: f32,
    fpc_radius: f32,
    hit_forward: Option<f32>,
    hit_back: Option<f32>,
) -> f32 {
    // Both copy distances inside the slack: no offset (too narrow to help).
    if forward < fpc_radius - ANTIWALLCLIP_RADIUS && back < fpc_radius - ANTIWALLCLIP_RADIUS {
        return 0.0;
    }
    let range = forward + back;
    let clip_f = hit_forward.map_or(-range, |d| forward - d);
    let clip_b = hit_back.map_or(-range, |d| back - d);
    if clip_f + clip_b < 0.0 {
        // `Mathf.Clamp(0, clip_b, -clip_f)`; the branch guarantees clip_b < -clip_f.
        0.0f32.clamp(clip_b, -clip_f)
    } else {
        (clip_b - clip_f) * 0.5
    }
}

/// `Scp096CharacterModel.ScalableHitbox.SetScale`: capsule radius and height scale
/// about the collider's own center; every other shape and all transforms (hence
/// every `CenterOfMass`) stay put.
fn scaled_shape(shape: &ShapeData, scale: f32) -> ShapeData {
    match shape {
        ShapeData::Capsule {
            center,
            radius,
            height,
            direction,
        } if scale != 1.0 => ShapeData::Capsule {
            center: *center,
            radius: radius * scale,
            height: height * scale,
            direction: *direction,
        },
        other => other.clone(),
    }
}

impl ModelHitboxes {
    /// `None` for a model without hitbox colliders.
    pub fn new(data: &ModelData) -> Option<Self> {
        if data.colliders.is_empty() {
            return None;
        }
        let mut kinds = HashMap::new();
        for c in &data.colliders {
            kinds.insert(c.hitbox, c.kind);
        }
        Some(Self {
            local_position: data.local_position,
            local_rotation: data.local_rotation,
            kinds,
            colliders: data.colliders.clone(),
            prefab: data.prefab.clone(),
            reach: data
                .colliders
                .iter()
                .map(collider_reach)
                .fold(0.0, f32::max),
        })
    }

    pub(crate) fn matches_capture(&self, prefab: &str, hitboxes: usize) -> bool {
        self.prefab == prefab && self.kinds.keys().max().is_some_and(|&last| last < hitboxes)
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
        self.raycast_scaled(center, yaw, [1.0; 3], origin, dir, max, 1.0, [0.0; 3])
    }

    /// `raycast` with the owner's `FpcScaleController.Scale`. The hitboxes remain in model space
    /// and the input ray range and returned distance use world units. `capsule_scale` is the
    /// victim-side capsule multiplier (SCP-096's rage scale); centers do not move.
    #[allow(clippy::too_many_arguments)]
    pub fn raycast_scaled(
        &self,
        center: Vec3,
        yaw: f32,
        scale: Vec3,
        origin: Vec3,
        dir: Vec3,
        max: f32,
        capsule_scale: f32,
        root_offset: Vec3,
    ) -> Option<ModelHit> {
        let (local_origin, local_dir, units_per_meter) =
            self.model_ray(center, yaw, scale, root_offset, origin, dir)?;
        let local_limit = max * units_per_meter;
        self.colliders
            .iter()
            .filter_map(|collider| {
                let affine = Affine::from_rows(&collider.matrix);
                let shape = scaled_shape(&collider.shape, capsule_scale);
                let distance =
                    raycast_primitive(&shape, &affine, local_origin, local_dir, local_limit)?;
                Some(ModelHit {
                    distance: distance / units_per_meter,
                    index: u8::try_from(collider.hitbox).ok()?,
                    kind: collider.kind,
                })
            })
            .min_by(|a, b| a.distance.total_cmp(&b.distance))
    }

    /// Raycast the primitive colliders at the supplied native poses, indexed by `HitboxIdentity`.
    /// Each matrix places that hitbox in model space with its animated hierarchy and scale.
    pub fn raycast_in_pose(
        &self,
        center: Vec3,
        yaw: f32,
        matrices: &[[f32; 12]],
        origin: Vec3,
        dir: Vec3,
        max: f32,
    ) -> Option<ModelHit> {
        self.raycast_in_pose_scaled(
            center, yaw, matrices, [1.0; 3], origin, dir, max, 1.0, [0.0; 3],
        )
    }

    /// `raycast_in_pose` with the owner's scale: the pose matrices are in the model's local
    /// space, and the ray is divided by the scale in `model_ray`. `capsule_scale` is the
    /// victim-side capsule multiplier (SCP-096's rage scale).
    #[allow(clippy::too_many_arguments)]
    pub fn raycast_in_pose_scaled(
        &self,
        center: Vec3,
        yaw: f32,
        matrices: &[[f32; 12]],
        scale: Vec3,
        origin: Vec3,
        dir: Vec3,
        max: f32,
        capsule_scale: f32,
        root_offset: Vec3,
    ) -> Option<ModelHit> {
        let (origin, dir, units_per_meter) =
            self.model_ray(center, yaw, scale, root_offset, origin, dir)?;
        let local_limit = max * units_per_meter;
        self.colliders
            .iter()
            .filter_map(|collider| {
                let matrix = Affine::from_rows(matrices.get(collider.hitbox)?);
                let shape = scaled_shape(&collider.shape, capsule_scale);
                let distance = raycast_primitive(&shape, &matrix, origin, dir, local_limit)?;
                Some(ModelHit {
                    distance: distance / units_per_meter,
                    index: u8::try_from(collider.hitbox).ok()?,
                    kind: collider.kind,
                })
            })
            .min_by(|a, b| a.distance.total_cmp(&b.distance))
    }

    fn model_ray(
        &self,
        center: Vec3,
        yaw: f32,
        scale: Vec3,
        root_offset: Vec3,
        origin: Vec3,
        dir: Vec3,
    ) -> Option<(Vec3, Vec3, f32)> {
        let body = yaw_rotation(yaw);
        // CharacterModel.OnPlayerMove: TransformPoint scales the model offset by the hub's
        // localScale. The model is a child of the hub (SetModel: SetParent(Hub.transform)),
        // so its hitboxes inherit the scale; dividing the ray by it undoing that.
        // `root_offset` is the summed IModelPositionOffsetProvider offset in the
        // same local space (AntiWallclip forward, SCP-106 submerge up).
        let offset = [
            (self.local_position[0] + root_offset[0]) * scale[0],
            (self.local_position[1] + root_offset[1]) * scale[1],
            (self.local_position[2] + root_offset[2]) * scale[2],
        ];
        let root_position = add(center, rotate(body, offset));
        // `CharacterModel.OnPlayerMove`: the prefab's offset multiplies the owner's yaw.
        let inverse = conjugate(multiply(self.local_rotation, body));
        let local_origin = rotate(inverse, sub(origin, root_position));
        let local_dir = rotate(inverse, dir);
        let local_dir = std::array::from_fn(|axis| local_dir[axis] / scale[axis]);
        let local_length = length(local_dir);
        let units_per_meter = local_length / length(dir);
        if !units_per_meter.is_finite() || units_per_meter <= 0.0 {
            return None;
        }
        Some((
            [
                local_origin[0] / scale[0],
                local_origin[1] / scale[1],
                local_origin[2] / scale[2],
            ],
            local_dir.map(|component| component / local_length),
            units_per_meter,
        ))
    }

    /// `Physics.OverlapCapsule` against the model's hitboxes, approximated by spheres sampled
    /// every half radius along the sweep: the `HitboxIdentity` index of the first hitbox the
    /// capsule touches, in flight order.
    #[allow(clippy::too_many_arguments)]
    pub fn overlap_capsule(
        &self,
        center: Vec3,
        yaw: f32,
        hub_scale: Vec3,
        from: Vec3,
        to: Vec3,
        radius: f32,
        capsule_scale: f32,
        root_offset: Vec3,
    ) -> Option<u8> {
        let delta = sub(to, from);
        let distance = length(delta);
        // Most sweeps are nowhere near the player: skip the samples that cannot touch it.
        let root = add(
            center,
            rotate(
                yaw_rotation(yaw),
                self.scaled_root_offset(root_offset, hub_scale),
            ),
        );
        let largest = hub_scale.into_iter().map(f32::abs).fold(0.0, f32::max);
        let reach = self.reach * largest * capsule_scale.max(1.0) + radius + REACH_SLACK;
        let along = if distance > 0.0 {
            (dot(sub(root, from), delta) / (distance * distance)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if length(sub(add(from, scale(delta, along)), root)) > reach {
            return None;
        }
        let steps = (distance / (radius * 0.5).max(0.02)).ceil().max(1.0) as usize;
        for step in 0..=steps {
            let t = step as f32 / steps as f32;
            let point = add(from, scale(delta, t));
            if let Some(&index) = self
                .overlap_sphere(
                    center,
                    yaw,
                    hub_scale,
                    point,
                    radius,
                    capsule_scale,
                    root_offset,
                )
                .first()
            {
                return Some(index);
            }
        }
        None
    }

    /// The `HitboxType` of a `HitboxIdentity` index.
    pub fn hitbox_kind(&self, index: u8) -> u8 {
        self.kinds.get(&(index as usize)).copied().unwrap_or(0)
    }

    /// World-space pose of every hitbox collider for a player at `center` facing
    /// `yaw` with the given model scale. Sizes are in model axes (pre-yaw), scaled
    /// per axis; centers are world positions. Mesh/terrain shapes report size 0.
    pub fn hitboxes_world(
        &self,
        center: Vec3,
        yaw: f32,
        scale: Vec3,
        capsule_scale: f32,
        root_offset: Vec3,
    ) -> Vec<HitboxPose> {
        let body = yaw_rotation(yaw);
        let offset = self.scaled_root_offset(root_offset, scale);
        let root_position = add(center, rotate(body, offset));
        // Forward rotation is the conjugate of model_ray's inverse.
        let forward = multiply(self.local_rotation, body);
        // Several colliders can share one HitboxIdentity: merge per index below.
        let mut poses: Vec<HitboxPose> = Vec::new();
        for collider in &self.colliders {
            if matches!(
                collider.shape,
                ShapeData::Mesh { .. } | ShapeData::Terrain { .. }
            ) {
                continue;
            }
            let Some(index) = u8::try_from(collider.hitbox).ok() else {
                continue;
            };
            let affine = Self::scaled_affine(&Affine::from_rows(&collider.matrix), scale);
            let (local_center, size) =
                shape_center_size(&scaled_shape(&collider.shape, capsule_scale));
            let model_point = affine.point(local_center);
            let center = add(root_position, rotate(forward, model_point));
            // Transform each local axis through the scaled collider before taking its absolute extent.
            let mut extents = [0.0f32; 3];
            for (axis, &axis_size) in size.iter().enumerate() {
                let basis = [
                    f32::from(axis == 0),
                    f32::from(axis == 1),
                    f32::from(axis == 2),
                ];
                let rotated = rotate(forward, affine.vector(basis));
                for (extent, component) in extents.iter_mut().zip(rotated) {
                    *extent += component.abs() * axis_size;
                }
            }
            if let Some(existing) = poses.iter_mut().find(|p| p.index == index) {
                existing.center = [
                    (existing.center[0] + center[0]) / 2.0,
                    (existing.center[1] + center[1]) / 2.0,
                    (existing.center[2] + center[2]) / 2.0,
                ];
                for (size, extent) in existing.size.iter_mut().zip(extents) {
                    *size = size.max(extent);
                }
            } else {
                poses.push(HitboxPose {
                    index,
                    kind: collider.kind,
                    center,
                    size: extents,
                });
            }
        }
        poses
    }

    /// `Physics.OverlapSphere` against the model's hitboxes: the indices of the hitboxes the
    /// sphere overlaps, for a player whose capsule is centered at `center` and who looks `yaw`.
    #[allow(clippy::too_many_arguments)]
    pub fn overlap_sphere(
        &self,
        center: Vec3,
        yaw: f32,
        hub_scale: Vec3,
        sphere: Vec3,
        radius: f32,
        capsule_scale: f32,
        root_offset: Vec3,
    ) -> Vec<u8> {
        let body = yaw_rotation(yaw);
        let root_position = add(
            center,
            rotate(body, self.scaled_root_offset(root_offset, hub_scale)),
        );
        let inverse = conjugate(multiply(self.local_rotation, body));
        let local = rotate(inverse, sub(sphere, root_position));
        let mut out: Vec<u8> = self
            .colliders
            .iter()
            .filter(|c| {
                sl_physics::data::sphere_overlaps_primitive(
                    &scaled_shape(&c.shape, capsule_scale),
                    &Self::scaled_affine(&Affine::from_rows(&c.matrix), hub_scale),
                    local,
                    radius,
                )
            })
            .filter_map(|c| u8::try_from(c.hitbox).ok())
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }
    /// Model-space point to world for a player capsule at `center` looking `yaw`
    /// (the inverse of the transform `overlap_sphere` applies).
    fn model_to_world(
        &self,
        center: Vec3,
        yaw: f32,
        hub_scale: Vec3,
        root_offset: Vec3,
        local_point: Vec3,
    ) -> Vec3 {
        let body = yaw_rotation(yaw);
        let root = add(
            center,
            rotate(body, self.scaled_root_offset(root_offset, hub_scale)),
        );
        add(
            root,
            rotate(multiply(self.local_rotation, body), local_point),
        )
    }

    /// `(local_position + root_offset)` scaled componentwise by the hub scale
    /// (`CharacterModel.OnPlayerMove` applies model offsets through the scaled
    /// hub transform).
    fn scaled_root_offset(&self, root_offset: Vec3, hub_scale: Vec3) -> Vec3 {
        [
            (self.local_position[0] + root_offset[0]) * hub_scale[0],
            (self.local_position[1] + root_offset[1]) * hub_scale[1],
            (self.local_position[2] + root_offset[2]) * hub_scale[2],
        ]
    }

    /// World `CenterOfMass` (`HitboxIdentity.FastTr.position`: the hitbox collider's own
    /// transform origin) of every hitbox collider the sphere overlaps.
    #[allow(clippy::too_many_arguments)]
    pub fn sphere_hit_centers(
        &self,
        center: Vec3,
        yaw: f32,
        hub_scale: Vec3,
        sphere: Vec3,
        radius: f32,
        capsule_scale: f32,
        root_offset: Vec3,
    ) -> Vec<Vec3> {
        let body = yaw_rotation(yaw);
        let root_position = add(
            center,
            rotate(body, self.scaled_root_offset(root_offset, hub_scale)),
        );
        let inverse = conjugate(multiply(self.local_rotation, body));
        let local = rotate(inverse, sub(sphere, root_position));
        let mut out: Vec<Vec3> = Vec::new();
        for c in &self.colliders {
            let affine = Self::scaled_affine(&Affine::from_rows(&c.matrix), hub_scale);
            let shape = scaled_shape(&c.shape, capsule_scale);
            if sl_physics::data::sphere_overlaps_primitive(&shape, &affine, local, radius) {
                let point = self.model_to_world(
                    center,
                    yaw,
                    hub_scale,
                    root_offset,
                    affine.point([0.0; 3]),
                );
                if !out.contains(&point) {
                    out.push(point);
                }
            }
        }
        out
    }

    /// `diag(scale) ∘ affine`: the collider placement with the hub scale applied
    /// in model space (hub `localScale` inherited through the model parent).
    fn scaled_affine(affine: &Affine, scale: Vec3) -> Affine {
        let mut rows = affine.0;
        for i in 0..3 {
            rows[i] = rows[i].map(|c| c * scale[i]);
        }
        Affine(rows)
    }

    /// Pose-and-scale sphere centres, mirroring `raycast_in_pose_scaled`: the
    /// query is taken through the scaled root, colliders keep their animated
    /// pose matrices with the hub scale premultiplied.
    #[allow(clippy::too_many_arguments)]
    pub fn sphere_hit_centers_in_pose(
        &self,
        center: Vec3,
        yaw: f32,
        scale: Vec3,
        matrices: &[[f32; 12]],
        sphere: Vec3,
        radius: f32,
        capsule_scale: f32,
        root_offset: Vec3,
    ) -> Vec<Vec3> {
        let body = yaw_rotation(yaw);
        let scaled_offset = [
            (self.local_position[0] + root_offset[0]) * scale[0],
            (self.local_position[1] + root_offset[1]) * scale[1],
            (self.local_position[2] + root_offset[2]) * scale[2],
        ];
        let root = add(center, rotate(body, scaled_offset));
        let inverse = conjugate(multiply(self.local_rotation, body));
        let local = rotate(inverse, sub(sphere, root));
        let forward = multiply(self.local_rotation, body);
        let mut out: Vec<Vec3> = Vec::new();
        for c in &self.colliders {
            let Some(pose) = matrices.get(c.hitbox) else {
                continue;
            };
            let affine = Self::scaled_affine(&Affine::from_rows(pose), scale);
            let shape = scaled_shape(&c.shape, capsule_scale);
            if sl_physics::data::sphere_overlaps_primitive(&shape, &affine, local, radius) {
                let point = add(root, rotate(forward, affine.point([0.0; 3])));
                if !out.contains(&point) {
                    out.push(point);
                }
            }
        }
        out
    }

    /// Pose-and-scale box centres, the `DamageBox` counterpart of
    /// `sphere_hit_centers_in_pose`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn box_hit_centers_in_pose(
        &self,
        center: Vec3,
        yaw: f32,
        scale: Vec3,
        matrices: &[[f32; 12]],
        query: Vec3,
        half: Vec3,
        rotation: [f32; 4],
        capsule_scale: f32,
        root_offset: Vec3,
    ) -> Vec<Vec3> {
        let body = yaw_rotation(yaw);
        let scaled_offset = [
            (self.local_position[0] + root_offset[0]) * scale[0],
            (self.local_position[1] + root_offset[1]) * scale[1],
            (self.local_position[2] + root_offset[2]) * scale[2],
        ];
        let root = add(center, rotate(body, scaled_offset));
        let inverse = conjugate(multiply(self.local_rotation, body));
        let local = rotate(inverse, sub(query, root));
        let orientation = multiply(inverse, rotation);
        let forward = multiply(self.local_rotation, body);
        let mut out: Vec<Vec3> = Vec::new();
        for c in &self.colliders {
            let Some(pose) = matrices.get(c.hitbox) else {
                continue;
            };
            let affine = Self::scaled_affine(&Affine::from_rows(pose), scale);
            let shape = scaled_shape(&c.shape, capsule_scale);
            if sl_physics::data::box_overlaps_primitive(&shape, &affine, local, half, orientation) {
                let point = add(root, rotate(forward, affine.point([0.0; 3])));
                if !out.contains(&point) {
                    out.push(point);
                }
            }
        }
        out
    }

    /// World `CenterOfMass` of every hitbox collider the oriented box overlaps
    /// (`Scp096HitHandler.DamageBox`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn box_hit_centers(
        &self,
        center: Vec3,
        yaw: f32,
        hub_scale: Vec3,
        query: Vec3,
        half: Vec3,
        rotation: [f32; 4],
        capsule_scale: f32,
        root_offset: Vec3,
    ) -> Vec<Vec3> {
        let body = yaw_rotation(yaw);
        let root = add(
            center,
            rotate(body, self.scaled_root_offset(root_offset, hub_scale)),
        );
        let inverse = conjugate(multiply(self.local_rotation, body));
        let local = rotate(inverse, sub(query, root));
        let orientation = multiply(inverse, rotation);
        let mut out: Vec<Vec3> = Vec::new();
        for c in &self.colliders {
            let affine = Self::scaled_affine(&Affine::from_rows(&c.matrix), hub_scale);
            let shape = scaled_shape(&c.shape, capsule_scale);
            if sl_physics::data::box_overlaps_primitive(&shape, &affine, local, half, orientation) {
                let point = self.model_to_world(
                    center,
                    yaw,
                    hub_scale,
                    root_offset,
                    affine.point([0.0; 3]),
                );
                if !out.contains(&point) {
                    out.push(point);
                }
            }
        }
        out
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
            prefab: String::new(),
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
    fn a_capsule_sweep_skips_no_player_that_its_samples_touch() {
        let model = model();
        let center = [3.0, 1.0, -2.0];
        let (mut hits, mut misses) = (0, 0);
        for hub_scale in [[1.0; 3], [0.5, 1.0, 2.0], [1.5, 0.7, 1.0]] {
            for i in 0..40_i16 {
                for j in 0..12_i16 {
                    let angle = f32::from(i) * 0.4;
                    let away = f32::from(j) * 0.3;
                    let height = f32::from(i % 9) * 0.4 - 1.6;
                    let from = [
                        center[0] + angle.cos() * away,
                        center[1] + height,
                        center[2] + angle.sin() * away,
                    ];
                    let to = add(from, [angle.sin(), 0.2, -angle.cos()]);
                    let touches = (0..=21_i16).any(|step| {
                        let point = add(from, scale(sub(to, from), f32::from(step) / 21.0));
                        !model
                            .overlap_sphere(center, 30.0, hub_scale, point, 0.1, 1.0, [0.0; 3])
                            .is_empty()
                    });
                    // 1.02 m in steps of at most 5 cm: the 21 samples of the sweep itself.
                    let swept = model
                        .overlap_capsule(center, 30.0, hub_scale, from, to, 0.1, 1.0, [0.0; 3])
                        .is_some();
                    if touches {
                        hits += 1;
                        assert!(swept, "from={from:?} to={to:?} scale={hub_scale:?}");
                    } else {
                        misses += 1;
                    }
                }
            }
        }
        assert!(hits > 50 && misses > 50, "{hits} hits, {misses} misses");
    }

    #[test]
    fn charge_box_excludes_a_side_hit_inside_its_bounding_sphere() {
        let model = model();
        let half = [0.5, 0.9, 1.0];
        let query = [1.0, 0.0, 0.0];
        assert!(
            !model
                .overlap_sphere([0.0; 3], 0.0, [1.0; 3], query, length(half), 1.0, [0.0; 3])
                .is_empty()
        );
        assert!(
            model
                .box_hit_centers(
                    [0.0; 3],
                    0.0,
                    [1.0; 3],
                    query,
                    half,
                    yaw_rotation(0.0),
                    1.0,
                    [0.0; 3]
                )
                .is_empty()
        );
        assert!(
            !model
                .box_hit_centers(
                    [0.0; 3],
                    0.0,
                    [1.0; 3],
                    query,
                    half,
                    yaw_rotation(90.0),
                    1.0,
                    [0.0; 3]
                )
                .is_empty()
        );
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

    /// `Scp096CharacterModel.ScalableHitbox`: enraged SCP-096's capsule hitboxes scale
    /// radius and height by 1.5 about their own centers; transforms (hence every
    /// `CenterOfMass`) and non-capsule shapes are untouched.
    #[test]
    fn capsule_rage_scale_widens_capsules_about_their_center() {
        let identity = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let m = ModelHitboxes::new(&ModelData {
            prefab: String::new(),
            local_position: [0.0; 3],
            local_rotation: [0.0, 0.0, 0.0, 1.0],
            colliders: vec![HitboxColliderData {
                hitbox: 0,
                kind: 0,
                matrix: identity,
                shape: ShapeData::Capsule {
                    center: [0.0; 3],
                    radius: 0.2,
                    height: 1.0,
                    direction: 1,
                },
            }],
        })
        .unwrap();

        let snapshot = m.hitboxes_world([0.; 3], 0., [1., 2., 1.], 1.5, [0., -1., 0.]);
        assert_eq!(snapshot[0].center, [0., -2., 0.]);
        assert_eq!(snapshot[0].size, [0.6, 3., 0.6]);
        // A 0.1 sphere 0.39 from the axis: clear of the 0.2 surface, inside the 0.3 one.
        assert!(
            m.sphere_hit_centers(
                [0.0; 3],
                0.0,
                [1.0; 3],
                [0.39, 0.0, 0.0],
                0.1,
                1.0,
                [0.0; 3]
            )
            .is_empty()
        );
        assert_eq!(
            m.sphere_hit_centers(
                [0.0; 3],
                0.0,
                [1.0; 3],
                [0.39, 0.0, 0.0],
                0.1,
                1.5,
                [0.0; 3]
            ),
            vec![[0.0; 3]],
            "the center does not move when the capsule scales"
        );
        assert!(
            m.overlap_sphere(
                [0.0; 3],
                0.0,
                [1.0; 3],
                [0.39, 0.0, 0.0],
                0.1,
                1.0,
                [0.0; 3]
            )
            .is_empty()
        );
        assert_eq!(
            m.overlap_sphere(
                [0.0; 3],
                0.0,
                [1.0; 3],
                [0.39, 0.0, 0.0],
                0.1,
                1.5,
                [0.0; 3]
            ),
            vec![0]
        );

        // A ray past the segment end: vertical gap 0.25 from the scaled segment end
        // (0.45) is inside the scaled radius (0.3) but outside the base radius (0.2).
        assert!(
            m.raycast_scaled(
                [0.0; 3],
                0.0,
                [1.0; 3],
                [5.0, 0.7, 0.0],
                [-1.0, 0.0, 0.0],
                10.0,
                1.0,
                [0.0; 3]
            )
            .is_none()
        );
        let hit = m
            .raycast_scaled(
                [0.0; 3],
                0.0,
                [1.0; 3],
                [5.0, 0.7, 0.0],
                [-1.0, 0.0, 0.0],
                10.0,
                1.5,
                [0.0; 3],
            )
            .expect("the scaled capsule catches the ray past its segment end");
        assert_eq!(hit.index, 0);
    }

    #[test]
    fn scaled_animated_and_static_hitboxes_use_world_ray_distances() {
        let model = model();
        let center = [0.0; 3];
        let scale = [1.5, 1.0, 2.0];
        let origin = [0.0, 0.7, -5.0];
        let direction = [0.0, 0.0, 1.0];
        let identity = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let pose = [identity, identity];

        assert!(
            model
                .raycast_scaled(center, 0.0, scale, origin, direction, 4.7, 1.0, [0.0; 3])
                .is_none()
        );
        assert!(
            model
                .raycast_in_pose_scaled(
                    center, 0.0, &pose, scale, origin, direction, 4.7, 1.0, [0.0; 3]
                )
                .is_none()
        );
        let static_hit = model
            .raycast_scaled(center, 0.0, scale, origin, direction, 5.0, 1.0, [0.0; 3])
            .unwrap();
        let animated_hit = model
            .raycast_in_pose_scaled(
                center, 0.0, &pose, scale, origin, direction, 5.0, 1.0, [0.0; 3],
            )
            .unwrap();
        assert_eq!((static_hit.index, animated_hit.index), (1, 1));
        assert!((static_hit.distance - 4.76).abs() < 1e-4, "{static_hit:?}");
        assert!(
            (animated_hit.distance - static_hit.distance).abs() < 1e-4,
            "{animated_hit:?}"
        );
    }

    #[test]
    fn antiwallclip_target_matches_the_subcontroller_math() {
        // Open field: both clips are -range, the clamp lands on 0.
        assert_eq!(antiwallclip_target(0.4, 0.75, 0.36, None, None), 0.0);
        // Wall ahead inside the forward copy distance: pushed back by the overlap.
        assert!((antiwallclip_target(0.4, 0.75, 0.36, Some(0.1), None) + 0.3).abs() < 1e-6);
        // Wall behind: pushed forward by the back overlap.
        assert!((antiwallclip_target(0.4, 0.75, 0.36, None, Some(0.1)) - 0.65).abs() < 1e-6);
        // Walls both sides: centered between the two clips.
        assert!((antiwallclip_target(0.4, 0.75, 0.36, Some(0.1), Some(0.1)) - 0.175).abs() < 1e-6);
        // Corridor rule: both copy distances inside the slack (radius - 0.22) -> 0.
        assert_eq!(
            antiwallclip_target(0.1, 0.1, 0.36, Some(0.05), Some(0.05)),
            0.0
        );
    }

    #[test]
    fn root_offset_shifts_the_whole_model() {
        // One head sphere whose matrix origin (its CenterOfMass) sits at model
        // [0, 1.7, 0] over a root 1 m below the player centre.
        let m = ModelHitboxes::new(&ModelData {
            prefab: String::new(),
            local_position: [0.0, -1.0, 0.0],
            local_rotation: [0.0, 0.0, 0.0, 1.0],
            colliders: vec![HitboxColliderData {
                hitbox: 0,
                kind: 2,
                matrix: [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.7, 0.0, 0.0, 1.0, 0.0],
                shape: ShapeData::Sphere {
                    center: [0.0; 3],
                    radius: 0.12,
                },
            }],
        })
        .unwrap();
        // Head world centre is [0, 0.7, 0] for a player at the origin.
        assert!(
            m.sphere_hit_centers([0.0; 3], 0.0, [1.0; 3], [0.0, 1.2, 0.0], 0.1, 1.0, [0.0; 3])
                .is_empty()
        );
        assert_eq!(
            m.sphere_hit_centers(
                [0.0; 3],
                0.0,
                [1.0; 3],
                [0.0, 1.2, 0.0],
                0.1,
                1.0,
                [0.0, 0.5, 0.0]
            ),
            vec![[0.0, 1.2, 0.0]]
        );
        // Hub scale multiplies the root offset as well as collider placement:
        // scale y=2 puts the root at -2, the +0.5 offset lands it at -1, and
        // the head centre (1.7 scaled to 3.4) ends up at y=2.4.
        assert_eq!(
            m.sphere_hit_centers(
                [0.0; 3],
                0.0,
                [1.0, 2.0, 1.0],
                [0.0, 2.4, 0.0],
                0.1,
                1.0,
                [0.0, 0.5, 0.0]
            ),
            vec![[0.0, 2.4, 0.0]]
        );
    }

    #[test]
    fn model_rotation_offset_precedes_owner_rotation() {
        let mut model = model();
        let half_turn = std::f32::consts::FRAC_1_SQRT_2;
        model.local_position = [0.0; 3];
        model.local_rotation = [half_turn, 0.0, 0.0, half_turn];

        // The local +Y head turns into world +Z with the prefab's X rotation.
        // Applying the owner's Y rotation last would put it on +X instead.
        let head = model
            .raycast([0.0; 3], 90.0, [0.0, 1.0, 1.7], [0.0, -1.0, 0.0], 2.0)
            .unwrap();
        assert_eq!(head.index, 1);
        assert!((head.distance - 0.88).abs() < 1e-4);
    }
}
