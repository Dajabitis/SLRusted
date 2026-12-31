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
        Aabb, Vec3, add, closest_on_triangle, cross, dot, normalized, ray_triangle, scale, sub,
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
                output(&mut w, &p, "compact-grid-ray-overlap", hit.is_some(), hit)?;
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
                "compact-grid-ray-overlap",
                compact.overlaps(o, radius),
                None,
            )?,
            "sweep" => {}
            _ => unreachable!(),
        }
    }
    // Full-sized *synthetic* grid allocation, no dense vertices/triangles. Broad-phase
    // tiles only; tiny repeatable sanity query, not a TPS benchmark.
    let large = Grid::new(1025, vec![8000; 1025 * 1025], [0.142, 4., 0.142]);
    let probe = large
        .cast([72.31, 5., 65.82], [0., -1., 0.], 10.)
        .expect("large flat grid ray");
    assert!((probe.0 - (5. - 8000. / DEN * 4.)).abs() < 1e-4);
    eprintln!(
        "synthetic grid samples={} height_bytes={} tiles={} tile_bytes={} (BVH not included), no dense vertices or triangles",
        large.h.len(),
        large.h.len() * std::mem::size_of::<i16>(),
        large.tiles.len(),
        large.tiles.capacity() * std::mem::size_of::<Tile>()
    );
    w.flush()
}
