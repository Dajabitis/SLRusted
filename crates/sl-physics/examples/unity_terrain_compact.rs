//! Test-only compact exact static height grid witness, plus Rapier diagonal toggle.
use rapier3d::{
    parry::{
        query::Ray,
        shape::{HeightField, HeightFieldCellStatus, HeightFieldFlags},
        utils::Array2,
    },
    prelude as r,
};
use sl_physics::{
    bvh::Bvh,
    math::{
        Aabb, Vec3, add, closest_on_triangle, cross, dot, length, normalized, ray_triangle, scale,
        sub,
    },
};
use std::io::{BufWriter, Write};
const RES: usize = 33;
const DEN: f32 = 32766.0;
const M: [f32; 3] = [0.25, 4., 0.375];
const TILE: usize = 8;
#[derive(Clone, Copy)]
struct Tile {
    x: usize,
    z: usize,
    bounds: Aabb,
}
struct Grid {
    res: usize,
    h: Vec<i16>,
    scale: Vec3,
    tiles: Vec<Tile>,
    bvh: Bvh,
}
impl Grid {
    fn new(res: usize, h: Vec<i16>, scale: Vec3) -> Self {
        assert_eq!(h.len(), res * res);
        let mut tiles = Vec::new();
        for z in (0..res - 1).step_by(TILE) {
            for x in (0..res - 1).step_by(TILE) {
                let mut bounds = Aabb::EMPTY;
                for k in z..=(z + TILE).min(res - 1) {
                    for j in x..=(x + TILE).min(res - 1) {
                        bounds.grow([
                            j as f32 * scale[0],
                            h[k * res + j] as f32 / DEN * scale[1],
                            k as f32 * scale[2],
                        ]);
                    }
                }
                // Broad-phase epsilon only; exact triangle narrow-phase is unchanged.
                tiles.push(Tile {
                    x,
                    z,
                    bounds: bounds.padded([1e-5; 3]),
                });
            }
        }
        let boxes: Vec<_> = tiles.iter().map(|t| t.bounds).collect();
        let (bvh, order) = Bvh::build_ordered(&boxes);
        let tiles = order.into_iter().map(|i| tiles[i as usize]).collect();
        Self {
            res,
            h,
            scale,
            tiles,
            bvh,
        }
    }
    fn at(&self, x: usize, z: usize) -> Vec3 {
        [
            x as f32 * self.scale[0],
            self.h[z * self.res + x] as f32 / DEN * self.scale[1],
            z as f32 * self.scale[2],
        ]
    }
    fn tris(&self, tile: Tile, mut f: impl FnMut([Vec3; 3]) -> bool) -> bool {
        for z in tile.z..(tile.z + TILE).min(self.res - 1) {
            for x in tile.x..(tile.x + TILE).min(self.res - 1) {
                let a = self.at(x, z);
                let b = self.at(x + 1, z);
                let c = self.at(x, z + 1);
                let d = self.at(x + 1, z + 1);
                if !f([a, c, d]) || !f([a, d, b]) {
                    return false;
                }
            }
        }
        true
    }
    fn cast(&self, o: Vec3, d: Vec3, max: f32) -> Option<(f32, Vec3, Vec3)> {
        let d = normalized(d);
        let inv = d.map(|v| 1. / v);
        let mut best: Option<(f32, Vec3, Vec3)> = None;
        self.bvh.ray(o, d, max, |i, lim| {
            let tile = self.tiles[i as usize];
            if tile.bounds.ray_padded([0.; 3], o, inv, lim).is_none() {
                return Some(lim);
            }
            self.tris(tile, |[a, b, c]| {
                if let Some((dist, true)) = ray_triangle(o, d, a, b, c)
                    && dist <= lim
                    && best.is_none_or(|hit| dist < hit.0)
                {
                    best = Some((
                        dist,
                        normalized(cross(sub(b, a), sub(c, a))),
                        add(o, scale(d, dist)),
                    ));
                }
                true
            });
            Some(best.map_or(lim, |h| lim.min(h.0)))
        });
        best
    }
    fn sweep(&self, o: Vec3, d: Vec3, r: f32, max: f32) -> Option<(f32, Vec3, Vec3)> {
        let d = normalized(d);
        let inv = d.map(|v| 1. / v);
        let mut best: Option<(f32, Vec3, Vec3)> = None;
        self.bvh.ray_padded(o, d, [r; 3], max, |i, lim| {
            let tile = self.tiles[i as usize];
            if tile.bounds.ray_padded([r; 3], o, inv, lim).is_none() {
                return Some(lim);
            }
            self.tris(tile, |tri| {
                let limit = best.map_or(lim, |h| lim.min(h.0));
                if triangle_bounds(&tri)
                    .ray_padded([r; 3], o, inv, limit)
                    .is_some()
                {
                    let [a, b, c] = tri;
                    // Production sphere_triangle returns (distance, point, normal);
                    // this probe's result and all CSV rows use (distance, normal, point).
                    if let Some((distance, point, normal)) =
                        sphere_triangle(o, r, d, limit, a, b, c, false, false)
                        && best.is_none_or(|old| distance < old.0)
                    {
                        best = Some((distance, normal, point));
                    }
                }
                true
            });
            Some(best.map_or(lim, |h| lim.min(h.0)))
        });
        best
    }
    fn overlaps(&self, o: Vec3, r: f32) -> bool {
        let query = Aabb {
            min: o.map(|x| x - r),
            max: o.map(|x| x + r),
        };
        let mut hit = false;
        self.bvh.overlap(&query, |i| {
            let t = self.tiles[i as usize];
            if !t.bounds.overlaps(&query) {
                return true;
            }
            self.tris(t, |[a, b, c]| {
                let p = closest_on_triangle(o, a, b, c);
                let d = sub(o, p);
                if dot(d, d) <= r * r {
                    hit = true;
                    false
                } else {
                    true
                }
            })
        });
        hit
    }
}
// Narrow-phase functions copied unchanged from same-base production lib.rs for this isolated
// benchmark only. Future production integration must use the existing shared functions.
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

