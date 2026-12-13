//! Landline phones end to end: dial/ring/join state machine, `SelfReportMessage`
//! registration with `LandlineSyncMessage` broadcasts, the proximity-visibility
//! voice exception for registered users, walk-out removal, and malformed
//! reports. Needs the extracted data (skipped otherwise; strict mode fails).

mod scp_fixtures;

use std::sync::Arc;

use mirror_proto::{NetworkReader, NetworkWriter, message_id, unbatch, unpack};
use sl_game::fpc::write_player_id;
use sl_game::map::{apply_spawn_state, map_objects};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::role;
use sl_game::session::landline::{self, phone_state};
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::voice::{self, Channel, Frame};
use sl_game::waypoints::Waypoints;
use sl_game::zones::Rooms;
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer, ServerConfig};

fn voice_payload(speaker: i32, channel: Channel) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    write_player_id(&mut w, speaker);
    w.write_u8(channel as u8)
        .write_u16(3)
        .write_bytes(&[1, 2, 3]);
    w.as_bytes().to_vec()
}

fn drain(server: &mut MirrorServer, now: f64) -> Vec<(ConnectionId, Vec<u8>)> {
    server.broadcast(now, |_| vec![]);
    let mut out = Vec::new();
    while let Some(t) = server.poll_transmit() {
        out.extend(
            unbatch(&t.data)
                .unwrap()
                .1
                .into_iter()
                .map(|m| (t.conn, m.to_vec())),
        );
    }
    out
}

/// `(recipient, player_id, volume code)` for every `LandlineSyncMessage`.
fn landline_syncs(server: &mut MirrorServer, now: f64) -> Vec<(ConnectionId, i32, i8)> {
    let mut out = Vec::new();
    for (conn, bytes) in drain(server, now) {
        let Ok((id, body)) = unpack(&bytes) else {
            continue;
        };
        if id != message_id(landline::SYNC_MESSAGE) {
            continue;
        }
        let mut reader = NetworkReader::new(body);
        let Ok(player_id) = sl_game::fpc::read_player_id(&mut reader) else {
            continue;
        };
        let Ok(code) = reader.read_i8() else {
            continue;
        };
        out.push((conn, player_id, code));
    }
    out
}

/// The voice channels `conn` received since the previous flush.
fn relayed(server: &mut MirrorServer, conn: ConnectionId, now: f64) -> Vec<Channel> {
    let mut out = Vec::new();
    for (target, bytes) in drain(server, now) {
        if target != conn {
            continue;
        }
        let Ok((id, body)) = unpack(&bytes) else {
            continue;
        };
        if id == message_id(voice::MESSAGE)
            && let Some(frame) = Frame::read(body)
            && let Some(channel) = frame.channel
        {
            out.push(channel);
        }
    }
    out
}

fn self_report(net_id: u32) -> Vec<u8> {
    let mut payload = net_id.to_le_bytes().to_vec();
    payload.push(0); // component index: the phone's only behaviour
    payload
}

