//! SCP-1509 server actions against the extracted prefab: the trigger-gated melee swing,
//! primary/full vs others/half damage selection, the Hume Shield provider, the respawn
//! criteria and the resurrect cooldown / eligibility bookkeeping.

use std::path::PathBuf;

use mirror_proto::NetworkWriter;
use sl_game::firearms::{AddReason, Effect};
use sl_game::inventory::{Inventories, ItemData, item};
use sl_game::roles::{role, team};
use sl_game::scp1509::{self, msg};
use sl_game::waypoints::RelativePosition;

fn inventories() -> Option<Inventories> {
    let path = std::env::var_os("SLRUSTED_TEST_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"))
        .join("world/items.json");
    if !path.exists() {
        assert!(
            std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref() != Ok("1"),
            "SCP-1509 items fixture required in strict mode: {}",
            path.display()
        );
        eprintln!("skipped: extracted items.json missing");
        return None;
    }
    let data = ItemData::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    Some(Inventories::new(data))
}

fn attack_cmd() -> Vec<u8> {
    let mut w = NetworkWriter::new();
    w.write_u8(msg::ATTACK_PERFORMED);
    RelativePosition::NONE.write(&mut w);
    for c in [0.0f32, 0.0, 0.0, 1.0] {
        w.write_f32(c);
    }
    w.write_u8(0);
    w.into_bytes()
}

#[test]
fn scp1509_swing_needs_a_trigger_and_reports_the_result() {
    let Some(mut inv) = inventories() else {
        return;
    };
    let serial = 41;
    inv.scp1509s.on_added(serial, AddReason::AdminCommand);
    inv.scp1509s.on_equipped(serial, 0.0);
    // AttackPerformed without a trigger: no pending attack.
    inv.scp1509s.on_command(serial, &attack_cmd(), 0.5).unwrap();
    assert!(inv.scp1509s.get(serial).unwrap().pending_attack.is_none());
    // Trigger then perform.
    let out = inv
        .scp1509s
        .on_command(serial, &[msg::ATTACK_TRIGGERED], 1.0)
        .unwrap();
    assert!(out.iter().any(|e| matches!(e, Effect::SerialRpc { payload, .. } if payload.first() == Some(&msg::ATTACK_TRIGGERED))));
    inv.scp1509s.on_command(serial, &attack_cmd(), 1.4).unwrap();
    assert!(inv.scp1509s.get(serial).unwrap().pending_attack.is_some());
    // Finish: a flesh hit sends HitFlesh with the bool.
    let mut out = Vec::new();
    inv.scp1509s.finish_attack(serial, true, false, &mut out);
    assert!(out.iter().any(|e| matches!(e, Effect::SerialRpc { payload, .. } if payload.first() == Some(&msg::ATTACK_PERFORMED_HIT_FLESH) && payload.get(1) == Some(&1))));
    // A miss sends HitMissed.
    let mut out = Vec::new();
    inv.scp1509s.finish_attack(serial, false, false, &mut out);
    assert!(out.iter().any(|e| matches!(e, Effect::SerialRpc { payload, .. } if payload.first() == Some(&msg::ATTACK_PERFORMED_HIT_MISSED))));
    // A wall hit sends HitWall.
    let mut out = Vec::new();
    inv.scp1509s.finish_attack(serial, false, true, &mut out);
    assert!(out.iter().any(|e| matches!(e, Effect::SerialRpc { payload, .. } if payload.first() == Some(&msg::ATTACK_PERFORMED_HIT_WALL))));
}

#[test]
fn scp1509_attack_cooldown_is_tolerant() {
    let Some(mut inv) = inventories() else {
        return;
    };
    let serial = 41;
    inv.scp1509s.on_added(serial, AddReason::AdminCommand);
    inv.scp1509s.on_equipped(serial, 0.0);
    // 0.66 s cooldown (15.0 prefab `_meleeCooldown`), 0.2 s tolerance:
    // ready from 1.0 + 0.66 - 0.2 = 1.46.
    inv.scp1509s
        .on_command(serial, &[msg::ATTACK_TRIGGERED], 1.0)
        .unwrap();
    let out = inv
        .scp1509s
        .on_command(serial, &[msg::ATTACK_TRIGGERED], 1.3)
        .unwrap();
    assert!(out.is_empty(), "too soon even with tolerance");
    let out = inv
        .scp1509s
        .on_command(serial, &[msg::ATTACK_TRIGGERED], 1.5)
        .unwrap();
    assert!(!out.is_empty(), "within the 0.2 s tolerance");
}

