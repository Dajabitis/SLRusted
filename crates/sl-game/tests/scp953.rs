//! SCP-953 against a Class-D: spawns disguised with the disguise role's loadout, slash is
//! refused while disguised, damage while disguised converts to essence, revealing enables
//! the slash, and the fox-hunt pounce grapples a hexed victim (kill decision). Needs the
//! extracted data (skipped otherwise).

use std::path::Path;
use std::sync::Arc;

use mirror_proto::{NetworkReader, NetworkWriter, message_id, unbatch, unpack};
use sl_game::damage::{Attacker, DamageHandler, Ragdolls};
use sl_game::fpc::{SyncData, write_player_id};
use sl_game::inventory::{Inventories, ItemData, item};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::role;
use sl_game::scp953::Scp953Params;
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::stats::STAT_MESSAGE;
use sl_game::subroutines::SubroutineMessage;
use sl_game::waypoints::{RelativePosition, Waypoints};
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer, ServerConfig};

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

fn place(session: &mut Session, conn: ConnectionId, z: f32, rot_h: u16) {
    let data = SyncData {
        movement_state: 1,
        position: Some(RelativePosition {
            waypoint: 32,
            x: 0,
            y: 0,
            z: (z * 256.0) as i16,
            out_of_range: false,
        }),
        rotation: Some((rot_h, 32768)),
        custom: false,
    };
    let mut w = NetworkWriter::new();
    data.write(&mut w);
    assert!(session.on_fpc_from_client(conn, w.as_bytes()));
}

fn slash_payload(z: f32, targets: &[(i32, f32)]) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    RelativePosition {
        waypoint: 32,
        x: 0,
        y: 0,
        z: (z * 256.0) as i16,
        out_of_range: false,
    }
    .write(&mut w);
    for c in [0i8, 0, 0, 127] {
        w.write_i8(c);
    }
    for (id, tz) in targets {
        write_player_id(&mut w, *id);
        RelativePosition {
            waypoint: 32,
            x: 0,
            y: 0,
            z: (tz * 256.0) as i16,
            out_of_range: false,
        }
        .write(&mut w);
    }
    w.into_bytes()
}

struct Fixture {
    session: Session,
    players: Players,
    world: World,
    server: MirrorServer,
    params: Scp953Params,
    ready: Vec<(ConnectionId, String)>,
    rng: rand::rngs::ThreadRng,
    roles: Vec<HumanRoleData>,
}

/// Under `SLRUSTED_STRICT_FIXTURES=1` missing/invalid extracted data fails the
/// test instead of silently skipping it.
fn require(f: Option<Fixture>) -> Option<Fixture> {
    if f.is_none() {
        assert_ne!(
            std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
            Ok("1"),
            "missing SCP-953 fixtures"
        );
    }
    f
}

fn fixture() -> Option<Fixture> {
    fixture_inner(true, true)
}

/// A fixture without the pre-assigned SCP-953/Class-D roles (flag tests assign
/// their own), optionally without registering the SCP-953 params at all.
fn fixture_bare(with_params: bool) -> Option<Fixture> {
    fixture_inner(false, with_params)
}

