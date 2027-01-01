//! Synthetic Unity vs production SLRusted Dynamics. No game/server process.
//! Args: <discrete.csv> <inventory.csv> [pb2-colliders.json | --matrix | --friction-lock]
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
    path::Path,
};
const Q: [f32; 4] = [0., 0., 0., 1.];
const STEP: f64 = 2822399.0 / 141120000.0;
const ASSET: u32 = 101;
const HEADER: &str = "case,tick,body,px,py,pz,vx,vy,vz,qx,qy,qz,qw,sleeping";
const CONTACTS: ContactSettings = ContactSettings {
    bounce_threshold: 2.,
    contact_offset: 0.01,
    max_depenetration_velocity: 10.,
    max_angular_speed: 7.,
    sleep_energy_threshold: 0.005,
    solver_iterations: 6,
    solver_velocity_iterations: 1,
    friction_type: Some(0),
    improved_patch_friction: false,
};
#[derive(Clone, Copy)]
struct Body {
    position: [f32; 3],
    velocity: [f32; 3],
}
#[derive(Clone, Copy)]
struct Case {
    name: &'static str,
    ticks: usize,
    floor: bool,
    shape: u8,
    restitution: f32,
    friction: f32,
    mass: f32,
    angular_damping: f32,
    constraints: u8,
    bodies: &'static [Body],
}
const DROP: Body = Body {
    position: [0., 2., 0.],
    velocity: [0.; 3],
};
const SLIDE: Body = Body {
    position: [0., 0.25, 0.],
    velocity: [3., 0., 0.],
};
const STACK: [Body; 2] = [
    Body {
        position: [0., 0.25, 0.],
        velocity: [0.; 3],
    },
    Body {
        position: [0., 0.75, 0.],
        velocity: [0.; 3],
    },
];
const COMMON: Case = Case {
    name: "fall_sphere",
    ticks: 30,
    floor: false,
    shape: 0,
    restitution: 0.,
    friction: 0.5,
    mass: 1.,
    angular_damping: 0.,
    constraints: 0,
    bodies: &[DROP],
};
const MEDKIT: Case = Case {
    name: "medkit_drop",
    ticks: 180,
    floor: true,
    shape: 2,
    restitution: 0.,
    friction: 0.6,
    mass: 0.7,
    angular_damping: 0.05,
    constraints: 0,
    bodies: &[DROP],
};
const CASES: [Case; 6] = [
    COMMON,
    Case {
        name: "settle_sphere",
        ticks: 180,
        floor: true,
        ..COMMON
    },
    Case {
        name: "bounce_sphere",
        ticks: 120,
        floor: true,
        restitution: 0.6,
        ..COMMON
    },
    Case {
        name: "slide_box",
        ticks: 180,
        floor: true,
        shape: 1,
        bodies: &[SLIDE],
        ..COMMON
    },
    Case {
        name: "stack_boxes",
        ticks: 300,
        floor: true,
        shape: 1,
        bodies: &STACK,
        ..COMMON
    },
    MEDKIT,
];
fn matrix_cases() -> Vec<Case> {
    const BOUNCE_BODIES: [[Body; 1]; 3] = [
        [Body {
            position: [0., 1., 0.],
            velocity: [0.; 3],
        }],
        [DROP],
        [Body {
            position: [0., 4., 0.],
            velocity: [0.; 3],
        }],
    ];
    const BOUNCE_NAMES: [[&str; 3]; 3] = [
        ["bounce_h1_r03", "bounce_h2_r03", "bounce_h4_r03"],
        ["bounce_h1_r06", "bounce_h2_r06", "bounce_h4_r06"],
        ["bounce_h1_r09", "bounce_h2_r09", "bounce_h4_r09"],
    ];
    const THRESHOLD_BODIES: [[Body; 1]; 5] = [
        [Body {
            position: [0., 0.35, 0.],
            velocity: [0.; 3],
        }],
        [Body {
            position: [0., 0.50, 0.],
            velocity: [0.; 3],
        }],
        [Body {
            position: [0., 0.25, 0.],
            velocity: [0., -1.7, 0.],
        }],
        [Body {
            position: [0., 0.25, 0.],
            velocity: [0., -1.9, 0.],
        }],
        [Body {
            position: [0., 0.25, 0.],
            velocity: [0., -2.05, 0.],
        }],
    ];
    const THRESHOLD_NAMES: [&str; 5] = [
        "bounce_near_threshold_low",
        "bounce_near_threshold_high",
        "bounce_contact_v17",
        "bounce_contact_v19",
        "bounce_contact_v205",
    ];
    const SLIDE_BODIES: [[Body; 1]; 3] = [
        [Body {
            position: [0., 0.25, 0.],
            velocity: [1., 0., 0.],
        }],
        [SLIDE],
        [Body {
            position: [0., 0.25, 0.],
            velocity: [5., 0., 0.],
        }],
    ];
    const SLIDE_NAMES: [[&str; 3]; 3] = [
        ["slide_v1_f02", "slide_v3_f02", "slide_v5_f02"],
        ["slide_v1_f05", "slide_v3_f05", "slide_v5_f05"],
        ["slide_v1_f08", "slide_v3_f08", "slide_v5_f08"],
    ];
    let mut cases = Vec::with_capacity(23);
    for (r, restitution) in [0.3, 0.6, 0.9].into_iter().enumerate() {
        for (h, bodies) in BOUNCE_BODIES.iter().enumerate() {
            cases.push(Case {
                name: BOUNCE_NAMES[r][h],
                ticks: 180,
                floor: true,
                restitution,
                bodies,
                ..COMMON
            });
        }
    }
    for (i, bodies) in THRESHOLD_BODIES.iter().enumerate() {
        cases.push(Case {
            name: THRESHOLD_NAMES[i],
            ticks: 90,
            floor: true,
            restitution: 0.6,
            bodies,
            ..COMMON
        });
    }
    for (f, friction) in [0.2, 0.5, 0.8].into_iter().enumerate() {
        for (v, bodies) in SLIDE_BODIES.iter().enumerate() {
            cases.push(Case {
                name: SLIDE_NAMES[f][v],
                ticks: 240,
                floor: true,
                shape: 1,
                friction,
                bodies,
                ..COMMON
            });
        }
    }
    cases
}

