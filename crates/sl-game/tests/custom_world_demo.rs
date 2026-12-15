//! Minimal custom-world acceptance at harness level (no original client): a session
//! built on an empty facility (disabled generation, seed -1) with operator spawnpoints,
//! a physics-only floor and pillar, a combined wall primitive, a visual-only primitive, a
//! private visual, and a fog zone — plus an SDK plugin whose spawns are tracked and
//! destroyed on unload. Graphic rendering on the stock client is NOT proven here;
//! that is the manual client QA in CLIENT_QA_REQUIRED.md. Needs extracted data.

mod scp_fixtures;

use std::sync::Arc;

use sl_game::admin_toys::{PhysicsColliderEdit as Edit, PluginPrimitive};
use sl_game::environment::{ZoneBounds, fog_type};
use sl_game::inventory::{Inventories, ItemData};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::role;
use sl_game::session::{Session, SessionConfig};
use sl_game::slforge_sdk::*;
use sl_game::spawnpoints::{CustomSpawnpoints, HumanRoleData, RoleSpawnpoints};
use sl_game::waypoints::Waypoints;
use sl_net::world::World;
use sl_net::{MirrorServer, ServerConfig};
use sl_physics::data::ColliderFile;
use sl_physics::math::Affine;
use sl_physics::{ColliderPlacement, Layers, PhysicsWorld, Shape};

fn primitive(position: [f32; 3], scale: [f32; 3], flags: u8) -> PluginPrimitive {
    PluginPrimitive {
        shape: 3, // Cube
        position,
        rotation: [0.0, 0.0, 0.0, 1.0],
        scale,
        color: [0.8, 0.8, 0.8, 1.0],
        flags,
    }
}

fn box_placement() -> Vec<ColliderPlacement> {
    vec![ColliderPlacement::new((
        Shape::Box,
        Affine::IDENTITY,
        0,
        false,
        0,
        0,
    ))]
}

/// Demo plugin: builds two objects in `on_ready`; both must vanish on unload.
struct DemoPlugin;

impl Plugin for DemoPlugin {
    const ID: &'static str = "custom-world-demo";

    fn register(&self, _cx: &mut Registration<'_>) -> Result {
        Ok(())
    }

