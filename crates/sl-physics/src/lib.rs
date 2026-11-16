//! The facility's collision world and the `UnityEngine.Physics` queries the server makes:
//! `Raycast`, `Linecast`, `SphereCast` and `CheckSphere`, filtered by layer masks.
//!
//! Mesh colliders (and the terrain) are triangle meshes shared between their instances; boxes,
//! spheres and capsules are tested analytically. Every instance carries its layer and an
//! optional group; groups (door panels) can be switched off. Bodies (elevator chambers) are sets
//! of colliders that move together; they stay out of the hierarchy and are tested one by one.
//! Every collider can name its owner (the room it belongs to). As in Unity with
//! `queriesHitBackfaces` off, rays and casts only hit the front of surfaces, so a query starting
//! inside a collider does not see it; sphere casts ignore what the sphere overlaps at its start.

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
        let mut triangles: Vec<[u32; 3]> = triangles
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
        // Triangles are stored in leaf order, so the hierarchy needs no index list.
        let (bvh, order) = Bvh::build_ordered(&boxes);
        triangles = order.iter().map(|&i| triangles[i as usize]).collect();
        Self {
            bvh,
            vertices,
            triangles,
            bounds,
        }
    }

    fn corners(&self, t: u32) -> [Vec3; 3] {
        self.triangles[t as usize].map(|i| self.vertices[i as usize])
    }
}

/// The geometry of a placed collider.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// A shared mesh (index into the world's meshes), placed by the instance's transform.
    Mesh(u32),
    /// The unit cube [-0.5, 0.5]³ under the instance's transform.
    Box,
    Sphere {
        center: Vec3,
        radius: f32,
    },
    Capsule {
        a: Vec3,
        b: Vec3,
        radius: f32,
    },
}

/// A placed collider.
#[derive(Clone, Debug)]
pub struct Instance {
    pub shape: Shape,
    pub transform: Affine,
    inverse: Affine,
    /// Whether the transform mirrors (its determinant is negative).
    mirrored: bool,
    pub layer: u8,
    pub trigger: bool,
    /// 0 for none; groups can be disabled (door panels by door net id).
    pub group: u32,
    /// What the collider belongs to, 0 for nothing (see `Placement`).
    pub owner: u32,
    pub bounds: Aabb,
}

/// A collider to place: shape, transform (identity for spheres and capsules, which are in world
/// space), layer, trigger flag, group and owner (a number the caller gives meaning to, 0 for
/// none).
pub type Placement = (Shape, Affine, u8, bool, u32, u32);

/// Colliders that move together, in the body's space.
#[derive(Clone, Debug)]
struct Body {
    id: u32,
    local: Vec<Placement>,
    /// Their first index in `PhysicsWorld::dynamic`.
    first: usize,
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
    pub owner: u32,
    /// Index of the instance that was hit (see `PhysicsWorld::instance`).
    pub instance: usize,
}

/// What a query looks at: a layer mask, and whether triggers count (`QueryTriggerInteraction`;
/// a plain mask hits them, as Unity's queries do by default).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Filter {
    pub layers: u32,
    pub triggers: bool,
}

impl Filter {
    /// `QueryTriggerInteraction.Ignore`, also what a `CharacterController` collides with.
    pub fn solid(layers: u32) -> Self {
        Self {
            layers,
            triggers: false,
        }
    }
}

