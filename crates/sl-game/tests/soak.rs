//! Soak / memory-stability tests: repeated join/leave, role changes, inventory grants, pickup
//! spawn/despawn and round rebuilds must not grow the server's key containers without bound.
//!
//! These assert on active object counts and container sizes across cycles, not on resident
//! memory (an allocator that keeps pages is not a leak). Needs the extracted data; skipped
//! otherwise. Each scenario has a fixed cycle budget so it always terminates.

// Strict fixture mode (REV-0601): a missing fixture must fail instead of
// reporting a silent PASS; the default developer run still records the skip.
macro_rules! strict_fixture_missing {
    () => {{
        assert_ne!(
            std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
            Ok("1"),
            "missing fixture under SLRUSTED_STRICT_FIXTURES=1"
        );
        eprintln!("skipped: missing fixture");
    }};
}
use std::path::Path;
use std::sync::Arc;

use rand::{SeedableRng, rngs::StdRng};
use sl_game::inventory::{Inventories, ItemData};
use sl_game::map::map_objects;
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::role;
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::waypoints::Waypoints;
use sl_mapgen::pickups::{PickupSource, SpawnedPickup};
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer, ServerConfig};

struct Fixture {
    schema: Arc<sl_proto::Schema>,
    templates: sl_proto::Templates,
    facility: sl_mapgen::Facility,
    roles: Vec<HumanRoleData>,
    items_json: String,
}

fn fixture() -> Option<Fixture> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let paths = [
        root.join("schema/schema.json"),
        root.join("world/identities.json"),
        root.join("world/mapgen.json"),
        root.join("world/roles.json"),
        root.join("world/items.json"),
    ];
    if paths.iter().any(|p| !p.exists()) {
        eprintln!("skipped: extracted data missing");
        return None;
    }
    let schema = Arc::new(sl_proto::Schema::load(&paths[0]).unwrap());
    let templates = sl_proto::Templates::load(&schema, &paths[1]).unwrap();
    let facility = MapGenerator::new(&MapGenData::load(&paths[2]).unwrap())
        .unwrap()
        .generate(12345);
    let roles = serde_json::from_str(&std::fs::read_to_string(&paths[3]).unwrap()).unwrap();
    let items_json = std::fs::read_to_string(&paths[4]).unwrap();
    Some(Fixture {
        schema,
        templates,
        facility,
        roles,
        items_json,
    })
}

/// A fresh round with the map objects spawned and a host, ready for players.
fn round(f: &Fixture) -> (World, MirrorServer, Session, Players) {
    let mut rng = StdRng::seed_from_u64(7);
    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let (map, _) = map_objects(&f.facility, &f.templates);
    let mut anchors = Vec::new();
    for o in map {
        let net_id = world.spawn(&mut server, o.object, None, 0.0);
        if o.template.net_id_waypoint {
            anchors.push((net_id, o.world_position));
        }
    }
    let mut session = Session::new(
        SessionConfig::default(),
        f.schema.clone(),
        RoleSpawnpoints::new(&f.roles, &f.facility, &mut rng),
        Waypoints::from_net_ids(anchors),
        None,
        64,
    );
    session.set_inventories(Inventories::new(ItemData::parse(&f.items_json).unwrap()));
    let db = sl_world::ItemDatabase::load(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/world/items.json"),
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/schema/schema.json"),
    )
    .unwrap();
    for (&item_type, item) in &db.available(0) {
        if let Some(t) = item
            .pickup
            .as_ref()
            .and_then(|p| p.asset_id)
            .and_then(|a| f.templates.prefabs.get(&a))
        {
            session.add_pickup_template(item_type, t.clone(), Some(item.weight.kg()));
        }
    }
    let mut players = Players::new(
        PlayerFactory::new(f.schema.clone(), &f.templates, PlayerConfig::default(), 0).unwrap(),
        "soak".into(),
    );
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    (world, server, session, players)
}

fn add_player(
    f: &Fixture,
    world: &mut World,
    server: &mut MirrorServer,
    session: &mut Session,
    players: &mut Players,
    conn: ConnectionId,
    now: f64,
) {
    server.on_connected(conn, now);
    players
        .on_add_player(world, server, conn, now)
        .unwrap()
        .unwrap();
    session.on_player_added(conn);
    let ready = vec![(conn, format!("ID_Offline_{conn}"))];
    session.update(players, world, server, &ready, now);
    let _ = f;
}

fn remove_player(
    world: &mut World,
    server: &mut MirrorServer,
    session: &mut Session,
    players: &mut Players,
    conn: ConnectionId,
    now: f64,
) {
    let net_id = players.get(conn).map(|h| h.net_id);
    session.on_disconnected(conn, net_id);
    players.on_disconnected(world, server, conn, now);
    server.on_disconnected(conn);
}

