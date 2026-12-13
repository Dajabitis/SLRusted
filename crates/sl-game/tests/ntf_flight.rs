use std::{path::PathBuf, sync::Arc};

use sl_game::{
    objects::instantiate, respawn::Wave, session::Session, spawnpoints::RoleSpawnpoints,
    waypoints::Waypoints,
};
use sl_net::{MirrorServer, ServerConfig, world::World};
use sl_proto::{Schema, Templates};

struct Flight {
    session: Session,
    world: World,
    server: MirrorServer,
    players: sl_game::players::Players,
    id: u32,
    index: usize,
    field: usize,
    duration: f64,
}

fn fixture() -> Option<Flight> {
    let strict = std::env::var_os("SLRUSTED_STRICT_FIXTURES").is_some();
    let root = std::env::var_os("SLRUSTED_TEST_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"));
    let schema = root.join("schema/schema.json");
    let identities = root.join("world/identities.json");
    if !schema.exists() || !identities.exists() {
        assert!(!strict, "updated NTF fixtures required");
        return None;
    }
    let schema = Arc::new(Schema::load(&schema).unwrap());
    let script = "PlayerRoles.FirstPersonControl.Spawnpoints.SpawnSequences.NtfHelicopter.HelicopterSequenceAnimator";
    if !schema.behaviours.iter().any(|b| b.name == script) {
        assert!(!strict, "updated NTF fixtures required");
        return None;
    }
    let templates = Templates::load(&schema, &identities).unwrap();
    let (template, index) = templates
        .nested
        .values()
        .find_map(|t| t.behaviour_index(script).map(|i| (t, i)))
        .expect("regenerate identities.json for the NTF helicopter");
    let field = template.behaviours[index]
        .sync_var_index("_syncTime")
        .unwrap();
    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let id = world.spawn(&mut server, instantiate(template), None, 0.0);
    let players = sl_game::players::Players::new(
        sl_game::player::PlayerFactory::new(schema.clone(), &templates, Default::default(), 0)
            .unwrap(),
        "flight-test".into(),
    );
    let mut session = Session::new(
        Default::default(),
        schema,
        RoleSpawnpoints::new(&[], &Default::default(), &mut rand::thread_rng()),
        Waypoints::from_net_ids(Vec::new()),
        None,
        20,
    );
    session.register_facility_object(
        id,
        template,
        [0.0; 3],
        template.local_rotation,
        None,
        &mut world,
    );
    let settings = &template.behaviours[index].settings;
    let duration = settings["arrival_duration"].as_f64().unwrap()
        + settings["_serverAutoReturnTime"].as_f64().unwrap();
    Some(Flight {
        session,
        world,
        server,
        players,
        id,
        index,
        field,
        duration,
    })
}

#[test]
fn only_primary_ntf_updates_flight_time() {
    let Some(Flight {
        mut session,
        mut world,
        mut server,
        players,
        id,
        index,
        field,
        duration,
    }) = fixture()
    else {
        return;
    };
    session.trigger_wave_animation(Wave::Ntf, &mut world, &mut server, 42.25);
    session.trigger_wave_animation(Wave::NtfMini, &mut world, &mut server, 55.0);
    session.trigger_wave_animation(Wave::Chaos, &mut world, &mut server, 56.0);
    let state = world.get(id).unwrap().components[index].state();
    assert_eq!(state.sync_vars.get(field), 42.25_f64.to_le_bytes());
    let deadline = 42.25 + duration;
    session.update(&players, &mut world, &mut server, &[], deadline);
    let state = world.get(id).unwrap().components[index].state();
    assert_eq!(state.sync_vars.get(field), 42.25_f64.to_le_bytes());
    let now = deadline + 1.0 / 120.0;
    session.update(&players, &mut world, &mut server, &[], now);
    let state = world.get(id).unwrap().components[index].state();
    assert_eq!(state.sync_vars.get(field), (-now).to_le_bytes());
}

#[test]
fn rappelling_wave_waits_for_last_dummy_at_120_hz() {
    let Some(Flight {
        mut session,
        mut world,
        mut server,
        mut players,
        id,
        index,
        field,
        ..
    }) = fixture()
    else {
        return;
    };
    let mut ready = Vec::new();
    for i in 0..4 {
        let name = format!("NTF{i}");
        let (c, _) = players
            .spawn_dummy(&mut world, &mut server, &name, 0.0)
            .unwrap();
        session.on_player_added(c);
        session.set_role(
            c,
            sl_game::roles::role::SPECTATOR,
            &players,
            &mut world,
            &mut server,
            0.0,
            &mut rand::thread_rng(),
        );
        ready.push((c, name));
    }
    let arrival = 10.0_f64;
    session.trigger_wave_animation(Wave::Ntf, &mut world, &mut server, arrival);
    let count =
        session.force_spawn_wave(Wave::Ntf, &players, &mut world, &mut server, &ready, 24.1);
    assert!(count >= 2);
    let crew: Vec<_> = ready
        .iter()
        .map(|(c, _)| *c)
        .filter(|c| session.effect_intensity(*c, "Rappelling") == 1)
        .collect();
    assert_eq!(crew.len(), count);
    let waiting = session.role(crew[0]).unwrap().position;
    assert!(
        crew.iter()
            .all(|c| session.role(*c).unwrap().position == waiting && !session.can_interact(*c))
    );
    let c = crew[0];
    assert!(!session.on_fpc_from_client(c, &[]));
    assert!(!session.on_fpc_from_client(c, &[0, 0]));
    assert!(!session.on_usable(c, &[], &mut server, 24.1));
    let state = session.fpc_state(c).unwrap();
    let mut packet = mirror_proto::NetworkWriter::new();
    sl_game::fpc::SyncData {
        movement_state: state.movement_state,
        position: Some(sl_game::waypoints::RelativePosition {
            x: state.position.x.wrapping_add(1),
            ..state.position
        }),
        rotation: Some((150, 200)),
        custom: false,
    }
    .write(&mut packet);
    assert!(session.on_fpc_from_client(c, &packet.into_bytes()));
    let updated = session.fpc_state(c).unwrap();
    assert_eq!(updated.position, state.position);
    assert_eq!((updated.rot_h, updated.rot_v), (150, 200));
    let mut released = false;
    for tick in 0..1200 {
        let now = 24.1 + f64::from(tick) / 120.0;
        session.update(&players, &mut world, &mut server, &[], now);
        let state = world.get(id).unwrap().components[index].state();
        let value = state.sync_vars.get(field);
        if released {
            assert_eq!(value, (-now).to_le_bytes());
            let mut landings = Vec::new();
            for c in crew {
                let p = session.role(c).unwrap().position;
                assert_ne!(p, waiting);
                assert!(!landings.contains(&p));
                landings.push(p);
            }
            return;
        }
        assert_eq!(value, arrival.to_le_bytes());
        released = crew
            .iter()
            .all(|c| session.effect_intensity(*c, "Rappelling") == 0);
        if tick < 288 {
            assert!(!released);
        }
    }
    panic!("helicopter never departed");
}
