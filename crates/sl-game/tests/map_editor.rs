//! The built-in map editor against the real toy prefabs: what a schematic puts into the world,
//! its collision, and its removal.

mod scp_fixtures;

use std::sync::Arc;

use mirror_proto::NetworkReader;
use sl_game::admin_toys::{AdminToys, PlacedKind, PlacedToy};
use sl_game::waypoints::Waypoints;
use sl_map_editor::Pose;
use sl_net::world::World;
use sl_net::{MirrorServer, ServerConfig};
use sl_physics::data::ColliderFile;
use sl_physics::{Filter, Layers, PhysicsWorld};

const NO_TURN: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

fn toy(kind: PlacedKind, position: [f32; 3], scale: [f32; 3]) -> PlacedToy {
    PlacedToy {
        kind,
        position,
        rotation: NO_TURN,
        scale,
        smoothing: 60,
        is_static: false,
        room: [0; 3],
        hidden: false,
        parent: 0,
        parent_toy: None,
        local: None,
    }
}

fn cube(flags: u8) -> PlacedKind {
    PlacedKind::Primitive {
        shape: 3,
        color: [2.5, 0.0, 0.5, 1.0],
        flags,
    }
}

#[test]
fn placed_toys_carry_their_state_and_collide() {
    let root = scp_fixtures::root();
    let files = [
        "schema/schema.json",
        "world/identities.json",
        "world/colliders.json",
    ]
    .map(|f| root.join(f));
    if files.iter().any(|f| !f.exists()) {
        return scp_fixtures::missing("extracted schema, identities and colliders are required");
    }
    let schema = Arc::new(sl_proto::Schema::load(&files[0]).unwrap());
    let templates = sl_proto::Templates::load(&schema, &files[1]).unwrap();
    let colliders = Arc::new(ColliderFile::load(&files[2]).unwrap());
    let mut toys = AdminToys::with_schema(schema.clone());
    toys.load(&templates);
    toys.set_colliders(Some(colliders.clone()));
    let layers = Layers {
        names: colliders.layers.clone(),
        collision_matrix: colliders.collision_matrix.clone(),
    };
    let mut physics = PhysicsWorld::new(layers, Vec::new(), Vec::new());
    let mut world = World::new();
    let mut waypoints = Waypoints::default();
    let mut server = MirrorServer::new(ServerConfig::default());

    let light = PlacedKind::Light {
        color: [1.0, 0.5, 0.0, 1.0],
        intensity: 7.0,
        range: 12.0,
        shadow_type: 2,
        shadow_strength: 0.5,
        light_type: 0,
        shape: 0,
        spot_angle: 45.0,
        inner_spot_angle: 10.0,
    };
    let text = PlacedKind::Text {
        format: "Zażółć".into(),
        display_size: [300.0, 20.0],
    };
    let specs = [
        toy(cube(3), [0.0, 0.0, 10.0], [4.0, 4.0, 1.0]),
        toy(cube(2), [0.0, 0.0, 5.0], [4.0, 4.0, 1.0]),
        // Mirrored and flat, as exported quads often are.
        toy(cube(3), [50.0, 0.0, 10.0], [-4.0, 4.0, 0.0]),
        toy(light, [1.0, 2.0, 3.0], [1.0; 3]),
        toy(text, [1.0; 3], [1.0; 3]),
        toy(cube(3), [f32::NAN, 0.0, 0.0], [1.0; 3]),
    ];
    let results = toys.spawn_placed(
        &specs,
        Some(&mut physics),
        &mut world,
        &mut waypoints,
        &mut server,
        0.0,
    );
    let ids: Vec<u32> = results
        .iter()
        .filter_map(|r| r.as_ref().ok().copied())
        .collect();
    assert_eq!(ids.len(), 5);
    assert!(results[5].is_err(), "a broken pose is refused alone");

    let var = |id: u32, script: &str, name: &str| -> Vec<u8> {
        let object = world.get(id).unwrap();
        let template = &templates.prefabs[&object.asset_id];
        let component = template.behaviour_index(script).unwrap();
        let index = template.behaviours[component].sync_var_index(name).unwrap();
        object.components[component]
            .state()
            .sync_vars
            .get(index)
            .to_vec()
    };
    let float = |bytes: Vec<u8>| NetworkReader::new(&bytes).read_f32().unwrap();
    let primitive = "AdminToys.PrimitiveObjectToy";
    assert_eq!(float(var(ids[0], primitive, "MaterialColor")), 2.5, "glow");
    assert_eq!(var(ids[0], primitive, "MovementSmoothing"), [60]);
    assert_eq!(var(ids[1], primitive, "PrimitiveFlags"), [2]);
    assert_eq!(
        float(var(ids[3], "AdminToys.LightSourceToy", "LightRange")),
        12.0
    );
    let format = var(ids[4], "AdminToys.TextToy", "_textFormat");
    assert_eq!(
        NetworkReader::new(&format)
            .read_string()
            .unwrap()
            .as_deref(),
        Some("Zażółć")
    );

    let hit = |physics: &PhysicsWorld, x: f32| {
        physics.raycast(
            [x, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            100.0,
            Filter::solid(u32::MAX),
        )
    };
    let wall = hit(&physics, 0.0).expect("the collidable cube is solid");
    assert_eq!(wall.group, ids[0], "the visible-only cube in front is not");
    assert!((wall.distance - 9.5).abs() < 1e-3);
    assert_eq!(hit(&physics, 50.0).map(|h| h.group), Some(ids[2]));

    toys.destroy_placed(
        &ids,
        Some(&mut physics),
        &mut world,
        &mut waypoints,
        &mut server,
        1.0,
    );
    assert!(ids.iter().all(|&id| world.get(id).is_none()));
    assert!(hit(&physics, 0.0).is_none() && hit(&physics, 50.0).is_none());
}

#[test]
fn a_sheared_toy_has_a_parent_and_collides_in_its_shape() {
    let root = scp_fixtures::root();
    let files = [
        "schema/schema.json",
        "world/identities.json",
        "world/colliders.json",
    ]
    .map(|f| root.join(f));
    if files.iter().any(|f| !f.exists()) {
        return scp_fixtures::missing("extracted schema, identities and colliders are required");
    }
    let schema = Arc::new(sl_proto::Schema::load(&files[0]).unwrap());
    let templates = sl_proto::Templates::load(&schema, &files[1]).unwrap();
    let colliders = Arc::new(ColliderFile::load(&files[2]).unwrap());
    let mut toys = AdminToys::with_schema(schema);
    toys.load(&templates);
    toys.set_colliders(Some(colliders.clone()));
    let layers = Layers {
        names: colliders.layers.clone(),
        collision_matrix: colliders.collision_matrix.clone(),
    };
    let mut physics = PhysicsWorld::new(layers, Vec::new(), Vec::new());
    let mut world = World::new();
    let mut waypoints = Waypoints::default();
    let mut server = MirrorServer::new(ServerConfig::default());

    // A cube turned by 45 degrees and then stretched three times: a rhombus with its corners at
    // x = 2.12 and y = 0.71. With a rotation and scale of its own it would be a square.
    let half = std::f32::consts::FRAC_PI_8;
    let turned = [0.0, 0.0, half.sin(), half.cos()];
    let specs = [
        toy(cube(0), [0.0, 0.0, 10.0], [3.0, 1.0, 1.0]),
        PlacedToy {
            rotation: turned,
            parent_toy: Some(0),
            local: Some(Pose {
                position: [0.0; 3],
                rotation: turned,
                scale: [1.0; 3],
            }),
            ..toy(cube(3), [0.0, 0.0, 10.0], [2.0, 2.0, 1.0])
        },
    ];
    let ids: Vec<u32> = toys
        .spawn_placed(
            &specs,
            Some(&mut physics),
            &mut world,
            &mut waypoints,
            &mut server,
            0.0,
        )
        .into_iter()
        .map(|id| id.unwrap())
        .collect();

    let object = world.get(ids[1]).unwrap();
    let template = &templates.prefabs[&object.asset_id];
    let component = template
        .behaviour_index("AdminToys.PrimitiveObjectToy")
        .unwrap();
    let state = object.components[component].state();
    assert_eq!(state.initial_tail[..4], ids[0].to_le_bytes());
    let index = template.behaviours[component]
        .sync_var_index("Position")
        .unwrap();
    assert_eq!(
        state.sync_vars.get(index),
        [0; 12],
        "its place is a local one"
    );

    let hit = |physics: &PhysicsWorld, x: f32, y: f32| {
        let filter = Filter::solid(u32::MAX);
        let hit = physics.raycast([x, y, 0.0], [0.0, 0.0, 1.0], 100.0, filter);
        hit.map(|h| (h.group, (h.distance * 100.0).round() / 100.0))
    };
    let cube = Some((ids[1], 9.5));
    assert_eq!(hit(&physics, 0.0, 0.0), cube);
    assert_eq!(hit(&physics, 1.9, 0.0), cube, "stretched");
    assert_eq!(hit(&physics, 0.0, 0.9), None, "but not that way");

    // It goes where its parent goes, and changes its shape with it.
    let mut pull = |physics: &mut PhysicsWorld, scale| {
        assert!(toys.set_transform(
            ids[0],
            Some([20.0, 0.0, 10.0]),
            None,
            Some(scale),
            &mut world,
            &mut waypoints,
            Some(physics),
            &mut server,
            1.0,
        ));
    };
    pull(&mut physics, [3.0, 1.0, 1.0]);
    assert_eq!(hit(&physics, 1.9, 0.0), None);
    assert_eq!(hit(&physics, 21.9, 0.0), cube);
    pull(&mut physics, [1.0, 3.0, 1.0]);
    assert_eq!(hit(&physics, 21.9, 0.0), None);
    assert_eq!(hit(&physics, 20.0, 1.9), cube);
}
