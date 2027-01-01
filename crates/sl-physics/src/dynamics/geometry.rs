use std::collections::HashMap;

use rapier3d::prelude as r;

use crate::data::{DataError, TERRAIN_MAX_HEIGHT, TerrainData, decode};
use crate::math::{Aabb, Affine, Vec3, dot, sub};
use crate::{Instance, Layers, PhysicsWorld, Shape, TriangleMesh};

// Keep Unity's numeric XYZ basis. Both quaternion implementations apply the same algebra to
// those components, so poses, angular velocity and cross products all use the same convention.
pub(super) fn pose(position: Vec3, rotation: [f32; 4]) -> r::Pose {
    r::Pose::from_parts(
        position.into(),
        r::Rotation::from_array(rotation).normalize(),
    )
}

impl Instance {
    /// Narrow phase for an oriented query box against a placed primitive.
    /// Mesh callers must supply their own fallback.
    pub fn primitive_intersects_box(
        &self,
        center: Vec3,
        half: Vec3,
        rotation: [f32; 4],
    ) -> Option<bool> {
        let (shape, at) = self.primitive_pose()?;
        let query = r::Cuboid::new(r::Vector::from_array(half));
        rapier3d::parry::query::intersection_test(
            &pose(center, rotation),
            &query,
            &at,
            shape.as_ref(),
        )
        .ok()
        .map(|hit| hit.intersecting)
    }

    /// Whether this collider overlaps the oriented query box (`Physics.OverlapBox` against one
    /// collider): exact for primitives, and the separating-axis test of the collider's world
    /// bounds against the box for meshes, which have no primitive pose here.
    pub fn intersects_box(&self, center: Vec3, half: Vec3, rotation: [f32; 4]) -> bool {
        self.primitive_intersects_box(center, half, rotation)
            .unwrap_or_else(|| aabb_intersects_obb(&self.bounds, center, half, rotation))
    }

    fn primitive_pose(&self) -> Option<(r::SharedShape, r::Pose)> {
        shape_pose(&self.shape, &self.transform)
    }
}

/// Parry shape and pose for a placed primitive shape under `transform`.
pub(crate) fn shape_pose(shape: &Shape, transform: &Affine) -> Option<(r::SharedShape, r::Pose)> {
    Some(match *shape {
        Shape::Box => {
            let (at, residual) = split(transform);
            let half = residual.diagonal().abs() * 0.5;
            let shape = if (residual - r::Matrix::from_diagonal(residual.diagonal()))
                .to_cols_array()
                .into_iter()
                .all(|v| v.abs() <= 1e-6)
            {
                r::SharedShape::cuboid(half.x, half.y, half.z)
            } else {
                // A rotated child of a nonuniformly scaled parent can be sheared.
                let vertices = std::array::from_fn::<_, 8, _>(|i| {
                    let corner = std::array::from_fn(|axis| ((i >> axis) & 1) as f32 - 0.5);
                    residual * r::Vector::from_array(corner)
                });
                r::SharedShape::convex_hull(&vertices)?
            };
            (shape, at)
        }
        Shape::Sphere { center, radius } => (
            r::SharedShape::ball(radius),
            r::Pose::from_translation(center.into()),
        ),
        Shape::Capsule { a, b, radius } => {
            let center = (r::Vector::from_array(a) + r::Vector::from_array(b)) * 0.5;
            (
                r::SharedShape::capsule(
                    r::Vector::from_array(a) - center,
                    r::Vector::from_array(b) - center,
                    radius,
                ),
                r::Pose::from_translation(center),
            )
        }
        Shape::Mesh(_) => return None,
    })
}