fn fixture_inner(assign_roles: bool, with_params: bool) -> Option<Fixture> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let paths = [
        root.join("schema/schema.json"),
        root.join("world/identities.json"),
        root.join("world/mapgen.json"),
        root.join("world/roles.json"),
        root.join("world/disguises.json"),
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
    let roles: Vec<HumanRoleData> =
        serde_json::from_str(&std::fs::read_to_string(&paths[3]).unwrap()).unwrap();
    let disguises =
        serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(&paths[4]).unwrap())
            .ok()
            .and_then(|v| serde_json::from_value(v.get("disguises")?.clone()).ok())?;
    let params = Scp953Params::from_roles(&roles, disguises)?;
    let mut rng = rand::thread_rng();
    let spawnpoints = RoleSpawnpoints::new(&roles, &facility, &mut rng);
    let waypoints = Waypoints::from_net_ids(vec![(100, [0.0, 0.0, 0.0]), (101, [40.0, 0.0, 0.0])]);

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
    if with_params {
        session.set_scp953(params.clone());
    }
    session.set_ragdolls(Ragdolls::new(&roles, &templates));
    let items_json = std::fs::read_to_string(&paths[5]).unwrap();
    session.set_inventories(Inventories::new(ItemData::parse(&items_json).unwrap()));
    for conn in [1, 2] {
        server.on_connected(conn, 0.0);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap()
            .unwrap();
        session.on_player_added(conn);
    }
    session.set_nickname(1, "Fox".into());
    session.set_nickname(2, "Victim".into());
    let ready = vec![
        (1, "ID_Offline_1".to_owned()),
        (2, "ID_Offline_2".to_owned()),
    ];
    session.update(&players, &mut world, &mut server, &ready, 0.0);
    if assign_roles {
        session.set_role(
            1,
            role::SCP_953,
            &players,
            &mut world,
            &mut server,
            0.5,
            &mut rng,
        );
        session.set_role(
            2,
            role::CLASS_D,
            &players,
            &mut world,
            &mut server,
            0.5,
            &mut rng,
        );
    }
    Some(Fixture {
        session,
        players,
        world,
        server,
        params,
        ready,
        rng,
        roles,
    })
}

impl Fixture {
    fn command(&mut self, conn: ConnectionId, index: u8, payload: &[u8], now: f64) {
        let msg = SubroutineMessage {
            index,
            target: self.players.get(conn).unwrap().player_id,
            role: self.session.role(conn).unwrap().role,
            payload: payload.to_vec(),
        };
        let mut w = NetworkWriter::new();
        msg.write(&mut w);
        self.session
            .on_subroutine(
                conn,
                w.as_bytes(),
                &self.players,
                &mut self.world,
                &mut self.server,
                now,
            )
            .unwrap();
    }

    fn update(&mut self, now: f64) {
        self.session.update(
            &self.players,
            &mut self.world,
            &mut self.server,
            &self.ready,
            now,
        );
    }

    fn step_frames(&mut self, from: f64, frames: u32) {
        for frame in 1..=frames {
            self.update(from + f64::from(frame) / 60.0);
        }
    }

    fn messages(&mut self, now: f64) -> Vec<(ConnectionId, Vec<u8>)> {
        received(&mut self.server, now)
    }

    fn essence_synced(&mut self, now: f64) -> bool {
        self.messages(now).iter().any(|(_, m)| {
            if unpack(m).map_or(0, |(id, _)| id) != message_id(STAT_MESSAGE) {
                return false;
            }
            let (_, payload) = unpack(m).unwrap();
            NetworkReader::new(payload).read_u32().is_ok_and(|net_id| {
                let mut r = NetworkReader::new(payload);
                r.read_u32().unwrap();
                net_id != 0 && r.read_u8() == Ok(6)
            })
        })
    }

    /// Deal damage to the disguised 953 so essence conversion funds the reveal.
    fn fund_essence(&mut self, now: f64) {
        let attacker = Attacker {
            net_id: self.players.get(2).unwrap().net_id,
            player_id: self.players.get(2).unwrap().player_id,
            nickname: "Victim".into(),
            role: role::CLASS_D,
            unit_name_id: 0,
        };
        let handler = DamageHandler::scp953(
            attacker,
            1000.0,
            sl_game::damage::scp953_damage::SLASH,
            sl_game::waypoints::RelativePosition::NONE,
        );
        self.session.deal_damage(
            1,
            handler,
            Some(2),
            &self.players,
            &mut self.world,
            &mut self.server,
            now,
        );
    }