    fn on_ready(&self, game: &mut Game<'_>) -> Result {
        game.spawn_physics_box(PhysicsBoxSpec {
            position: [5.0, 1.0, 0.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            size: [1.0, 2.0, 1.0],
            layer: 0,
            trigger: false,
        })?;
        game.create_zone(
            ZoneBounds::Sphere {
                center: [10.0, 0.0, 0.0],
                radius: 2.0,
            },
            None,
        )?;
        Ok(())
    }
}

#[test]
fn custom_world_demo_map() {
    let root = scp_fixtures::root();
    let needed = [
        "schema/schema.json",
        "world/identities.json",
        "world/roles.json",
        "world/items.json",
        "world/colliders.json",
    ];
    if needed.iter().any(|p| !root.join(p).exists()) {
        scp_fixtures::missing("required extracted custom world data missing");
        return;
    }
    let schema = Arc::new(sl_proto::Schema::load(&root.join("schema/schema.json")).unwrap());
    let templates =
        sl_proto::Templates::load(&schema, &root.join("world/identities.json")).unwrap();
    let roles: Vec<HumanRoleData> =
        serde_json::from_str(&std::fs::read_to_string(root.join("world/roles.json")).unwrap())
            .unwrap();
    let item_data =
        ItemData::parse(&std::fs::read_to_string(root.join("world/items.json")).unwrap()).unwrap();
    let colliders = ColliderFile::load(&root.join("world/colliders.json")).unwrap();

    // Disabled generation: an empty facility, spawnpoints from the operator file.
    let facility = sl_mapgen::Facility {
        seed: -1,
        ..Default::default()
    };
    let mut rng = rand::thread_rng();
    let spawnpoints = RoleSpawnpoints::new(&roles, &facility, &mut rng).with_custom_spawnpoints(
        CustomSpawnpoints::parse(r#"{"fallback": {"position": [0.0, 1.0, 0.0], "yaw": 0.0}}"#)
            .unwrap(),
    );

    let mut world = World::new();
    let mut server = MirrorServer::new(ServerConfig::default());
    let mut session = Session::new(
        SessionConfig::default(),
        schema.clone(),
        spawnpoints,
        Waypoints::default(),
        None,
        20,
    );
    session.set_inventories(Inventories::new(item_data));
    session.set_grenade_templates(&templates);
    let (toys_loaded, missing) = session.set_admin_toy_templates(&templates, Some(0));
    assert!(toys_loaded > 0, "toy prefabs missing: {missing:?}");
    session.set_physics(
        PhysicsWorld::new(
            Layers {
                names: colliders.layers.clone(),
                collision_matrix: colliders.collision_matrix.clone(),
            },
            Vec::new(),
            Vec::new(),
        ),
        &world,
    );

    let mut players = Players::new(
        PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap(),
        "salt".into(),
    );
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    server.on_connected(1, 0.0);
    players
        .on_add_player(&mut world, &mut server, 1, 0.0)
        .unwrap()
        .unwrap();
    session.on_player_added(1);
    session.force_start(&mut world, 0.0);
    let mut now = 1.0;
    session.set_role(
        1,
        role::CLASS_D,
        &players,
        &mut world,
        &mut server,
        now,
        &mut rng,
    );
    session.update(
        &players,
        &mut world,
        &mut server,
        &[(1, "unit".into())],
        now,
    );

    // The player stands on the custom fallback spawnpoint, not at the origin default.
    let role_state = session.role(1).expect("player has a role");
    assert_eq!(role_state.position, [0.0, 1.0, 0.0], "custom spawnpoint");

    // --- Build the demo map through the session APIs a plugin would use. ---
    let floor = session
        .spawn_physics_collider(
            box_placement(),
            [0.0, -0.5, 0.0],
            [0.0, 0.0, 0.0, 1.0],
            Some([20.0, 1.0, 20.0]),
        )
        .expect("physics-only floor");
    let pillar = session
        .spawn_physics_collider(
            box_placement(),
            [3.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
            Some([1.0, 2.0, 1.0]),
        )
        .expect("physics-only pillar");
    let wall = session
        .plugin_spawn_primitive(
            primitive([0.0, 1.5, 5.0], [4.0, 3.0, 0.2], 3),
            None,
            &mut world,
            &mut server,
            now,
        )
        .expect("combined wall");
    let decor = session
        .plugin_spawn_primitive(
            primitive([-3.0, 1.0, 0.0], [1.0, 1.0, 1.0], 2),
            None,
            &mut world,
            &mut server,
            now,
        )
        .expect("visual-only decor");
    let private = session
        .plugin_spawn_primitive(
            primitive([0.0, 2.0, -3.0], [1.0, 1.0, 1.0], 2),
            Some(1),
            &mut world,
            &mut server,
            now,
        )
        .expect("private visual");
    let zone = session
        .create_zone(
            ZoneBounds::Sphere {
                center: [0.0, 1.0, 0.0],
                radius: 5.0,
            },
            Some(fog_type::CHRISTMAS_OUTSIDE),
        )
        .expect("fog zone");
    now += 0.1;
    session.update(
        &players,
        &mut world,
        &mut server,
        &[(1, "unit".into())],
        now,
    );

    let physics = session.physics().expect("physics installed");
    // Floor blocks downward, wall blocks forward, pillar blocks sideways.
    let down = physics
        .raycast([0.0, 5.0, 0.0], [0.0, -1.0, 0.0], 10.0, 1u32)
        .expect("floor hit");
    assert_eq!(down.owner, floor.id());
    assert!(
        (down.distance - 5.0).abs() < 1e-3,
        "floor distance {}",
        down.distance
    );
    let forward = physics
        .raycast([0.0, 1.5, 0.0], [0.0, 0.0, 1.0], 10.0, 1u32)
        .expect("wall hit");
    assert_eq!(forward.owner, wall);
    let side = physics
        .raycast([3.0, 1.0, -5.0], [0.0, 0.0, 1.0], 10.0, 1u32)
        .expect("pillar hit");
    assert_eq!(side.owner, pillar.id());
    // Visual-only decor exists in the world but has no collider; the private visual
    // is scoped to its recipient and is not an admin toy.
    assert!(world.get(decor).is_some());
    assert!(
        physics
            .raycast([-3.0, 1.0, -5.0], [0.0, 0.0, 1.0], 10.0, 1u32)
            .is_none()
    );
    assert_eq!(world.private_visual_recipient(private), Some(1));
    assert!(!session.admin_toy_handles(private));
    assert!(
        physics
            .raycast([0.0, 2.0, -6.0], [0.0, 0.0, 1.0], 4.0, 1u32)
            .is_none()
    );

    // Inside the zone the player carries its fog (ChristmasOutside + 1).
    assert_eq!(session.zone_at([0.0, 1.0, 0.0]), Some(zone));
    assert_eq!(
        session.player_fog_intensity(1),
        fog_type::CHRISTMAS_OUTSIDE + 1
    );

    // --- SDK plugin lifecycle: tracked spawns die on unload. ---
    let colliders_before = session.physics_collider_count();
    let zones_before = session.zone_count();
    let mut plugins = Plugins::default();
    {
        let mut game = Game::new(&mut session, &players, &mut world, &mut server, now);
        plugins
            .load(&mut game, DemoPlugin)
            .expect("demo plugin loads");
    }
    assert_eq!(session.physics_collider_count(), colliders_before + 1);
    assert_eq!(session.zone_count(), zones_before + 1);
    {
        let mut game = Game::new(&mut session, &players, &mut world, &mut server, now);
        plugins
            .unload::<DemoPlugin>(&mut game)
            .expect("demo plugin unloads");
    }
    assert_eq!(session.physics_collider_count(), colliders_before);
    assert_eq!(session.zone_count(), zones_before);

    // The backend edits physics only, not the replicated object registry.
    let net_objects = world.objects().count();
    let before = session.physics().unwrap().dynamic_rebuild_count();
    let ids = session
        .apply_physics_batch(
            (0..3)
                .map(|i| Edit::Spawn {
                    placements: box_placement(),
                    position: [20.0 + i as f32, 0.0, 0.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    scale: None,
                })
                .collect(),
        )
        .unwrap();
    assert_eq!(ids.len(), 3);
    assert_eq!(
        session.physics().unwrap().dynamic_rebuild_count(),
        before + 1
    );
    assert_eq!(world.objects().count(), net_objects);
    session
        .apply_physics_batch(ids.into_iter().map(Edit::Destroy).collect())
        .unwrap();
    assert_eq!(
        session.physics().unwrap().dynamic_rebuild_count(),
        before + 2
    );
    assert_eq!(session.physics_collider_count(), colliders_before);
    assert_eq!(world.objects().count(), net_objects);

    // A valid but different player cannot write another player's private visual.
    server.on_connected(2, now);
    players
        .on_add_player(&mut world, &mut server, 2, now)
        .unwrap()
        .unwrap();
    session.on_player_added(2);
    // SyncVars equality includes both encoded field bytes and dirty bits used on the next send.
    let replicated = |world: &World| {
        world
            .get(private)
            .unwrap()
            .components
            .iter()
            .map(|component| component.state().sync_vars.clone())
            .collect::<Vec<_>>()
    };
    let original = replicated(&world);
    let initial = world.get(private).unwrap().position;
    let moved = primitive([7.0, 2.0, -3.0], [1.0; 3], 2);
    let owner = {
        let mut game = Game::new(&mut session, &players, &mut world, &mut server, now);
        let other = game.player(players.get(2).unwrap().player_id).unwrap();
        assert_eq!(
            game.update_private_primitive(private, moved, other),
            Err(Error::Rejected)
        );
        game.player(players.get(1).unwrap().player_id).unwrap()
    };
    assert_eq!(world.get(private).unwrap().position, initial);
    assert_eq!(replicated(&world), original);
    Game::new(&mut session, &players, &mut world, &mut server, now)
        .update_private_primitive(private, moved, owner)
        .unwrap();
    assert_eq!(world.get(private).unwrap().position, moved.position);
    assert_ne!(replicated(&world), original);

    // Connection id reuse cannot transfer authority to an old SDK Player or resurrect an id.
    scp_fixtures::reconnect(
        &mut session,
        &mut players,
        &mut world,
        &mut server,
        now + 1.0,
    );
    assert!(world.get(private).is_none());
    let fresh = {
        let mut game = Game::new(&mut session, &players, &mut world, &mut server, now + 1.0);
        let live = game.player(players.get(1).unwrap().player_id).unwrap();
        let fresh = game
            .spawn_private_primitive(primitive(initial, [1.0; 3], 2), live)
            .unwrap();
        assert_ne!(fresh, private);
        assert_eq!(
            game.update_private_primitive(fresh, moved, owner),
            Err(Error::Stale)
        );
        assert_eq!(
            game.update_private_primitive(private, moved, live),
            Err(Error::Rejected)
        );
        fresh
    };
    assert_eq!(world.get(fresh).unwrap().position, initial);

    // Session-local numeric ids restart. An old collider handle must never destroy the
    // freshly created first collider from another Session, even through the raw backend.
    let mut next = Session::new(
        SessionConfig::default(),
        schema,
        RoleSpawnpoints::new(&roles, &facility, &mut rng),
        Waypoints::default(),
        None,
        20,
    );
    let first = Edit::Spawn {
        placements: box_placement(),
        position: [0.0; 3],
        rotation: [0.0, 0.0, 0.0, 1.0],
        scale: None,
    };
    use sl_game::admin_toys::PhysicsBatchError;
    assert_eq!(
        next.apply_physics_batch(vec![first.clone()]),
        Err(PhysicsBatchError::WorldUnavailable)
    );
    next.set_physics(
        PhysicsWorld::new(
            Layers {
                names: vec!["Default".into()],
                collision_matrix: vec![1],
            },
            Vec::new(),
            Vec::new(),
        ),
        &World::new(),
    );
    let current = next.apply_physics_batch(vec![first]).unwrap()[0];
    assert_eq!(current.id(), floor.id());
    assert_ne!(current, floor);
    let stamp = next.physics().unwrap().batch_stamp();
    assert_eq!(
        next.apply_physics_batch(vec![Edit::Destroy(floor)]),
        Err(PhysicsBatchError::InactiveHandle)
    );
    assert!(!next.destroy_physics_collider(floor));
    assert_eq!(next.physics().unwrap().batch_stamp(), stamp);
    assert!(next.has_physics_collider(current));
    next.apply_physics_batch(vec![Edit::Destroy(current)])
        .unwrap();
    assert_eq!(next.physics_collider_count(), 0);
}