impl PhysicsWorld {
    /// `Physics.OverlapBox` against one placed collider by instance index: exact for
    /// primitives (current animated pose included) and a per-triangle separating-axis
    /// test for meshes at their current transform, instead of the sweep bounds a mesh
    /// instance carries for broad-phase culling. A query box lying wholly inside a
    /// closed mesh volume without touching a triangle reads as a miss; the door and
    /// window panes this serves are far thinner than any query box.
    pub fn instance_intersects_box(
        &self,
        index: usize,
        center: Vec3,
        half: Vec3,
        rotation: [f32; 4],
    ) -> bool {
        let Some(inst) = self.instance(index) else {
            return false;
        };
        if let Some(hit) = inst.primitive_intersects_box(center, half, rotation) {
            return hit;
        }
        let Shape::Mesh(mesh_index) = inst.shape else {
            return aabb_intersects_obb(&inst.bounds, center, half, rotation);
        };
        let Some(mesh) = self.meshes.get(mesh_index as usize) else {
            return aabb_intersects_obb(&inst.bounds, center, half, rotation);
        };
        // The sweep bounds are a superset of every pose: a miss there cannot hit.
        if !aabb_intersects_obb(&inst.bounds, center, half, rotation) {
            return false;
        }
        let norm = rotation.iter().map(|c| c * c).sum::<f32>().sqrt();
        if !norm.is_finite() || norm <= 0.0 {
            return false;
        }
        let q = rotation.map(|c| c / norm);
        let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|axis| rotate(q, axis));
        let verts: Vec<Vec3> = mesh
            .vertices
            .iter()
            .map(|v| inst.transform.point(*v))
            .collect();
        mesh.triangles.iter().any(|tri| {
            let corners = [
                verts[tri[0] as usize],
                verts[tri[1] as usize],
                verts[tri[2] as usize],
            ];
            triangle_intersects_obb(corners, center, half, axes)
        })
    }
}

fn rotate(q: [f32; 4], v: Vec3) -> Vec3 {
    let [x, y, z, w] = q;
    let t = [
        2.0 * (y * v[2] - z * v[1]),
        2.0 * (z * v[0] - x * v[2]),
        2.0 * (x * v[1] - y * v[0]),
    ];
    [
        v[0] + w * t[0] + (y * t[2] - z * t[1]),
        v[1] + w * t[1] + (z * t[0] - x * t[2]),
        v[2] + w * t[2] + (x * t[1] - y * t[0]),
    ]
}

/// Triangle vs oriented box separating-axis test (box axes, triangle normal, and the
/// nine edge cross products). Touching counts as intersecting.
fn triangle_intersects_obb(tri: [Vec3; 3], center: Vec3, half: Vec3, axes: [Vec3; 3]) -> bool {
    let edges = [
        sub(tri[1], tri[0]),
        sub(tri[2], tri[1]),
        sub(tri[0], tri[2]),
    ];
    let mut tests: Vec<Vec3> = Vec::with_capacity(13);
    tests.extend(axes);
    tests.push(crate::math::cross(edges[0], edges[1]));
    for axis in axes {
        for edge in edges {
            tests.push(crate::math::cross(axis, edge));
        }
    }
    for axis in tests {
        if axis.iter().map(|c| c * c).sum::<f32>() <= f32::EPSILON {
            continue;
        }
        let tri_min = tri
            .iter()
            .map(|v| dot(*v, axis))
            .fold(f32::INFINITY, f32::min);
        let tri_max = tri
            .iter()
            .map(|v| dot(*v, axis))
            .fold(f32::NEG_INFINITY, f32::max);
        let box_radius: f32 = (0..3).map(|j| dot(axis, axes[j]).abs() * half[j]).sum();
        let box_center = dot(center, axis);
        if tri_max < box_center - box_radius || tri_min > box_center + box_radius {
            return false;
        }
    }
    true
}

/// Separating-axis test of a world AABB against an oriented box: the three axes of each box
/// and the nine cross products.
fn aabb_intersects_obb(bounds: &Aabb, center: Vec3, half: Vec3, rotation: [f32; 4]) -> bool {
    let norm = rotation.iter().map(|c| c * c).sum::<f32>().sqrt();
    if !norm.is_finite() || norm <= 0.0 {
        return false;
    }
    let rotation = rotation.map(|c| c / norm);
    let rotate = |v: Vec3| {
        let [x, y, z, w] = rotation;
        let t = [
            2.0 * (y * v[2] - z * v[1]),
            2.0 * (z * v[0] - x * v[2]),
            2.0 * (x * v[1] - y * v[0]),
        ];
        [
            v[0] + w * t[0] + (y * t[2] - z * t[1]),
            v[1] + w * t[1] + (z * t[0] - x * t[2]),
            v[2] + w * t[2] + (x * t[1] - y * t[0]),
        ]
    };
    let cross = |a: Vec3, b: Vec3| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let axes_a = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let axes_b = axes_a.map(rotate);
    let center_a = bounds.center();
    let half_a: Vec3 = std::array::from_fn(|i| (bounds.max[i] - bounds.min[i]) * 0.5);
    let delta = std::array::from_fn(|i| center[i] - center_a[i]);
    let mut axes: Vec<Vec3> = Vec::with_capacity(15);
    axes.extend(axes_a);
    axes.extend(axes_b);
    for a in axes_a {
        for b in axes_b {
            axes.push(cross(a, b));
        }
    }
    for axis in axes {
        let len2 = axis.iter().map(|c| c * c).sum::<f32>();
        if len2 <= f32::EPSILON {
            continue;
        }
        let radius_a: f32 = (0..3).map(|i| axis[i].abs() * half_a[i]).sum();
        let dot = |a: Vec3, b: Vec3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let radius_b: f32 = (0..3).map(|j| dot(axis, axes_b[j]).abs() * half[j]).sum();
        if dot(axis, delta).abs() > radius_a + radius_b {
            return false;
        }
    }
    true
}

