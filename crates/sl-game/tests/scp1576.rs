//! The SCP-1576 headset through Session: the four second use, the transmission and its
//! cooldown, with the item template from the extracted data.
use mirror_proto::{NetworkWriter, message_id, unbatch, unpack};
use sl_game::{
    inventory::{Inventories, ItemData, item},
    player::{PlayerConfig, PlayerFactory},
    players::Players,
    roles::role,
    session::{Session, SessionConfig},
    spawnpoints::{HumanRoleData, RoleSpawnpoints},
    waypoints::Waypoints,
};
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::{ConnectionId, MirrorServer, ServerConfig, world::World};
use std::{path::PathBuf, sync::Arc};

const STATUS: &str = "InventorySystem.Items.Usables.StatusMessage";
const COOLDOWN: &str = "InventorySystem.Items.Usables.ItemCooldownMessage";
const WARNING: &str =
    "InventorySystem.Items.Usables.Scp1576.Scp1576SpectatorWarningHandler+SpectatorWarningMessage";

fn request(serial: u16, start: bool) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    w.write_u8(if start { 0 } else { 1 }).write_u16(serial);
    w.into_bytes()
}

fn select(session: &mut Session, serial: u16, players: &Players, world: &mut World) {
    let mut w = NetworkWriter::new();
    w.write_u16(serial);
    assert!(
        session
            .inventories_mut()
            .unwrap()
            .select(1, w.as_bytes(), players, world)
            .is_some()
    );
}

/// Every message sent since the last call, with the connection it went to.
fn sent(server: &mut MirrorServer, now: f64) -> Vec<(ConnectionId, u16, Vec<u8>)> {
    // Flush regardless of the send rate: the test drives the time by hand.
    server.flush(now);
    let mut out = Vec::new();
    while let Some(tx) = server.poll_transmit() {
        let (_, messages) = unbatch(&tx.data).unwrap();
        for message in messages {
            let (id, payload) = unpack(message).unwrap();
            out.push((tx.conn, id, payload.to_vec()));
        }
    }
    out
}

/// The connections that received a `SpectatorWarningMessage`.
fn warning_receivers(sent: &[(ConnectionId, u16, Vec<u8>)], is_stop: bool) -> Vec<ConnectionId> {
    let id = message_id(WARNING);
    sent.iter()
        .filter(|(_, mid, payload)| {
            *mid == id && payload.len() == 1 && payload[0] == u8::from(is_stop)
        })
        .map(|(conn, _, _)| *conn)
        .collect()
}

fn statuses(sent: &[(ConnectionId, u16, Vec<u8>)], start: bool) -> Vec<u16> {
    let id = message_id(STATUS);
    sent.iter()
        .filter(|(_, mid, payload)| {
            *mid == id && payload.len() == 3 && payload[0] == u8::from(!start)
        })
        .map(|(_, _, payload)| u16::from_le_bytes([payload[1], payload[2]]))
        .collect()
}

struct Setup {
    session: Session,
    players: Players,
    world: World,
    server: MirrorServer,
}

/// One Class-D with a headset, and optionally a spectator to receive warnings.
fn setup(with_spectator: bool) -> Option<Setup> {
    let root = std::env::var_os("SLRUSTED_TEST_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"));
    if !root.join("world/items.json").exists() {
        return None;
    }
    let schema = Arc::new(sl_proto::Schema::load(&root.join("schema/schema.json")).unwrap());
    let templates =
        sl_proto::Templates::load(&schema, &root.join("world/identities.json")).unwrap();
    let data =
        ItemData::parse(&std::fs::read_to_string(root.join("world/items.json")).unwrap()).unwrap();
    assert!(data.scp1576_use_time > 0.0, "regenerate items.json");
    let map_data = MapGenData::load(root.join("world/mapgen.json")).unwrap();
    let facility = MapGenerator::new(&map_data).unwrap().generate(12345);
    let roles: Vec<HumanRoleData> =
        serde_json::from_str(&std::fs::read_to_string(root.join("world/roles.json")).unwrap())
            .unwrap();
    let mut rng = rand::thread_rng();
    let mut session = Session::new(
        SessionConfig::default(),
        schema.clone(),
        RoleSpawnpoints::new(&roles, &facility, &mut rng),
        Waypoints::from_net_ids(vec![]),
        None,
        20,
    );
    session.set_inventories(Inventories::new(data));
    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let mut players = Players::new(
        PlayerFactory::new(schema, &templates, PlayerConfig::default(), 0).unwrap(),
        "salt".into(),
    );
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    let conns: &[ConnectionId] = if with_spectator { &[1, 2] } else { &[1] };
    for &conn in conns {
        server.on_connected(conn, 0.0);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap()
            .unwrap();
        session.on_player_added(conn);
    }
    session.set_role(1, 1, &players, &mut world, &mut server, 0.0, &mut rng);
    if with_spectator {
        session.set_role(
            2,
            role::SPECTATOR,
            &players,
            &mut world,
            &mut server,
            0.0,
            &mut rng,
        );
    }
    session.update(&players, &mut world, &mut server, &[], 0.0);
    Some(Setup {
        session,
        players,
        world,
        server,
    })
}

