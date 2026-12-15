//! Custom-world batch primitives: public spawns (visual-only / combined), private
//! per-recipient spawns (never toys, never physics bodies), and batched private
//! updates — over the real extracted templates (skipped without data).

mod scp_fixtures;

use std::sync::Arc;

use sl_game::admin_toys::{AdminToys, PluginPrimitive};
use sl_game::waypoints::Waypoints;
use sl_net::world::{NetObject, World};
use sl_net::{MirrorServer, ServerConfig};
use sl_physics::{Layers, PhysicsWorld};

fn spec(position: [f32; 3], flags: u8) -> PluginPrimitive {
    PluginPrimitive {
        shape: 3, // Cube
        position,
        rotation: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0, 1.0, 1.0],
        color: [1.0, 0.0, 0.0, 1.0],
        flags,
    }
}

#[test]
fn batch_spawns_public_and_private_primitives() {
    let root = scp_fixtures::root();
    if !root.join("world/identities.json").exists() || !root.join("schema/schema.json").exists() {
        scp_fixtures::missing("required extracted custom world data missing");
        return;
    }
    let schema = Arc::new(sl_proto::Schema::load(&root.join("schema/schema.json")).unwrap());
    let templates =
        sl_proto::Templates::load(&schema, &root.join("world/identities.json")).unwrap();
    let mut toys = AdminToys::with_schema(schema);
    toys.set_camera_map_count(Some(0));
    let (loaded, missing) = toys.load(&templates);
    assert_eq!(loaded, 15, "missing toy prefabs: {missing:?}");

    let mut world = World::new();
    let mut server = MirrorServer::new(ServerConfig::default());
    server.on_connected(1, 0.0);
    world.add_player(&mut server, 1, NetObject::new(0, 1, vec![]), 0.0);
    let mut waypoints = Waypoints::default();
    let mut physics = PhysicsWorld::new(
        Layers {
            names: vec!["Default".to_string()],
            collision_matrix: vec![u32::MAX],
        },
        Vec::new(),
        Vec::new(),
    );

    // The invisible but collidable public toy (flag 1) still has a replicated identity.
    let before = physics.dynamic_rebuild_count();
    let mut invalid = spec([9.0, 9.0, 9.0], 3);
    invalid.shape = 99;
    let ids = toys.spawn_primitives_batch(
        [
            spec([0.0, 0.0, -5.0], 2), // visual-only
            spec([0.0, 0.0, 5.0], 3),  // combined (collidable + visible)
            spec([13.0, 0.0, 5.0], 1),
            invalid,
        ],
        Some(&mut physics),
        &mut world,
        &mut waypoints,
        &mut server,
        0.0,
    );
    assert_eq!(ids.len(), 3, "invalid spec skipped: {ids:?}");
    assert!(ids.iter().all(|id| toys.contains(*id)));

    assert_eq!(physics.dynamic_rebuild_count(), before + 1);
    assert_eq!(
        physics.bodies().iter().map(|b| b.0).collect::<Vec<_>>(),
        ids[1..]
    );
    let stamp = physics.batch_stamp();
    // The combined cube blocks the ray under its own net id; the visual-only one does not.
    let hit = physics
        .raycast([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 10.0, 1u32)
        .expect("combined primitive collides");
    assert_eq!(hit.owner, ids[1]);
    assert!(
        physics
            .raycast([0.0, 0.0, 0.0], [0.0, 0.0, -1.0], 10.0, 1u32)
            .is_none(),
        "visual-only primitive has no body"
    );

    // Private batch: per-recipient visuals — registered only in the world, never toys,
    // and never physics bodies even though a physics world is present.
    let mut bad_scale = spec([7.0, 0.0, 0.0], 2);
    bad_scale.scale = [0.0, 1.0, 1.0];
    let private_ids = toys.spawn_private_primitives_batch(
        [
            spec([7.0, 0.0, 0.0], 2),
            bad_scale,
            spec([8.0, 0.0, 0.0], 2),
        ],
        1,
        Some(&mut physics),
        &mut world,
        &mut waypoints,
        &mut server,
        0.0,
    );
    assert_eq!(
        private_ids.len(),
        2,
        "invalid spec skipped: {private_ids:?}"
    );
    for id in &private_ids {
        assert!(!toys.contains(*id), "private visual {id} is not a toy");
        assert_eq!(world.private_visual_recipient(*id), Some(1));
    }
    assert!(
        physics
            .raycast([7.0, 0.0, -5.0], [0.0, 0.0, 1.0], 10.0, 1u32)
            .is_none(),
        "private visual creates no collider"
    );

    // Batched private updates: one valid move applies, one invalid spec is rejected
    // without disturbing the stored object.
    let moved = toys.update_private_primitives_batch(
        &[
            (private_ids[0], spec([7.0, 3.0, 0.0], 2)),
            (private_ids[1], bad_scale),
        ],
        &mut world,
    );
    assert_eq!(moved, 1);
    assert_eq!(world.get(private_ids[0]).unwrap().position, [7.0, 3.0, 0.0]);
    assert_eq!(world.get(private_ids[1]).unwrap().position, [8.0, 0.0, 0.0]);

    // A late join sees public visuals, never the existing private ones. These are
    // observer sets in an in-memory world, not a claim about packet delivery.
    server.on_connected(2, 1.0);
    world
        .add_player(&mut server, 2, NetObject::new(0, 1, vec![]), 1.0)
        .unwrap();
    for &id in &ids {
        let mut observers = world.get(id).unwrap().observers().collect::<Vec<_>>();
        observers.sort_unstable();
        assert_eq!(observers, [1, 2]);
    }
    for &id in &private_ids {
        assert_eq!(world.get(id).unwrap().observers().collect::<Vec<_>>(), [1]);
    }
    world.on_disconnected(&mut server, 1, 2.0);
    assert!(private_ids.iter().all(|&id| world.get(id).is_none()));
    assert_eq!(physics.batch_stamp(), stamp);
    assert_eq!(physics.dynamic_rebuild_count(), before + 1);
}