#[derive(Clone, Default)]
pub(super) struct Shapes {
    meshes: HashMap<(u32, bool, [i64; 9]), r::SharedShape>,
    terrains: HashMap<u32, (r::SharedShape, r::Vector)>,
}

impl Shapes {
    pub(super) fn mesh_count(&self) -> usize {
        self.meshes.len()
    }

    pub(super) fn insert_terrain(
        &mut self,
        index: u32,
        terrain: &TerrainData,
    ) -> Result<(), DataError> {
        let res = terrain.resolution;
        let raw = decode(&terrain.heights)?;
        if res < 2
            || res
                .checked_mul(res)
                .is_none_or(|samples| samples > raw.len() / 2)
        {
            return Err(DataError::Invalid("terrain heightmap too small".into()));
        }
        // Array2 is column-major. Unity supplies samples in Z rows with X varying fastest.
        let heights = (0..res)
            .flat_map(|x| {
                let raw = &raw;
                (0..res).map(move |z| {
                    let at = (z * res + x) * 2;
                    f32::from(i16::from_le_bytes([raw[at], raw[at + 1]])) / TERRAIN_MAX_HEIGHT
                })
            })
            .collect();
        let [x, y, z] = terrain.scale;
        let intervals = (res - 1) as f32;
        let scale = r::Vector::new(x * intervals, y, z * intervals);
        use rapier3d::parry::shape::{HeightField, HeightFieldCellStatus, HeightFieldFlags};
        let mut field = HeightField::with_flags(
            rapier3d::parry::utils::Array2::new(res, res, heights),
            scale,
            HeightFieldFlags::FIX_INTERNAL_EDGES,
        );
        // A Unity TerrainCollider splits each grid cell along its local (0,0) -> (1,1)
        // diagonal. The default Parry subdivision is the opposite diagonal; on a
        // non-coplanar cell it changes the physical support height. Parry already stores
        // one status byte per cell, so selecting its native alternate subdivision keeps
        // the complete compact heightfield without allocating a dense triangle mesh.
        for z in 0..res - 1 {
            for x in 0..res - 1 {
                field.set_cell_status(z, x, HeightFieldCellStatus::ZIGZAG_SUBDIVISION);
            }
        }
        let shape = r::SharedShape::new(field);
        let center = r::Vector::new(scale.x * 0.5, 0.0, scale.z * 0.5);
        self.terrains.insert(index, (shape, center));
        Ok(())
    }