#[test]
fn headset_use_transmission_and_cooldown_run_through_the_session() {
    let Some(Setup {
        mut session,
        players,
        mut world,
        mut server,
    }) = setup(false)
    else {
        return;
    };
    session.inventories_mut().unwrap().give(
        1,
        item::SCP1576,
        1,
        &players,
        &mut world,
        &mut server,
        0.0,
    );
    let serial = session.inventories().unwrap().items(1)[0].0;
    select(&mut session, serial, &players, &mut world);
    let _ = sent(&mut server, 0.0);
    // Another connection cannot start the use of a serial it does not hold.
    assert!(session.on_usable(2, &request(serial, true), &mut server, 0.0));
    assert!(statuses(&sent(&mut server, 0.0), true).is_empty());
    assert!(session.on_usable(1, &request(serial, true), &mut server, 0.0));
    assert_eq!(statuses(&sent(&mut server, 0.0), true), [serial]);
    // UseTime is 4 s: the effect comes on with its intensity following TimeLeft.
    let effects = players
        .factory
        .component_index("PlayerEffectsController")
        .unwrap() as usize;
    let headset = players
        .factory
        .effect_index("CustomPlayerEffects.Scp1576")
        .unwrap();
    let intensity = |world: &World| {
        world
            .get(players.get(1).unwrap().net_id)
            .unwrap()
            .components[effects]
            .state()
            .lists[0]
            .items()[headset][0]
    };
    session.update(&players, &mut world, &mut server, &[], 4.1);
    assert_eq!(intensity(&world), 32, "the effect starts at UseTime");
    // One second later the intensity is the truncated TimeLeft.
    session.update(&players, &mut world, &mut server, &[], 10.0);
    assert_eq!(intensity(&world), 26);
    // The transmission stops 30 s after the use started: the effect goes off, a cancel goes
    // out and the owner gets the cooldown.
    let _ = sent(&mut server, 10.0);
    session.update(&players, &mut world, &mut server, &[], 34.1);
    let messages = sent(&mut server, 34.1);
    assert_eq!(statuses(&messages, false), [serial]);
    assert_eq!(cooldowns(&messages), [(serial, 120.0)]);
    assert_eq!(intensity(&world), 0);
    // A start during the cooldown only repeats the cooldown message.
    assert!(session.on_usable(1, &request(serial, true), &mut server, 34.2));
    let messages = sent(&mut server, 34.2);
    assert!(statuses(&messages, true).is_empty());
    let remaining = cooldowns(&messages)[0].1;
    assert!((remaining - 119.9).abs() < 0.01, "{remaining}");
    // Past the cooldown the headset works again; a cancel request after the use completes
    // stops the transmission on the next update.
    assert!(session.on_usable(1, &request(serial, true), &mut server, 155.0));
    assert_eq!(statuses(&sent(&mut server, 155.0), true), [serial]);
    session.update(&players, &mut world, &mut server, &[], 159.1);
    assert!(intensity(&world) > 0);
    assert!(session.on_usable(1, &request(serial, false), &mut server, 159.2));
    assert!(statuses(&sent(&mut server, 159.2), false).is_empty());
    session.update(&players, &mut world, &mut server, &[], 159.3);
    let messages = sent(&mut server, 159.3);
    assert_eq!(statuses(&messages, false), [serial]);
    assert_eq!(cooldowns(&messages).len(), 1);
    assert_eq!(intensity(&world), 0);
    // Holstering stops a new transmission too: AllowHolster is true for the headset.
    assert!(session.on_usable(1, &request(serial, true), &mut server, 280.0));
    let _ = sent(&mut server, 280.0);
    session.update(&players, &mut world, &mut server, &[], 284.1);
    assert!(intensity(&world) > 0);
    select(&mut session, 0, &players, &mut world);
    session.update(&players, &mut world, &mut server, &[], 284.2);
    let messages = sent(&mut server, 284.2);
    assert_eq!(statuses(&messages, false), [serial]);
    assert_eq!(intensity(&world), 0);
}