impl From<u32> for Filter {
    fn from(layers: u32) -> Self {
        Self {
            layers,
            triggers: true,
        }
    }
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

/// The closest point of segment `a b` to `p`.
fn closest_on_segment(p: Vec3, a: Vec3, b: Vec3) -> Vec3 {
    let ab = sub(b, a);
    let len2 = dot(ab, ab);
    if len2 <= 0.0 {
        return a;
    }
    let t = (dot(sub(p, a), ab) / len2).clamp(0.0, 1.0);
    add(a, scale(ab, t))
}

/// Entry distance of a ray (unit `dir`) into a sphere from outside.
fn ray_sphere(origin: Vec3, dir: Vec3, center: Vec3, radius: f32) -> Option<f32> {
    let oc = sub(origin, center);
    let c = dot(oc, oc) - radius * radius;
    if c <= 0.0 {
        return None;
    }
    let b = dot(oc, dir);
    let disc = b * b - c;
    if disc < 0.0 || b > 0.0 {
        return None;
    }
    Some(-b - disc.sqrt())
}

/// Entry distance of a ray (unit `dir`) into a capsule from outside.
fn ray_capsule(origin: Vec3, dir: Vec3, a: Vec3, b: Vec3, radius: f32) -> Option<f32> {
    let r2 = radius * radius;
    let start = sub(origin, closest_on_segment(origin, a, b));
    if dot(start, start) <= r2 {
        return None;
    }
    let mut best: Option<f32> = None;
    let mut take = |t: f32| {
        if t >= 0.0 && best.is_none_or(|b| t < b) {
            best = Some(t);
        }
    };
    // The cylinder between the caps.
    let axis = sub(b, a);
    let len = length(axis);
    if len > 1e-6 {
        let n = scale(axis, 1.0 / len);
        let oa = sub(origin, a);
        let d_perp = sub(dir, scale(n, dot(dir, n)));
        let o_perp = sub(oa, scale(n, dot(oa, n)));
        let qa = dot(d_perp, d_perp);
        let qb = 2.0 * dot(o_perp, d_perp);
        let qc = dot(o_perp, o_perp) - r2;
        let disc = qb * qb - 4.0 * qa * qc;
        if qa > 1e-12 && disc >= 0.0 {
            let t = (-qb - disc.sqrt()) / (2.0 * qa);
            let along = dot(add(oa, scale(dir, t)), n);
            if (0.0..=len).contains(&along) {
                take(t);
            }
        }
    }
    for c in [a, b] {
        if let Some(t) = ray_sphere(origin, dir, c, radius) {
            take(t);
        }
    }
    best
}

/// The collision world: static colliders in a hierarchy, and moving bodies.
#[derive(Clone, Debug)]
pub struct PhysicsWorld {
    pub layers: Layers,
    meshes: Vec<TriangleMesh>,
    instances: Vec<Instance>,
    tlas: Bvh,
    disabled: HashSet<u32>,
    bodies: Vec<Body>,
    /// The colliders of every body where it is now; hit indices continue after `instances`.
    dynamic: Vec<Instance>,
}

/// A placed collider with its bounds, or `None` when its transform cannot be inverted or its
/// mesh is missing.
fn make_instance(meshes: &[TriangleMesh], placement: Placement) -> Option<Instance> {
    let (shape, transform, layer, trigger, group, owner) = placement;
    let unit = Aabb {
        min: [-0.5; 3],
        max: [0.5; 3],
    };
    let inverse = transform.inverse()?;
    let bounds = match shape {
        Shape::Mesh(m) => meshes.get(m as usize)?.bounds.transformed(&transform),
        Shape::Box => unit.transformed(&transform),
        Shape::Sphere { center, radius } => Aabb {
            min: center.map(|c| c - radius),
            max: center.map(|c| c + radius),
        },
        Shape::Capsule { a, b, radius } => Aabb {
            min: std::array::from_fn(|i| a[i].min(b[i]) - radius),
            max: std::array::from_fn(|i| a[i].max(b[i]) + radius),
        },
    };
    Some(Instance {
        shape,
        transform,
        inverse,
        mirrored: transform.determinant() < 0.0,
        layer,
        trigger,
        group,
        owner,
        bounds,
    })
}

/// A placement moved by `pose` (spheres and capsules carry their coordinates in the shape).
fn posed(pose: &Affine, p: &Placement) -> Placement {
    let (shape, transform, layer, trigger, group, owner) = *p;
    let (shape, transform) = match shape {
        Shape::Sphere { center, radius } => (
            Shape::Sphere {
                center: pose.point(center),
                radius,
            },
            transform,
        ),
        Shape::Capsule { a, b, radius } => (
            Shape::Capsule {
                a: pose.point(a),
                b: pose.point(b),
                radius,
            },
            transform,
        ),
        other => (other, pose.then(&transform)),
    };
    (shape, transform, layer, trigger, group, owner)
}

impl PhysicsWorld {
    pub fn new(layers: Layers, meshes: Vec<TriangleMesh>, placed: Vec<Placement>) -> Self {
        let mut instances: Vec<Instance> = placed
            .into_iter()
            .filter_map(|p| make_instance(&meshes, p))
            .collect();
        let boxes: Vec<Aabb> = instances.iter().map(|i| i.bounds).collect();
        let (tlas, order) = Bvh::build_ordered(&boxes);
        instances = order
            .iter()
            .map(|&i| instances[i as usize].clone())
            .collect();
        Self {
            layers,
            meshes,
            tlas,
            instances,
            disabled: HashSet::new(),
            bodies: Vec::new(),
            dynamic: Vec::new(),
        }
    }