#[test]
fn scp1509_hume_provider_while_equipped() {
    let Some(mut inv) = inventories() else {
        return;
    };
    let serial = 41;
    inv.scp1509s.on_added(serial, AddReason::AdminCommand);
    assert!(inv.scp1509s.hume_provider(serial).is_none(), "not equipped");
    inv.scp1509s.on_equipped(serial, 0.0);
    let provider = inv.scp1509s.hume_provider(serial).expect("equipped HS");
    assert_eq!(provider.max_shield, 35.0);
    assert_eq!(provider.regen_rate, 3.0);
    assert_eq!(provider.decay_rate, 10.0);
    assert_eq!(provider.on_damage_pause, 5.0);
    assert_eq!(provider.unequip_decay_delay, 3.0);
    inv.scp1509s.on_holstered(serial);
    assert!(inv.scp1509s.hume_provider(serial).is_none(), "holstered");
}

#[test]
fn scp1509_respawn_criteria_by_killer_faction() {
    // NTF killer -> NtfPrivate; CI killer -> ChaosConscript; Tutorial -> Tutorial.
    assert_eq!(
        scp1509::respawn_role_for(role::NTF_PRIVATE, role::CLASS_D, team::CLASS_D),
        role::NTF_PRIVATE
    );
    assert_eq!(
        scp1509::respawn_role_for(role::CHAOS_MARAUDER, role::SCIENTIST, team::SCIENTISTS),
        role::CHAOS_CONSCRIPT
    );
    assert_eq!(
        scp1509::respawn_role_for(role::TUTORIAL, role::CLASS_D, team::CLASS_D),
        role::TUTORIAL
    );
    // SCP victims (except 049-2 and 939) are skippable.
    assert_eq!(
        scp1509::respawn_role_for(role::NTF_PRIVATE, role::SCP_173, team::SCPS),
        role::NONE
    );
    assert_eq!(
        scp1509::respawn_role_for(role::NTF_PRIVATE, role::SCP_049_2, team::SCPS),
        role::NTF_PRIVATE
    );
    assert_eq!(
        scp1509::respawn_role_for(role::NTF_PRIVATE, role::SCP_939, team::SCPS),
        role::NTF_PRIVATE
    );
    // ClassD killer: back to ClassD while below the start count, else ChaosConscript.
    assert_eq!(
        scp1509::respawn_role_with_counts(
            role::CLASS_D,
            role::SCIENTIST,
            team::SCIENTISTS,
            5,
            5,
            0,
            0,
            2,
            3
        ),
        role::CLASS_D
    );
    assert_eq!(
        scp1509::respawn_role_with_counts(
            role::CLASS_D,
            role::SCIENTIST,
            team::SCIENTISTS,
            5,
            5,
            2,
            0,
            3,
            3
        ),
        role::CHAOS_CONSCRIPT
    );
    // Scientist killer: back to Scientist while below the start count, else FacilityGuard.
    assert_eq!(
        scp1509::respawn_role_with_counts(
            role::SCIENTIST,
            role::CLASS_D,
            team::CLASS_D,
            5,
            5,
            0,
            0,
            3,
            2
        ),
        role::SCIENTIST
    );
    assert_eq!(
        scp1509::respawn_role_with_counts(
            role::SCIENTIST,
            role::CLASS_D,
            team::CLASS_D,
            5,
            5,
            0,
            2,
            3,
            3
        ),
        role::FACILITY_GUARD
    );
}

#[test]
fn scp1509_kill_sets_the_cooldown_and_marks_ineligible() {
    let Some(mut inv) = inventories() else {
        return;
    };
    let serial = 41;
    inv.scp1509s.on_added(serial, AddReason::AdminCommand);
    inv.scp1509s.on_equipped(serial, 0.0);
    let mut out = Vec::new();
    // An NTF kill resolves to NtfPrivate and starts the 30 s cooldown.
    let respawn = inv.scp1509s.on_kill(
        serial,
        role::NTF_PRIVATE,
        role::CLASS_D,
        team::CLASS_D,
        10.0,
        &mut out,
    );
    assert_eq!(respawn, Some(role::NTF_PRIVATE));
    assert!(out.iter().any(|e| matches!(e, Effect::SerialRpc { payload, .. } if payload.first() == Some(&msg::KILLED_PLAYER))));
    assert_eq!(inv.scp1509s.get(serial).unwrap().next_resurrect_time, 40.0);
    // A second kill within the cooldown: KilledPlayer RPC but no respawn.
    let mut out = Vec::new();
    let respawn = inv.scp1509s.on_kill(
        serial,
        role::NTF_PRIVATE,
        role::CLASS_D,
        team::CLASS_D,
        20.0,
        &mut out,
    );
    assert_eq!(respawn, None);
    assert!(!out.is_empty());
}