    pub(super) fn collider(
        &mut self,
        inst: &Instance,
        layers: &Layers,
        meshes: &[TriangleMesh],
        dynamic: bool,
        legacy_patch_friction: bool,
    ) -> Option<r::ColliderBuilder> {
        let (shape, at) = match inst.shape {
            Shape::Box | Shape::Sphere { .. } | Shape::Capsule { .. } => inst.primitive_pose()?,
            Shape::Mesh(index) if self.terrains.contains_key(&index) => {
                if dynamic {
                    return None;
                }
                let (shape, center) = self.terrains.get(&index)?;
                let at = r::Vector::from_array(inst.transform.point([0.0; 3])) + *center;
                (shape.clone(), r::Pose::from_translation(at))
            }
            Shape::Mesh(index) => {
                if dynamic && !inst.convex {
                    return None;
                }
                let (at, residual) = split(&inst.transform);
                // Rotate/translate instances without rebuilding their mesh BVH. Round only the
                // lookup key so equivalent scaled copies share despite quaternion round-off.
                let scale = residual
                    .to_cols_array()
                    .map(|v| (f64::from(v) * 100_000.0).round() as i64);
                let key = (index, inst.convex, scale);
                let shape = if let Some(shape) = self.meshes.get(&key) {
                    shape.clone()
                } else {
                    let mesh = meshes.get(index as usize)?;
                    let vertices: Vec<_> = mesh
                        .vertices
                        .iter()
                        .map(|&p| residual * r::Vector::from_array(p))
                        .collect();
                    let shape = if inst.convex {
                        r::SharedShape::convex_hull(&vertices)?
                    } else {
                        let mut triangles = mesh.triangles.clone();
                        if inst.mirrored {
                            // Preserve the front normal under a reflected local transform.
                            for triangle in &mut triangles {
                                triangle.swap(1, 2);
                            }
                        }
                        r::SharedShape::trimesh_with_flags(
                            vertices,
                            triangles,
                            r::TriMeshFlags::FIX_INTERNAL_EDGES,
                        )
                        .ok()?
                    };
                    self.meshes.insert(key, shape.clone());
                    shape
                };
                (shape, at)
            }
        };
        let material = inst.material;
        let static_friction = material.static_friction.unwrap_or(material.friction);
        let patch = legacy_patch_friction && shape.as_cuboid().is_some();
        let hooks = if static_friction != material.friction || material.restitution > 0.0 || patch {
            r::ActiveHooks::MODIFY_SOLVER_CONTACTS
        } else {
            r::ActiveHooks::empty()
        };
        let membership = 1u32.checked_shl(u32::from(inst.layer))?;
        let group = r::InteractionGroups::new(
            r::Group::from_bits_retain(membership),
            r::Group::from_bits_retain(layers.colliding_with(inst.layer)),
            r::InteractionTestMode::And,
        );
        Some(
            r::ColliderBuilder::new(shape)
                .position(at)
                .collision_groups(group)
                .active_hooks(hooks)
                .user_data(static_friction.to_bits().into())
                .friction(material.friction)
                .restitution(material.restitution)
                .friction_combine_rule(combine(material.friction_combine))
                .restitution_combine_rule(combine(material.restitution_combine)),
        )
    }
}

pub(super) fn split(affine: &Affine) -> (r::Pose, r::Matrix) {
    let columns = std::array::from_fn::<_, 3, _>(|i| {
        r::Vector::new(affine.0[0][i], affine.0[1][i], affine.0[2][i])
    });
    let [x, y, z] = columns;
    let x_axis = x.normalize();
    let z_axis = x_axis.cross(y).normalize();
    let basis = r::Matrix::from_cols(x_axis, z_axis.cross(x_axis), z_axis);
    let residual = basis.transpose() * r::Matrix::from_cols(x, y, z);
    let translation = affine.point([0.0; 3]);
    (
        r::Pose::from_parts(translation.into(), r::Rotation::from_mat3(&basis)),
        residual,
    )
}

pub(super) fn combine(mode: u8) -> r::CoefficientCombineRule {
    use r::CoefficientCombineRule::{Average, Max, Min, Multiply};
    // UnityEngine.PhysicsMaterialCombine.
    match mode {
        1 => Multiply,
        2 => Min,
        3 => Max,
        _ => Average,
    }
}

