//! The facility's collision world and the `UnityEngine.Physics` queries the server makes:
//! `Raycast`, `Linecast`, `SphereCast` and `CheckSphere`, filtered by layer masks.
//!
//! Every collider is a triangle mesh (primitives are tessellated) shared between its instances,
//! which carry the transform, the layer and an optional group. Groups (door panels) can be
//! switched off. As in Unity with `queriesHitBackfaces` off, rays and casts only hit the front of
//! triangles, so a query starting inside a collider does not see it; sphere casts ignore what
//! the sphere overlaps at its start.

pub mod bvh;
pub mod data;
pub mod math;

use std::collections::HashSet;

use bvh::Bvh;
use math::{
    Aabb, Affine, Vec3, add, closest_on_triangle, cross, dot, length, normalized, ray_triangle,
    scale, sub,
};

/// A triangle mesh in its own space.
#[derive(Clone, Debug)]
pub struct TriangleMesh {
    pub vertices: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    bvh: Bvh,
    bounds: Aabb,
}

impl TriangleMesh {
    pub fn new(vertices: Vec<Vec3>, triangles: Vec<[u32; 3]>) -> Self {
        let triangles: Vec<[u32; 3]> = triangles
            .into_iter()
            .filter(|t| t.iter().all(|&i| (i as usize) < vertices.len()))
            .collect();
        let boxes: Vec<Aabb> = triangles
            .iter()
            .map(|t| {
                let mut b = Aabb::EMPTY;
                for &i in t {
                    b.grow(vertices[i as usize]);
                }
                b
            })
            .collect();
        let mut bounds = Aabb::EMPTY;
        for b in &boxes {
            bounds = bounds.union(b);
        }
        Self {
            bvh: Bvh::build(&boxes),
            vertices,
            triangles,
            bounds,
        }
    }

    fn corners(&self, t: u32) -> [Vec3; 3] {
        self.triangles[t as usize].map(|i| self.vertices[i as usize])
    }
}

/// A placed collider.
#[derive(Clone, Debug)]
pub struct Instance {
    pub mesh: usize,
    pub transform: Affine,
    inverse: Affine,
    /// Whether the transform mirrors (its determinant is negative).
    mirrored: bool,
    pub layer: u8,
    pub trigger: bool,
    /// 0 for none; groups can be disabled (door panels by door net id).
    pub group: u32,
    bounds: Aabb,
}

/// What a query hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub distance: f32,
    pub point: Vec3,
    /// Unit normal of the surface (facing the query).
    pub normal: Vec3,
    pub layer: u8,
    pub group: u32,
    /// Index of the instance that was hit.
    pub instance: usize,
}

/// `Physics.GetIgnoreLayerCollision` data and layer names.
#[derive(Clone, Debug)]
pub struct Layers {
    pub names: Vec<String>,
    /// Per layer, the mask of layers it collides with.
    pub collision_matrix: Vec<u32>,
}

impl Layers {
    /// `LayerMask.GetMask`: unknown names are left out.
    pub fn mask(&self, names: &[&str]) -> u32 {
        names
            .iter()
            .filter_map(|n| self.names.iter().position(|l| l == n))
            .fold(0, |m, i| m | (1 << i))
    }

    pub fn index(&self, name: &str) -> Option<u8> {
        self.names.iter().position(|l| l == name).map(|i| i as u8)
    }

    /// The layers that collide with `layer`.
    pub fn colliding_with(&self, layer: u8) -> u32 {
        self.collision_matrix
            .get(layer as usize)
            .copied()
            .unwrap_or(u32::MAX)
    }
}

/// The static collision world.
#[derive(Clone, Debug)]
pub struct PhysicsWorld {
    pub layers: Layers,
    meshes: Vec<TriangleMesh>,
    instances: Vec<Instance>,
    tlas: Bvh,
    disabled: HashSet<u32>,
}

impl PhysicsWorld {
    pub fn new(
        layers: Layers,
        meshes: Vec<TriangleMesh>,
        placed: Vec<(usize, Affine, u8, bool, u32)>,
    ) -> Self {
        let instances: Vec<Instance> = placed
            .into_iter()
            .filter_map(|(mesh, transform, layer, trigger, group)| {
                let inverse = transform.inverse()?;
                let bounds = meshes.get(mesh)?.bounds.transformed(&transform);
                Some(Instance {
                    mesh,
                    transform,
                    inverse,
                    mirrored: transform.determinant() < 0.0,
                    layer,
                    trigger,
                    group,
                    bounds,
                })
            })
            .collect();
        let boxes: Vec<Aabb> = instances.iter().map(|i| i.bounds).collect();
        Self {
            layers,
            meshes,
            tlas: Bvh::build(&boxes),
            instances,
            disabled: HashSet::new(),
        }
    }

