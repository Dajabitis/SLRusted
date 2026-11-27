//! Marshmallow Man's server attack against the extracted prefab: the credited swing damages
//! a target inside the small sphere, sends the swing/hit RPCs and a direct hitmarker.

use std::{path::Path, sync::Arc};

use mirror_proto::{NetworkWriter, message_id, unbatch, unpack};
use sl_game::damage::{Attacker, DamageHandler, HITMARKER, Kind, Ragdolls};
use sl_game::firearms::AUTOSYNC_MESSAGE;
use sl_game::fpc::write_player_id;
use sl_game::inventory::{Inventories, ItemData, item};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::role;
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::waypoints::{RelativePosition, Waypoints};
use sl_mapgen::Facility;
use sl_net::world::World;
use sl_net::{MirrorServer, ServerConfig};

struct Fixture {
    session: Session,
    players: Players,
    world: World,
    server: MirrorServer,
}

fn fixture(victim_role: i8) -> Option<Fixture> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let [schema, identities, items, roles] = [
        "schema/schema.json",
        "world/identities.json",
        "world/items.json",
        "world/roles.json",
    ]
    .map(|p| root.join(p));
    if [&schema, &identities, &items, &roles]
        .iter()
        .any(|p| !p.exists())
    {
        eprintln!("skipped: extracted data missing");
        return None;
    }
    let schema = Arc::new(sl_proto::Schema::load(&schema).unwrap());
    let templates = sl_proto::Templates::load(&schema, &identities).unwrap();
    let items = ItemData::parse(&std::fs::read_to_string(items).unwrap()).unwrap();
    let roles: Vec<HumanRoleData> =
        serde_json::from_str(&std::fs::read_to_string(roles).unwrap()).unwrap();
    let factory =
        PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap();
    let mut session = Session::new(
        SessionConfig::default(),
        schema,
        RoleSpawnpoints::new(&roles, &Facility::default(), &mut rand::thread_rng()),
        Waypoints::from_net_ids(vec![(100, [0.0; 3])]),
        None,
        20,
    );
    session.set_ragdolls(Ragdolls::new(&roles, &templates));
    session.set_inventories(Inventories::new(items));
    let mut players = Players::new(factory, "salt".into());
    let mut world = World::new();
    let mut server = MirrorServer::new(ServerConfig::default());
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    for conn in [1, 2] {
        server.on_connected(conn, 0.0);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap();
        session.on_player_added(conn);
    }
    session.force_start(&mut world);
    let mut rng = rand::thread_rng();
    for conn in [1, 2] {
        session.set_role(
            conn,
            if conn == 1 {
                role::CLASS_D
            } else {
                victim_role
            },
            &players,
            &mut world,
            &mut server,
            0.1,
            &mut rng,
        );
    }
    assert!(session.teleport(1, [0.0, 0.0, 0.0], &mut server, 0.2));
    assert!(session.teleport(2, [0.0, 0.0, 1.2], &mut server, 0.2));
    step(&mut session, &players, &mut world, &mut server, 0.3);
    Some(Fixture {
        session,
        players,
        world,
        server,
    })
}

fn step(
    session: &mut Session,
    players: &Players,
    world: &mut World,
    server: &mut MirrorServer,
    now: f64,
) {
    session.update_with_simulation(players, world, server, &[], now, now, 0.05);
}

fn autosync(serial: u16, item_type: i32, data: &[u8]) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    sl_game::firearms::write_autosync(&mut w, serial, item_type, data);
    w.into_bytes()
}

fn swing_with_target(target_id: Option<i32>) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    // `MarshmallowItem.ServerProcessCmd` has no command byte: any non-empty payload is a swing.
    RelativePosition::NONE.write(&mut w);
    for v in [0.0f32, 0.0, 0.0, 1.0] {
        w.write_f32(v);
    }
    if let Some(id) = target_id {
        write_player_id(&mut w, id);
        RelativePosition::NONE.write(&mut w);
    }
    w.into_bytes()
}

fn swing() -> Vec<u8> {
    swing_with_target(None)
}