pub(super) fn constraints(raw: u8) -> r::LockedAxes {
    // UnityEngine.RigidbodyConstraints.
    const POSITION_X: u8 = 1 << 1;
    const ROTATION_X: u8 = 1 << 4;
    let flags = [
        (POSITION_X, r::LockedAxes::TRANSLATION_LOCKED_X),
        (POSITION_X << 1, r::LockedAxes::TRANSLATION_LOCKED_Y),
        (POSITION_X << 2, r::LockedAxes::TRANSLATION_LOCKED_Z),
        (ROTATION_X, r::LockedAxes::ROTATION_LOCKED_X),
        (ROTATION_X << 1, r::LockedAxes::ROTATION_LOCKED_Y),
        (ROTATION_X << 2, r::LockedAxes::ROTATION_LOCKED_Z),
    ];
    flags
        .into_iter()
        .filter_map(|(bit, flag)| (raw & bit != 0).then_some(flag))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn yaw(degrees: f32) -> [f32; 4] {
        let h = degrees.to_radians() / 2.0;
        [0.0, h.sin(), 0.0, h.cos()]
    }

    #[test]
    fn terrain_heightfield_uses_unity_diagonal() {
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        use rapier3d::parry::query::Ray;
        // A single non-coplanar cell, measured Unity diagonal orientation:
        // a and d are high, b and c low. The alternate diagonal keeps the
        // middle high instead of collapsing it onto the low edge.
        let samples = [8000_i16, 4000, 4000, 8000];
        let raw: Vec<u8> = samples.into_iter().flat_map(i16::to_le_bytes).collect();
        let data = TerrainData {
            resolution: 2,
            scale: [1.0, 4.0, 1.0],
            heights: STANDARD.encode(raw),
        };
        let mut shapes = Shapes::default();
        shapes.insert_terrain(7, &data).unwrap();
        let (shape, center) = shapes.terrains.get(&7).unwrap();
        assert_eq!(*center, r::Vector::new(0.5, 0.0, 0.5));
        for (x, z, expected_raw) in [
            (0.0, 0.0, 8000.0),
            (0.25, -0.25, 6000.0),
            (-0.25, 0.25, 6000.0),
        ] {
            let from = 3.0;
            let ray = Ray::new(r::Vector::new(x, from, z), r::Vector::new(0.0, -1.0, 0.0));
            let hit = shape
                .cast_local_ray_and_get_normal(&ray, 5.0, false)
                .unwrap();
            let support_height = from - hit.time_of_impact;
            assert!(
                (support_height - expected_raw * 4.0 / TERRAIN_MAX_HEIGHT).abs() < 1e-5,
                "cell ({x}, {z}) support height {support_height}"
            );
        }
    }

    #[test]
    fn aabb_sat_rejects_the_side_of_the_charge_box() {
        // `Scp096ChargeAbility._detectionExtents` at the origin: a mesh door beside 096 is
        // inside the circumscribed sphere (reach ~1.41) but outside the box (half x 0.5).
        let side = Aabb {
            min: [1.2, -0.5, -0.5],
            max: [1.4, 0.5, 1.5],
        };
        assert!(!aabb_intersects_obb(
            &side,
            [0.0, 0.0, 0.5],
            [0.5, 0.9, 1.0],
            yaw(0.0)
        ));
        // The same bounds in front of the box overlap it.
        let front = Aabb {
            min: [-0.5, -0.5, 1.2],
            max: [0.5, 0.5, 1.4],
        };
        assert!(aabb_intersects_obb(
            &front,
            [0.0, 0.0, 0.5],
            [0.5, 0.9, 1.0],
            yaw(0.0)
        ));
        // Turning the box 90 degrees puts its long axis along x: bounds starting at x 0.8
        // (outside the unrotated half-extent 0.5, inside the rotated reach 1.0) now overlap,
        // and the front bounds no longer do.
        let near_side = Aabb {
            min: [0.8, -0.5, -0.5],
            max: [1.0, 0.5, 1.5],
        };
        assert!(!aabb_intersects_obb(
            &near_side,
            [0.0, 0.0, 0.5],
            [0.5, 0.9, 1.0],
            yaw(0.0)
        ));
        assert!(aabb_intersects_obb(
            &near_side,
            [0.0, 0.0, 0.5],
            [0.5, 0.9, 1.0],
            yaw(90.0)
        ));
        assert!(!aabb_intersects_obb(
            &front,
            [0.0, 0.0, 0.5],
            [0.5, 0.9, 1.0],
            yaw(90.0)
        ));
        // Touching faces count as overlapping, a gap does not.
        let touching = Aabb {
            min: [0.5, -0.5, -0.5],
            max: [0.7, 0.5, 1.5],
        };
        assert!(aabb_intersects_obb(
            &touching,
            [0.0, 0.0, 0.5],
            [0.5, 0.9, 1.0],
            yaw(0.0)
        ));
    }

    #[test]
    fn mesh_box_test_uses_the_pane_not_its_bounds() {
        // A flat diamond pane in XZ (|x| + |z| <= sqrt(2)): its axis-aligned bounds
        // cover the corner boxes at (1.1, 1.1) that never touch the pane.
        let c = std::f32::consts::SQRT_2;
        let mesh = TriangleMesh::new(
            vec![[c, 0.0, 0.0], [0.0, 0.0, c], [-c, 0.0, 0.0], [0.0, 0.0, -c]],
            vec![[0, 1, 2], [0, 2, 3]],
        );
        let world = PhysicsWorld::new(
            Layers {
                names: vec!["Default".into()],
                collision_matrix: vec![1],
            },
            vec![mesh],
            vec![(Shape::Mesh(0), Affine::IDENTITY, 0, false, 7, 0)],
        );
        assert!(world.instance_intersects_box(0, [0.0, 0.0, 0.0], [0.5, 0.5, 0.5], yaw(0.0)));
        assert!(!world.instance_intersects_box(0, [1.1, 0.0, 1.1], [0.3, 0.5, 0.3], yaw(0.0)));
        // The bounds test alone would have accepted the corner box.
        assert!(aabb_intersects_obb(
            &Aabb {
                min: [-c, 0.0, -c],
                max: [c, 0.0, c]
            },
            [1.1, 0.0, 1.1],
            [0.3, 0.5, 0.3],
            yaw(0.0)
        ));
    }
}
