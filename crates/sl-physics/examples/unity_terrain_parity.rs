//! Test-only synthetic terrain differential. The production WorldBuilder emits its current
//! decimated terrain; full meshes and a direct Rapier heightfield are independent small
//! reference witnesses, not proposed production geometry.
use base64::{Engine, engine::general_purpose::STANDARD};
use rapier3d::{
    parry::{query::Ray, shape::HeightFieldFlags, utils::Array2},
    prelude as r,
};
use sl_physics::{
    Filter, Hit, Layers, PhysicsWorld, Shape, TriangleMesh,
    data::{ColliderFile, WorldBuilder},
    math::{Affine, Vec3},
};
use std::io::{BufWriter, Write};
const RES: usize = 33;
const SCALE: Vec3 = [0.25, 4.0, 0.375];
const DEN: f32 = 32766.0;

fn grid() -> Vec<i16> {
    let mut heights = vec![0; RES * RES];
    for line in include_str!("terrain_heights.csv").lines().skip(1) {
        let p: Vec<_> = line.split(',').collect();
        if p.len() != 3 {
            continue;
        }
        let (x, z): (usize, usize) = (p[0].parse().unwrap(), p[1].parse().unwrap());
        heights[z * RES + x] = p[2].parse().unwrap();
    }
    heights
}
fn imported(heights: &[i16]) -> PhysicsWorld {
    let bytes: Vec<u8> = heights.iter().flat_map(|q| q.to_le_bytes()).collect();
    let data: ColliderFile = serde_json::from_value(serde_json::json!({
        "layers":["Default"], "collision_matrix":[1], "meshes":[],
        "terrains":[{"resolution":RES,"scale":SCALE,"heights":STANDARD.encode(bytes)}],
        "prefabs":{"terrain:synthetic":[{
            "layer":0,"matrix":[1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.,0.],
            "identity":null,"path":"synthetic_heightfield","shape":"terrain","terrain":0
        }]}
    }))
    .unwrap();
    let mut b = WorldBuilder::new(&data);
    assert!(
        b.add_prefab("terrain:synthetic", [0.; 3], [0., 0., 0., 1.], 0, |_| 0)
            .unwrap()
    );
    b.build()
}
fn full_mesh(heights: &[i16], diagonal: u8) -> PhysicsWorld {
    let verts: Vec<Vec3> = (0..RES)
        .flat_map(|z| {
            (0..RES).map(move |x| {
                [
                    x as f32 * SCALE[0],
                    heights[z * RES + x] as f32 / DEN * SCALE[1],
                    z as f32 * SCALE[2],
                ]
            })
        })
        .collect();
    let mut tris = Vec::new();
    for z in 0..RES - 1 {
        for x in 0..RES - 1 {
            let a = (z * RES + x) as u32;
            let b = a + 1;
            let c = a + RES as u32;
            let d = c + 1;
            let flip = match diagonal {
                0 => false,
                1 => true,
                2 => (x + z) % 2 == 0,
                3 => (x + z) % 2 == 1,
                _ => unreachable!(),
            };
            if flip {
                tris.extend([[a, c, d], [a, d, b]]);
            } else {
                tris.extend([[a, c, b], [b, c, d]]);
            }
        }
    }
    let m = TriangleMesh::new(verts, tris);
    PhysicsWorld::new(
        Layers {
            names: vec!["Default".into()],
            collision_matrix: vec![1],
        },
        vec![m],
        vec![(Shape::Mesh(0), Affine::IDENTITY, 0, false, 0, 0)],
    )
}
fn output(
    w: &mut impl Write,
    p: &[&str],
    mode: &str,
    hit: bool,
    result: Option<(f32, Vec3, Vec3)>,
) -> std::io::Result<()> {
    write!(w, "{},{},{},{},{}", p[0], p[1], p[7], mode, u8::from(hit))?;
    if let Some((distance, n, point)) = result {
        writeln!(
            w,
            ",{},{},{},{},{},{},{}",
            distance, n[0], n[1], n[2], point[0], point[1], point[2]
        )
    } else {
        writeln!(w, ",,,,,,,")
    }
}
fn as_tuple(h: Hit) -> (f32, Vec3, Vec3) {
    (h.distance, h.normal, h.point)
}

fn main() -> std::io::Result<()> {
    let output_path = std::env::args_os().nth(1).expect("output CSV argument");
    let mut w = BufWriter::new(std::fs::File::create(output_path)?);
    let heights = grid();
    let worlds = [
        ("production-step8", imported(&heights)),
        ("full-bc", full_mesh(&heights, 0)),
        ("full-ad", full_mesh(&heights, 1)),
        ("full-alternate-a", full_mesh(&heights, 2)),
        ("full-alternate-b", full_mesh(&heights, 3)),
    ];
    // Same construction as dynamics/geometry.rs insert_terrain: column-major x/z samples,
    // heightfield centered on local origin, horizontal scale is the full width/depth.
    // This is a direct library ray oracle, not a Dynamics pipeline integration measurement.
    let column_major = (0..RES)
        .flat_map(|x| {
            let h = &heights;
            (0..RES).map(move |z| h[z * RES + x] as f32 / DEN)
        })
        .collect();
    let heightfield = r::SharedShape::heightfield_with_flags(
        Array2::new(RES, RES, column_major),
        r::Vector::new(8., 4., 12.),
        HeightFieldFlags::FIX_INTERNAL_EDGES,
    );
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
        let down = [0., -1., 0.];
        for (mode, world) in &worlds {
            match p[1] {
                "ray" | "sweep" => {
                    let h = if p[1] == "ray" {
                        world.raycast(o, down, max, Filter::solid(1))
                    } else {
                        world.sphere_cast(o, radius, down, max, Filter::solid(1))
                    };
                    output(&mut w, &p, mode, h.is_some(), h.map(as_tuple))?;
                }
                "overlap" => {
                    output(
                        &mut w,
                        &p,
                        mode,
                        world.check_sphere(o, radius, Filter::solid(1)),
                        None,
                    )?;
                }
                _ => unreachable!(),
            }
        }
        if p[1] == "ray" {
            let ray = Ray::new(
                r::Vector::new(o[0] - 4., o[1], o[2] - 6.),
                r::Vector::new(0., -1., 0.),
            );
            let hit = heightfield.cast_local_ray_and_get_normal(&ray, max, false);
            let result = hit.map(|h| {
                (
                    h.time_of_impact,
                    h.normal.to_array(),
                    [o[0], o[1] - h.time_of_impact, o[2]],
                )
            });
            output(&mut w, &p, "rapier-full-ray", result.is_some(), result)?;
        }
    }
    w.flush()
}