/// 100 join/leave cycles on one connection id: the world and session return to the same
/// object count each cycle (no per-player residue).
#[test]
fn repeated_join_leave_does_not_grow_containers() {
    let Some(f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    let (mut world, mut server, mut session, mut players) = round(&f);
    let baseline = world.objects().count();
    let mut now = 1.0;
    for cycle in 0..100 {
        now += 1.0;
        add_player(
            &f,
            &mut world,
            &mut server,
            &mut session,
            &mut players,
            1,
            now,
        );
        now += 1.0;
        remove_player(&mut world, &mut server, &mut session, &mut players, 1, now);
        // Drain whatever the disconnect queued.
        server.flush(now);
        while server.poll_transmit().is_some() {}
        if cycle % 25 == 24 {
            assert_eq!(
                world.objects().count(),
                baseline,
                "cycle {cycle}: net objects leaked"
            );
        }
    }
    assert_eq!(world.objects().count(), baseline);
}

/// 100 role changes on one player: the session's per-player maps stay bounded (one entry per
/// live player, not one per change).
#[test]
fn repeated_role_changes_do_not_grow_containers() {
    let Some(f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    let (mut world, mut server, mut session, mut players) = round(&f);
    let mut rng = StdRng::seed_from_u64(3);
    add_player(
        &f,
        &mut world,
        &mut server,
        &mut session,
        &mut players,
        1,
        1.0,
    );
    let roles = [
        role::CLASS_D,
        role::SCIENTIST,
        role::FACILITY_GUARD,
        role::NTF_PRIVATE,
        role::CHAOS_CONSCRIPT,
        role::SPECTATOR,
    ];
    let mut now = 2.0;
    for i in 0..100 {
        now += 0.1;
        session.set_role(
            1,
            roles[i % roles.len()],
            &players,
            &mut world,
            &mut server,
            now,
            &mut rng,
        );
        let items = session.inventories().unwrap().items(1);
        let serials: std::collections::HashSet<_> =
            items.iter().map(|(serial, _)| serial).collect();
        assert_eq!(
            serials.len(),
            items.len(),
            "duplicate item serial in role cycle {i}"
        );
        server.flush(now);
        while server.poll_transmit().is_some() {}
    }
    // One player: the world holds the map + host + one player object, no accumulation.
    let count = world.objects().count();
    for i in 0..10 {
        now += 0.1;
        session.set_role(
            1,
            roles[i % roles.len()],
            &players,
            &mut world,
            &mut server,
            now,
            &mut rng,
        );
        server.flush(now);
        while server.poll_transmit().is_some() {}
    }
    assert_eq!(
        world.objects().count(),
        count,
        "role changes leaked objects"
    );
}

/// Repeated pickup spawn/despawn: the tracked pickup count returns to zero each cycle.
#[test]
fn repeated_pickup_spawn_despawn_does_not_grow() {
    let Some(f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    let (mut world, mut server, mut session, mut players) = round(&f);
    let rooms: Vec<[f32; 3]> = f.facility.rooms.iter().map(|r| r.position).collect();
    let kinds = [
        sl_game::inventory::item::MEDKIT,
        sl_game::inventory::item::RADIO,
        sl_game::inventory::item::KEYCARD_SCIENTIST,
    ];
    let mut now = 1.0;
    for cycle in 0..20 {
        let mut ids = Vec::new();
        for i in 0..100 {
            now += 0.01;
            let room = rooms[i % rooms.len()];
            let pickup = SpawnedPickup {
                item_type: kinds[i % kinds.len()],
                position: [room[0], room[1] + 0.5, room[2]],
                rotation: [0.0, 0.0, 0.0, 1.0],
                weight: Some(1.0),
                locked: false,
                source: PickupSource::Spawnpoint("soak".into()),
                deferred: None,
            };
            ids.push(
                session
                    .place_pickup(&pickup, &mut world, &mut server, now)
                    .unwrap(),
            );
        }
        assert_eq!(session.pickup_views(&world).len(), 100);
        now += 1.0;
        let removed = session.cleanup_items(100, &mut world, &mut server, now);
        assert_eq!(removed, 100);
        assert_eq!(
            session.pickup_views(&world).len(),
            0,
            "cycle {cycle}: pickups leaked"
        );
        server.flush(now);
        while server.poll_transmit().is_some() {}
    }
    let _ = &mut players;
}

/// Several round rebuilds: clearing the scene and respawning the map returns to the same
/// object count (no cross-round residue in the world).
#[test]
fn repeated_round_rebuild_returns_to_baseline() {
    let Some(f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    let (mut world, mut server, _session, _players) = round(&f);
    // The baseline includes the host player; a rebuild spawns only the map objects.
    let map_count = world.objects().count() - 1;
    for _ in 0..5 {
        world.clear_scene();
        assert_eq!(world.objects().count(), 0);
        let (map, _) = map_objects(&f.facility, &f.templates);
        for o in map {
            world.spawn(&mut server, o.object, None, 0.0);
        }
        assert_eq!(world.objects().count(), map_count);
    }
}
