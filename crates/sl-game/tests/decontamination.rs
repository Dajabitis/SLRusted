//! The LCZ decontamination over a generated facility: the announcements reach the zone, the
//! evacuation opens its checkpoints, the end locks the zone and its elevators and melts whoever
//! stayed inside; turning it off lifts all of that. Needs the extracted data (skipped otherwise).

use std::path::Path;
use std::sync::Arc;

use mirror_proto::{message_id, unbatch, unpack};
use sl_game::decontamination::{self, Status};
use sl_game::doors::{Doors, lock};
use sl_game::elevators::{ElevatorData, Elevators, group};
use sl_game::map::{apply_spawn_state, map_objects};
use sl_game::objects::instantiate;
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::role;
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::waypoints::Waypoints;
use sl_game::zones::{Rooms, zone};
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer, ServerConfig};
use sl_proto::ObjectTemplate;

/// The connections that got a `SubtitleMessage` since the last call.
fn subtitled(server: &mut MirrorServer, now: f64) -> Vec<ConnectionId> {
    server.broadcast(now, |_| Vec::new());
    let mut got = Vec::new();
    while let Some(tx) = server.poll_transmit() {
        for message in unbatch(&tx.data).unwrap().1 {
            let (id, _) = unpack(message).unwrap();
            if id == message_id(decontamination::SUBTITLE) && !got.contains(&tx.conn) {
                got.push(tx.conn);
            }
        }
    }
    got
}

/// `_decontaminationOverride`, the SyncVar (dirty bit 4) that also stops the client countdown.
fn decontamination_override(world: &World, template: &ObjectTemplate, net_id: u32) -> u8 {
    let component = template
        .behaviour_index(decontamination::COMPONENT)
        .expect("DecontaminationController");
    let variable = template.behaviours[component]
        .sync_var_index("_decontaminationOverride")
        .expect("DecontaminationController._decontaminationOverride");
    let object = world.get(net_id).expect("the controller object");
    object.components[component].state().sync_vars.get(variable)[0]
}