    /// The static colliders.
    pub fn instances(&self) -> &[Instance] {
        &self.instances
    }

    /// A collider by the index a hit names (static ones, then the bodies').
    pub fn instance(&self, index: usize) -> Option<&Instance> {
        match index.checked_sub(self.instances.len()) {
            None => self.instances.get(index),
            Some(i) => self.dynamic.get(i),
        }
    }

    /// Adds a body (replacing one with the same id): colliders in its own space, at the origin
    /// until `set_body_pose`. Mesh shapes index this world's meshes (`WorldBuilder::add_body`).
    pub fn add_body(&mut self, id: u32, local: Vec<Placement>) {
        self.bodies.retain(|b| b.id != id);
        // Only colliders that can be placed keep a slot.
        let local = local
            .into_iter()
            .filter(|p| make_instance(&self.meshes, *p).is_some())
            .collect();
        self.bodies.push(Body {
            id,
            local,
            first: 0,
        });
        self.dynamic.clear();
        for body in &mut self.bodies {
            body.first = self.dynamic.len();
            for p in &body.local {
                if let Some(i) = make_instance(&self.meshes, *p) {
                    self.dynamic.push(i);
                }
            }
        }
    }

    /// Moves a body. Returns false for an unknown id.
    pub fn set_body_pose(&mut self, id: u32, position: Vec3, rotation: [f32; 4]) -> bool {
        let Some(body) = self.bodies.iter().find(|b| b.id == id) else {
            return false;
        };
        let pose = Affine::from_pose(position, rotation);
        for (k, p) in body.local.iter().enumerate() {
            if let (Some(i), Some(slot)) = (
                make_instance(&self.meshes, posed(&pose, p)),
                self.dynamic.get_mut(body.first + k),
            ) {
                *slot = i;
            }
        }
        true
    }

    /// Triangles stored (shared meshes once).
    pub fn triangle_count(&self) -> usize {
        self.meshes.iter().map(|m| m.triangles.len()).sum()
    }

    /// Switches a group's colliders on or off.
    pub fn set_group_enabled(&mut self, group: u32, enabled: bool) {
        if enabled {
            self.disabled.remove(&group);
        } else {
            self.disabled.insert(group);
        }
    }

    fn active(&self, i: &Instance, filter: Filter) -> bool {
        filter.layers & (1 << i.layer) != 0
            && (filter.triggers || !i.trigger)
            && (i.group == 0 || !self.disabled.contains(&i.group))
    }

    /// The front-face hit of one instance within `limit`: distance and world normal.
    fn ray_instance(
        &self,
        inst: &Instance,
        origin: Vec3,
        dir: Vec3,
        limit: f32,
    ) -> Option<(f32, Vec3)> {
        match inst.shape {
            Shape::Mesh(m) => {
                let mesh = &self.meshes[m as usize];
                // In the mesh's space the distance along the transformed (unnormalized) direction
                // is the world distance.
                let o = inst.inverse.point(origin);
                let d = inst.inverse.vector(dir);
                let mut best: Option<(f32, u32)> = None;
                mesh.bvh.ray(o, d, limit, |t, lim| {
                    let [a, b, c] = mesh.corners(t);
                    if let Some((dist, true)) = ray_triangle(o, d, a, b, c)
                        && dist <= lim
                    {
                        best = Some((dist, t));
                        return Some(dist);
                    }
                    Some(lim)
                });
                let (dist, t) = best?;
                let [a, b, c] = mesh.corners(t);
                let n = Affine::normal_from_inverse(&inst.inverse, cross(sub(b, a), sub(c, a)));
                Some((dist, normalized(n)))
            }
            Shape::Box => {
                let o = inst.inverse.point(origin);
                let d = inst.inverse.vector(dir);
                // Outside the box only (back faces are not hit).
                if o.iter().all(|c| c.abs() <= 0.5) {
                    return None;
                }
                let inv = d.map(|c| 1.0 / c);
                let (mut t0, mut t1, mut axis) = (0.0f32, limit, 0usize);
                for i in 0..3 {
                    let a = (-0.5 - o[i]) * inv[i];
                    let b = (0.5 - o[i]) * inv[i];
                    let (near, far) = if a <= b { (a, b) } else { (b, a) };
                    if near > t0 {
                        t0 = near;
                        axis = i;
                    }
                    if far < t1 {
                        t1 = far;
                    }
                    if t0 > t1 {
                        return None;
                    }
                }
                let mut n = [0.0; 3];
                n[axis] = -d[axis].signum();
                Some((
                    t0,
                    normalized(Affine::normal_from_inverse(&inst.inverse, n)),
                ))
            }
            Shape::Sphere { center, radius } => {
                let t = ray_sphere(origin, dir, center, radius).filter(|t| *t <= limit)?;
                Some((t, normalized(sub(add(origin, scale(dir, t)), center))))
            }
            Shape::Capsule { a, b, radius } => {
                let t = ray_capsule(origin, dir, a, b, radius).filter(|t| *t <= limit)?;
                let p = add(origin, scale(dir, t));
                Some((t, normalized(sub(p, closest_on_segment(p, a, b)))))
            }
        }
    }