#[test]
fn pb1_headset_global_cooldown_counts_level_time_after_transmitting() {
    let Setup {
        mut session,
        players,
        mut world,
        mut server,
    } = setup(false).expect("required PB1 SCP-1576 fixtures");
    let serial = session
        .inventories_mut()
        .unwrap()
        .give(1, item::SCP1576, 1, &players, &mut world, &mut server, 0.0)
        .expect("grant stock headset");
    select(&mut session, serial, &players, &mut world);
    let _ = sent(&mut server, 0.0);
    assert!(session.on_usable(1, &request(serial, true), &mut server, 0.0));
    assert_eq!(statuses(&sent(&mut server, 0.0), true), [serial]);
    session.update_with_simulation(&players, &mut world, &mut server, &[], 4.1, 4.1, 4.1);
    assert!(session.effect_intensity(1, "Scp1576") > 0);
    let _ = sent(&mut server, 4.1);

    // The item's Stopwatch ends the transmission at 34 wall seconds, even
    // though its level clock has barely advanced since the effect began.
    session.update_with_simulation(&players, &mut world, &mut server, &[], 34.1, 4.5, 0.4);
    let stopped = sent(&mut server, 34.1);
    assert_eq!(statuses(&stopped, false), [serial]);
    assert_eq!(cooldowns(&stopped), [(serial, 120.0)]);
    assert_eq!(session.effect_intensity(1, "Scp1576"), 0);

    // Plenty of wall time passed, but only one second of the cooldown elapsed.
    session.update_with_simulation(&players, &mut world, &mut server, &[], 200.0, 5.5, 1.0);
    server.set_ready(1);
    assert_eq!(
        session.on_select_item(1, &[0, 0], &players, &mut world, &mut server, 200.0),
        Some((0, -1))
    );
    assert_eq!(
        session.on_select_item(
            1,
            &serial.to_le_bytes(),
            &players,
            &mut world,
            &mut server,
            200.0,
        ),
        Some((serial, item::SCP1576))
    );
    let equipped = sent(&mut server, 200.0);
    assert_eq!(cooldowns(&equipped), [(serial, 119.0)]);
    assert!(
        statuses(&equipped, true).is_empty(),
        "selection alone must not start use"
    );

    assert!(session.on_usable_with_simulation(1, &request(serial, true), &mut server, 200.0, 5.5));
    let refused = sent(&mut server, 200.0);
    assert!(statuses(&refused, true).is_empty());
    assert_eq!(cooldowns(&refused), [(serial, 119.0)]);
    assert_eq!(session.effect_intensity(1, "Scp1576"), 0);

    // At 120 level seconds since the stop, the same held item can start again.
    session.update_with_simulation(&players, &mut world, &mut server, &[], 400.0, 124.5, 119.0);
    assert!(session.on_usable_with_simulation(
        1,
        &request(serial, true),
        &mut server,
        400.0,
        124.5
    ));
    let restarted = sent(&mut server, 400.0);
    assert_eq!(statuses(&restarted, true), [serial]);
    assert!(cooldowns(&restarted).is_empty());
    session.update_with_simulation(&players, &mut world, &mut server, &[], 404.1, 128.6, 4.1);
    assert!(session.effect_intensity(1, "Scp1576") > 0);
}