fn friction_lock_cases() -> Vec<Case> {
    const BODIES: [[Body; 1]; 3] = [
        [Body {
            position: [0., 0.25, 0.],
            velocity: [1., 0., 0.],
        }],
        [SLIDE],
        [Body {
            position: [0., 0.25, 0.],
            velocity: [5., 0., 0.],
        }],
    ];
    const NAMES: [[[&str; 3]; 3]; 2] = [
        [
            [
                "friction_free_v1_f02",
                "friction_free_v3_f02",
                "friction_free_v5_f02",
            ],
            [
                "friction_free_v1_f05",
                "friction_free_v3_f05",
                "friction_free_v5_f05",
            ],
            [
                "friction_free_v1_f08",
                "friction_free_v3_f08",
                "friction_free_v5_f08",
            ],
        ],
        [
            [
                "friction_locked_v1_f02",
                "friction_locked_v3_f02",
                "friction_locked_v5_f02",
            ],
            [
                "friction_locked_v1_f05",
                "friction_locked_v3_f05",
                "friction_locked_v5_f05",
            ],
            [
                "friction_locked_v1_f08",
                "friction_locked_v3_f08",
                "friction_locked_v5_f08",
            ],
        ],
    ];
    const FREEZE_ROTATION: u8 = 0b0111_0000; // Unity RigidbodyConstraints.FreezeRotation
    let mut cases = Vec::with_capacity(18);
    for (mode, constraints) in [0, FREEZE_ROTATION].into_iter().enumerate() {
        for (f, friction) in [0.2, 0.5, 0.8].into_iter().enumerate() {
            for (v, bodies) in BODIES.iter().enumerate() {
                cases.push(Case {
                    name: NAMES[mode][f][v],
                    ticks: 240,
                    floor: true,
                    shape: 1,
                    friction,
                    constraints,
                    bodies,
                    ..COMMON
                });
            }
        }
    }
    cases
}