    /// `Physics.Raycast`: the closest front face along `dir` within `max`.
    pub fn raycast(
        &self,
        origin: Vec3,
        dir: Vec3,
        max: f32,
        filter: impl Into<Filter>,
    ) -> Option<Hit> {
        let mask = filter.into();
        let dir = normalized(dir);
        if dir == [0.0; 3] {
            return None;
        }
        let mut best: Option<Hit> = None;
        self.tlas.ray(origin, dir, max, |index, limit| {
            let inst = &self.instances[index as usize];
            if !self.active(inst, mask)
                || inst
                    .bounds
                    .ray(origin, dir.map(|d| 1.0 / d), limit)
                    .is_none()
            {
                return Some(limit);
            }
            if let Some((dist, normal)) = self.ray_instance(inst, origin, dir, limit) {
                best = Some(Hit {
                    distance: dist,
                    point: add(origin, scale(dir, dist)),
                    normal,
                    layer: inst.layer,
                    group: inst.group,
                    owner: inst.owner,
                    instance: index as usize,
                });
                return Some(dist);
            }
            Some(limit)
        });
        for (k, inst) in self.dynamic.iter().enumerate() {
            let limit = best.map_or(max, |h| h.distance);
            if !self.active(inst, mask)
                || inst
                    .bounds
                    .ray(origin, dir.map(|d| 1.0 / d), limit)
                    .is_none()
            {
                continue;
            }
            if let Some((dist, normal)) = self.ray_instance(inst, origin, dir, limit) {
                best = Some(Hit {
                    distance: dist,
                    point: add(origin, scale(dir, dist)),
                    normal,
                    layer: inst.layer,
                    group: inst.group,
                    owner: inst.owner,
                    instance: self.instances.len() + k,
                });
            }
        }
        best
    }

    /// `Physics.Linecast`: whether anything is between `from` and `to`.
    pub fn linecast(&self, from: Vec3, to: Vec3, mask: impl Into<Filter>) -> bool {
        let d = sub(to, from);
        let len = length(d);
        len > 0.0 && self.raycast(from, d, len, mask).is_some()
    }

    /// Surfaces overlapping a sphere: (instance, triangle (0 for primitives), closest point,
    /// outward unit normal); `visit` returns false to stop.
    fn sphere_contacts(
        &self,
        center: Vec3,
        radius: f32,
        mask: Filter,
        mut visit: impl FnMut(usize, u32, Vec3, Vec3) -> bool,
    ) {
        let query = Aabb {
            min: center.map(|c| c - radius),
            max: center.map(|c| c + radius),
        };
        let mut keep_going = true;
        self.tlas.overlap(&query, |index| {
            keep_going = self.instance_contacts(
                index as usize,
                &self.instances[index as usize],
                center,
                radius,
                mask,
                &query,
                &mut visit,
            );
            keep_going
        });
        for (k, inst) in self.dynamic.iter().enumerate() {
            if !keep_going {
                return;
            }
            keep_going = self.instance_contacts(
                self.instances.len() + k,
                inst,
                center,
                radius,
                mask,
                &query,
                &mut visit,
            );
        }
    }