    pub fn instances(&self) -> &[Instance] {
        &self.instances
    }

    pub fn triangle_count(&self) -> usize {
        self.instances
            .iter()
            .map(|i| self.meshes[i.mesh].triangles.len())
            .sum()
    }

    /// Switches a group's colliders on or off.
    pub fn set_group_enabled(&mut self, group: u32, enabled: bool) {
        if enabled {
            self.disabled.remove(&group);
        } else {
            self.disabled.insert(group);
        }
    }

    fn active(&self, i: &Instance, mask: u32) -> bool {
        mask & (1 << i.layer) != 0 && (i.group == 0 || !self.disabled.contains(&i.group))
    }

    /// `Physics.Raycast`: the closest front face along `dir` within `max`.
    pub fn raycast(&self, origin: Vec3, dir: Vec3, max: f32, mask: u32) -> Option<Hit> {
        let dir = normalized(dir);
        if dir == [0.0; 3] {
            return None;
        }
        let mut best: Option<Hit> = None;
        self.tlas.ray(origin, dir, max, |index, limit| {
            let inst = &self.instances[index as usize];
            if !self.active(inst, mask) {
                return Some(limit);
            }
            let mesh = &self.meshes[inst.mesh];
            // In the mesh's space the distance along the transformed (unnormalized) direction is
            // the world distance.
            let o = inst.inverse.point(origin);
            let d = inst.inverse.vector(dir);
            let mut local_best: Option<(f32, u32)> = None;
            let local_limit = best.map_or(limit, |b| b.distance.min(limit));
            mesh.bvh.ray(o, d, local_limit, |t, lim| {
                let [a, b, c] = mesh.corners(t);
                if let Some((dist, front)) = ray_triangle(o, d, a, b, c)
                    && front
                    && dist <= lim
                {
                    local_best = Some((dist, t));
                    return Some(dist);
                }
                Some(lim)
            });
            if let Some((dist, t)) = local_best
                && best.is_none_or(|b| dist < b.distance)
            {
                let [a, b, c] = mesh.corners(t);
                let n = normalized(Affine::normal_from_inverse(
                    &inst.inverse,
                    cross(sub(b, a), sub(c, a)),
                ));
                best = Some(Hit {
                    distance: dist,
                    point: add(origin, scale(dir, dist)),
                    normal: n,
                    layer: inst.layer,
                    group: inst.group,
                    instance: index as usize,
                });
            }
            Some(best.map_or(limit, |b| b.distance))
        });
        best
    }

    /// `Physics.Linecast`: whether anything is between `from` and `to`.
    pub fn linecast(&self, from: Vec3, to: Vec3, mask: u32) -> bool {
        let d = sub(to, from);
        let len = length(d);
        len > 0.0 && self.raycast(from, d, len, mask).is_some()
    }

    /// Triangles overlapping a sphere: (instance, triangle, closest point, outward unit normal).
    fn sphere_contacts(
        &self,
        center: Vec3,
        radius: f32,
        mask: u32,
        mut visit: impl FnMut(usize, u32, Vec3, Vec3) -> bool,
    ) {
        let query = Aabb {
            min: center.map(|c| c - radius),
            max: center.map(|c| c + radius),
        };
        let r2 = radius * radius;
        self.tlas.overlap(&query, |index| {
            let inst = &self.instances[index as usize];
            if !self.active(inst, mask) {
                return true;
            }
            let mesh = &self.meshes[inst.mesh];
            let local = query.transformed(&inst.inverse);
            let mut keep_going = true;
            mesh.bvh.overlap(&local, |t| {
                let [a, b, c] = mesh.corners(t).map(|v| inst.transform.point(v));
                let p = closest_on_triangle(center, a, b, c);
                let d = sub(center, p);
                if dot(d, d) <= r2 {
                    let mut n = normalized(cross(sub(b, a), sub(c, a)));
                    if inst.mirrored {
                        n = scale(n, -1.0);
                    }
                    keep_going = visit(index as usize, t, p, n);
                }
                keep_going
            });
            keep_going
        });
    }

    /// `Physics.CheckSphere`.
    pub fn check_sphere(&self, center: Vec3, radius: f32, mask: u32) -> bool {
        let mut any = false;
        self.sphere_contacts(center, radius, mask, |_, _, _, _| {
            any = true;
            false
        });
        any
    }