    /// Funds essence, waits out the spawn disguise cooldown (5 s), reveals and
    /// returns the time after the reveal transition completed.
    fn reveal(&mut self, now: f64) -> f64 {
        self.fund_essence(now);
        self.step_frames(now, 360);
        let cmd_at = now + 6.1;
        let mut payload = NetworkWriter::new();
        payload
            .write_i32(self.params.reveal_index as i32)
            .write_u8(sl_game::scp953::disguise_request::NORMAL);
        self.command(1, self.params.polymorphic, payload.as_bytes(), cmd_at);
        // Reveal transition (0.8 s) at 60 Hz frames.
        self.step_frames(cmd_at, 60);
        cmd_at + 1.0
    }
}

#[test]
fn spawn_disguised_slash_gated_until_reveal() {
    let Some(mut f) = require(fixture()) else {
        return;
    };
    place(&mut f.session, 1, 0.0, 0);
    place(&mut f.session, 2, 1.0, 32768);
    f.update(1.0);
    let victim_id = f.players.get(2).unwrap().player_id;
    let before = f.session.health(2).unwrap().health;
    // Disguised as a non-attack role: the slash is refused.
    f.command(
        1,
        f.params.slash,
        &slash_payload(0.0, &[(victim_id, 1.0)]),
        1.5,
    );
    f.update(1.6);
    assert_eq!(
        f.session.health(2).unwrap().health,
        before,
        "disguised slash must be refused"
    );
    // Essence stat (sync id 6) was synced on role change.
    assert!(f.essence_synced(1.6), "essence stat sync expected");
    // Fund essence via disguised damage, then reveal.
    let t = f.reveal(2.0);
    // Revealed slash lands for BaseDamage (30) on an unarmored Class-D.
    let before = f.session.health(2).unwrap().health;
    f.command(
        1,
        f.params.slash,
        &slash_payload(0.0, &[(victim_id, 1.0)]),
        t + 0.5,
    );
    f.update(t + 0.6);
    let after = f.session.health(2).unwrap().health;
    assert!(
        (before - after - 30.0).abs() < 0.01,
        "revealed slash damage: {before} -> {after}"
    );
}

#[test]
fn fox_hunt_pounce_grapple_kill_decision() {
    check_grapple_decision(
        sl_game::scp953::grapple_decision::KILL,
        sl_game::scp953::fate::ABANDONED,
    );
}

#[test]
fn fox_hunt_pounce_grapple_disguise_decision() {
    check_grapple_decision(
        sl_game::scp953::grapple_decision::DISGUISE,
        sl_game::scp953::fate::DISGUISED,
    );
}