    /// `sphere_contacts` for one collider; false once `visit` asks to stop.
    #[allow(clippy::too_many_arguments)]
    fn instance_contacts(
        &self,
        index: usize,
        inst: &Instance,
        center: Vec3,
        radius: f32,
        mask: Filter,
        query: &Aabb,
        visit: &mut impl FnMut(usize, u32, Vec3, Vec3) -> bool,
    ) -> bool {
        let r2 = radius * radius;
        {
            if !self.active(inst, mask) || !inst.bounds.overlaps(query) {
                return true;
            }
            let near = |p: Vec3| {
                let d = sub(center, p);
                dot(d, d) <= r2
            };
            let outward = |p: Vec3, fallback: Vec3| {
                let n = normalized(sub(center, p));
                if n == [0.0; 3] { fallback } else { n }
            };
            match inst.shape {
                Shape::Mesh(m) => {
                    let mesh = &self.meshes[m as usize];
                    let local = query.transformed(&inst.inverse);
                    let mut keep_going = true;
                    mesh.bvh.overlap(&local, |t| {
                        let [a, b, c] = mesh.corners(t).map(|v| inst.transform.point(v));
                        let p = closest_on_triangle(center, a, b, c);
                        if near(p) {
                            let mut n = normalized(cross(sub(b, a), sub(c, a)));
                            if inst.mirrored {
                                n = scale(n, -1.0);
                            }
                            keep_going = visit(index, t, p, n);
                        }
                        keep_going
                    });
                    keep_going
                }
                Shape::Box => {
                    let local = inst.inverse.point(center);
                    let clamped = local.map(|c| c.clamp(-0.5, 0.5));
                    let p = inst.transform.point(clamped);
                    if near(p) {
                        visit(index, 0, p, outward(p, [0.0, 1.0, 0.0]))
                    } else {
                        true
                    }
                }
                Shape::Sphere {
                    center: c,
                    radius: r,
                } => {
                    let dir = normalized(sub(center, c));
                    let p = add(c, scale(dir, r));
                    if length(sub(center, c)) <= r + radius {
                        visit(
                            index,
                            0,
                            p,
                            if dir == [0.0; 3] {
                                [0.0, 1.0, 0.0]
                            } else {
                                dir
                            },
                        )
                    } else {
                        true
                    }
                }
                Shape::Capsule { a, b, radius: r } => {
                    let axis = closest_on_segment(center, a, b);
                    let dir = normalized(sub(center, axis));
                    let p = add(axis, scale(dir, r));
                    if length(sub(center, axis)) <= r + radius {
                        visit(
                            index,
                            0,
                            p,
                            if dir == [0.0; 3] {
                                [0.0, 1.0, 0.0]
                            } else {
                                dir
                            },
                        )
                    } else {
                        true
                    }
                }
            }
        }
    }