#[test]
fn scp1509_spectator_selection_prefers_faction_and_marks_ineligible() {
    let Some(mut inv) = inventories() else {
        return;
    };
    let serial = 41;
    inv.scp1509s.on_added(serial, AddReason::AdminCommand);
    // Two spectators: conn 2 spectating longer, conn 3 with a matching previous role.
    inv.scp1509s.record_role(2, role::SCIENTIST);
    inv.scp1509s.record_role(3, role::NTF_PRIVATE);
    let candidates = [(2, 100.0), (3, 10.0)];
    // Respawn as NtfPrivate: conn 3's previous role matches the team, preferred over conn 2.
    let chosen =
        inv.scp1509s
            .pick_spectator(role::NTF_PRIVATE, team::FOUNDATION_FORCES, &candidates);
    assert_eq!(chosen, Some(3));
    assert!(
        !inv.scp1509s.is_eligible(3),
        "the resurrected player is ineligible"
    );
    assert!(inv.scp1509s.is_eligible(2));
    // Next pick takes conn 2 (the only eligible one left).
    let chosen =
        inv.scp1509s
            .pick_spectator(role::NTF_PRIVATE, team::FOUNDATION_FORCES, &candidates);
    assert_eq!(chosen, Some(2));
    // A victim marked ineligible cannot be picked.
    inv.scp1509s.mark_ineligible(5);
    assert!(!inv.scp1509s.is_eligible(5));
}

#[test]
fn scp1509_can_resurrect_status_syncs() {
    let Some(mut inv) = inventories() else {
        return;
    };
    let serial = 41;
    inv.scp1509s.on_added(serial, AddReason::AdminCommand);
    let mut out = Vec::new();
    inv.scp1509s.set_can_resurrect(serial, true, &mut out);
    assert!(out.iter().any(|e| matches!(e, Effect::SerialRpc { payload, .. } if payload.first() == Some(&msg::CAN_RESURRECT))));
    assert!(inv.scp1509s.get(serial).unwrap().can_resurrect);
    // No change: no RPC.
    let mut out = Vec::new();
    inv.scp1509s.set_can_resurrect(serial, true, &mut out);
    assert!(out.is_empty());
    let mut out = Vec::new();
    inv.scp1509s.set_can_resurrect(serial, false, &mut out);
    assert!(out.iter().any(|e| matches!(e, Effect::SerialRpc { payload, .. } if payload.first() == Some(&msg::CAN_NOT_RESURRECT))));
    // The late-join snapshot carries the status.
    let sync = inv.scp1509s.new_player_sync();
    assert!(sync.iter().any(|(_, t, p)| *t == item::SCP1509 && p.first() == Some(&msg::NEW_PLAYER_FULL_RESYNC)));
}

use mirror_proto::{message_id, unbatch, unpack};
use sha2::{Digest, Sha256};
use sl_game::fpc::{SyncData, write_player_id};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::waypoints::Waypoints;
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer, ServerConfig};
use std::path::Path;
use std::sync::Arc;

