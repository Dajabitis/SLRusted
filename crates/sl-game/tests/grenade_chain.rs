//! Grenade chain reactions: a `TimedGrenadePickup` inside a blast (`ExplosionGrenade`'s
//! `IExplosionTrigger` sweep) turns into its activated projectile with the explosion's
//! attacker and explodes on its own fuse.

use std::{path::Path, sync::Arc};

use mirror_proto::NetworkWriter;
use sl_game::inventory::{Inventories, ItemData, item};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::role;
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::waypoints::{RelativePosition, Waypoints};
use sl_mapgen::pickups::{PickupSource, SpawnedPickup};
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::world::World;
use sl_net::{MirrorServer, ServerConfig};
use sl_physics::{Layers, PhysicsWorld, Shape, math::Affine};

fn request(serial: u16, action: u8, pose: RelativePosition) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    w.write_u16(serial).write_u8(action);
    if matches!(action, 1 | 2) {
        w.write_bytes(&[0, 0, 0, 127]);
        pose.write(&mut w);
        for _ in 0..3 {
            w.write_f32(0.0);
        }
    }
    w.into_bytes()
}

#[test]
fn a_dropped_grenade_explodes_after_a_nearby_blast() {
    run_grenade_chain(false);
}

#[test]
fn a_chained_grenade_inherits_the_pickups_blast_motion() {
    run_grenade_chain(true);
}

