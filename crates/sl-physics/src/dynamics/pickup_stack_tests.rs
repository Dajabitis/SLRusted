use std::collections::HashMap;
use std::path::PathBuf;

use crate::{
    Filter, PhysicsWorld,
    data::{ColliderData, ColliderFile, ContactSettings, DynamicsData, ShapeData, WorldBuilder},
};

use super::{Dynamics, Motion, RigidBodyData};

const IDENTITY: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

// Owner-level reproduction uses ordinary inventory drops, not motion overrides.
fn inventory_drop(sim: &mut Dynamics, id: u32, (item, asset, mass): (i32, u32, f32), at: [f32; 3]) {
    assert!(sim.spawn_inventory_drop(
        id,
        asset,
        Motion::at(at, IDENTITY),
        Some(mass),
        Some((item, 0))
    ));
}

fn validate_stack(
    mut map: PhysicsWorld,
    floor: f32,
    [x, z]: [f32; 2],
    lower: (i32, u32, f32),
    upper: (i32, u32, f32),
    pile: bool,
) {
    let sim = map.dynamics_mut().expect("pickup dynamics");
    let step = sim.fixed_step();
    let mut output = Vec::new();
    let count = if pile { 8 } else { 2 };

    if pile {
        for id in 1..=count {
            inventory_drop(
                sim,
                id,
                lower,
                [x + (id % 3) as f32 * 0.008, floor + 0.003, z],
            );
        }
    } else {
        inventory_drop(sim, 1, lower, [x, floor + 0.16, z]);
    }

    for tick in 0..250 {
        if !pile && tick == 80 {
            assert!(
                sim.motion(1).unwrap().sleeping,
                "initial pickup did not settle"
            );
            inventory_drop(sim, 2, upper, [x, floor + 0.25, z]);
        }
        sim.advance(step, &mut output);
        let spawned = if !pile && tick < 80 { 1 } else { count };
        for id in 1..=spawned {
            let motion = sim.motion(id).expect("live pickup");
            assert!(
                motion.position[1] > floor - 0.02,
                "pickup {id} sank below support {floor} on step {tick}: {motion:?}"
            );
        }
    }
    assert!(
        sim.active_body_count() == 0,
        "stack must still sleep together"
    );
}

fn box_collider(layer: u8, center: [f32; 3], size: [f32; 3]) -> ColliderData {
    ColliderData {
        layer,
        trigger: false,
        pit_killer: false,
        matrix: [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.],
        identity: None,
        identity_source: None,
        path: "synthetic box".into(),
        material: Default::default(),
        attachments: Vec::new(),
        wall_panel: None,
        keycard_reader: None,
        animated: None,
        shape: ShapeData::Box { center, size },
    }
}

#[test]
fn inventory_stacks_keep_support_on_thin_and_thick_floors() {
    let medkit_like = (1, 101, 0.7);
    let heavier = (2, 102, 3.9);
    for thickness in [0.02, 1.0] {
        let mut layers = vec![String::new(); 32];
        layers[0] = "Default".into();
        layers[1] = "Pickup".into();
        let mut collision_matrix = vec![0; 32];
        collision_matrix[0] = 3;
        collision_matrix[1] = 3;
        let body = RigidBodyData {
            mass: 1.0,
            rotation: IDENTITY,
            linear_damping: 0.0,
            angular_damping: 0.05,
            gravity: true,
            kinematic: false,
            constraints: 0,
            center_of_mass: None,
            inertia: None,
        };
        let data = ColliderFile {
            layers,
            collision_matrix,
            meshes: Vec::new(),
            terrains: Vec::new(),
            prefabs: HashMap::from([
                (
                    "floor".into(),
                    vec![box_collider(
                        0,
                        [0.0, -thickness / 2.0, 0.0],
                        [8.0, thickness, 8.0],
                    )],
                ),
                (
                    "pickup:101".into(),
                    vec![box_collider(1, [0.0; 3], [0.27, 0.092, 0.2])],
                ),
                (
                    "pickup:102".into(),
                    vec![box_collider(1, [0.0; 3], [0.66, 0.073, 0.13])],
                ),
            ]),
            connector_walls: HashMap::new(),
            clutter_conflicts: Default::default(),
            primitive_meshes: HashMap::new(),
            dynamics: Some(DynamicsData {
                gravity: [0.0, -9.81, 0.0],
                fixed_step: 0.02,
                pickups: HashMap::from([(101, body), (102, body)]),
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
            }),
        };
        let mut builder = WorldBuilder::new(&data);
        assert!(
            builder
                .add_prefab("floor", [0.0; 3], IDENTITY, 1, |_| 0)
                .unwrap()
        );
        let map = builder.build_with_dynamics().unwrap();
        for pile in [false, true] {
            validate_stack(map.clone(), 0.0, [0.0, 0.0], medkit_like, heavier, pile);
        }
    }
}

#[test]
#[ignore = "requires the exact privately exported PB2 colliders.json"]
fn admitted_pb2_914_intake_and_output_keep_stacked_pickups_above_authored_floor() {
    let path = PathBuf::from(
        std::env::var_os("SLRUSTED_PB2_914_COLLIDERS")
            .expect("set SLRUSTED_PB2_914_COLLIDERS to the admitted PB2 colliders.json"),
    );
    let mut data = ColliderFile::load(&path).unwrap();
    let medkit = (14, 2808038258, 0.7);
    let shotgun = (41, 1925130715, 3.9);
    let dynamics = data.dynamics.as_mut().expect("PB2 dynamics");
    dynamics
        .pickups
        .retain(|asset, _| [medkit.1, shotgun.1].contains(asset));
    dynamics
        .variants
        .retain(|item, _| [medkit.0, shotgun.0].contains(item));
    let mut builder = WorldBuilder::new(&data);
    assert!(
        builder
            .add_prefab(
                "room:sharedassets2.assets:390986",
                [0.0; 3],
                IDENTITY,
                1,
                |_| 0
            )
            .unwrap()
    );
    let map = builder.build_with_dynamics().unwrap();
    let filter = Filter::solid(data.collision_matrix[9]);
    // Controller's room-local intake/output transforms, from the admitted PB2 identities.
    for [x, z] in [[-5.3414755, 4.771852], [5.4393196, 4.7668285]] {
        let support = map
            .raycast([x, -3.6241417, z], [0.0, -1.0, 0.0], 3.0, filter)
            .expect("authored 914 chamber floor");
        assert!(support.owner == 1 && support.layer == 0 && support.normal[1] > 0.99);
        assert!((support.point[1] - -5.190791).abs() < 0.002, "{support:?}");
        for pile in [false, true] {
            validate_stack(map.clone(), support.point[1], [x, z], medkit, shotgun, pile);
        }
    }
}
