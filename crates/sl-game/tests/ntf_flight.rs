mod fixture_guard;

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
    ground_points: Vec<[f32; 3]>,
    waiting: [f32; 3],
    rope_toggle: f64,
}

fn fixture() -> Option<Flight> {
    fixture_with_rig(true)
}

fn fixture_with_rig(rig_available: bool) -> Option<Flight> {
    let root = std::env::var_os("SLRUSTED_TEST_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"));
    let schema_path = root.join("schema/schema.json");
    let identities = root.join("world/identities.json");
    if let Some(path) = [&schema_path, &identities]
        .into_iter()
        .find(|path| !path.exists())
    {
        fixture_guard::missing(path.display());
        return None;
    }
    let schema = Arc::new(Schema::load(&schema_path).unwrap());
    let script = "PlayerRoles.FirstPersonControl.Spawnpoints.SpawnSequences.NtfHelicopter.HelicopterSequenceAnimator";
    if !schema.behaviours.iter().any(|b| b.name == script) {
        fixture_guard::missing("updated NTF fixtures required");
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
    let spawner = template
        .behaviour_index("PlayerRoles.FirstPersonControl.Spawnpoints.SpawnSequences.NtfHelicopter.HelicopterSequenceSpawner")
        .expect("stock NTF spawner");
    let deployment = &template.behaviours[spawner].settings["deployment"];
    let ground_points: Vec<[f32; 3]> =
        serde_json::from_value(deployment["points"].clone()).unwrap();
    let ground_points = ground_points
        .into_iter()
        .map(|p| sl_game::geometry::rotate(template.local_rotation, p))
        .collect();
    let waiting: [f32; 3] = serde_json::from_value(deployment["waiting"].clone()).unwrap();
    let waiting = sl_game::geometry::rotate(template.local_rotation, waiting);
    let rope_toggle = deployment["motion"]["toggle"].as_f64().unwrap();
    let mut registration = template.clone();
    if !rig_available {
        assert!(
            registration.behaviours[spawner]
                .settings
                .remove("deployment")
                .is_some()
        );
    }
    session.register_facility_object(
        id,
        &registration,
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
        ground_points,
        waiting,
        rope_toggle,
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
        ..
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

#[test]
fn pb2_primary_ntf_uses_ground_until_ropes_are_deployed() {
    use sl_game::roles::{role, spawn_flags};

    // Each case gets an independent round/deployment; one eligible spectator
    // removes wave-ranking random choices from the assertions.
    for (rig_available, arrival, offset, expected_deployed) in [
        (true, false, 0.0, false),
        (true, true, -0.001, false),
        (true, true, 0.0, false),
        (true, true, 0.001, true),
        (false, true, 0.001, false),
    ] {
        let Some(mut f) = fixture_with_rig(rig_available) else {
            return;
        };
        assert_eq!(f.ground_points.len(), 14);
        assert_eq!(f.rope_toggle, 12.0);
        let (conn, _) = f
            .players
            .spawn_dummy(&mut f.world, &mut f.server, "NTF", 0.0)
            .unwrap();
        f.session.on_player_added(conn);
        f.session.set_role(
            conn,
            role::SPECTATOR,
            &f.players,
            &mut f.world,
            &mut f.server,
            0.0,
            &mut rand::thread_rng(),
        );
        let before = f.session.role(conn).unwrap().position;
        if arrival {
            f.session
                .trigger_wave_animation(Wave::Ntf, &mut f.world, &mut f.server, 10.0);
        }
        let now = 10.0 + f.rope_toggle + offset;
        let ready = [(conn, "NTF".to_owned())];
        assert_eq!(
            f.session.force_spawn_wave(
                Wave::Ntf,
                &f.players,
                &mut f.world,
                &mut f.server,
                &ready,
                now
            ),
            1,
        );
        let role = f.session.role(conn).unwrap();
        assert_eq!(
            role.spawn_flags & spawn_flags::SHOW_INTRO_SCREEN != 0,
            !expected_deployed
        );
        assert_eq!(
            f.session.effect_intensity(conn, "Rappelling"),
            u8::from(expected_deployed)
        );
        if expected_deployed {
            assert_eq!(role.position, f.waiting);
        } else if rig_available {
            assert!(
                f.ground_points.contains(&role.position),
                "{:?}",
                role.position
            );
            assert_ne!(role.position, f.waiting);
        } else {
            // Empty ordinary-role spawnpoints in this fixture retain prior position.
            assert_eq!(role.position, before);
        }
    }
}

#[test]
fn pb2_empty_primary_wave_cancels_auto_return_but_mini_does_not() {
    for wave in [Wave::Ntf, Wave::NtfMini] {
        let Some(mut f) = fixture() else {
            return;
        };
        let arrival = 10.0_f64;
        f.session
            .trigger_wave_animation(Wave::Ntf, &mut f.world, &mut f.server, arrival);
        assert_eq!(
            f.session.force_spawn_wave(
                wave,
                &f.players,
                &mut f.world,
                &mut f.server,
                &[],
                arrival + 1.0
            ),
            0,
        );
        let later = arrival + f.duration + 1.0;
        f.session
            .update(&f.players, &mut f.world, &mut f.server, &[], later);
        let state = f.world.get(f.id).unwrap().components[f.index].state();
        let expected = if wave == Wave::Ntf { arrival } else { -later };
        assert_eq!(state.sync_vars.get(f.field), expected.to_le_bytes());
    }
}