    /// `Physics.CheckSphere`.
    pub fn check_sphere(&self, center: Vec3, radius: f32, mask: impl Into<Filter>) -> bool {
        let mut any = false;
        self.sphere_contacts(center, radius, mask.into(), |_, _, _, _| {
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
        mask: impl Into<Filter>,
    ) -> Option<Hit> {
        let mask = mask.into();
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
                let inst = self.instance(i)?;
                return Some(Hit {
                    distance: hi,
                    point: p,
                    normal: if normal == [0.0; 3] { n } else { normal },
                    layer: inst.layer,
                    group: inst.group,
                    owner: inst.owner,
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

    fn world() -> PhysicsWorld {
        let layers = Layers {
            names: vec!["Default".into(), "Door".into()],
            collision_matrix: vec![u32::MAX; 2],
        };
        // A floor (a flat box) and a wall at z = 5 (a door panel in group 7), as unit cubes
        // scaled into place.
        let cube = |center: Vec3, size: Vec3| {
            Affine::translation(center).then(&Affine::from_rows(&[
                size[0], 0.0, 0.0, 0.0, 0.0, size[1], 0.0, 0.0, 0.0, 0.0, size[2], 0.0,
            ]))
        };
        PhysicsWorld::new(
            layers,
            Vec::new(),
            vec![
                (
                    Shape::Box,
                    cube([0.0, -0.5, 0.0], [20.0, 1.0, 20.0]),
                    0,
                    false,
                    0,
                    3,
                ),
                (
                    Shape::Box,
                    cube([0.0, 1.5, 5.0], [4.0, 3.0, 0.2]),
                    1,
                    false,
                    7,
                    0,
                ),
                (
                    Shape::Capsule {
                        a: [5.0, 0.5, 0.0],
                        b: [5.0, 1.5, 0.0],
                        radius: 0.5,
                    },
                    Affine::IDENTITY,
                    0,
                    false,
                    0,
                    0,
                ),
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
        assert_eq!(down.owner, 3);
        // From inside the floor nothing is hit going down (back faces).
        assert!(
            w.raycast([0.0, -0.5, 0.0], [0.0, -1.0, 0.0], 10.0, all)
                .is_none()
        );
        assert!(w.linecast([0.0, 1.0, 0.0], [0.0, 1.0, 8.0], all));
        w.set_group_enabled(7, false);
        assert!(!w.linecast([0.0, 1.0, 0.0], [0.0, 1.0, 8.0], all));
        // The capsule: its side, then its top cap.
        let side = w
            .raycast([2.0, 1.0, 0.0], [1.0, 0.0, 0.0], 10.0, all)
            .unwrap();
        assert!((side.distance - 2.5).abs() < 1e-4);
        let top = w
            .raycast([5.0, 4.0, 0.0], [0.0, -1.0, 0.0], 10.0, all)
            .unwrap();
        assert!((top.distance - 2.0).abs() < 1e-4 && top.normal[1] > 0.99);
    }

    #[test]
    fn solid_queries_skip_triggers() {
        let layers = Layers {
            names: vec!["Default".into()],
            collision_matrix: vec![1],
        };
        let w = PhysicsWorld::new(
            layers,
            Vec::new(),
            vec![(
                Shape::Sphere {
                    center: [0.0, 0.0, 5.0],
                    radius: 1.0,
                },
                Affine::IDENTITY,
                0,
                true,
                0,
                0,
            )],
        );
        assert!(w.linecast([0.0; 3], [0.0, 0.0, 10.0], 1));
        assert!(!w.linecast([0.0; 3], [0.0, 0.0, 10.0], Filter::solid(1)));
        assert!(!w.check_sphere([0.0, 0.0, 5.0], 0.5, Filter::solid(1)));
    }

    #[test]
    fn bodies_move_with_their_pose() {
        let mut w = world();
        let all = u32::MAX;
        // A 2 m wide platform (a box and a sphere on it), placed under (20, 5, 0) and moved.
        let platform =
            Affine::from_rows(&[2.0, 0.0, 0.0, 0.0, 0.0, 0.2, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0]);
        w.add_body(
            9,
            vec![
                (Shape::Box, platform, 0, false, 0, 5),
                (
                    Shape::Sphere {
                        center: [0.0, 0.5, 0.0],
                        radius: 0.25,
                    },
                    Affine::IDENTITY,
                    0,
                    false,
                    0,
                    5,
                ),
            ],
        );
        assert!(w.set_body_pose(9, [20.0, 5.0, 0.0], [0.0, 0.0, 0.0, 1.0]));
        let hit = w
            .raycast([20.0, 10.0, 0.0], [0.0, -1.0, 0.0], 20.0, all)
            .unwrap();
        // The sphere's top at 5.75.
        assert!((hit.distance - 4.25).abs() < 1e-4, "{hit:?}");
        assert_eq!(hit.owner, 5);
        assert_eq!(w.instance(hit.instance).unwrap().owner, 5);
        let floor = w
            .raycast([20.6, 10.0, 0.0], [0.0, -1.0, 0.0], 20.0, all)
            .unwrap();
        assert!((floor.distance - 4.9).abs() < 1e-4, "{floor:?}");
        assert!(w.check_sphere([20.0, 5.2, 0.5], 0.15, all));
        let landing = w
            .sphere_cast([20.0, 8.0, 0.8], 0.3, [0.0, -1.0, 0.0], 5.0, all)
            .unwrap();
        assert!((landing.distance - 2.6).abs() < 0.02, "{landing:?}");
        // Moved down by 2 m: the old place is empty, the new one is hit.
        w.set_body_pose(9, [20.0, 3.0, 0.0], [0.0, 0.0, 0.0, 1.0]);
        assert!(!w.check_sphere([20.0, 5.2, 0.5], 0.15, all));
        let lower = w
            .raycast([20.6, 10.0, 0.0], [0.0, -1.0, 0.0], 20.0, all)
            .unwrap();
        assert!((lower.distance - 6.9).abs() < 1e-4);
        assert!(!w.set_body_pose(10, [0.0; 3], [0.0, 0.0, 0.0, 1.0]));
    }

    #[test]
    fn spheres() {
        let w = world();
        let all = u32::MAX;
        assert!(w.check_sphere([0.0, 0.3, 0.0], 0.36, all));
        assert!(!w.check_sphere([0.0, 1.0, 0.0], 0.36, all));
        assert!(w.check_sphere([5.0, 2.2, 0.0], 0.36, all));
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