/// The AABB of one triangle. The mesh BVH culls leaves; this tighter per-triangle test keeps
/// thin and diagonal triangles out of the exact ray/sphere math inside a visited leaf.
fn triangle_bounds([a, b, c]: &[Vec3; 3]) -> Aabb {
    Aabb {
        min: std::array::from_fn(|i| a[i].min(b[i]).min(c[i])),
        max: std::array::from_fn(|i| a[i].max(b[i]).max(c[i])),
    }
}

/// Entry of a swept sphere (unit `dir`) into one triangle within `limit`: distance, contact point
/// and world normal.
#[allow(clippy::too_many_arguments)]
fn sphere_triangle(
    origin: Vec3,
    radius: f32,
    dir: Vec3,
    limit: f32,
    a: Vec3,
    b: Vec3,
    c: Vec3,
    mirrored: bool,
    initial_overlap: bool,
) -> Option<(f32, Vec3, Vec3)> {
    let (b, c) = if mirrored { (c, b) } else { (b, c) };
    let n = normalized(cross(sub(b, a), sub(c, a)));
    if n == [0.0; 3] {
        return None;
    }
    let r2 = radius * radius;
    let p0 = closest_on_triangle(origin, a, b, c);
    let d0 = sub(origin, p0);
    if dot(d0, d0) <= r2 {
        if initial_overlap
            && (dot(sub(origin, a), n) >= 0.0
                || (dot(n, dir) < 0.0 && dot(sub(p0, origin), dir) > 0.0))
        {
            return Some((0.0, p0, scale(dir, -1.0)));
        }
        return None;
    }
    if dot(n, dir) >= 0.0 {
        return None;
    }
    // Interior hit on the shifted front face (always precedes any edge capsule).
    let shifted = sub(origin, scale(n, radius));
    if let Some((t, true)) = ray_triangle(shifted, dir, a, b, c) {
        return (t <= limit).then(|| (t, add(shifted, scale(dir, t)), n));
    }
    // Boundary hit on the three edge capsules (including the three corner spheres).
    let mut best: Option<(f32, Vec3, Vec3)> = None;
    for (u, v) in [(a, b), (b, c), (c, a)] {
        let cur = best.map_or(limit, |(bt, _, _)| bt);
        if let Some(t) = ray_capsule(origin, dir, u, v, radius)
            && t <= cur
        {
            let center = add(origin, scale(dir, t));
            let p = closest_on_segment(center, u, v);
            let normal = normalized(sub(center, p));
            best = Some((t, p, if normal == [0.0; 3] { n } else { normal }));
        } else if initial_overlap {
            let p = closest_on_segment(origin, u, v);
            let sd = sub(origin, p);
            if dot(sd, sd) <= r2
                && (dot(sub(origin, a), n) >= 0.0 || dot(sub(p, origin), dir) > 0.0)
            {
                return Some((0.0, p, scale(dir, -1.0)));
            }
        }
    }
    best
}