#[test]
fn pb1_headset_cancel_stops_only_after_the_owner_commits_transmission() {
    let Setup {
        mut session,
        players,
        mut world,
        mut server,
    } = setup(false).expect("required PB1 SCP-1576 fixtures");
    let inv = session.inventories_mut().unwrap();
    let delay = inv.scp1576_use_time();
    let serial = inv
        .give(1, item::SCP1576, 1, &players, &mut world, &mut server, 0.0)
        .expect("grant stock headset");
    select(&mut session, serial, &players, &mut world);
    let _ = sent(&mut server, 0.0);
    assert!(session.on_usable(1, &request(serial, true), &mut server, 0.0));
    assert_eq!(statuses(&sent(&mut server, 0.0), true), [serial]);

    // A cancel can arrive after four wall seconds while the use is still the
    // CurrentUsable: no owner update has run since the request.
    let boundary = delay + 0.01;
    assert!(session.on_usable(1, &request(serial, false), &mut server, boundary));
    assert_eq!(session.effect_intensity(1, "Scp1576"), 0);
    session.update(&players, &mut world, &mut server, &[], boundary);
    let accepted_use = sent(&mut server, boundary);
    assert!(statuses(&accepted_use, false).is_empty());
    assert!(cooldowns(&accepted_use).is_empty());
    assert!(session.effect_intensity(1, "Scp1576") > 0);

    // The same command after completion stops transmission and starts cooldown.
    let stop = boundary + 0.1;
    assert!(session.on_usable(1, &request(serial, false), &mut server, stop));
    session.update(&players, &mut world, &mut server, &[], stop);
    let stopped = sent(&mut server, stop);
    assert_eq!(statuses(&stopped, false), [serial]);
    assert_eq!(cooldowns(&stopped), [(serial, 120.0)]);
    assert_eq!(session.effect_intensity(1, "Scp1576"), 0);
}
/// `Scp1576SpectatorWarningHandler`: the start warning goes out in the last two seconds of
/// the use, the stop warning on the following update, and only to `SpectatorRole` clients.
#[test]
fn spectator_warnings_are_sent_to_spectators_only() {
    let Some(Setup {
        mut session,
        players,
        mut world,
        mut server,
    }) = setup(true)
    else {
        return;
    };
    session.inventories_mut().unwrap().give(
        1,
        item::SCP1576,
        1,
        &players,
        &mut world,
        &mut server,
        0.0,
    );
    let serial = session.inventories().unwrap().items(1)[0].0;
    select(&mut session, serial, &players, &mut world);
    assert!(session.on_usable(1, &request(serial, true), &mut server, 0.0));
    let _ = sent(&mut server, 0.0);

    // UseTime is 4 s; the handler triggers at UseTime - WarningDuration.
    session.update(&players, &mut world, &mut server, &[], 2.1);
    assert_eq!(warning_receivers(&sent(&mut server, 2.1), false), [2]);
    session.update(&players, &mut world, &mut server, &[], 3.0);
    assert!(warning_receivers(&sent(&mut server, 3.0), false).is_empty());
    session.update(&players, &mut world, &mut server, &[], 4.1);
    let _ = sent(&mut server, 4.1);

    // The transmission stops at 34 s; the scheduled stop goes out on the next update.
    session.update(&players, &mut world, &mut server, &[], 34.1);
    assert!(warning_receivers(&sent(&mut server, 34.1), true).is_empty());
    session.update(&players, &mut world, &mut server, &[], 34.2);
    assert_eq!(warning_receivers(&sent(&mut server, 34.2), true), [2]);
}

fn cooldowns(sent: &[(ConnectionId, u16, Vec<u8>)]) -> Vec<(u16, f32)> {
    let id = message_id(COOLDOWN);
    sent.iter()
        .filter(|(_, mid, payload)| *mid == id && payload.len() == 6)
        .map(|(_, _, payload)| {
            (
                u16::from_le_bytes([payload[0], payload[1]]),
                f32::from_le_bytes([payload[2], payload[3], payload[4], payload[5]]),
            )
        })
        .collect()
}