struct GameplayFixture {
    server: MirrorServer,
    world: World,
    players: Players,
    session: Session,
    ready: Vec<(ConnectionId, String)>,
}
fn trace_data_root() -> PathBuf {
    std::env::var_os("SLRUSTED_TEST_DATA").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        PathBuf::from,
    )
}
fn trace_fixture(root: &Path) -> GameplayFixture {
    let schema =
        Arc::new(sl_proto::Schema::load(&root.join("schema/schema.json")).expect("strict schema"));
    let templates = sl_proto::Templates::load(&schema, &root.join("world/identities.json"))
        .expect("strict identities");
    let facility = MapGenerator::new(
        &MapGenData::load(&root.join("world/mapgen.json")).expect("strict mapgen"),
    )
    .unwrap()
    .generate(12345);
    let roles: Vec<HumanRoleData> =
        serde_json::from_slice(&std::fs::read(root.join("world/roles.json")).unwrap()).unwrap();
    let mut rng = rand::thread_rng();
    let spawnpoints = RoleSpawnpoints::new(&roles, &facility, &mut rng);
    let waypoints = Waypoints::from_net_ids(vec![(100, [0.0; 3]), (101, [40.0, 0.0, 0.0])]);
    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let factory =
        PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap();
    let mut players = Players::new(factory, "salt".into());
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    let mut session = Session::new(
        SessionConfig::default(),
        schema,
        spawnpoints,
        waypoints,
        None,
        20,
    );
    session.set_rooms(sl_game::zones::Rooms::new(&facility));
    session.set_ragdolls(sl_game::damage::Ragdolls::new(&roles, &templates));
    let item_data =
        ItemData::parse(&std::fs::read_to_string(root.join("world/items.json")).unwrap()).unwrap();
    session.set_inventories(Inventories::new(item_data));
    for conn in 1..=4 {
        server.on_connected(conn, 0.0);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap()
            .unwrap();
        session.on_player_added(conn);
    }
    let ready: Vec<_> = (1..=4).map(|c| (c, format!("ID_Offline_{c}"))).collect();
    session.update(&players, &mut world, &mut server, &ready, 0.0);
    for (conn, kind) in [
        (1, role::CLASS_D),
        (2, role::SCIENTIST),
        (3, role::SCIENTIST),
        (4, role::SPECTATOR),
    ] {
        session.set_role(conn, kind, &players, &mut world, &mut server, 0.5, &mut rng);
    }
    let mut f = GameplayFixture {
        server,
        world,
        players,
        session,
        ready,
    };
    f.tick(0.7);
    f
}
fn received(server: &mut MirrorServer, now: f64) -> Vec<(ConnectionId, Vec<u8>)> {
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
impl GameplayFixture {
    fn tick(&mut self, now: f64) -> Vec<(ConnectionId, Vec<u8>)> {
        self.session.update(
            &self.players,
            &mut self.world,
            &mut self.server,
            &self.ready,
            now,
        );
        received(&mut self.server, now)
    }
}
fn trace_place(f: &mut GameplayFixture, conn: ConnectionId, pos: [f32; 3], now: f64) {
    assert!(f.session.teleport(conn, pos, &mut f.server, now));
    let data = SyncData {
        movement_state: 0,
        position: None,
        rotation: Some((0, 32768)),
        custom: false,
    };
    let mut w = NetworkWriter::new();
    data.write(&mut w);
    assert!(f.session.on_fpc_from_client(conn, w.as_bytes()));
}
fn trace_swing(
    f: &mut GameplayFixture,
    serial: u16,
    now: f64,
    candidates: &[ConnectionId],
    pos_a: [f32; 3],
    pos_b: [f32; 3],
) -> Vec<(ConnectionId, Vec<u8>)> {
    let send = |f: &mut GameplayFixture, payload: &[u8], at: f64| {
        let mut w = NetworkWriter::new();
        sl_game::firearms::write_autosync(&mut w, serial, item::SCP1509, payload);
        assert!(f.session.on_autosync(1, w.as_bytes(), at));
    };
    send(f, &[msg::ATTACK_TRIGGERED], now);
    let mut packets = f.tick(now);
    let execute = now + 0.4;
    // Serialize only actual nearby ordinary player positions. Exact glass
    // detections are server overlap; no invented object references.
    let mut w = NetworkWriter::new();
    w.write_u8(msg::ATTACK_PERFORMED);
    f.session
        .waypoints_relative(f.session.role(1).unwrap().position)
        .write(&mut w);
    for q in [0.0, 0.0, 0.0, 1.0] {
        w.write_f32(q);
    }
    let nearby: Vec<_> = candidates
        .iter()
        .zip([pos_a, pos_b])
        .filter(|(_, pos)| sl_game::geometry::length(*pos) < 1.8)
        .map(|(&conn, _)| conn)
        .collect();
    w.write_u8(nearby.len() as u8);
    for conn in nearby {
        write_player_id(&mut w, f.players.get(conn).unwrap().player_id);
        f.session
            .waypoints_relative(f.session.role(conn).unwrap().position)
            .write(&mut w);
    }
    send(f, w.as_bytes(), execute);
    packets.extend(f.tick(execute));
    packets.extend(received(&mut f.server, execute + 1.0 / 60.0 + 0.001));
    packets
}

#[derive(Debug, PartialEq, Eq)]
struct FeedbackTrace {
    owner: Vec<Vec<u8>>,
    observer: Vec<Vec<u8>>,
    owner_markers: usize,
    observer_markers: usize,
    owner_marker_payloads: Vec<Vec<u8>>,
    observer_marker_payloads: Vec<Vec<u8>>,
}

fn feedback_packets(packets: &[(ConnectionId, Vec<u8>)], serial: u16) -> FeedbackTrace {
    use sl_game::damage::HITMARKER;
    use sl_game::firearms::{AUTOSYNC_MESSAGE, read_autosync};
    let mut trace = FeedbackTrace {
        owner: Vec::new(),
        observer: Vec::new(),
        owner_markers: 0,
        observer_markers: 0,
        owner_marker_payloads: Vec::new(),
        observer_marker_payloads: Vec::new(),
    };
    for (receiver, bytes) in packets {
        if !matches!(*receiver, 1 | 4) {
            continue;
        }
        let (id, body) = unpack(bytes).expect("ordinary in-memory Mirror packet");
        if id == message_id(HITMARKER) {
            if *receiver == 1 {
                trace.owner_markers += 1;
                trace.owner_marker_payloads.push(body.to_vec());
            } else {
                trace.observer_markers += 1;
                trace.observer_marker_payloads.push(body.to_vec());
            }
        } else if id == message_id(AUTOSYNC_MESSAGE) {
            let (s, kind, payload) = read_autosync(body).unwrap();
            if s != serial
                || kind != item::SCP1509
                || !matches!(
                    payload.first().copied(),
                    Some(
                        msg::ATTACK_TRIGGERED
                            | msg::ATTACK_PERFORMED_HIT_FLESH
                            | msg::ATTACK_PERFORMED_HIT_WALL
                            | msg::ATTACK_PERFORMED_HIT_MISSED
                    )
                )
            {
                continue;
            }
            if *receiver == 1 {
                trace.owner.push(payload);
            } else {
                trace.observer.push(payload);
            }
        }
    }
    trace
}

/// Shared PB2 Viewmodel.OnCmdSent predicts at the trigger; successful final
/// ClientProcessRpcTemplate plays a world clip from IDENTICAL authored clip
/// references. Prediction was not serialized in either command. The direct
/// marker is separate expected feedback, not another stab source.
fn projected_owner_stab_clips(predicted_flesh: bool, final_feedback: &[Vec<u8>]) -> usize {
    usize::from(predicted_flesh)
        + final_feedback
            .iter()
            .filter(|payload| payload.as_slice() == [msg::ATTACK_PERFORMED_HIT_FLESH, 1])
            .count()
}

#[test]
#[ignore = "requires exact privately admitted PB2 roles/schema/world fixture"]
fn pb2_scp1509_owner_feedback_glass_and_secondary_trace() {
    let owner_audio_qa = std::env::var("SLRUSTED_SCP1509_OWNER_AUDIO_QA").as_deref() != Ok("0");
    let mut expected_marker = NetworkWriter::new();
    sl_game::damage::write_hitmarker(&mut expected_marker, 1.0);
    let root = trace_data_root();
    for (name, expected) in [
        (
            "roles.json",
            "ff51fea79307a98fa52b14cda5fa0e47644fac060d48e77304cde0f3db1754d4",
        ),
        (
            "items.json",
            "9fdb83c39c0cfb86b82ee192623f10110bca158a77bb5ad28f4c0296a1e83640",
        ),
        (
            "identities.json",
            "f6fd17d849fcdbf2dd916b5116360280252d70273c6da66b2b63cdf52c78dded",
        ),
    ] {
        let bytes = std::fs::read(root.join("world").join(name)).expect("strict fixture");
        assert_eq!(format!("{:x}", Sha256::digest(&bytes)), expected, "{name}");
    }
    let data: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("world/items.json")).unwrap()).unwrap();
    let authored = data["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["item_type"] == item::SCP1509)
        .unwrap();
    assert_eq!(authored["fields"]["MeleeDamage"].as_f64(), Some(50.0));
    assert_eq!(
        authored["fields"]["_secondaryTargetDamage"].as_f64(),
        Some(20.0)
    );
    let mut f = trace_fixture(&root);
    let serial = f
        .session
        .inventories_mut()
        .unwrap()
        .give(
            1,
            item::SCP1509,
            1,
            &f.players,
            &mut f.world,
            &mut f.server,
            1.0,
        )
        .unwrap();
    assert_eq!(
        f.session.on_select_item(
            1,
            &serial.to_le_bytes(),
            &f.players,
            &mut f.world,
            &mut f.server,
            1.1
        ),
        Some((serial, item::SCP1509))
    );
    f.tick(1.6);
    let schema = sl_proto::Schema::load(&root.join("schema/schema.json")).unwrap();
    let templates =
        sl_proto::Templates::load(&schema, &root.join("world/identities.json")).unwrap();
    let pane_template = templates.nested.get(&(
        "HCZ_EZ_Checkpoint Part".into(),
        "HCZ_EZ_Checkpoint Part/Checkpoint/Glass & Reflection Probes 1 1/Checkpoint Breakable Glass".into(),
    )).expect("exact PB2 checkpoint pane").clone();
    let component = pane_template
        .behaviour_index("MapGeneration.Spawnables.BreakableGlass")
        .unwrap();
    assert_eq!(
        pane_template.behaviours[component].settings["Health"].as_f64(),
        Some(45.0)
    );
    let broken_var = pane_template.behaviours[component]
        .sync_var_index("_isBroken")
        .unwrap();
    let pane_center = [0.75, 0.63, 0.8];
    let pane = f.world.spawn(
        &mut f.server,
        sl_game::objects::instantiate(&pane_template),
        None,
        1.7,
    );
    f.session.register_facility_object(
        pane,
        &pane_template,
        pane_center,
        [0.0, 0.0, 0.0, 1.0],
        None,
        &mut f.world,
    );
    let glass_physics = |occluded| {
        let mut names = vec![String::new(); 32];
        names[0] = "Default".into();
        names[14] = "Glass".into();
        let geometry = sl_physics::math::Affine([
            [0.08, 0.0, 0.0, pane_center[0]],
            [0.0, 0.7, 0.0, pane_center[1]],
            [0.0, 0.0, 0.4, pane_center[2]],
        ]);
        // Same net identity, even with multiple collider placements,
        // should receive one destructible damage application per swing.
        let mut placements = vec![(sl_physics::Shape::Box, geometry, 14, false, pane, 0); 2];
        if occluded {
            placements.push((
                sl_physics::Shape::Box,
                sl_physics::math::Affine([
                    [0.12, 0.0, 0.0, 0.375],
                    [0.0, 0.7, 0.0, 0.63],
                    [0.0, 0.0, 0.12, 0.4],
                ]),
                0,
                false,
                0,
                0,
            ));
        }
        sl_physics::PhysicsWorld::new(
            sl_physics::Layers {
                names,
                collision_matrix: vec![u32::MAX; 32],
            },
            Vec::new(),
            placements,
        )
    };
    let far = [5.0, 0.0, 5.0];
    let front = [0.0, 0.0, 1.05];
    let secondary = [-0.65, 0.0, 1.0];
    let mut errors = Vec::new();
    for (
        label,
        time,
        a,
        b,
        native_feedback,
        markers,
        primary_damage,
        secondary_damage,
        broken,
        glass,
    ) in [
        (
            "single target",
            2.0,
            front,
            far,
            msg::ATTACK_PERFORMED_HIT_FLESH,
            1usize,
            50.0f32,
            0.0f32,
            false,
            0,
        ),
        (
            "two targets",
            3.0,
            front,
            secondary,
            msg::ATTACK_PERFORMED_HIT_FLESH,
            2,
            50.0,
            20.0,
            false,
            0,
        ),
        (
            "beyond PB2 sphere",
            4.0,
            [0.0, 0.0, 2.8],
            far,
            msg::ATTACK_PERFORMED_HIT_MISSED,
            0,
            0.0,
            0.0,
            false,
            0,
        ),
        (
            "occluded glass",
            5.0,
            far,
            far,
            msg::ATTACK_PERFORMED_HIT_MISSED,
            0,
            0.0,
            0.0,
            false,
            1,
        ),
        (
            "glass first",
            6.0,
            far,
            far,
            msg::ATTACK_PERFORMED_HIT_FLESH,
            1,
            0.0,
            0.0,
            false,
            2,
        ),
        (
            "glass second",
            7.0,
            far,
            far,
            msg::ATTACK_PERFORMED_HIT_FLESH,
            1,
            0.0,
            0.0,
            false,
            2,
        ),
        (
            "glass and human",
            8.0,
            front,
            far,
            msg::ATTACK_PERFORMED_HIT_FLESH,
            2,
            50.0,
            0.0,
            true,
            2,
        ),
        (
            "broken glass",
            9.0,
            far,
            far,
            msg::ATTACK_PERFORMED_HIT_MISSED,
            0,
            0.0,
            0.0,
            true,
            2,
        ),
    ] {
        f.tick(time);
        if glass == 1 {
            f.session.set_physics(glass_physics(true), &f.world);
        }
        if label == "glass first" {
            f.session.set_physics(glass_physics(false), &f.world);
        }
        trace_place(&mut f, 1, [0.0; 3], time);
        trace_place(&mut f, 2, a, time);
        trace_place(&mut f, 3, b, time);
        for conn in [2, 3] {
            assert!(
                f.session
                    .set_health(conn, 100.0, &f.players, &mut f.server, time)
            );
        }
        received(&mut f.server, time);
        let before_a = f.session.health(2).unwrap().health;
        let before_b = f.session.health(3).unwrap().health;
        let native_predicted_flesh =
            label == "single target" || label == "two targets" || label == "glass and human";
        let packets = trace_swing(&mut f, serial, time, &[2, 3], a, b);
        let actual = feedback_packets(&packets, serial);
        let expected = vec![
            vec![msg::ATTACK_TRIGGERED],
            vec![
                native_feedback,
                u8::from(native_feedback == msg::ATTACK_PERFORMED_HIT_FLESH),
            ],
        ];
        let mut expected_owner = expected.clone();
        if owner_audio_qa && native_feedback == msg::ATTACK_PERFORMED_HIT_FLESH {
            expected_owner[1][1] = 0;
        }
        let hp2 = f.session.health(2).unwrap().health;
        let hp3 = f.session.health(3).unwrap().health;
        let pane_broken = f.world.get(pane).unwrap().components[component]
            .state()
            .sync_vars
            .get(broken_var)
            == [1];
        eprintln!(
            "1509 {label} t={time:.2}: HP2 {before_a:.1}->{hp2:.1}, HP3 {before_b:.1}->{hp3:.1}; glass broken={pane_broken}; {actual:?}; projected owner stab clips={} if local prediction hit, {} if no local hit",
            projected_owner_stab_clips(native_predicted_flesh, &actual.owner),
            projected_owner_stab_clips(false, &actual.owner)
        );
        if actual.owner != expected_owner
            || actual.observer != expected
            || actual.owner_markers != markers
            || actual.observer_markers != 0
            || actual.owner_marker_payloads != vec![expected_marker.as_bytes().to_vec(); markers]
            || !actual.observer_marker_payloads.is_empty()
        {
            errors.push(format!("{label}: expected owner {expected_owner:?}, observer {expected:?}, owner markers {markers}, observer markers 0; actual {actual:?}"));
        }
        if (before_a - hp2 - primary_damage).abs() > 0.05
            || (before_b - hp3 - secondary_damage).abs() > 0.05
            || pane_broken != broken
        {
            errors.push(format!("{label}: expected damage ({primary_damage},{secondary_damage}) broken={broken}; actual ({},{}) broken={pane_broken}",before_a-hp2,before_b-hp3));
        }
        if label == "single target" {
            // A/B model only. The QA experiment removes one world clip for
            // an already predicted hit, but also removes late flesh feedback
            // when local prediction missed. Marker payload stays identical.
            assert_eq!(
                projected_owner_stab_clips(true, &actual.owner),
                if owner_audio_qa { 1 } else { 2 }
            );
            assert_eq!(
                projected_owner_stab_clips(false, &actual.owner),
                if owner_audio_qa { 0 } else { 1 }
            );
        }
    }
    assert!(
        errors.is_empty(),
        "ordinary PB2 SCP1509 trace divergences: {errors:#?}"
    );
}
