//! Seasonal `FlybyDetectorProjectile`s: the snowball sweeps its flight for the first player
//! hitbox and damages it (never its thrower during `_selfDamageDelay`), and SCP-2536's special
//! coal moves the touched human onto the nearest SCP. Needs the extracted data (skipped
//! otherwise).

use std::path::Path;
use std::sync::Arc;

use mirror_proto::NetworkWriter;
use sl_game::{
    inventory::{Inventories, ItemData, item},
    player::{PlayerConfig, PlayerFactory},
    players::Players,
    roles::role,
    session::{Session, SessionConfig},
    spawnpoints::{HumanRoleData, RoleSpawnpoints},
    waypoints::{RelativePosition, Waypoints},
};
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::{MirrorServer, ServerConfig, world::World};
use sl_physics::{Layers, PhysicsWorld, Shape, math::Affine};

/// `ThrowableNetworkHandler.ThrowableItemRequestMessage` as the client writes it.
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
fn snowball_and_special_coal_sweep_their_flight() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let paths = [
        "schema/schema.json",
        "world/identities.json",
        "world/mapgen.json",
        "world/roles.json",
        "world/items.json",
    ]
    .map(|p| root.join(p));
    if paths.iter().any(|p| !p.exists()) {
        eprintln!("skipped: extracted data missing");
        return;
    }
    let items_json = std::fs::read_to_string(&paths[4]).unwrap();
    let schema = Arc::new(sl_proto::Schema::load(&paths[0]).unwrap());
    let templates = sl_proto::Templates::load(&schema, &paths[1]).unwrap();
    let facility = MapGenerator::new(&MapGenData::load(&paths[2]).unwrap())
        .unwrap()
        .generate(12345);
    let roles: Vec<HumanRoleData> =
        serde_json::from_str(&std::fs::read_to_string(&paths[3]).unwrap()).unwrap();
    let items = ItemData::parse(&items_json).unwrap();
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
    assert!(
        session.set_grenade_templates(&templates) >= 5,
        "the seasonal projectiles must resolve"
    );
    // A Grenade layer that collides with Default: the flight's landing sphere casts hit the
    // floor.
    let layers = Layers {
        names: vec!["Default".into(), "Grenade".into()],
        collision_matrix: vec![3, 3],
    };
    let floor = Affine([
        [100.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, -0.5],
        [0.0, 0.0, 100.0, 0.0],
    ]);
    session.set_physics(
        PhysicsWorld::new(layers, vec![], vec![(Shape::Box, floor, 0, false, 0, 0)]),
        &World::new(),
    );
    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let mut players = Players::new(
        PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap(),
        "salt".into(),
    );
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    for (conn, role, position) in [
        (1, role::CLASS_D, [0.0, 1.0, 0.0]),
        // A scientist straight down the throw's path: the snowball's friendly-fire config
        // allows enemies.
        (2, role::SCIENTIST, [0.0, 1.7, 1.0]),
        // The SCP-2536 destination.
        (3, role::SCP_173, [4.0, 1.0, 6.0]),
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
    let pose = waypoints.relative([0.0, 1.6, 0.0]);
    let send = |session: &mut Session,
                world: &mut World,
                server: &mut MirrorServer,
                conn,
                serial,
                action,
                now| {
        assert!(session.on_throwable(
            conn,
            &request(serial, action, pose),
            &players,
            world,
            server,
            now
        ));
    };
    let give_and_select =
        |session: &mut Session, world: &mut World, server: &mut MirrorServer, item, now| {
            let inv = session.inventories_mut().unwrap();
            inv.give(1, item, 1, &players, world, server, now);
            let serial = inv
                .items(1)
                .into_iter()
                .find(|&(_, t)| t == item)
                .unwrap()
                .0;
            assert!(
                inv.select(1, &serial.to_le_bytes(), &players, world)
                    .is_some()
            );
            serial
        };
    let projectile = |world: &World, prefab| {
        let asset = templates
            .prefabs
            .values()
            .find(|t| t.object == prefab)
            .unwrap()
            .asset_id;
        world
            .objects()
            .find(|(_, o)| o.asset_id == asset)
            .map(|(id, _)| id)
    };

    // A snowball primed for less than four seconds does 15 (30 on a headshot) and never hurts
    // its thrower: `_selfDamageDelay` covers the flight.
    let snowball = give_and_select(&mut session, &mut world, &mut server, item::SNOWBALL, 0.0);
    send(&mut session, &mut world, &mut server, 1, snowball, 0, 0.0);
    send(&mut session, &mut world, &mut server, 1, snowball, 1, 0.5);
    let snowball_id = projectile(&world, "SnowballProjectile").expect("snowball spawned");
    for now in [0.6, 0.7, 0.8, 1.0] {
        session.update(&players, &mut world, &mut server, &[], now);
    }
    let health = session.health(2).unwrap().health;
    assert!(
        health == 70.0 || health == 85.0,
        "snowball dealt an unexpected amount: {health}"
    );
    assert_eq!(
        session.health(1).unwrap().health,
        100.0,
        "the thrower is immune during the self-damage delay"
    );
    // The pickup stays until the destination plus `_destroyTime` (2 s).
    assert!(world.get(snowball_id).is_some());
    session.update(&players, &mut world, &mut server, &[], 3.6);
    assert!(
        world.get(snowball_id).is_none(),
        "the snowball must disappear two seconds after landing"
    );

    // `Scp2536Projectile.ServerProcessHit`: the touched human is moved onto the nearest SCP and
    // turned to zero look angles.
    let coal = give_and_select(
        &mut session,
        &mut world,
        &mut server,
        item::SPECIAL_COAL,
        4.0,
    );
    send(&mut session, &mut world, &mut server, 1, coal, 0, 4.0);
    send(&mut session, &mut world, &mut server, 1, coal, 1, 4.5);
    let coal_id = projectile(&world, "Scp2536Projectile").expect("special coal spawned");
    for now in [4.6, 4.7, 4.8, 5.0] {
        session.update(&players, &mut world, &mut server, &[], now);
    }
    let position = session.role(2).unwrap().position;
    for (axis, expected) in position.iter().zip([4.0, 1.0, 6.0]) {
        assert!(
            (axis - expected).abs() < 0.05,
            "the human was not moved onto the SCP: {position:?}"
        );
    }
    assert_eq!(
        session.health(2).unwrap().health,
        health,
        "the special coal deals no damage"
    );
    assert!(world.get(coal_id).is_some());
}