fn check_grapple_decision(choice: u8, final_fate: u8) {
    let Some(mut f) = require(fixture()) else {
        return;
    };
    // Physics floor so the motor grounds the pounce (pattern from the SCP-939 tests).
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/world/colliders.json");
    if !path.exists() {
        assert_ne!(
            std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
            Ok("1"),
            "missing colliders.json for the SCP-953 motor test"
        );
        return;
    }
    let mut colliders = sl_physics::data::ColliderFile::load(&path).unwrap();
    let layer = colliders
        .layers
        .iter()
        .position(|name| name == "Default")
        .unwrap();
    colliders.prefabs.insert(
        "test:scp953-floor".into(),
        vec![
            serde_json::from_value(serde_json::json!({
                "layer": layer, "matrix": [1,0,0,0,0,1,0,0,0,0,1,0], "path": "floor",
                "shape": "box", "center": [0.0, -0.5, 0.0], "size": [30.0, 1.0, 30.0]
            }))
            .unwrap(),
        ],
    );
    let mut builder = sl_physics::data::WorldBuilder::new(&colliders);
    assert!(
        builder
            .add_prefab(
                "test:scp953-floor",
                [0.0; 3],
                sl_game::geometry::yaw_rotation(0.0),
                0,
                |_| 0
            )
            .unwrap()
    );
    f.session
        .set_physics(builder.build_with_dynamics().unwrap(), &f.world);

    let mut t = f.reveal(1.0);
    // A rotated movable waypoint over the arena: the grapple starts inside its
    // frame, and the yaw check below drags the victim out of it.
    const ROTATED_FRAME: u8 = 7;
    f.session.waypoints.set_movable(
        ROTATED_FRAME,
        [0.0, 0.0, 0.0],
        sl_game::geometry::yaw_rotation(90.0),
        [0.0, 0.0, 0.0],
        [20.0, 20.0, 20.0],
    );
    place(&mut f.session, 1, 0.0, 0);
    assert!(f.session.teleport(2, [0.0, 0.9, 2.0], &mut f.server, t));
    let y = sl_game::spawnpoints::base_role(&f.roles, i32::from(role::SCP_953))
        .unwrap()
        .movement
        .as_ref()
        .unwrap()
        .height
        * 0.5;
    assert!(f.session.teleport(1, [0.0, y, 0.0], &mut f.server, t));
    t += 0.1;
    f.update(t);
    // Fox hunt on: hexes the victim within 15 m on transition end (1 s).
    f.command(1, f.params.fox_hunt, &[], t);
    f.step_frames(t, 90);
    t += 1.5;
    assert!(
        f.session
            .effect_intensity_for_test(2, "CustomPlayerEffects.Hexed")
            > 0,
        "fox hunt must hex the victim in range"
    );
    // Fox hunt off (manual exit cooldown applies, transition 0.5 s).
    f.command(1, f.params.fox_hunt, &[], t);
    f.step_frames(t, 45);
    t += 0.75;
    // Charge the pounce (Zoom held) for the full 1.5 s.
    let mut hold = NetworkWriter::new();
    hold.write_bool(true).write_bool(false);
    f.command(1, f.params.pounce, hold.as_bytes(), t);
    f.step_frames(t, 110);
    t += 110.0 / 60.0;
    // Request the trigger (Shoot) while still holding.
    let mut req = NetworkWriter::new();
    req.write_bool(true).write_bool(true);
    f.command(1, f.params.pounce, req.as_bytes(), t);
    let victim_spawn_yaw = f.session.role(2).unwrap().yaw;
    // Drive forward in 60 Hz frames claiming pounce motion until the grapple lands.
    let mut grappled = false;
    for _ in 0..90 {
        t += 1.0 / 60.0;
        let cur = f.session.role(1).unwrap().position;
        let next = [cur[0], cur[1], cur[2] + 0.25];
        let mut packet = NetworkWriter::new();
        SyncData {
            movement_state: 1,
            position: Some(f.session.waypoints.relative(next)),
            rotation: None,
            custom: false,
        }
        .write(&mut packet);
        assert!(f.session.on_fpc_from_client(1, packet.as_bytes()));
        f.update(t);
        let _ = f.messages(t);
        if f.session
            .effect_intensity_for_test(2, "CustomPlayerEffects.Grappled")
            > 0
        {
            grappled = true;
            break;
        }
    }
    assert!(grappled, "pounce must grapple the hexed victim");
    t += 1.0 / 60.0;
    f.update(t);
    assert_eq!(
        f.session.role(2).unwrap().yaw,
        victim_spawn_yaw,
        "drag must not overwrite look"
    );
    // Live look (`FpcState.rot_h` via `view_yaw`), not the role snapshot above:
    // drag the victim out of the rotated movable waypoint into a static frame
    // and require the same world yaw afterwards.
    assert_eq!(
        f.session
            .waypoints
            .relative(f.session.role(2).unwrap().position)
            .waypoint,
        ROTATED_FRAME,
        "yaw regression must begin inside the rotated waypoint"
    );
    let yaw_before = f.session.view_yaw(2, f32::NAN);
    // Outside the 20 m waypoint but still over the 30 m test floor.
    assert!(f.session.teleport(1, [0.0, y, 12.0], &mut f.server, t));
    for _ in 0..90 {
        t += 1.0 / 60.0;
        f.update(t);
        let _ = f.messages(t);
        if f.session.role(2).unwrap().position == f.session.role(1).unwrap().position {
            break;
        }
    }
    assert_eq!(
        f.session.role(2).unwrap().position,
        f.session.role(1).unwrap().position,
        "drag must follow the attacker out of the rotated waypoint"
    );
    assert_ne!(
        f.session
            .waypoints
            .relative(f.session.role(2).unwrap().position)
            .waypoint,
        ROTATED_FRAME,
        "yaw regression must actually cross into a different waypoint"
    );
    let yaw_after = f.session.view_yaw(2, f32::NAN);
    let diff = (yaw_after - yaw_before).rem_euclid(360.0);
    assert!(
        diff < 0.5 || diff > 359.5,
        "world yaw changed across rotated waypoints: {yaw_before} -> {yaw_after}"
    );
    // Both choices kill the victim after the decision animation.
    let mut decision = NetworkWriter::new();
    decision
        .write_u8(sl_game::scp953::grapple_request::DECISION_MADE)
        .write_u8(choice);
    f.command(1, f.params.grapple, decision.as_bytes(), t + 0.1);
    let mut fates = Vec::new();
    for _ in 0..150 {
        t += 1.0 / 60.0;
        f.update(t);
        for (conn, m) in f.messages(t) {
            let (id, payload) = unpack(&m).unwrap();
            if conn == 2
                && id
                    == message_id(
                        "PlayerRoles.PlayableScps.Scp953.Scp953GrapplePhysicsSynchronizer+FateChangedMessage",
                    )
            {
                let mut r = NetworkReader::new(payload);
                fates.push((
                    r.read_u16().unwrap(),
                    r.read_u8().unwrap(),
                    r.read_u16().unwrap(),
                ));
            }
        }
    }
    assert_eq!(
        f.session.role(2).unwrap().role,
        role::SPECTATOR,
        "the grapple decision must kill the victim"
    );
    let body = f
        .session
        .ragdoll_infos()
        .find(|(_, info)| info.owner_player_id == f.players.get(2).unwrap().player_id)
        .expect("dead grapple victim's body")
        .1
        .serial;
    assert_ne!(body, 0);
    assert_eq!(fates.len(), 2, "one DraggedDead then one final fate");
    let sim = fates[0].0;
    assert_eq!(
        fates,
        [
            (sim, sl_game::scp953::fate::DRAGGED_DEAD, body),
            (sim, final_fate, body),
        ]
    );
}

