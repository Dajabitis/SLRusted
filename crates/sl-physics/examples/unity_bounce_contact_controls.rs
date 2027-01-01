//! Synthetic ordinary multi-contact restitution controls. Test-only. Build the
//! identical example on pre-fix and post-fix revisions; no production toggle.
//! Usage: unity_bounce_contact_controls <trace.csv>
#![allow(clippy::excessive_precision)] // Values as Unity printed them.
use sl_physics::{
    data::{ColliderData, ColliderFile, ContactSettings, DynamicsData, ShapeData, WorldBuilder},
    dynamics::{Dynamics, Material, Motion, RigidBodyData},
};
use std::{
    collections::HashMap,
    env,
    error::Error,
    fs::File,
    io::{BufWriter, Write},
};
const DT: f64 = 2822399.0 / 141120000.0;
const G: f32 = 9.8100004196167;
const ASSET: u32 = 101;
const Q: [f32; 4] = [0., 0., 0., 1.];
const HEADER: &str = "case,mode,tick,px,py,pz,vx,vy,vz,wx,wy,wz,qx,qy,qz,qw,sleeping,kinetic_j,potential_j,total_j,normal_velocity";
#[derive(Clone, Copy)]
enum Layout {
    Single,
    Corner,
    Compound,
    MergedCompound,
    Incline(f32),
}
#[derive(Clone, Copy)]
struct Case {
    name: &'static str,
    layout: Layout,
    restitution: f32,
    incoming: f32,
}
const CASES: [Case; 13] = [
    Case {
        name: "single_r06",
        layout: Layout::Single,
        restitution: 0.6,
        incoming: 2.05,
    },
    Case {
        name: "single_r09",
        layout: Layout::Single,
        restitution: 0.9,
        incoming: 2.05,
    },
    Case {
        name: "corner_r06",
        layout: Layout::Corner,
        restitution: 0.6,
        incoming: 2.05,
    },
    Case {
        name: "corner_r09",
        layout: Layout::Corner,
        restitution: 0.9,
        incoming: 2.05,
    },
    Case {
        name: "compound_r06",
        layout: Layout::Compound,
        restitution: 0.6,
        incoming: 2.05,
    },
    Case {
        name: "compound_r09",
        layout: Layout::Compound,
        restitution: 0.9,
        incoming: 2.05,
    },
    Case {
        name: "compound_merged_r06",
        layout: Layout::MergedCompound,
        restitution: 0.6,
        incoming: 2.05,
    },
    Case {
        name: "compound_merged_r09",
        layout: Layout::MergedCompound,
        restitution: 0.9,
        incoming: 2.05,
    },
    Case {
        name: "incline30_r06",
        layout: Layout::Incline(30.),
        restitution: 0.6,
        incoming: 2.05,
    },
    Case {
        name: "incline30_r09",
        layout: Layout::Incline(30.),
        restitution: 0.9,
        incoming: 2.05,
    },
    Case {
        name: "incline45_r06",
        layout: Layout::Incline(45.),
        restitution: 0.6,
        incoming: 2.05,
    },
    Case {
        name: "incline45_r09",
        layout: Layout::Incline(45.),
        restitution: 0.9,
        incoming: 2.05,
    },
    // Corrected threshold but effective e would exceed one: candidate retains
    // authored sub-unit coefficient. This is intentionally a bounded partial fix.
    Case {
        name: "single_bounded_r095",
        layout: Layout::Single,
        restitution: 0.95,
        incoming: 1.9,
    },
];
fn material(restitution: f32) -> Material {
    serde_json::from_value(serde_json::json!({"friction":0.,"static_friction":0.,"restitution":restitution,"friction_combine":0,"restitution_combine":0})).unwrap()
}
fn collider(shape: ShapeData, mat: Material) -> ColliderData {
    ColliderData {
        layer: 0,
        trigger: false,
        pit_killer: false,
        matrix: [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.],
        identity: None,
        identity_source: None,
        path: "synthetic control".into(),
        keycard_reader: None,
        material: mat,
        attachments: Vec::new(),
        wall_panel: None,
        animated: None,
        shape,
    }
}
fn fixture(case: Case) -> ColliderFile {
    let mut layers = vec![String::new(); 32];
    layers[0] = "Default".into();
    let mut collision_matrix = vec![0; 32];
    collision_matrix[0] = 1;
    let mat = material(case.restitution);
    let floor = collider(
        ShapeData::Box {
            center: [0., -0.5, 0.],
            size: [20., 1., 20.],
        },
        mat,
    );
    let wall = collider(
        ShapeData::Box {
            center: [-0.5, 4., 0.],
            size: [1., 8., 20.],
        },
        mat,
    );
    let parts = match case.layout {
        Layout::Compound | Layout::MergedCompound => vec![
            collider(
                ShapeData::Sphere {
                    center: [-0.3, 0., 0.],
                    radius: 0.2,
                },
                mat,
            ),
            collider(
                ShapeData::Sphere {
                    center: [0.3, 0., 0.],
                    radius: 0.2,
                },
                mat,
            ),
        ],
        _ => vec![collider(
            ShapeData::Sphere {
                center: [0.; 3],
                radius: 0.25,
            },
            mat,
        )],
    };
    let body = RigidBodyData {
        mass: 1.,
        rotation: Q,
        linear_damping: 0.,
        angular_damping: 0.,
        gravity: true,
        kinematic: false,
        constraints: 0,
        center_of_mass: None,
        inertia: None,
    };
    ColliderFile {
        layers,
        collision_matrix,
        meshes: vec![],
        terrains: vec![],
        prefabs: HashMap::from([
            ("floor".into(), vec![floor]),
            ("wall".into(), vec![wall]),
            (format!("pickup:{ASSET}"), parts),
        ]),
        connector_walls: HashMap::new(),
        clutter_conflicts: Default::default(),
        primitive_meshes: HashMap::new(),
        dynamics: Some(DynamicsData {
            gravity: [0., -G, 0.],
            fixed_step: DT,
            pickups: HashMap::from([(ASSET, body)]),
            variants: HashMap::new(),
            contact_settings: Some(ContactSettings {
                bounce_threshold: 2.,
                contact_offset: 0.01,
                max_depenetration_velocity: 10.,
                max_angular_speed: 7.,
                sleep_energy_threshold: 0.005,
                solver_iterations: 6,
                solver_velocity_iterations: 1,
                friction_type: Some(0),
                improved_patch_friction: false,
            }),
        }),
    }
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.into_iter().zip(b).map(|(x, y)| x * y).sum()
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn local_rotation(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let axis = [-q[0], -q[1], -q[2]];
    let d = cross(axis, v);
    let dd = cross(axis, d);
    std::array::from_fn(|i| v[i] + 2. * (q[3] * d[i] + dd[i]))
}
fn record(
    out: &mut impl Write,
    sim: &Dynamics,
    case: Case,
    mode: &str,
    tick: usize,
    normal: [f32; 3],
) -> Result<(), Box<dyn Error>> {
    let motion = sim.motion(1).ok_or("body removed")?;
    let [px, py, pz] = motion.position;
    let [vx, vy, vz] = motion.velocity;
    let [wx, wy, wz] = motion.angular_velocity;
    let [qx, qy, qz, qw] = motion.rotation;
    let inertia = match case.layout {
        Layout::Compound | Layout::MergedCompound => [0.016, 0.106, 0.106],
        _ => [0.025; 3],
    };
    let local_w = local_rotation(motion.rotation, motion.angular_velocity);
    let kinetic = 0.5
        * (dot(motion.velocity, motion.velocity)
            + dot(inertia, std::array::from_fn(|i| local_w[i] * local_w[i])));
    let potential = G * py;
    let energy = kinetic + potential;
    let vn = dot(motion.velocity, normal);
    let name = case.name;
    assert!(
        motion
            .position
            .iter()
            .chain(&motion.velocity)
            .chain(&motion.angular_velocity)
            .chain(&motion.rotation)
            .chain([kinetic, potential, energy, vn].iter())
            .all(|x| x.is_finite())
    );
    writeln!(
        out,
        "{name},{mode},{tick},{px:.9},{py:.9},{pz:.9},{vx:.9},{vy:.9},{vz:.9},{wx:.9},{wy:.9},{wz:.9},{qx:.9},{qy:.9},{qz:.9},{qw:.9},{},{kinetic:.9},{potential:.9},{energy:.9},{vn:.9}",
        motion.sleeping
    )?;
    Ok(())
}
fn run(out: &mut impl Write, case: Case, inventory: bool) -> Result<(), Box<dyn Error>> {
    let data = fixture(case);
    let mut builder = WorldBuilder::new(&data);
    let angle = match case.layout {
        Layout::Incline(deg) => deg.to_radians(),
        _ => 0.,
    };
    let (sin, cos) = angle.sin_cos();
    let normal = [-sin, cos, 0.];
    let rotation = [0., 0., (angle * 0.5).sin(), (angle * 0.5).cos()];
    assert!(builder.add_prefab("floor", [0.; 3], rotation, 0, |_| 0)?);
    if matches!(case.layout, Layout::Corner) {
        assert!(builder.add_prefab("wall", [0.; 3], Q, 0, |_| 0)?);
    }
    let mut world = builder.build_with_dynamics()?;
    let sim = world.dynamics_mut().ok_or("no Dynamics")?;
    sim.set_compound_pickups(matches!(case.layout, Layout::MergedCompound));
    let radius = if matches!(case.layout, Layout::Compound | Layout::MergedCompound) {
        0.2
    } else {
        0.25
    };
    let mut pos = normal.map(|v| v * radius);
    let mut vel = normal.map(|v| -v * case.incoming);
    if matches!(case.layout, Layout::Corner) {
        pos[0] = 0.25;
        vel[0] = -case.incoming;
    }
    let motion = Motion {
        velocity: vel,
        ..Motion::at(pos, Q)
    };
    let spawned = if inventory {
        sim.spawn_inventory_drop(1, ASSET, motion, Some(1.), None)
    } else {
        sim.spawn_item(1, ASSET, motion, Some(1.), false, None)
    };
    assert!(spawned);
    let mode = if inventory { "inventory" } else { "discrete" };
    let mut updates = Vec::new();
    record(out, sim, case, mode, 0, normal)?;
    for tick in 1..=90 {
        sim.advance(DT, &mut updates);
        record(out, sim, case, mode, tick, normal)?;
    }
    Ok(())
}
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os().skip(1);
    let path = args
        .next()
        .ok_or("usage: unity_bounce_contact_controls <trace.csv>")?;
    assert!(args.next().is_none());
    let mut out = BufWriter::new(File::create(path)?);
    writeln!(out, "{HEADER}")?;
    for case in CASES {
        run(&mut out, case, false)?;
        run(&mut out, case, true)?;
    }
    out.flush()?;
    Ok(())
}