fn grid() -> Vec<i16> {
    let mut h = vec![0; RES * RES];
    for line in include_str!("terrain_heights.csv").lines().skip(1) {
        let p: Vec<_> = line.split(',').collect();
        if p.len() != 3 {
            continue;
        }
        let (x, z): (usize, usize) = (p[0].parse().unwrap(), p[1].parse().unwrap());
        h[z * RES + x] = p[2].parse().unwrap()
    }
    h
}
fn output(
    w: &mut impl Write,
    p: &[&str],
    mode: &str,
    hit: bool,
    result: Option<(f32, Vec3, Vec3)>,
) -> std::io::Result<()> {
    write!(w, "{},{},{},{},{}", p[0], p[1], p[7], mode, u8::from(hit))?;
    if let Some((d, n, q)) = result {
        writeln!(
            w,
            ",{},{},{},{},{},{},{}",
            d, n[0], n[1], n[2], q[0], q[1], q[2]
        )
    } else {
        writeln!(w, ",,,,,,,")
    }
}

fn main() -> std::io::Result<()> {
    let output_path = std::env::args_os().nth(1).expect("output CSV argument");
    let mut w = BufWriter::new(std::fs::File::create(output_path)?);
    let heights = grid();
    let column_major = (0..RES)
        .flat_map(|x| {
            let h = &heights;
            (0..RES).map(move |z| h[z * RES + x] as f32 / DEN)
        })
        .collect();
    let mut field = HeightField::with_flags(
        Array2::new(RES, RES, column_major),
        r::Vector::new(8., 4., 12.),
        HeightFieldFlags::FIX_INTERNAL_EDGES,
    );
    for i in 0..RES - 1 {
        for j in 0..RES - 1 {
            field.set_cell_status(i, j, HeightFieldCellStatus::ZIGZAG_SUBDIVISION);
        }
    }
    let field = r::SharedShape::new(field);
    let compact = Grid::new(RES, heights, M);
    writeln!(w, "id,kind,category,mode,hit,distance,nx,ny,nz,px,py,pz")?;
    for line in include_str!("terrain_cases.csv").lines().skip(1) {
        let p: Vec<_> = line.split(',').collect();
        if p.len() != 8 {
            continue;
        }
        let f = |i: usize| p[i].parse::<f32>().unwrap();
        let o = [f(2), f(3), f(4)];
        let radius = f(5);
        let max = f(6);
        match p[1] {
            "ray" => {
                let hit = compact.cast(o, [0., -1., 0.], max);
                output(&mut w, &p, "compact-grid", hit.is_some(), hit)?;
                let ray = Ray::new(
                    r::Vector::new(o[0] - 4., o[1], o[2] - 6.),
                    r::Vector::new(0., -1., 0.),
                );
                let hit = field
                    .cast_local_ray_and_get_normal(&ray, max, false)
                    .map(|h| {
                        (
                            h.time_of_impact,
                            h.normal.to_array(),
                            [o[0], o[1] - h.time_of_impact, o[2]],
                        )
                    });
                output(&mut w, &p, "rapier-zigzag-ray", hit.is_some(), hit)?;
            }
            "overlap" => output(
                &mut w,
                &p,
                "compact-grid",
                compact.overlaps(o, radius),
                None,
            )?,
            "sweep" => {
                let hit = compact.sweep(o, [0., -1., 0.], radius, max);
                output(&mut w, &p, "compact-grid", hit.is_some(), hit)?;
            }
            _ => unreachable!(),
        }
    }
    benchmark();
    w.flush()
}