fn received(server: &mut MirrorServer, now: f64) -> Vec<(sl_net::ConnectionId, Vec<u8>)> {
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

/// The payloads of the marshmallow's `AutosyncMessage`s and their receivers.
fn rpc_payloads(
    messages: &[(sl_net::ConnectionId, Vec<u8>)],
    serial: u16,
) -> Vec<(sl_net::ConnectionId, Vec<u8>)> {
    messages
        .iter()
        .filter_map(|(conn, message)| {
            let (id, body) = unpack(message).ok()?;
            if id != message_id(AUTOSYNC_MESSAGE) {
                return None;
            }
            let (found, item_type, data) = sl_game::firearms::read_autosync(body).ok()?;
            (found == serial && item_type == item::MARSHMALLOW).then_some((*conn, data))
        })
        .collect()
}

fn give_marshmallow(f: &mut Fixture) -> u16 {
    let serial = f
        .session
        .inventories_mut()
        .unwrap()
        .give(
            1,
            item::MARSHMALLOW,
            1,
            &f.players,
            &mut f.world,
            &mut f.server,
            0.4,
        )
        .unwrap();
    assert!(
        f.session
            .inventories_mut()
            .unwrap()
            .select_serial(1, serial, &f.players, &mut f.world)
            .is_some()
    );
    serial
}

#[test]
fn marshmallow_without_a_claimed_target_spares_players() {
    let Some(mut f) = fixture(role::SCIENTIST) else {
        return;
    };
    let serial = give_marshmallow(&mut f);
    let before = f.session.health(2).unwrap().health;
    assert!(
        f.session
            .on_autosync(1, &autosync(serial, item::MARSHMALLOW, &swing()), 0.5)
    );
    step(&mut f.session, &f.players, &mut f.world, &mut f.server, 0.6);
    assert_eq!(
        f.session.health(2).unwrap().health,
        before,
        "`ServerAttack` only damages the `ReferenceHub` claimed by the client"
    );
}

#[test]
fn marshmallow_swing_damages_enemy_and_reports_the_hit() {
    let Some(mut f) = fixture(role::SCIENTIST) else {
        return;
    };
    let serial = give_marshmallow(&mut f);
    let Some(victim_id) = f.players.get(2).map(|hub| hub.player_id) else {
        return;
    };
    let before = f.session.health(2).unwrap().health;
    assert!(f.session.on_autosync(
        1,
        &autosync(
            serial,
            item::MARSHMALLOW,
            &swing_with_target(Some(victim_id))
        ),
        0.5
    ));
    step(&mut f.session, &f.players, &mut f.world, &mut f.server, 0.6);
    let after = f.session.health(2).unwrap().health;
    assert!(
        after < before,
        "the swing must damage the victim: {before} -> {after}"
    );
    let messages = received(&mut f.server, 0.7);
    assert!(
        messages
            .iter()
            .any(|(c, m)| *c == 1 && unpack(m).unwrap().0 == message_id(HITMARKER)),
        "the owner gets a direct hitmarker"
    );
    let rpcs = rpc_payloads(&messages, serial);
    assert!(
        rpcs.iter().any(|(_, data)| data.first() == Some(&1)),
        "the hit RPC must be public"
    );
    assert!(
        rpcs.iter()
            .any(|(conn, data)| *conn == 2 && data.first() == Some(&0)),
        "the swing RPC goes to everyone but the owner"
    );
}

#[test]
fn marshmallow_with_a_claimed_target_spares_everybody_else() {
    let Some(mut f) = fixture(role::SCIENTIST) else {
        return;
    };
    let serial = give_marshmallow(&mut f);
    let Some(owner_id) = f.players.get(1).map(|hub| hub.player_id) else {
        return;
    };
    let before = f.session.health(2).unwrap().health;
    assert!(f.session.on_autosync(
        1,
        &autosync(
            serial,
            item::MARSHMALLOW,
            &swing_with_target(Some(owner_id))
        ),
        0.5
    ));
    step(&mut f.session, &f.players, &mut f.world, &mut f.server, 0.6);
    assert_eq!(
        f.session.health(2).unwrap().health,
        before,
        "the server must not retarget a swing to a player the client did not claim"
    );
}

#[test]
fn marshmallow_spares_same_team_without_the_effect_but_hits_a_disguised_player() {
    let Some(mut f) = fixture(role::CLASS_D) else {
        return;
    };
    let serial = give_marshmallow(&mut f);
    let Some(victim_id) = f.players.get(2).map(|hub| hub.player_id) else {
        return;
    };
    let before = f.session.health(2).unwrap().health;
    assert!(f.session.on_autosync(
        1,
        &autosync(
            serial,
            item::MARSHMALLOW,
            &swing_with_target(Some(victim_id))
        ),
        0.5
    ));
    step(&mut f.session, &f.players, &mut f.world, &mut f.server, 0.6);
    assert_eq!(f.session.health(2).unwrap().health, before);

    assert!(
        f.session
            .enable_effect(2, "MarshmallowEffect", 5.0, &f.players, &mut f.world,)
    );
    assert!(f.session.on_autosync(
        1,
        &autosync(
            serial,
            item::MARSHMALLOW,
            &swing_with_target(Some(victim_id))
        ),
        1.5
    ));
    step(&mut f.session, &f.players, &mut f.world, &mut f.server, 1.6);
    assert!(
        f.session.health(2).unwrap().health < before,
        "a player wearing the disguise is damageable"
    );
}

fn marshmallow_kill(f: &Fixture) -> DamageHandler {
    let owner = f.players.get(1).expect("owner");
    DamageHandler {
        attacker: Some(Attacker {
            net_id: owner.net_id,
            player_id: owner.player_id,
            nickname: "owner".to_owned(),
            role: role::CLASS_D,
        }),
        damage: 90.0,
        kind: Kind::Marshmallow,
    }
}

#[test]
fn marshmallow_death_of_an_scp_queues_the_termination_announcement() {
    let Some(mut f) = fixture(role::SCP_173) else {
        return;
    };
    let handler = marshmallow_kill(&f);
    assert!(
        f.session
            .kill(2, &handler, &f.players, &mut f.world, &mut f.server, 0.7)
    );
    assert_eq!(
        f.session.cassie_pending(),
        1,
        "`CassieScpTerminationAnnouncement.AnnounceScpTermination` queues a line for SCP deaths"
    );
}

#[test]
fn marshmallow_death_of_a_human_does_not_queue_a_termination_announcement() {
    let Some(mut f) = fixture(role::SCIENTIST) else {
        return;
    };
    let handler = marshmallow_kill(&f);
    assert!(
        f.session
            .kill(2, &handler, &f.players, &mut f.world, &mut f.server, 0.7)
    );
    assert_eq!(f.session.cassie_pending(), 0);
}