fn material(friction: f32, restitution: f32) -> Material {
    serde_json::from_value(serde_json::json!({"friction":friction,"static_friction":friction,"restitution":restitution,"friction_combine":0,"restitution_combine":0})).unwrap()
}
fn collider(shape: ShapeData, material: Material) -> ColliderData {
    ColliderData {
        layer: 0,
        trigger: false,
        pit_killer: false,
        matrix: [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.],
        identity: None,
        identity_source: None,
        path: "baseline collider".into(),
        keycard_reader: None,
        material,
        attachments: Vec::new(),
        wall_panel: None,
        animated: None,
        shape,
    }
}
fn floor(mat: Material) -> ColliderData {
    collider(
        ShapeData::Box {
            center: [0., -0.5, 0.],
            size: [20., 1., 20.],
        },
        mat,
    )
}
fn fixture(case: Case) -> ColliderFile {
    let mut layers = vec![String::new(); 32];
    layers[0] = "Default".into();
    let mut collision_matrix = vec![0; 32];
    collision_matrix[0] = 1;
    let mat = material(case.friction, case.restitution);
    let shape = match case.shape {
        0 => ShapeData::Sphere {
            center: [0.; 3],
            radius: 0.25,
        },
        1 => ShapeData::Box {
            center: [0.; 3],
            size: [0.5; 3],
        },
        2 => ShapeData::Box {
            center: [-0.006084721, -0.000151196, -0.000285642],
            size: [0.2656973, 0.0915549, 0.1953414],
        },
        _ => unreachable!(),
    };
    let body = RigidBodyData {
        mass: case.mass,
        rotation: Q,
        linear_damping: 0.,
        angular_damping: case.angular_damping,
        gravity: true,
        kinematic: false,
        constraints: case.constraints,
        center_of_mass: None,
        inertia: None,
    };
    ColliderFile {
        layers,
        collision_matrix,
        meshes: Vec::new(),
        terrains: Vec::new(),
        prefabs: HashMap::from([
            ("baseline-floor".into(), vec![floor(mat)]),
            (format!("pickup:{ASSET}"), vec![collider(shape, mat)]),
        ]),
        connector_walls: HashMap::new(),
        clutter_conflicts: Default::default(),
        primitive_meshes: HashMap::new(),
        dynamics: Some(DynamicsData {
            gravity: [0., -9.8100004196167, 0.],
            fixed_step: STEP,
            pickups: HashMap::from([(ASSET, body)]),
            variants: HashMap::new(),
            contact_settings: Some(CONTACTS),
        }),
    }
}
fn record(
    out: &mut impl Write,
    sim: &Dynamics,
    case: Case,
    tick: usize,
) -> Result<(), Box<dyn Error>> {
    for i in 0..case.bodies.len() {
        let motion = sim
            .motion(1 + i as u32)
            .ok_or("body removed during trace")?;
        let body = ["a", "b"][i];
        let name = case.name;
        let [px, py, pz] = motion.position;
        let [vx, vy, vz] = motion.velocity;
        let [qx, qy, qz, qw] = motion.rotation;
        assert!(
            motion
                .position
                .iter()
                .chain(&motion.velocity)
                .chain(&motion.rotation)
                .all(|x| x.is_finite())
        );
        writeln!(
            out,
            "{name},{tick},{body},{px:.9},{py:.9},{pz:.9},{vx:.9},{vy:.9},{vz:.9},{qx:.9},{qy:.9},{qz:.9},{qw:.9},{}",
            motion.sleeping
        )?;
    }
    Ok(())
}
fn run(
    out: &mut impl Write,
    data: &ColliderFile,
    case: Case,
    asset: u32,
    item: Option<i32>,
    inventory: bool,
) -> Result<(), Box<dyn Error>> {
    let mut builder = WorldBuilder::new(data);
    if case.floor {
        assert!(builder.add_prefab("baseline-floor", [0.; 3], Q, 0, |_| 0)?);
    }
    let mut world = builder.build_with_dynamics()?;
    let sim = world.dynamics_mut().ok_or("missing Dynamics")?;
    sim.set_compound_pickups(false); // explicitly separate collider path, sequential default executor
    let step = sim.fixed_step();
    assert!((step - STEP).abs() <= 1e-8, "fixed-step mismatch: {step}");
    for (i, body) in case.bodies.iter().enumerate() {
        let motion = Motion {
            velocity: body.velocity,
            ..Motion::at(body.position, Q)
        };
        let id = i as u32 + 1;
        let variant = item.map(|item| (item, 0));
        // Controlled Discrete uses ordinary production spawn_item. Inventory comparison
        // includes the production free-fall, quiet-energy, spin and throw-CCD policies.
        let spawned = if inventory {
            sim.spawn_inventory_drop(id, asset, motion, Some(case.mass), variant)
        } else {
            sim.spawn_item(id, asset, motion, Some(case.mass), false, variant)
        };
        assert!(spawned, "missing prototype {asset}");
    }
    let mut updates = Vec::new();
    record(out, sim, case, 0)?;
    for tick in 1..=case.ticks {
        sim.advance(step, &mut updates);
        record(out, sim, case, tick)?;
    }
    eprintln!(
        "case={} inventory={inventory} steps={} fixed_step={step:.15}",
        case.name, case.ticks
    );
    Ok(())
}
fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let (a, b, pb2, matrix, friction_lock) = match args.as_slice() {
        [a, b] => (a, b, None, false, false),
        [a, b, c] if c == "--matrix" => (a, b, None, true, false),
        [a, b, c] if c == "--friction-lock" => (a, b, None, false, true),
        [a, b, c] => (a, b, Some(c), false, false),
        _ => return Err(
            "usage: unity_dynamics_baseline <discrete.csv> <inventory.csv> [pb2-colliders.json | --matrix | --friction-lock]"
                .into(),
        ),
    };
    assert!(a != b, "two distinct output files required");
    let mut discrete = BufWriter::new(File::create(a)?);
    let mut inventory = BufWriter::new(File::create(b)?);
    writeln!(discrete, "{HEADER}")?;
    writeln!(inventory, "{HEADER}")?;
    let cases = if matrix {
        matrix_cases()
    } else if friction_lock {
        friction_lock_cases()
    } else {
        CASES.to_vec()
    };
    for case in cases {
        let data = fixture(case);
        run(&mut discrete, &data, case, ASSET, None, false)?;
        run(&mut inventory, &data, case, ASSET, None, true)?;
    }
    if let Some(path) = pb2 {
        // Exported PB2 prototypes on a synthetic plane, supplemental Rust-only traces.
        let mut data = ColliderFile::load(Path::new(path))?;
        let dynamics = data
            .dynamics
            .as_mut()
            .ok_or("PB2 colliders omit dynamics")?;
        let items = [
            (14, 2808038258, 0.7, "actual_pb2_medkit_drop"),
            (11, 2672653014, 0.1, "actual_pb2_card_drop"),
        ];
        dynamics
            .pickups
            .retain(|asset, _| items.iter().any(|(_, id, _, _)| id == asset));
        dynamics
            .variants
            .retain(|item, _| items.iter().any(|(id, _, _, _)| id == item));
        data.prefabs
            .insert("baseline-floor".into(), vec![floor(material(0.6, 0.))]);
        for (item, asset, mass, name) in items {
            let case = Case {
                name,
                mass,
                ..MEDKIT
            };
            run(&mut inventory, &data, case, asset, Some(item), true)?;
        }
    }
    discrete.flush()?;
    inventory.flush()?;
    Ok(())
}