fn run_grenade_chain(rapier: bool) {
    let root = std::env::var_os("SLRUSTED_TEST_DATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"));
    let paths = [
        "schema/schema.json",
        "world/identities.json",
        "world/mapgen.json",
        "world/roles.json",
        "world/items.json",
    ]
    .map(|p| root.join(p));
    if paths.iter().any(|p| !p.exists()) {
        assert_ne!(
            std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
            Ok("1"),
            "missing extracted grenade data"
        );
        eprintln!("skipped: extracted data missing");
        return;
    }
    let schema = Arc::new(sl_proto::Schema::load(&paths[0]).unwrap());
    let templates = sl_proto::Templates::load(&schema, &paths[1]).unwrap();
    let facility = MapGenerator::new(&MapGenData::load(&paths[2]).unwrap())
        .unwrap()
        .generate(12345);
    let roles: Vec<HumanRoleData> =
        serde_json::from_str(&std::fs::read_to_string(&paths[3]).unwrap()).unwrap();
    let items = ItemData::parse(&std::fs::read_to_string(&paths[4]).unwrap()).unwrap();
    let db = sl_world::ItemDatabase::load(&paths[4], &paths[0]).unwrap();
    let mut rng = rand::thread_rng();
    let waypoints = Waypoints::from_net_ids(vec![(100, [0.0; 3])]);
    let mut session = Session::new(
        SessionConfig::default(),
        schema.clone(),
        RoleSpawnpoints::new(&roles, &facility, &mut rng),
        waypoints.clone(),
        None,
        20,
    );
    session.set_inventories(Inventories::new(items));
    assert!(session.set_grenade_templates(&templates) >= 2);
    for (&id, item) in &db.available(0) {
        if let Some(template) = item
            .pickup
            .as_ref()
            .and_then(|p| p.asset_id)
            .and_then(|id| templates.prefabs.get(&id))
        {
            session.add_pickup_template(id, template.clone(), Some(item.weight.kg()));
        }
    }
    let layers = Layers {
        names: vec!["Default".into(), "Grenade".into()],
        collision_matrix: vec![3, 3],
    };
    let floor = Affine([
        [100.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, -0.5],
        [0.0, 0.0, 100.0, 0.0],
    ]);
    if rapier {
        use sl_physics::data::{ColliderFile, WorldBuilder};
        let path = root.join("world/colliders.json");
        if !path.exists() {
            assert_ne!(
                std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
                Ok("1"),
                "missing extracted collider data"
            );
            eprintln!("skipped: extracted collider data missing");
            return;
        }
        let mut data = ColliderFile::load(&path).unwrap();
        assert!(data.dynamics.is_some(), "regenerate colliders.json");
        let layer = data
            .layers
            .iter()
            .position(|name| name == "Default")
            .unwrap();
        let floor = serde_json::from_value(serde_json::json!({
            "layer": layer, "matrix": floor.0.as_flattened(), "shape": "box",
            "center": [0,0,0], "size": [1,1,1], "identity": null, "path": "fixture"
        }))
        .unwrap();
        data.prefabs
            .insert("test:grenade-chain".into(), vec![floor]);
        let mut builder = WorldBuilder::new(&data);
        assert!(
            builder
                .add_prefab(
                    "test:grenade-chain",
                    [0.0; 3],
                    [0.0, 0.0, 0.0, 1.0],
                    0,
                    |_| 0
                )
                .unwrap()
        );
        session.set_physics(builder.build_with_dynamics().unwrap(), &World::new());
    } else {
        session.set_physics(
            PhysicsWorld::new(layers, vec![], vec![(Shape::Box, floor, 0, false, 0, 0)]),
            &World::new(),
        );
    }
    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let mut players = Players::new(
        PlayerFactory::new(schema, &templates, PlayerConfig::default(), 0).unwrap(),
        "salt".into(),
    );
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    for (conn, role, position) in [
        (1, role::CLASS_D, [0.0, 1.0, 0.0]),
        // Far from the first blast: only the chained grenade can hurt it.
        (2, role::SCIENTIST, [0.0, 1.0, 60.0]),
    ] {
        server.on_connected(conn, 0.0);
        world.on_ready(&mut server, conn, 0.0);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap()
            .unwrap();
        session.on_player_added(conn);
        session.set_role(conn, role, &players, &mut world, &mut server, 0.0, &mut rng);
        assert!(session.teleport(conn, position, &mut server, 0.0));
    }
    let projectile_asset = templates
        .prefabs
        .values()
        .find(|t| t.object == "HegProjectile")
        .unwrap()
        .asset_id;
    let projectiles = |world: &World| -> Vec<u32> {
        world
            .objects()
            .filter(|(_, o)| o.asset_id == projectile_asset)
            .map(|(id, _)| id)
            .collect()
    };
    let pose = waypoints.relative([0.0, 1.6, 0.0]);
    let inv = session.inventories_mut().unwrap();
    inv.give(
        1,
        item::GRENADE_HE,
        1,
        &players,
        &mut world,
        &mut server,
        0.1,
    );
    let serial = inv
        .items(1)
        .into_iter()
        .find(|&(_, t)| t == item::GRENADE_HE)
        .unwrap()
        .0;
    assert!(
        inv.select(1, &serial.to_le_bytes(), &players, &mut world)
            .is_some()
    );
    assert!(session.on_throwable(
        1,
        &request(serial, 0, pose),
        &players,
        &mut world,
        &mut server,
        0.2
    ));
    assert!(session.on_throwable(
        1,
        &request(serial, 1, pose),
        &players,
        &mut world,
        &mut server,
        1.6
    ));
    let mut last = 1.6;
    let mut advance =
        |session: &mut Session, world: &mut World, server: &mut MirrorServer, now: f64| {
            while last + 0.02 < now {
                last += 0.02;
                session.update(&players, world, server, &[], last);
            }
            session.update(&players, world, server, &[], now);
            last = now;
        };
    eprintln!(
        "current={:?} objects={} configs_ok={}",
        session.inventories().unwrap().current(1),
        world.objects().count(),
        projectiles(&world).len()
    );
    advance(&mut session, &mut world, &mut server, 0.6);
    let first = projectiles(&world);
    eprintln!(
        "after update objects={} first={:?}",
        world.objects().count(),
        first
    );
    assert_eq!(first.len(), 1, "the thrown HE is live");
    // The fuse is 3.5 s: it detonates at 5.1. Drop a second HE next to where it comes to rest.
    advance(&mut session, &mut world, &mut server, 5.05);
    let landing = world.get(first[0]).unwrap().position;
    let dropped = session
        .place_pickup(
            &SpawnedPickup {
                item_type: item::GRENADE_HE,
                position: [landing[0] + 1.0, 0.2, landing[2]],
                rotation: [0.0, 0.0, 0.0, 1.0],
                weight: Some(0.5),
                locked: false,
                source: PickupSource::Spawnpoint("test".into()),
                deferred: None,
            },
            &mut world,
            &mut server,
            5.05,
        )
        .unwrap();
    // Past 40 % of the 9 m radius (`OnExplosionDetected`): this one stays a pickup.
    let far = session
        .place_pickup(
            &SpawnedPickup {
                item_type: item::GRENADE_HE,
                position: [landing[0] + 6.0, 0.2, landing[2]],
                rotation: [0.0, 0.0, 0.0, 1.0],
                weight: Some(0.5),
                locked: false,
                source: PickupSource::Spawnpoint("test".into()),
                deferred: None,
            },
            &mut world,
            &mut server,
            5.05,
        )
        .unwrap();
    // Ensure the nearby pickup has a dynamic body before the triggering blast.
    advance(&mut session, &mut world, &mut server, 5.075);
    let pickup_motion = rapier.then(|| {
        session
            .physics()
            .unwrap()
            .dynamics()
            .unwrap()
            .motion(dropped)
            .expect("pickup body before blast")
    });
    advance(&mut session, &mut world, &mut server, 5.2);
    assert!(world.get(first[0]).is_none(), "the thrown HE exploded");
    assert!(
        world.get(dropped).is_none(),
        "`TimedGrenadePickup` is destroyed by the replacement"
    );
    assert!(world.get(far).is_some(), "the far pickup is not triggered");
    let chained = projectiles(&world);
    assert_eq!(chained.len(), 1, "the dropped HE became a live projectile");
    if let Some(before) = pickup_motion {
        let dynamics = session.physics().unwrap().dynamics().unwrap();
        assert!(dynamics.motion(dropped).is_none(), "replaced body retired");
        let launched = dynamics.motion(chained[0]).expect("activated dynamic body");
        assert!(
            launched.velocity[0] > before.velocity[0] + 0.1,
            "the blast's outward movement survives the handoff: {before:?} -> {launched:?}"
        );
    }
    let chained_position = world.get(chained[0]).unwrap().position;
    // Its own 3.5 s fuse has not run out yet.
    advance(&mut session, &mut world, &mut server, 6.5);
    assert!(world.get(chained[0]).is_some());
    if rapier {
        let moved = world.get(chained[0]).unwrap().position;
        assert!(
            moved[0] > chained_position[0] + 0.1,
            "the activated grenade moves: {chained_position:?} -> {moved:?}"
        );
    }
    // The activated projectile must remain live until just before its own fuse expires.
    advance(&mut session, &mut world, &mut server, 8.55);
    assert!(
        world.get(chained[0]).is_some(),
        "the chained fuse is still live"
    );
    // Keep the original stationary-chain damage scenario independent from the Rapier
    // handoff scenario: the latter carries the grenade away, rather than expecting a
    // victim at floor height near an earlier sample of a moving projectile.
    if !rapier {
        let chained_position = world.get(chained[0]).unwrap().position;
        assert!(session.teleport(
            2,
            [chained_position[0], 1.0, chained_position[2] + 1.0],
            &mut server,
            8.55
        ));
    }
    advance(&mut session, &mut world, &mut server, 8.8);
    assert!(world.get(chained[0]).is_none(), "the chained HE exploded");
    if !rapier {
        assert!(
            session.health(2).is_none_or(|h| h.health < 100.0),
            "the chained blast damaged the scientist"
        );
    }
}
