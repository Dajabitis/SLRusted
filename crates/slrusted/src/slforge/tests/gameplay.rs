//! Installed SDK gameplay and custom-item regressions against Greenfield.
use super::*;
use sl_plugin_api::PluginCommandQuery;

#[test]
#[ignore = "run slforge/tests/run-gameplay.ps1 with the .NET 10 nethost"]
fn managed_gameplay_round_trip() {
    use sl_game::player::{PlayerConfig, PlayerFactory};
    use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
    use sl_mapgen::{MapGenData, MapGenerator};
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let data = std::env::var_os("SLRUSTED_TEST_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"));
    let files = [
        "schema/schema.json",
        "world/identities.json",
        "world/mapgen.json",
        "world/roles.json",
    ]
    .map(|name| data.join(name));
    if let Some(missing) = files.iter().find(|p| !p.exists()) {
        assert_ne!(
            std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
            Ok("1"),
            "missing {}",
            missing.display()
        );
        eprintln!("skipped: missing {}", missing.display());
        return;
    }
    let schema = Arc::new(sl_proto::Schema::load(&files[0]).unwrap());
    let templates = sl_proto::Templates::load(&schema, &files[1]).unwrap();
    let facility = MapGenerator::new(&MapGenData::load(&files[2]).unwrap())
        .unwrap()
        .generate(12345);
    let roles: Vec<HumanRoleData> =
        serde_json::from_slice(&std::fs::read(&files[3]).unwrap()).unwrap();
    let spawnpoints = RoleSpawnpoints::new(&roles, &facility, &mut rand::thread_rng());
    let factory =
        PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap();
    let mut players = Players::new(factory, "offline".into());
    let mut world = World::new();
    let mut server = MirrorServer::new(Default::default());
    let mut doors = Doors::new(schema.clone());
    let mut session = Session::new(
        Default::default(),
        schema,
        spawnpoints,
        Default::default(),
        None,
        20,
    );
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    let conn = 1;
    server.on_connected(conn, 0.0);
    server.set_ready(conn);
    players
        .on_add_player(&mut world, &mut server, conn, 0.0)
        .unwrap();
    session.on_player_added(conn);
    let root = PathBuf::from(std::env::var_os("SLFORGE_GAMEPLAY_FIXTURE").expect("fixture root"));
    let scope = ManagedScope {
        plugins: root.join("plugins"),
        dependencies: vec![],
        configs: root.join("configs"),
        data: root.join("data"),
        embedded_root: None,
    };
    let settings = SlForgeSettings {
        dotnet_root: None,
        enabled: true,
        mode: Default::default(),
        host: std::env::var_os("SLFORGE_GAMEPLAY_HOST")
            .expect("managed host")
            .into(),
        nethost: std::env::var_os("SLFORGE_NETHOST").expect("nethost").into(),
        plugins: scope.plugins.clone(),
    };
    let mut runtime = Runtime::start(&settings, vec![scope], &mut server).expect("start runtime");
    assert!(runtime.greenfield.is_some());
    macro_rules! operator {
        ($command:literal) => {
            assert!(runtime.command_with_game_api(
                $command,
                &mut session,
                &mut world,
                &mut doors,
                &mut server,
                &players,
                1.0,
            ));
        };
    }
    // Retiring a generation must discard its queued command before any mutation.
    assert!(runtime.has_pending_work());
    operator!("slforge reload roundtrip");
    assert!(runtime.has_pending_work());
    operator!("slforge unload roundtrip");
    assert!(!runtime.has_pending_work());
    operator!("slforge load roundtrip");
    assert!(runtime.has_pending_work());
    runtime.command_with_game_api(
        "slforge drain",
        &mut session,
        &mut world,
        &mut doors,
        &mut server,
        &players,
        1.0,
    );
    assert!(!runtime.has_pending_work());
    assert_eq!(
        session.role(conn).unwrap().role,
        sl_game::roles::role::SCIENTIST
    );
    assert_eq!(session.health(conn).unwrap().health, 73.0);
    assert_eq!(
        std::fs::read_to_string(root.join("data/roundtrip/verified")).unwrap(),
        "verified"
    );
    // A built-in miss offered on the event bus reaches the managed command handler.
    let mut attempt = sl_plugin_api::PluginCommandAttempt {
        name: "roundtrip-hello".into(),
        args: vec!["world".into()],
        sender_kind: sl_plugin_api::command_sender::SERVER_CONSOLE,
        connection_id: None,
        player_incarnation: 0,
        permissions: u64::MAX,
        permission_query: true,
        handled: false,
        response: None,
    };
    let PluginCommandQuery::Sticky(claim) =
        server.plugin_events().query_plugin_command(&mut attempt)
    else {
        panic!("managed plugin command did not claim the attempt");
    };
    assert_eq!(claim.execute().unwrap(), "hello world");
    // After unload the generation's registrations are gone: same attempt is unclaimed.
    operator!("slforge unload roundtrip");
    let mut after_unload = sl_plugin_api::PluginCommandAttempt {
        name: "roundtrip-hello".into(),
        args: vec!["world".into()],
        sender_kind: sl_plugin_api::command_sender::SERVER_CONSOLE,
        connection_id: None,
        player_incarnation: 0,
        permissions: u64::MAX,
        permission_query: true,
        handled: false,
        response: None,
    };
    assert!(matches!(
        server
            .plugin_events()
            .query_plugin_command(&mut after_unload),
        PluginCommandQuery::NoClaim
    ));
    runtime.shutdown();
}