/// Gives connection 1 a gun and reserve 9mm ammo as a Class-D, parked far away.
fn arm_class_d(f: &mut Fixture) {
    f.session.set_role(
        1,
        role::CLASS_D,
        &f.players,
        &mut f.world,
        &mut f.server,
        1.0,
        &mut f.rng,
    );
    let inv = f.session.inventories_mut().unwrap();
    inv.give(
        1,
        item::GUN_COM15,
        1,
        &f.players,
        &mut f.world,
        &mut f.server,
        1.1,
    )
    .unwrap();
    inv.give(
        1,
        item::AMMO_9,
        17,
        &f.players,
        &mut f.world,
        &mut f.server,
        1.1,
    )
    .unwrap();
    assert!(
        f.session
            .teleport(1, [500.0, 0.0, 500.0], &mut f.server, 1.2)
    );
}

#[test]
fn spawn_without_assign_inventory_preserves_items_and_reserve() {
    let Some(mut f) = require(fixture_bare(true)) else {
        return;
    };
    arm_class_d(&mut f);
    let before_items = f.session.inventories().unwrap().items(1);
    assert!(!before_items.is_empty(), "setup must hold a gun");
    // UseSpawnpoint only: the disguise applies (and teleports), inventory is untouched.
    f.session.set_role_with_flags(
        1,
        role::SCP_953,
        sl_game::roles::spawn_flags::USE_SPAWNPOINT
            | sl_game::roles::spawn_flags::SHOW_INTRO_SCREEN,
        &f.players,
        &mut f.world,
        &mut f.server,
        2.0,
        &mut f.rng,
    );
    assert_eq!(f.session.role(1).unwrap().role, role::SCP_953);
    assert_eq!(
        f.session.role(1).unwrap().spawn_flags,
        sl_game::roles::spawn_flags::USE_SPAWNPOINT
            | sl_game::roles::spawn_flags::SHOW_INTRO_SCREEN
    );
    let position = f.session.role(1).unwrap().position;
    assert_ne!(
        position,
        [500.0, 0.0, 500.0],
        "UseSpawnpoint must move the player to the disguise spawnpoint"
    );
    let inv = f.session.inventories().unwrap();
    assert_eq!(
        inv.items(1),
        before_items,
        "items must survive a spawn without AssignInventory"
    );
    assert_eq!(
        inv.reserve_ammo(1, item::AMMO_9),
        17,
        "reserve ammo must survive a spawn without AssignInventory"
    );
}