#[test]
fn landline_call_flow_and_voice_exception() {
    let root = scp_fixtures::root();
    let paths = [
        "schema/schema.json",
        "world/identities.json",
        "world/mapgen.json",
        "world/roles.json",
    ]
    .map(|p| root.join(p));
    if paths.iter().any(|p| !p.exists()) {
        scp_fixtures::missing("landline integration data");
        return;
    }
    let schema = Arc::new(sl_proto::Schema::load(&paths[0]).unwrap());
    let templates = sl_proto::Templates::load(&schema, &paths[1]).unwrap();
    let facility = sl_mapgen::MapGenerator::new(&sl_mapgen::MapGenData::load(&paths[2]).unwrap())
        .unwrap()
        .generate(12345);
    let roles: Vec<HumanRoleData> =
        serde_json::from_str(&std::fs::read_to_string(&paths[3]).unwrap()).unwrap();

    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let (mut map, _) = map_objects(&facility, &templates);
    let mut clock = 0;
    apply_spawn_state(&schema, &mut map, &mut clock).unwrap();

    // Phone naming (`LandlinePhone.Start`): the checkpoint pair shares the
    // prefab name `UNNAMED PHONE` and must end up ALPHA/BRAVO suffixed.
    let mut unnamed: Vec<String> = Vec::new();
    for o in &map {
        if let Some(component) = o.template.behaviour_index(landline::SCRIPT)
            && o.template.behaviours[component].path == o.template.object
            && let Some(var) =
                o.template.behaviours[component].sync_var_index("<PhoneName>k__BackingField")
        {
            let bytes = o.object.components[component].state().sync_vars.get(var);
            let mut reader = NetworkReader::new(bytes);
            if let Ok(Some(name)) = reader.read_string()
                && name.starts_with("UNNAMED PHONE")
            {
                unnamed.push(name);
            }
        }
    }
    assert_eq!(
        unnamed,
        ["UNNAMED PHONE ALPHA", "UNNAMED PHONE BRAVO"],
        "duplicate prefab names gain NATO suffixes in spawn order"
    );

    // Spawn the map, collecting phones (own-GameObject behaviours only).
    struct Phone {
        net_id: u32,
        position: [f32; 3],
        rotation: [f32; 4],
        template: sl_proto::ObjectTemplate,
    }
    let mut phones: Vec<Phone> = Vec::new();
    let mut anchors = Vec::new();
    for o in map {
        let is_phone = o
            .template
            .behaviour_index(landline::SCRIPT)
            .is_some_and(|c| o.template.behaviours[c].path == o.template.object);
        let record = is_phone.then(|| Phone {
            net_id: 0,
            position: o.world_position,
            rotation: o.world_rotation,
            template: o.template.clone(),
        });
        let net_id = world.spawn(&mut server, o.object, None, 0.0);
        if o.template.net_id_waypoint {
            anchors.push((net_id, o.world_position));
        }
        if let Some(mut phone) = record {
            phone.net_id = net_id;
            phones.push(phone);
        }
    }
    assert!(phones.len() >= 2, "the facility has phones");

    let mut rng = rand::thread_rng();
    let mut session = Session::new(
        SessionConfig::default(),
        schema.clone(),
        RoleSpawnpoints::new(&roles, &facility, &mut rng),
        Waypoints::from_net_ids(anchors),
        None,
        20,
    );
    session.set_rooms(Rooms::new(&facility));
    for phone in &phones {
        session.register_facility_object(
            phone.net_id,
            &phone.template,
            phone.position,
            phone.rotation,
            None,
            &mut world,
        );
    }
    // Two phones far enough apart that indoor proximity voice cannot reach.
    let (a, b) = phones
        .iter()
        .enumerate()
        .find_map(|(i, p)| {
            phones[i + 1..]
                .iter()
                .find(|q| sl_game::geometry::sqr_distance(p.position, q.position) > 40.0 * 40.0)
                .map(|q| (p, q))
        })
        .expect("two phones over 40 m apart");
    let (phone_a, phone_b) = (a.net_id, b.net_id);
    let (pos_a, pos_b) = (a.position, b.position);

    let mut players = Players::new(
        PlayerFactory::new(schema, &templates, PlayerConfig::default(), 0).unwrap(),
        "salt".into(),
    );
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    for conn in [1, 2] {
        server.on_connected(conn, 0.0);
        world.on_ready(&mut server, conn, 0.0);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap()
            .unwrap();
        session.on_player_added(conn);
    }
    assert!(session.force_start(&mut world, 0.0));
    for conn in [1, 2] {
        server.set_ready(conn);
    }
    let mut now = 1.0;
    session.set_role(
        1,
        role::SCIENTIST,
        &players,
        &mut world,
        &mut server,
        now,
        &mut rng,
    );
    session.set_role(
        2,
        role::CLASS_D,
        &players,
        &mut world,
        &mut server,
        now,
        &mut rng,
    );
    let player1 = players.get(1).unwrap().player_id;
    let player2 = players.get(2).unwrap().player_id;

    // Stand at the two phones. Negative paths first: an interaction from
    // beyond the verification distance does nothing, and a report naming an
    // idle or unknown phone registers nothing.
    assert!(session.teleport(2, pos_b, &mut server, now));
    assert!(session.teleport(1, [pos_a[0] + 20.0, pos_a[1], pos_a[2]], &mut server, now));
    assert!(session.interact_phone(1, phone_a, 0, &players, &mut world, now));
    assert_eq!(
        session.phone_state(phone_a),
        Some(phone_state::IDLE),
        "out of verification range: no dial"
    );
    assert!(session.teleport(1, pos_a, &mut server, now));
    assert!(session.on_landline_self_report(1, &self_report(phone_a), &players, &mut server, now));
    assert_eq!(
        session.landline_user_phone(1),
        None,
        "an idle phone confers nothing"
    );
    assert!(session.on_landline_self_report(1, &self_report(999_999), &players, &mut server, now));
    assert_eq!(
        session.landline_user_phone(1),
        None,
        "an unknown net id is ignored"
    );

    // Dial from A: B rings.
    assert!(session.interact_phone(1, phone_a, 0, &players, &mut world, now));
    assert_eq!(session.phone_state(phone_a), Some(phone_state::DIALING_OUT));
    assert_eq!(
        world.get(phone_a).unwrap().components[0]
            .state()
            .sync_vars
            .get(0),
        [1, 0, 0, 0],
        "CurState syncs as i32 with dirty bit 1"
    );
    assert_eq!(session.phone_state(phone_b), Some(phone_state::RINGING));

    // Nobody answers: the dialer goes LineBusy after the ringing timeout,
    // the ringing phones return to Idle, and LineBusy cools down to Idle.
    now += 16.0;
    session.update_landline(&players, &mut world, &mut server, now, 0.1);
    assert_eq!(session.phone_state(phone_a), Some(phone_state::LINE_BUSY));
    assert_eq!(session.phone_state(phone_b), Some(phone_state::IDLE));
    now += 6.4;
    session.update_landline(&players, &mut world, &mut server, now, 0.1);
    assert_eq!(
        session.phone_state(phone_a),
        Some(phone_state::LINE_BUSY),
        "the disconnect cooldown has not elapsed yet"
    );
    now += 0.2;
    session.update_landline(&players, &mut world, &mut server, now, 0.1);
    assert_eq!(session.phone_state(phone_a), Some(phone_state::IDLE));

    // Dial again and pick up at B; the dialer joins on the next server update.
    assert!(session.interact_phone(1, phone_a, 0, &players, &mut world, now));
    assert_eq!(session.phone_state(phone_a), Some(phone_state::DIALING_OUT));
    assert_eq!(session.phone_state(phone_b), Some(phone_state::RINGING));
    now += 0.1;
    assert!(session.interact_phone(2, phone_b, 0, &players, &mut world, now));
    assert_eq!(session.phone_state(phone_b), Some(phone_state::IN_CALL));
    now += 0.1;
    session.update_landline(&players, &mut world, &mut server, now, 0.1);
    assert_eq!(
        session.phone_state(phone_a),
        Some(phone_state::IN_CALL),
        "the dialer auto-joins once someone is in call"
    );

    // A report with a bogus component index is ignored.
    let mut bogus = phone_b.to_le_bytes().to_vec();
    bogus.push(9);
    now += 0.1;
    assert!(session.on_landline_self_report(2, &bogus, &players, &mut server, now));
    assert_eq!(session.landline_user_phone(2), None);

    // Proximity voice does not reach 40+ m indoors without registration.
    let payload = voice_payload(player2, Channel::Proximity);
    now += 0.1;
    assert!(session.on_voice(2, &payload, &players, &mut server, now, |_| true));
    now += 0.1;
    assert!(
        relayed(&mut server, 1, now).is_empty(),
        "unregistered phone users hear nothing extra"
    );

    // Both users self-report: everyone gets both sync broadcasts (code 127 at
    // distance 0 on the transmitter curve).
    now += 0.1;
    assert!(session.on_landline_self_report(1, &self_report(phone_a), &players, &mut server, now));
    now += 0.1;
    assert!(session.on_landline_self_report(2, &self_report(phone_b), &players, &mut server, now));
    now += 0.1;
    let syncs = landline_syncs(&mut server, now);
    assert_eq!(
        syncs.len(),
        4,
        "two reports broadcast to two clients: {syncs:?}"
    );
    assert!(syncs.iter().all(|&(_, _, code)| code == 127));
    assert!(syncs.iter().any(|&(_, p, _)| p == player1));
    assert!(syncs.iter().any(|&(_, p, _)| p == player2));
    assert_eq!(session.landline_user_phone(1), Some(phone_a));
    assert_eq!(session.landline_user_phone(2), Some(phone_b));

    // Late join: a newly ready client receives every current registration
    // (with its stored codes), and nobody else receives anything.
    now += 0.1;
    server.on_connected(3, now);
    world.on_ready(&mut server, 3, now);
    players
        .on_add_player(&mut world, &mut server, 3, now)
        .unwrap()
        .unwrap();
    session.on_player_added(3);
    server.set_ready(3);
    session.on_ready_client(3, &players, &mut world, &mut server, now);
    now += 0.1;
    let syncs = landline_syncs(&mut server, now);
    assert!(
        syncs.iter().all(|&(conn, _, _)| conn == 3),
        "the initial sync goes only to the joiner: {syncs:?}"
    );
    assert!(
        syncs
            .iter()
            .any(|&(_, p, code)| p == player1 && code == 127)
    );
    assert!(
        syncs
            .iter()
            .any(|&(_, p, code)| p == player2 && code == 127)
    );

    // A duplicate report is a no-op (no rebroadcast).
    now += 0.1;
    assert!(session.on_landline_self_report(1, &self_report(phone_a), &players, &mut server, now));
    now += 0.1;
    assert!(landline_syncs(&mut server, now).is_empty());

    // Now the voice exception applies in both directions.
    now += 0.1;
    assert!(session.on_voice(2, &payload, &players, &mut server, now, |_| true));
    now += 0.1;
    assert_eq!(
        relayed(&mut server, 1, now),
        [Channel::Proximity],
        "registered users hear each other across the facility"
    );
    let payload1 = voice_payload(player1, Channel::Proximity);
    now += 0.1;
    assert!(session.on_voice(1, &payload1, &players, &mut server, now, |_| true));
    now += 0.1;
    assert_eq!(relayed(&mut server, 2, now), [Channel::Proximity]);

    // Volume resend hysteresis: a move inside the curve's flat head changes
    // no code and broadcasts nothing; a move down the curve crosses the
    // >=3-code threshold and broadcasts exactly the new code.
    now += 0.1;
    assert!(session.teleport(1, [pos_a[0] + 0.5, pos_a[1], pos_a[2]], &mut server, now));
    now += 0.1;
    session.update_landline(&players, &mut world, &mut server, now, 0.1);
    now += 0.1;
    assert!(
        landline_syncs(&mut server, now).is_empty(),
        "sub-threshold volume drift is not rebroadcast"
    );
    now += 0.1;
    assert!(session.teleport(1, [pos_a[0] + 4.0, pos_a[1], pos_a[2]], &mut server, now));
    now += 0.1;
    session.update_landline(&players, &mut world, &mut server, now, 0.1);
    now += 0.1;
    let syncs = landline_syncs(&mut server, now);
    assert!(
        syncs
            .iter()
            .all(|&(_, p, code)| p != player1 || (10..120).contains(&code)),
        "the crossed-threshold broadcast carries the dropped code: {syncs:?}"
    );
    assert!(syncs.iter().any(|&(_, p, code)| p == player1 && code < 120));

    // Walking out of audible range drops the registration with a removal
    // broadcast (-128) on the next server update.
    now += 0.1;
    assert!(session.teleport(1, [pos_a[0] + 20.0, pos_a[1], pos_a[2]], &mut server, now));
    now += 0.1;
    session.update_landline(&players, &mut world, &mut server, now, 0.1);
    now += 0.1;
    let syncs = landline_syncs(&mut server, now);
    assert!(
        syncs
            .iter()
            .all(|&(_, p, code)| p != player1 || code == -128),
        "the walk-out broadcast is the removal sentinel: {syncs:?}"
    );
    assert!(
        syncs
            .iter()
            .any(|&(_, p, code)| p == player1 && code == -128)
    );
    assert_eq!(session.landline_user_phone(1), None);
    now += 0.1;
    assert!(session.on_voice(2, &payload, &players, &mut server, now, |_| true));
    now += 0.1;
    assert!(
        relayed(&mut server, 1, now).is_empty(),
        "the exception lapses with the registration"
    );
    // And the mirror image: an unregistered speaker gains nothing towards a
    // registered listener.
    now += 0.1;
    assert!(session.on_voice(1, &payload1, &players, &mut server, now, |_| true));
    now += 0.1;
    assert!(relayed(&mut server, 2, now).is_empty());

    // Malformed reports disconnect; a null phone is ignored.
    assert!(!session.on_landline_self_report(2, &[1, 2], &players, &mut server, now));
    assert!(session.on_landline_self_report(2, &[0, 0, 0, 0], &players, &mut server, now));
    assert_eq!(
        session.landline_user_phone(2),
        Some(phone_b),
        "a null report changes nothing"
    );

    // SCP-079 hears a registered user from any camera distance: reuse the
    // exception with conn 2 as SCP-079 at phone B reporting from its current
    // phone is covered by the unit path; here a plain SCP speaker must NOT
    // leak ScpChat through the landline: switch conn 2 to SCP-096, register
    // at B, and confirm conn 1 (re-registered at A) receives nothing.
    session.set_role(
        2,
        role::SCP_096,
        &players,
        &mut world,
        &mut server,
        now,
        &mut rng,
    );
    assert!(session.teleport(2, pos_b, &mut server, now));
    assert!(session.teleport(1, pos_a, &mut server, now));
    now += 0.2; // past the accepted-switch interval
    assert!(session.on_landline_self_report(1, &self_report(phone_a), &players, &mut server, now));
    now += 0.2;
    assert!(session.on_landline_self_report(2, &self_report(phone_b), &players, &mut server, now));
    now += 0.1;
    let _ = landline_syncs(&mut server, now);
    let scp_payload = voice_payload(player2, Channel::ScpChat);
    now += 0.1;
    assert!(session.on_voice(2, &scp_payload, &players, &mut server, now, |_| true));
    now += 0.1;
    assert!(
        relayed(&mut server, 1, now).is_empty(),
        "ScpChat gains nothing from the landline registration"
    );

    // Accepted-switch rate limit: switch user 1 from A to B (accepted, with
    // a fresh broadcast and no removal for the old phone), then an immediate
    // switch back is dropped.
    now += 0.2;
    assert!(session.teleport(1, pos_b, &mut server, now));
    assert!(session.on_landline_self_report(1, &self_report(phone_b), &players, &mut server, now));
    assert_eq!(session.landline_user_phone(1), Some(phone_b));
    let syncs = landline_syncs(&mut server, now);
    assert!(
        syncs.iter().all(|&(_, _, code)| code != -128),
        "switching phones broadcasts no removal for the old one: {syncs:?}"
    );
    assert!(
        syncs
            .iter()
            .any(|&(_, p, code)| p == player1 && code == 127)
    );
    assert!(session.teleport(1, pos_a, &mut server, now));
    now += 0.05;
    assert!(session.on_landline_self_report(1, &self_report(phone_a), &players, &mut server, now));
    assert_eq!(
        session.landline_user_phone(1),
        Some(phone_b),
        "a switch inside the server interval is ignored"
    );
    assert!(session.teleport(1, pos_b, &mut server, now));

    // Hangup gate: with two registered users on B, interacting does nothing.
    now += 0.1;
    assert!(session.interact_phone(2, phone_b, 0, &players, &mut world, now));
    assert_eq!(
        session.phone_state(phone_b),
        Some(phone_state::IN_CALL),
        "two users on the phone: interact is a no-op"
    );

    // Disconnecting drops the registration silently (no removal broadcast).
    let net_id1 = players.get(1).unwrap().net_id;
    session.on_disconnected(1, Some(net_id1));
    assert_eq!(session.landline_user_phone(1), None);
    now += 0.1;
    assert!(landline_syncs(&mut server, now).is_empty());

    // Now the sole remaining user hangs up: B disconnects and, with exactly
    // one phone left in call, A is cascaded down with it.
    now += 0.1;
    assert!(session.interact_phone(2, phone_b, 0, &players, &mut world, now));
    assert_eq!(
        session.phone_state(phone_b),
        Some(phone_state::DISCONNECTED)
    );
    assert_eq!(
        session.phone_state(phone_a),
        Some(phone_state::DISCONNECTED),
        "the last survivor of a two-phone call hangs up too"
    );

    // After the disconnect cooldown both phones are idle again, and the
    // stranded registration lapses with the removal sentinel.
    now += 6.6;
    session.update_landline(&players, &mut world, &mut server, now, 0.1);
    assert_eq!(session.phone_state(phone_a), Some(phone_state::IDLE));
    assert_eq!(session.phone_state(phone_b), Some(phone_state::IDLE));
    now += 0.1;
    session.update_landline(&players, &mut world, &mut server, now, 0.1);
    now += 0.1;
    let syncs = landline_syncs(&mut server, now);
    assert!(
        syncs
            .iter()
            .any(|&(_, p, code)| p == player2 && code == -128)
    );
}