    /// `Physics.SphereCast`: the first front face the sphere touches moving along `dir` within
    /// `max`. Very thin spheres are cast as rays.
    pub fn sphere_cast(
        &self,
        origin: Vec3,
        radius: f32,
        dir: Vec3,
        max: f32,
        mask: u32,
    ) -> Option<Hit> {
        let dir = normalized(dir);
        if dir == [0.0; 3] {
            return None;
        }
        if radius < 0.05 {
            return self.raycast(origin, dir, max, mask);
        }
        // What the sphere already overlaps is ignored.
        let mut ignored: HashSet<(usize, u32)> = HashSet::new();
        self.sphere_contacts(origin, radius, mask, |i, t, _, _| {
            ignored.insert((i, t));
            true
        });
        let touching = |t: f32| -> Option<(usize, Vec3, Vec3)> {
            let center = add(origin, scale(dir, t));
            let mut found = None;
            self.sphere_contacts(center, radius, mask, |i, tri, p, n| {
                if ignored.contains(&(i, tri)) || dot(n, dir) >= 0.0 {
                    return true;
                }
                found = Some((i, p, n));
                false
            });
            found
        };
        let step = (radius * 0.5).max(0.02);
        let mut prev = 0.0f32;
        let mut t = 0.0f32;
        while t < max {
            t = (t + step).min(max);
            if touching(t).is_some() {
                // Refine between the last free and the first touching position.
                let (mut lo, mut hi) = (prev, t);
                for _ in 0..10 {
                    let mid = (lo + hi) * 0.5;
                    if touching(mid).is_some() {
                        hi = mid;
                    } else {
                        lo = mid;
                    }
                }
                let (i, p, n) = touching(hi)?;
                let center = add(origin, scale(dir, hi));
                let normal = normalized(sub(center, p));
                let inst = &self.instances[i];
                return Some(Hit {
                    distance: hi,
                    point: p,
                    normal: if normal == [0.0; 3] { n } else { normal },
                    layer: inst.layer,
                    group: inst.group,
                    instance: i,
                });
            }
            prev = t;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::box_mesh;

    fn world() -> PhysicsWorld {
        let layers = Layers {
            names: vec!["Default".into(), "Door".into()],
            collision_matrix: vec![u32::MAX; 2],
        };
        // A floor (a flat box) and a wall at z = 5 (a door panel in group 7).
        let floor = box_mesh([0.0, -0.5, 0.0], [20.0, 1.0, 20.0]);
        let wall = box_mesh([0.0, 1.5, 5.0], [4.0, 3.0, 0.2]);
        PhysicsWorld::new(
            layers,
            vec![floor, wall],
            vec![
                (0, Affine::IDENTITY, 0, false, 0),
                (1, Affine::IDENTITY, 1, false, 7),
            ],
        )
    }

    #[test]
    fn rays_and_lines() {
        let mut w = world();
        let all = w.layers.mask(&["Default", "Door"]);
        let hit = w
            .raycast([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], 10.0, all)
            .unwrap();
        assert!((hit.distance - 4.9).abs() < 1e-4);
        assert!((hit.normal[2] + 1.0).abs() < 1e-4);
        assert_eq!(hit.group, 7);
        assert!(
            w.raycast(
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
                10.0,
                w.layers.mask(&["Default"])
            )
            .is_none()
        );
        let down = w
            .raycast([0.0, 1.0, 0.0], [0.0, -1.0, 0.0], 10.0, all)
            .unwrap();
        assert!((down.distance - 1.0).abs() < 1e-4 && down.normal[1] > 0.99);
        // From inside the floor nothing is hit going down (back faces).
        assert!(
            w.raycast([0.0, -0.5, 0.0], [0.0, -1.0, 0.0], 10.0, all)
                .is_none()
        );
        assert!(w.linecast([0.0, 1.0, 0.0], [0.0, 1.0, 8.0], all));
        w.set_group_enabled(7, false);
        assert!(!w.linecast([0.0, 1.0, 0.0], [0.0, 1.0, 8.0], all));
    }

    #[test]
    fn spheres() {
        let w = world();
        let all = u32::MAX;
        assert!(w.check_sphere([0.0, 0.3, 0.0], 0.36, all));
        assert!(!w.check_sphere([0.0, 1.0, 0.0], 0.36, all));
        let hit = w
            .sphere_cast([0.0, 2.0, 0.0], 0.36, [0.0, -1.0, 0.0], 3.6, all)
            .unwrap();
        assert!((hit.distance - 1.64).abs() < 0.01, "{hit:?}");
        assert!(hit.normal[1] > 0.99);
        // Starting in contact with the floor, it is ignored.
        assert!(
            w.sphere_cast([0.0, 0.3, 0.0], 0.36, [0.0, -1.0, 0.0], 3.0, all)
                .is_none()
        );
    }
}