#[test]
fn spawn_without_use_spawnpoint_preserves_pose_but_still_assigns_a_disguise() {
    let Some(mut f) = require(fixture_bare(true)) else {
        return;
    };
    arm_class_d(&mut f);
    let yaw_before = f.session.view_yaw(1, f.session.role(1).unwrap().yaw);
    let old_gun = f
        .session
        .inventories()
        .unwrap()
        .items(1)
        .into_iter()
        .find(|(_, kind)| *kind == item::GUN_COM15)
        .unwrap();
    // Clear earlier traffic; check the disguise actually sent for this role change.
    let _ = f.messages(1.3);
    // AssignInventory runs, but the selected disguise must not move this player.
    f.session.set_role_with_flags(
        1,
        role::SCP_953,
        sl_game::roles::spawn_flags::ASSIGN_INVENTORY
            | sl_game::roles::spawn_flags::SHOW_INTRO_SCREEN,
        &f.players,
        &mut f.world,
        &mut f.server,
        2.0,
        &mut f.rng,
    );
    assert_eq!(f.session.role(1).unwrap().role, role::SCP_953);
    assert_eq!(
        f.session.role(1).unwrap().position,
        [500.0, 0.0, 500.0],
        "position must survive a spawn without UseSpawnpoint"
    );
    assert_eq!(
        f.session.role(1).unwrap().yaw,
        yaw_before,
        "view direction must survive a spawn without UseSpawnpoint"
    );
    assert_eq!(
        f.session.role(1).unwrap().spawn_flags,
        sl_game::roles::spawn_flags::ASSIGN_INVENTORY
            | sl_game::roles::spawn_flags::SHOW_INTRO_SCREEN
    );
    let owner = f.players.get(1).unwrap().player_id;
    let disguise_controller = f.params.disguise_controller;
    let active = f
        .messages(2.0)
        .into_iter()
        .find_map(|(conn, m)| {
            let (id, data) = unpack(&m).ok()?;
            if conn != 1 || id != message_id(sl_game::subroutines::SUBROUTINE_MESSAGE) {
                return None;
            }
            let rpc = SubroutineMessage::read(&mut NetworkReader::new(data)).ok()?;
            (rpc.target == owner && rpc.role == role::SCP_953 && rpc.index == disguise_controller)
                .then(|| NetworkReader::new(&rpc.payload).read_i32().unwrap() as usize)
        })
        .expect("disguise RPC to the owner");
    assert!(f.params.default_disguises().contains(&active));
    assert_ne!(active, f.params.reveal_index);
    assert!(!f.session.inventories().unwrap().items(1).contains(&old_gun));
}

#[test]
fn direct_assignment_without_params_is_inert() {
    let Some(mut f) = require(fixture_bare(false)) else {
        return;
    };
    // No disguise registry was registered with the session: a direct assignment
    // still sets the role (admin intent) but must not panic or grant abilities.
    f.session.set_role(
        1,
        role::SCP_953,
        &f.players,
        &mut f.world,
        &mut f.server,
        1.0,
        &mut f.rng,
    );
    assert_eq!(f.session.role(1).unwrap().role, role::SCP_953);
    f.update(1.5);
    f.command(1, 1, &[], 1.6);
    f.update(1.7);
    assert_eq!(f.session.role(1).unwrap().role, role::SCP_953);
}