#[test]
fn lcz_is_evacuated_locked_and_decontaminated() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let paths = [
        "schema/schema.json",
        "world/identities.json",
        "world/mapgen.json",
        "world/elevators.json",
        "world/roles.json",
    ]
    .map(|p| root.join(p));
    if paths.iter().any(|p| !p.exists()) {
        eprintln!("skipped: extracted data missing");
        return;
    }
    let schema = Arc::new(sl_proto::Schema::load(&paths[0]).unwrap());
    let templates = sl_proto::Templates::load(&schema, &paths[1]).unwrap();
    let Some(controller) = templates
        .scene
        .iter()
        .find(|t| t.behaviour_index(decontamination::COMPONENT).is_some())
    else {
        panic!("no DecontaminationController in identities.json");
    };
    assert!(
        controller.behaviours[controller
            .behaviour_index(decontamination::COMPONENT)
            .unwrap()]
        .decontamination
        .len()
            > 1,
        "regenerate identities.json (extract.py ... identities)"
    );
    let facility = MapGenerator::new(&MapGenData::load(&paths[2]).unwrap())
        .unwrap()
        .generate(12345);
    let rooms = Rooms::new(&facility);
    let roles: Vec<HumanRoleData> =
        serde_json::from_str(&std::fs::read_to_string(&paths[4]).unwrap()).unwrap();

    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let controller_id = world.spawn(&mut server, instantiate(controller), None, 0.0);
    let (mut map, _) = map_objects(&facility, &templates);
    let mut clock = 0;
    apply_spawn_state(&schema, &mut map, &mut clock).unwrap();
    let mut doors = Doors::new(schema.clone());
    let mut elevators = Elevators::new(ElevatorData::load(&paths[3]).unwrap());
    let mut anchors = Vec::new();
    // LCZ checkpoint doors with a DoorEventOpenerExtension, and a plain LCZ opener door.
    let mut checkpoints = Vec::new();
    let mut plain = Vec::new();
    for o in map {
        let (t, p, r) = (o.template.clone(), o.world_position, o.world_rotation);
        let net_id = world.spawn(&mut server, o.object, None, 0.0);
        doors.add(net_id, &t, p, r);
        elevators.add_door(net_id, &t, p, r);
        if t.net_id_waypoint {
            anchors.push((net_id, p));
        }
        let opener = t
            .behaviours
            .iter()
            .find(|b| b.door.as_ref().is_some_and(|d| d.event_opener));
        if let Some(b) = opener
            && rooms.zone_at(p, None) == zone::LIGHT_CONTAINMENT
        {
            if b.script.ends_with("CheckpointDoor") {
                checkpoints.push(net_id);
            } else {
                plain.push(net_id);
            }
        }
    }
    assert!(!checkpoints.is_empty() && !plain.is_empty());
    elevators.spawn_chambers(
        &schema,
        &templates,
        &mut world,
        &mut server,
        &mut rand::thread_rng(),
        0.0,
    );

    let mut rng = rand::thread_rng();
    let mut session = Session::new(
        SessionConfig::default(),
        schema.clone(),
        RoleSpawnpoints::new(&roles, &facility, &mut rng),
        Waypoints::from_net_ids(anchors),
        None,
        20,
    );
    session.set_elevators(elevators);
    session.set_rooms(rooms);
    assert!(session.set_decontamination(controller_id, controller));

    let mut players = Players::new(
        PlayerFactory::new(schema, &templates, PlayerConfig::default(), 0).unwrap(),
        "salt".into(),
    );
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    let ready = [(1, "lcz".into()), (2, "hcz".into())];
    for conn in [1, 2] {
        server.on_connected(conn, 0.0);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap()
            .unwrap();
        session.on_player_added(conn);
    }

    // A controller disabled in the lobby must still start its clock when it is enabled after
    // the round has begun: the original's `ServersideSetup()` runs every frame.
    assert!(session.set_decontamination_status(Status::Disabled, &mut world, &mut doors));
    session.force_start(&mut world);
    let mut now = 1.0;
    session.update_map(&mut world, &mut doors, now);
    session.update(&players, &mut world, &mut server, &ready, now);
    assert!(session.round_started());
    assert!(session.decontamination().unwrap().elapsed(now).is_none());
    assert!(session.set_decontamination_status(Status::None, &mut world, &mut doors));
    session.update_map(&mut world, &mut doors, now);
    assert!(
        session.decontamination().unwrap().elapsed(now).is_some(),
        "RoundStartTime must be set by the next frame after the late enable"
    );

    // The round starts: RoundStartTime is set.
    while session.decontamination().unwrap().elapsed(now).is_none() {
        now += 0.1;
        session.update_map(&mut world, &mut doors, now);
        session.update(&players, &mut world, &mut server, &ready, now);
        assert!(now < 60.0, "the round did not start");
    }
    assert_eq!(
        decontamination_override(&world, controller, controller_id),
        0,
        "Idle: the override SyncVar starts at None"
    );
    let start = now;
    let lcz = facility
        .rooms
        .iter()
        .find(|r| r.zone == zone::LIGHT_CONTAINMENT)
        .unwrap()
        .position;
    let hcz = facility
        .rooms
        .iter()
        .find(|r| r.zone == zone::HEAVY_CONTAINMENT)
        .unwrap()
        .position;
    for (conn, role, at) in [(1, role::CLASS_D, lcz), (2, role::SCIENTIST, hcz)] {
        session.set_role(conn, role, &players, &mut world, &mut server, now, &mut rng);
        assert!(session.teleport(conn, [at[0], at[1] + 1.0, at[2]], &mut server, now));
    }
    let step = |session: &mut Session,
                world: &mut World,
                doors: &mut Doors,
                server: &mut MirrorServer,
                t: f64| {
        session.update_map(world, doors, t);
        session.update(&players, world, server, &ready, t);
    };
    step(
        &mut session,
        &mut world,
        &mut doors,
        &mut server,
        start + 1.0,
    );
    subtitled(&mut server, start + 1.0);

    // 0.7 minutes in: the first announcement, heard in the zone only.
    let t = start + 0.7 * 60.0 + 0.1;
    step(&mut session, &mut world, &mut doors, &mut server, t);
    assert_eq!(subtitled(&mut server, t), [1]);

    // 11.25 minutes in (one phase per frame): the zone's checkpoints open for the evacuation.
    let t = start + 11.25 * 60.0 + 0.1;
    for _ in 0..5 {
        step(&mut session, &mut world, &mut doors, &mut server, t);
    }
    for &d in &checkpoints {
        assert!(doors.target_states(&world, d).contains(&true));
        assert_ne!(doors.locks(&world, d) & lock::DECONT_EVACUATE, 0);
    }
    assert!(
        plain
            .iter()
            .all(|&d| doors.locks(&world, d) & lock::DECONT_EVACUATE == 0)
    );
    assert!(!session.decontamination().unwrap().is_decontaminating());

    // 11.75 minutes in: the lockdown, announced everywhere.
    let t = start + 11.75 * 60.0 + 0.1;
    step(&mut session, &mut world, &mut doors, &mut server, t);
    assert!(session.decontamination().unwrap().killing());
    assert_eq!(
        decontamination_override(&world, controller, controller_id),
        2,
        "the final phase sends the Forced override (SyncVar dirty bit 4)"
    );
    let heard = subtitled(&mut server, t);
    assert!(heard.contains(&1) && heard.contains(&2), "{heard:?}");
    for &d in checkpoints.iter().chain(&plain) {
        assert!(!doors.target_states(&world, d).contains(&true));
        let locks = doors.locks(&world, d);
        assert_ne!(locks & lock::DECONT_LOCKDOWN, 0);
        assert_eq!(locks & lock::DECONT_EVACUATE, 0);
    }
    assert_eq!(session.elevators().destination(group::LCZ_A01), Some(1));

    // A second later the zone check gives the effect; it ticks every second from then:
    // 100 / 10 = 10 damage, then 5 more each tick.
    let enabled = t + 1.05;
    step(&mut session, &mut world, &mut doors, &mut server, enabled);
    assert_eq!(session.health(1).unwrap().health, 100.0);
    step(
        &mut session,
        &mut world,
        &mut doors,
        &mut server,
        enabled + 1.0,
    );
    assert_eq!(session.health(1).unwrap().health, 90.0);
    step(
        &mut session,
        &mut world,
        &mut doors,
        &mut server,
        enabled + 2.0,
    );
    assert_eq!(session.health(1).unwrap().health, 75.0);
    assert_eq!(session.health(2).unwrap().health, 100.0);

    // Enabling it again (the override back to None) lifts the locks and the effect.
    assert!(session.set_decontamination_status(Status::None, &mut world, &mut doors));
    assert_eq!(
        decontamination_override(&world, controller, controller_id),
        0,
        "Cancelled: the same SyncVar cancels the client countdown; there is no RPC"
    );
    assert!(!session.decontamination().unwrap().killing());
    step(
        &mut session,
        &mut world,
        &mut doors,
        &mut server,
        enabled + 2.5,
    );
    for &d in checkpoints.iter().chain(&plain) {
        assert_eq!(
            doors.locks(&world, d) & (lock::DECONT_LOCKDOWN | lock::DECONT_EVACUATE),
            0
        );
    }
    step(
        &mut session,
        &mut world,
        &mut doors,
        &mut server,
        enabled + 4.0,
    );
    assert_eq!(session.health(1).unwrap().health, 75.0);
    assert_eq!(
        session.effect_intensity_for_test(1, "CustomPlayerEffects.Decontaminating"),
        0,
        "the gas effect is lifted by the cancel"
    );

    // A force after the cancel is a clean restart: the same one-second warm-up starts again,
    // without the stale effect or a doubled damage tick.
    assert!(session.set_decontamination_status(Status::Forced, &mut world, &mut doors));
    assert_eq!(
        decontamination_override(&world, controller, controller_id),
        2,
        "a restart sets the same override SyncVar again"
    );
    assert!(session.decontamination().unwrap().killing());
    step(
        &mut session,
        &mut world,
        &mut doors,
        &mut server,
        enabled + 5.0,
    );
    step(
        &mut session,
        &mut world,
        &mut doors,
        &mut server,
        enabled + 6.05,
    );
    assert!(
        session.effect_intensity_for_test(1, "CustomPlayerEffects.Decontaminating") > 0,
        "the gas effect is applied again after the warm-up"
    );
    assert_eq!(
        session.health(1).unwrap().health,
        75.0,
        "no damage before the first tick after the restart"
    );
    step(
        &mut session,
        &mut world,
        &mut doors,
        &mut server,
        enabled + 7.05,
    );
    assert_eq!(
        session.health(1).unwrap().health,
        65.0,
        "first tick after restart"
    );
    step(
        &mut session,
        &mut world,
        &mut doors,
        &mut server,
        enabled + 8.05,
    );
    assert_eq!(
        session.health(1).unwrap().health,
        50.0,
        "second tick after restart"
    );
    assert_eq!(session.health(2).unwrap().health, 100.0);

    // `Disabled` is the other cancellation value; both are written to the same SyncVar.
    assert!(session.set_decontamination_status(Status::Disabled, &mut world, &mut doors));
    assert_eq!(
        decontamination_override(&world, controller, controller_id),
        1
    );
    assert!(!session.decontamination().unwrap().killing());
    step(
        &mut session,
        &mut world,
        &mut doors,
        &mut server,
        enabled + 9.05,
    );
    assert_eq!(
        session.effect_intensity_for_test(1, "CustomPlayerEffects.Decontaminating"),
        0
    );
    assert_eq!(session.health(1).unwrap().health, 50.0);
}
