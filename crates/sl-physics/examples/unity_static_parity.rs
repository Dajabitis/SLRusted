//! Deterministic production static-query comparison against the clean Unity batch.
//! No networking, game data, or gameplay session. Input CSV is identical to Unity's fixture.
#![allow(clippy::excessive_precision)] // Values as Unity printed them.
use sl_physics::math::{Affine, Vec3};
use sl_physics::{Filter, Layers, PhysicsWorld, Shape, TriangleMesh};
use std::io::{BufWriter, Write};

fn world(name: &str) -> PhysicsWorld {
    let (shape, affine, meshes, layer, trigger) = match name {
        "box" => (Shape::Box, Affine::IDENTITY, vec![], 0, false),
        "triggerbox" => (Shape::Box, Affine::IDENTITY, vec![], 8, true),
        "rotbox" => (
            Shape::Box,
            Affine::from_pose(
                [2., 0.3, -1.],
                [0., 0.2588190451025207, 0., 0.9659258262890683],
            )
            .then(&Affine::scaling([2., 0.6, 1.3])),
            vec![],
            0,
            false,
        ),
        "sphere" => (
            Shape::Sphere {
                center: [0.; 3],
                radius: 0.7,
            },
            Affine::IDENTITY,
            vec![],
            0,
            false,
        ),
        "capsule" => (
            Shape::Capsule {
                a: [0., -0.7, 0.],
                b: [0., 0.7, 0.],
                radius: 0.4,
            },
            Affine::IDENTITY,
            vec![],
            0,
            false,
        ),
        "mesh" | "scaledmesh" | "mirrormesh" => {
            let a = if name == "mesh" {
                Affine::IDENTITY
            } else {
                Affine::translation([2., 0.3, -1.]).then(&Affine::scaling([
                    if name == "mirrormesh" { -1.5 } else { 1.5 },
                    0.75,
                    0.9,
                ]))
            };
            (
                Shape::Mesh(0),
                a,
                vec![TriangleMesh::new(
                    vec![
                        [-2., -0.25, -2.],
                        [-2., -0.25, 2.],
                        [2., 0.75, 2.],
                        [2., 0.75, -2.],
                    ],
                    vec![[0, 1, 2], [0, 2, 3]],
                )],
                0,
                false,
            )
        }
        _ => panic!("unknown shape {name}"),
    };
    PhysicsWorld::new(
        Layers {
            names: (0..32).map(|i| format!("layer{i}")).collect(),
            collision_matrix: vec![u32::MAX; 32],
        },
        meshes,
        vec![(shape, affine, layer, trigger, 0, 0)],
    )
}
fn f(p: &[&str], i: usize) -> f32 {
    p[i].parse().unwrap()
}
fn v(p: &[&str], i: usize) -> Vec3 {
    [f(p, i), f(p, i + 1), f(p, i + 2)]
}

fn main() -> std::io::Result<()> {
    let out = std::env::args_os().nth(1).expect("output CSV argument");
    let mut w = BufWriter::new(std::fs::File::create(out)?);
    writeln!(
        w,
        "id,shape,kind,category,count,hit,distance,nx,ny,nz,px,py,pz"
    )?;
    let mut shape = "";
    let mut scene = world("box");
    for line in include_str!("static_cases.csv")
        .lines()
        .skip(1)
        .filter(|s| !s.trim().is_empty())
    {
        let p: Vec<_> = line.split(',').collect();
        if p[1] != shape {
            scene = world(p[1]);
            shape = p[1];
        }
        let origin = v(&p, 3);
        let dir = v(&p, 6);
        let radius = f(&p, 9);
        let max = f(&p, 10);
        let mask: u32 = p[11].parse().unwrap();
        let filter = if p[12] == "1" {
            Filter::from(mask)
        } else {
            Filter::solid(mask)
        };
        let (count, hit, result) = match p[2] {
            "ray" => {
                let h = scene.raycast(origin, dir, max, filter);
                (usize::from(h.is_some()), h.is_some(), h)
            }
            "sweep" => {
                let h = scene.sphere_cast(origin, radius, dir, max, filter);
                (usize::from(h.is_some()), h.is_some(), h)
            }
            "sweepall" => {
                let h = scene.sphere_cast_all(origin, radius, dir, max, filter);
                (h.len(), !h.is_empty(), h.first().copied())
            }
            "overlap" => {
                let n = scene.overlap_sphere(origin, radius, filter).len();
                let h = scene.check_sphere(origin, radius, filter);
                assert_eq!(n != 0, h, "{}", p[0]);
                (n, h, None)
            }
            _ => panic!("invalid query {}", p[2]),
        };
        write!(
            w,
            "{},{},{},{},{},{}",
            p[0],
            p[1],
            p[2],
            p[13],
            count,
            u8::from(hit)
        )?;
        if let Some(h) = result {
            writeln!(
                w,
                ",{},{},{},{},{},{},{}",
                h.distance,
                h.normal[0],
                h.normal[1],
                h.normal[2],
                h.point[0],
                h.point[1],
                h.point[2]
            )?;
        } else {
            writeln!(w, ",,,,,,,")?;
        }
    }
    w.flush()
}