fn benchmark() {
    use std::time::Instant;
    const N: usize = 1025;
    const SPACING: f32 = 0.142;
    let build_start = Instant::now();
    let heights = (0..N)
        .flat_map(|z| (0..N).map(move |x| (6000 + 5 * x + 3 * z) as i16))
        .collect();
    let large = Grid::new(N, heights, [SPACING, 4., SPACING]);
    let build_ms = build_start.elapsed().as_secs_f64() * 1000.;
    let sx = 5.0 * 4.0 / DEN / SPACING;
    let sz = 3.0 * 4.0 / DEN / SPACING;
    let intercept = 6000.0 * 4.0 / DEN;
    let normal = normalized([-sx, 1., -sz]);
    let nlen = (1.0 + sx * sx + sz * sz).sqrt();
    let plane = |x: f32, z: f32| intercept + sx * x + sz * z;
    let mut max_error = [0.0_f32; 3];
    let mut max_normal_error = [0.0_f32; 3];
    let mut timings = [0.0_f64; 4];
    // 1024 of each ordinary query class, separated timing. Deterministic interior positions:
    // off-axis rays and sweeps remain far from the large heightfield edges.
    for class in 0..4 {
        let start = Instant::now();
        for i in 0..1024_u32 {
            let x = (25.23 + ((i * 73 + 19) % 970) as f32) * SPACING;
            let z = (25.71 + ((i * 173 + 31) % 970) as f32) * SPACING;
            let y = plane(x, z);
            let d = if class == 0 {
                [0., -1., 0.]
            } else {
                normalized([
                    if i % 2 == 0 { 0.21 } else { -0.21 },
                    -1.,
                    if i % 3 == 0 { 0.13 } else { -0.13 },
                ])
            };
            if class == 3 {
                let hit = large.overlaps([x, y + if i % 2 == 0 { 0.04 } else { 0.15 }, z], 0.08);
                assert_eq!(hit, i % 2 == 0, "large overlap fixture {i}");
            } else {
                let o = [x, y + 2., z];
                let r = if class == 2 { 0.08 } else { 0. };
                let expected = (r * nlen - 2.) / (d[1] - sx * d[0] - sz * d[2]);
                let result = if class == 2 {
                    large.sweep(o, d, r, 5.)
                } else {
                    large.cast(o, d, 5.)
                }
                .expect("interior plane collision");
                let err = (result.0 - expected).abs();
                let normal_err = length(sub(result.1, normal));
                max_error[class] = max_error[class].max(err);
                max_normal_error[class] = max_normal_error[class].max(normal_err);
                assert!(err < 0.001, "class {class} row {i} error {err}");
                assert!(
                    normal_err < 0.01,
                    "class {class} row {i} normal error {normal_err}"
                );
            }
        }
        timings[class] = start.elapsed().as_secs_f64() * 1000.;
    }
    let hbytes = large.h.capacity() * std::mem::size_of::<i16>();
    let tiles = large.tiles.capacity() * std::mem::size_of::<Tile>();
    // Existing Bvh source: 32-byte node, median splits to <=8 items per leaf. With 16,384
    // distinct tiles this produces 4095 nodes. Validated source-derived bytes; not an RSS claim.
    let bvh_est = 4095 * 32;
    eprintln!(
        "synthetic grid samples={} height_bytes={} tiles={} tile_bytes={} bvh_est_bytes={} retained_est_bytes={} build_ms={:.3}",
        large.h.len(),
        hbytes,
        large.tiles.len(),
        tiles,
        bvh_est,
        hbytes + tiles + bvh_est,
        build_ms
    );
    eprintln!(
        "queries=4096 vertical=1024 inclined=1024 sweep=1024 overlap=1024 times_ms={timings:?} max_distance_error_m={max_error:?} max_normal_vector_error={max_normal_error:?}"
    );
}