/// Custom items lifecycle through the real Session: the managed fixture
/// registers/spawns/uses/destroys while this harness injects search and
/// use packets and drives reload + round restart (fresh Session).
#[test]
#[ignore = "run slforge/tests/run-gameplay.ps1 with the .NET 10 nethost"]
fn managed_custom_items_round_trip() {
    use mirror_proto::{NetworkWriter, message_id};
    use sl_game::inventory::{Inventories, ItemData, item};
    use sl_game::player::{PlayerConfig, PlayerFactory};
    use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
    use sl_mapgen::{MapGenData, MapGenerator};
    use sl_net::ConnectionId;
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let data = std::env::var_os("SLRUSTED_TEST_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"));
    let files = [
        "schema/schema.json",
        "world/identities.json",
        "world/mapgen.json",
        "world/roles.json",
        "world/items.json",
    ]
    .map(|name| data.join(name));
    if let Some(missing) = files.iter().find(|p| !p.exists()) {
        assert_ne!(
            std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
            Ok("1"),
            "missing {}",
            missing.display()
        );
        eprintln!("skipped: missing {}", missing.display());
        return;
    }
    let schema = Arc::new(sl_proto::Schema::load(&files[0]).unwrap());
    let templates = sl_proto::Templates::load(&schema, &files[1]).unwrap();
    let facility = MapGenerator::new(&MapGenData::load(&files[2]).unwrap())
        .unwrap()
        .generate(12345);
    let roles: Vec<HumanRoleData> =
        serde_json::from_slice(&std::fs::read(&files[3]).unwrap()).unwrap();
    let items_data = ItemData::parse(&std::fs::read_to_string(&files[4]).unwrap()).unwrap();
    let items_json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&files[4]).unwrap()).unwrap();
    let medkit_asset = items_json["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["item_type"].as_i64() == Some(i64::from(item::MEDKIT)))
        .unwrap()["pickup"]["asset_id"]
        .as_u64()
        .unwrap() as u32;
    let make_spawnpoints =
        |rng: &mut rand::rngs::ThreadRng| RoleSpawnpoints::new(&roles, &facility, rng);
    let factory =
        PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap();
    let mut players = Players::new(factory, "offline".into());
    let mut world = World::new();
    let mut server = MirrorServer::new(Default::default());
    let mut doors = Doors::new(schema.clone());
    let mut session = Session::new(
        Default::default(),
        schema.clone(),
        make_spawnpoints(&mut rand::thread_rng()),
        Default::default(),
        None,
        20,
    );
    session.set_inventories(Inventories::new(items_data.clone()));
    session.add_pickup_template(
        item::MEDKIT,
        templates.prefabs[&medkit_asset].clone(),
        Some(1.0),
    );
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    let mut ready: Vec<(ConnectionId, String)> = Vec::new();
    for conn in [1, 2] {
        server.on_connected(conn, 0.0);
        server.set_ready(conn);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap();
        session.on_player_added(conn);
        ready.push((conn, format!("ID_Offline_{conn}")));
    }
    session.force_start(&mut world, 0.0);
    let mut rng = rand::thread_rng();
    for conn in [1, 2] {
        session.set_role(
            conn,
            sl_game::roles::role::SCIENTIST,
            &players,
            &mut world,
            &mut server,
            1.0,
            &mut rng,
        );
    }
    let root =
        PathBuf::from(std::env::var_os("SLFORGE_CUSTOMITEMS_FIXTURE").expect("fixture root"));
    let scope = ManagedScope {
        plugins: root.join("plugins"),
        dependencies: vec![],
        configs: root.join("configs"),
        data: root.join("data"),
        embedded_root: None,
    };
    let settings = SlForgeSettings {
        dotnet_root: None,
        enabled: true,
        mode: Default::default(),
        host: std::env::var_os("SLFORGE_GAMEPLAY_HOST")
            .expect("managed host")
            .into(),
        nethost: std::env::var_os("SLFORGE_NETHOST").expect("nethost").into(),
        plugins: scope.plugins.clone(),
    };
    let mut runtime = Runtime::start(&settings, vec![scope], &mut server).expect("start runtime");
    let log_path = root.join("data/custom-items-fixture/ci-log.txt");
    let read_log = |path: &Path| -> Vec<String> {
        std::fs::read_to_string(path)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    };
    let drain = |runtime: &mut Runtime,
                 session: &mut Session,
                 world: &mut World,
                 doors: &mut Doors,
                 server: &mut MirrorServer,
                 players: &Players,
                 now: f64| {
        // Owner work is capped per drain (8 callbacks / 0.5 ms); loop
        // until the queue is empty so phases never starve silently.
        for _ in 0..16 {
            runtime.command_with_game_api(
                "slforge drain",
                session,
                world,
                doors,
                server,
                players,
                now,
            );
            if !runtime.has_pending_work() {
                break;
            }
        }
    };
    let mut now = 2.0;
    // Phase 0: register, spawn A+B, set states, drop B (plugin-side).
    drain(
        &mut runtime,
        &mut session,
        &mut world,
        &mut doors,
        &mut server,
        &players,
        now,
    );
    let log = read_log(&log_path);
    let p0 = log
        .iter()
        .find(|l| l.starts_with("p0:"))
        .unwrap_or_else(|| panic!("phase0 missing, log: {log:?}"))
        .clone();
    let p0: Vec<&str> = p0.split(':').collect();
    let serial_a: u16 = p0[1].parse().unwrap();
    let generation_a: u64 = p0[2].parse().unwrap();
    let serial_b: u16 = p0[3].parse().unwrap();
    let generation_b: u64 = p0[4].parse().unwrap();
    assert_eq!(
        session.custom_item_info(serial_b, generation_b),
        Some(("fixture:tonic".into(), "charged:2".into()))
    );
    let fx_fields = |lines: &[String], marker: &str| -> Vec<u64> {
        let rows: Vec<_> = lines
            .iter()
            .filter_map(|line| line.strip_prefix(marker))
            .collect();
        assert_eq!(rows.len(), 1, "expected exactly one {marker} in {lines:?}");
        rows[0].split(':').map(|s| s.parse().unwrap()).collect()
    };
    let owners = fx_fields(&log, "fx-players:");
    assert_eq!(log.iter().filter(|l| *l == "fx-cancel").count(), 1);
    assert!(log.contains(&format!("fx-removed:1:{}:Manual", owners[0])));
    assert_eq!(
        log.iter().filter(|l| l.starts_with("fx-applied:")).count(),
        2
    );
    // Player 2 picks B up through the real search path.
    let p1_pos = session.role(1).unwrap().position;
    assert!(session.teleport(2, p1_pos, &mut server, now));
    let search_pickup = |session: &mut Session,
                         world: &mut World,
                         server: &mut MirrorServer,
                         players: &Players,
                         ready: &[(ConnectionId, String)],
                         conn: ConnectionId,
                         serial: u16,
                         now: &mut f64| {
        let net_id = session
            .pickup_views(world)
            .into_iter()
            .find(|view| view.serial == serial)
            .map(|view| view.net_id)
            .unwrap_or_else(|| panic!("no pickup for serial {serial}"));
        let mut request = NetworkWriter::new();
        request.write_u8(7);
        request.write_u32(net_id);
        request.write_f64(*now);
        request.write_f64(*now);
        assert!(session.on_search(
            conn,
            message_id(sl_game::pickups::SEARCH_REQUEST),
            request.as_bytes(),
            world,
            server,
            *now,
        ));
        for _ in 0..60 {
            *now += 0.1;
            let tick = *now;
            session.update(players, world, server, ready, tick);
            if session
                .inventory_items(conn)
                .iter()
                .any(|&(s, _)| s == serial)
            {
                return;
            }
        }
        panic!("search did not complete for serial {serial}");
    };
    search_pickup(
        &mut session,
        &mut world,
        &mut server,
        &players,
        &ready,
        2,
        serial_b,
        &mut now,
    );
    assert_eq!(
        session.custom_item_info(serial_b, generation_b),
        Some(("fixture:tonic".into(), "charged:2".into()))
    );
    let step_command = |server: &mut MirrorServer| {
        let mut attempt = sl_plugin_api::PluginCommandAttempt {
            name: "ci-step".into(),
            args: vec![],
            sender_kind: sl_plugin_api::command_sender::SERVER_CONSOLE,
            connection_id: None,
            player_incarnation: 0,
            permissions: u64::MAX,
            permission_query: true,
            handled: false,
            response: None,
        };
        let PluginCommandQuery::Sticky(claim) =
            server.plugin_events().query_plugin_command(&mut attempt)
        else {
            panic!("ci-step command not claimed");
        };
        claim.execute().unwrap();
    };
    // Phase 1 (plugin): transfer verified, player 2 killed (B drops).
    let p2_pos = session.role(2).unwrap().position;
    step_command(&mut server);
    drain(
        &mut runtime,
        &mut session,
        &mut world,
        &mut doors,
        &mut server,
        &players,
        now,
    );
    let log1 = read_log(&log_path);
    assert!(
        log1.iter().any(|l| l == "p1"),
        "phase1 missing, log: {log1:?}"
    );
    assert_eq!(
        session.custom_item_info(serial_b, generation_b),
        Some(("fixture:tonic".into(), "charged:2".into())),
        "B survives player 2 death"
    );
    assert!(log1.contains(&format!("fx-removed:2:{}:RoleChanged", owners[1])));
    // Player 1 reclaims B, then really uses (consumes) A.
    assert!(session.teleport(1, p2_pos, &mut server, now));
    search_pickup(
        &mut session,
        &mut world,
        &mut server,
        &players,
        &ready,
        1,
        serial_b,
        &mut now,
    );
    let _ = session.plugin_damage(1, 80.0, None, 0, &players, &mut world, &mut server, now);
    assert!(
        session
            .on_select_item(
                1,
                &serial_a.to_le_bytes(),
                &players,
                &mut world,
                &mut server,
                now,
            )
            .is_some()
            || session
                .inventory_items(1)
                .iter()
                .find(|&&(s, _)| s == serial_a)
                .is_some_and(|_| {
                    session
                        .inventories()
                        .and_then(|inv| inv.current(1))
                        .is_some_and(|(s, _)| s == serial_a)
                })
    );
    assert!(session.on_usable(
        1,
        &[0, (serial_a & 0xff) as u8, (serial_a >> 8) as u8],
        &mut server,
        now,
    ));
    for _ in 0..50 {
        now += 0.1;
        let tick = now;
        session.update(&players, &mut world, &mut server, &ready, tick);
    }
    assert_eq!(
        session.custom_item_info(serial_a, generation_a),
        None,
        "A consumed by real medkit use"
    );
    // ItemUseCompleted queued owner work. Baseline is after vanilla healing;
    // the additional HP must come from the two independent custom stacks.
    let hp = session.health(1).unwrap().health;
    assert!(
        hp > 20.0 && hp <= 90.0,
        "target still wounded after medkit: {hp}"
    );
    drain(
        &mut runtime,
        &mut session,
        &mut world,
        &mut doors,
        &mut server,
        &players,
        now,
    );
    let stacks = fx_fields(&read_log(&log_path), "fx-use:");
    let inc = session.plugin_player_incarnation(1);
    assert_eq!(
        session.custom_effect_generations(1, inc, "fixture:regen"),
        stacks
    );
    for (elapsed, healed) in [(0.25, 0.0), (0.50, 6.0), (1.0, 10.0)] {
        session.update(&players, &mut world, &mut server, &ready, now + elapsed);
        assert_eq!(
            session.health(1).unwrap().health,
            hp + healed,
            "regen at {elapsed}"
        );
    }
    now += 1.0;
    assert!(
        session
            .custom_effect_generations(1, inc, "fixture:regen")
            .is_empty()
    );
    let tick_log = read_log(&log_path);
    assert!(tick_log.contains(&"fx-reentry-rejected".to_string()));
    for (&generation, expected_ticks) in stacks.iter().zip([2, 1]) {
        assert_eq!(
            tick_log
                .iter()
                .filter(|l| **l == format!("fx-tick:1:{generation}"))
                .count(),
            expected_ticks
        );
        assert_eq!(
            tick_log
                .iter()
                .filter(|l| **l == format!("fx-removed:1:{generation}:Expired"))
                .count(),
            1
        );
    }
    // Phase 2 (plugin): stale A rejected, B destroyed, C spawned.
    step_command(&mut server);
    drain(
        &mut runtime,
        &mut session,
        &mut world,
        &mut doors,
        &mut server,
        &players,
        now,
    );
    for _ in 0..3 {
        now += 0.1;
        let tick = now;
        session.update(&players, &mut world, &mut server, &ready, tick);
    }
    let log = read_log(&log_path);
    let p2 = log
        .iter()
        .find(|l| l.starts_with("p2:"))
        .unwrap_or_else(|| panic!("phase2 missing, log: {log:?}"))
        .clone();
    let p2: Vec<&str> = p2.split(':').collect();
    let serial_c: u16 = p2[1].parse().unwrap();
    let generation_c: u64 = p2[2].parse().unwrap();
    assert!(log.iter().any(|l| l == &format!("removed:1:{serial_b}:4")));
    assert!(
        log.iter()
            .any(|l| l == &format!("use-completed:1:{serial_a}"))
    );
    let old_fx = fx_fields(&log, "fx-reload:");
    assert!(
        session
            .custom_effect_info(1, old_fx[0], old_fx[1])
            .is_some()
    );
    // Reload through the production console path (publishes the game API,
    // so unload cleanup destroys C before the new generation activates).
    runtime.command_with_game_api(
        "slforge reload custom-items-fixture",
        &mut session,
        &mut world,
        &mut doors,
        &mut server,
        &players,
        now,
    );
    drain(
        &mut runtime,
        &mut session,
        &mut world,
        &mut doors,
        &mut server,
        &players,
        now,
    );
    let log3 = read_log(&log_path);
    assert!(
        log3.iter().any(|l| l.starts_with("p3:")),
        "phase3 missing, log: {log3:?}"
    );
    assert_eq!(
        session.custom_item_info(serial_c, generation_c),
        None,
        "reload cleanup destroyed C"
    );
    assert_eq!(session.custom_item_type_of(serial_c), None);
    assert!(
        session
            .custom_effect_info(1, old_fx[0], old_fx[1])
            .is_none()
    );
    let restart_fx = fx_fields(&log3, "fx-restart:");
    assert_ne!(restart_fx[0], old_fx[1]);
    assert_ne!(restart_fx[1], old_fx[2]);
    assert!(session.custom_effect_info(1, inc, restart_fx[0]).is_some());
    // Restart: fresh Session on the same server/bus; old handles die.
    step_command(&mut server);
    let mut restarted = Session::new(
        Default::default(),
        schema.clone(),
        make_spawnpoints(&mut rand::thread_rng()),
        Default::default(),
        None,
        20,
    );
    restarted.set_inventories(Inventories::new(items_data.clone()));
    restarted.carry_custom_item_types(&mut session);
    restarted.carry_custom_effect_types(&mut session);
    session.drain_pending_events(&mut server, &players);
    restarted.on_player_added(1);
    restarted.set_role(
        1,
        sl_game::roles::role::SCIENTIST,
        &players,
        &mut world,
        &mut server,
        now,
        &mut rng,
    );
    drain(
        &mut runtime,
        &mut restarted,
        &mut world,
        &mut doors,
        &mut server,
        &players,
        now,
    );
    let log4 = read_log(&log_path);
    assert!(
        log4.iter().any(|l| l == "p4"),
        "phase4 missing, log: {log4:?}"
    );
    assert_eq!(restarted.custom_item_info(serial_c, generation_c), None);
    let fresh = fx_fields(&log4, "fx-fresh:");
    assert_ne!(fresh[0], restart_fx[0]);
    assert!(log4.contains(&format!("fx-removed:1:{}:RoundRestarted", restart_fx[0])));
    assert!(log4.contains(&format!("fx-removed:1:{}:OwnerUnloaded", fresh[0])));
    // Exercise the real unload command while game access is published.
    let unload = fx_fields(&log4, "fx-unload:");
    assert!(
        restarted
            .custom_effect_info(1, unload[0], unload[1])
            .is_some()
    );
    runtime.command_with_game_api(
        "slforge unload custom-items-fixture",
        &mut restarted,
        &mut world,
        &mut doors,
        &mut server,
        &players,
        now,
    );
    assert!(
        restarted
            .custom_effect_info(1, unload[0], unload[1])
            .is_none()
    );
    assert!(
        restarted
            .register_custom_effect_type("fixture:regen", "replacement", 0.5)
            .is_ok()
    );
    let before = read_log(&log_path);
    assert!(
        restarted
            .apply_custom_effect(
                1,
                "fixture:regen",
                99.0,
                0.5,
                0.0,
                "",
                &players,
                &mut server
            )
            .is_some(),
        "unloaded listener no longer cancels"
    );
    restarted.update(&players, &mut world, &mut server, &ready, now + 0.5);
    assert_eq!(read_log(&log_path), before, "no callbacks after unload");
    runtime.shutdown();
}
