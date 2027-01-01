//! Synthetic Unity differential. No game assets or wire protocol are used.
#![allow(clippy::excessive_precision)] // Values as Unity printed them.
use super::*;
use crate::{Shape, math::Affine};
use std::io::{BufWriter, Write};

const ID: u32 = 1;
const ASSET: u32 = 2;
const PLATFORM: u32 = 3;
const DT: f64 = 2_822_399.0 / 141_120_000.0;
const ROT: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

fn target(tick: u32) -> (Vec3, [f32; 4]) {
    let fraction = |start| (tick.saturating_sub(start) as f32 / 100.0).clamp(0.0, 1.0);
    let half_angle = (90.0 * fraction(250)).to_radians() * 0.5;
    (
        [fraction(150), fraction(350), 0.0],
        [0.0, half_angle.sin(), 0.0, half_angle.cos()],
    )
}

fn cube(center: Vec3, size: Vec3, layer: u8) -> ColliderPlacement {
    ColliderPlacement::new((
        Shape::Box,
        crate::data::box_transform(&Affine::IDENTITY, center, size),
        layer,
        false,
        0,
        0,
    ))
    .with_material(Material {
        friction: 0.5,
        static_friction: Some(0.5),
        restitution: 0.0,
        friction_combine: 0,
        restitution_combine: 0,
    })
}

fn world() -> PhysicsWorld {
    let mut map = PhysicsWorld::new(
        Layers {
            names: vec!["Default".into(), "Pickup".into()],
            collision_matrix: vec![3; 2],
        },
        vec![],
        vec![],
    );
    assert_eq!(
        map.add_body_placements(PLATFORM, vec![cube([0.0, -0.1, 0.0], [4.0, 0.2, 4.0], 0)],),
        1
    );
    let data = DynamicsData {
        gravity: [0.0, -9.8100004196167, 0.0],
        fixed_step: DT,
        pickups: HashMap::new(),
        variants: HashMap::new(),
        contact_settings: Some(ContactSettings {
            bounce_threshold: 2.0,
            contact_offset: 0.01,
            max_depenetration_velocity: 10.0,
            max_angular_speed: 7.0,
            sleep_energy_threshold: 0.005,
            solver_iterations: 6,
            solver_velocity_iterations: 1,
            friction_type: Some(0),
            improved_patch_friction: false,
        }),
    };
    let spec = RigidBodyData {
        mass: 1.0,
        rotation: ROT,
        linear_damping: 0.0,
        angular_damping: 0.0,
        gravity: true,
        kinematic: false,
        constraints: 0,
        center_of_mass: None,
        inertia: None,
    };
    let pickup = cube([0.0; 3], [0.5; 3], 1);
    map.dynamics = Some(Box::new(
        Dynamics::from_map(
            &map,
            &data,
            vec![((ASSET, None), spec, vec![pickup])],
            Vec::new(),
            None,
        )
        .unwrap(),
    ));
    map
}

fn write_row(csv: &mut impl Write, name: &str, tick: u32, sim: &Dynamics) {
    let item = sim.motion(ID).unwrap();
    let platform = sim.chamber_motion(PLATFORM).unwrap();
    let local = pose(platform.position, platform.rotation)
        .inverse_transform_point(r::Vector::from_array(item.position))
        .to_array();
    let near_support =
        local[0].abs() <= 2.25 && local[2].abs() <= 2.25 && (0.18..=0.32).contains(&local[1]);
    let values = item
        .position
        .into_iter()
        .chain(item.velocity)
        .chain(item.rotation)
        .chain(item.angular_velocity);
    write!(csv, "{name},{tick}").unwrap();
    for x in values {
        assert!(x.is_finite(), "{name} tick {tick}");
        write!(csv, ",{x:.9}").unwrap();
    }
    write!(csv, ",{}", item.sleeping).unwrap();
    for x in platform
        .position
        .into_iter()
        .chain(platform.rotation)
        .chain(local)
    {
        assert!(x.is_finite(), "{name} tick {tick}");
        write!(csv, ",{x:.9}").unwrap();
    }
    writeln!(csv, ",{near_support}").unwrap();
}

#[test]
#[ignore = "manual differential: requires output directory"]
fn unity_kinematic_trace() {
    // All behavior below drives existing production paths. Numerical parity is
    // calculated from the two recorded traces; this test asserts only valid output.
    let output = std::env::var_os("SLRUSTED_UNITY_PHYSX_OUT")
        .expect("set SLRUSTED_UNITY_PHYSX_OUT to the isolated benchmark output directory");
    let outfile = std::path::Path::new(&output).join("rust-kinematic.csv");
    let mut csv = BufWriter::new(std::fs::File::create(outfile).unwrap());
    writeln!(
        csv,
        "case,tick,px,py,pz,vx,vy,vz,qx,qy,qz,qw,wx,wy,wz,sleeping,platform_x,platform_y,platform_z,platform_qx,platform_qy,platform_qz,platform_qw,local_x,local_y,local_z,near_support"
    )
    .unwrap();
    for waypoint in [false, true] {
        let name = if waypoint { "waypoint" } else { "generic" };
        let mut map = world();
        let sim = map.dynamics_mut().unwrap();
        if waypoint {
            sim.set_chamber_waypoint(PLATFORM, [0.0, 1.0, 0.0], [5.0, 4.0, 5.0]);
        }
        assert!(sim.spawn_inventory_drop(
            ID,
            ASSET,
            Motion::at([0.7, 0.26, 0.2], ROT),
            Some(1.0),
            None,
        ));
        write_row(&mut csv, name, 0, sim);
        let mut updates = Vec::new();
        for tick in 1..=550 {
            let (position, rotation) = target(tick);
            assert!(map.set_body_pose(PLATFORM, position, rotation));
            let sim = map.dynamics_mut().unwrap();
            sim.advance(DT, &mut updates);
            write_row(&mut csv, name, tick, sim);
        }
    }
    csv.flush().unwrap();
}
