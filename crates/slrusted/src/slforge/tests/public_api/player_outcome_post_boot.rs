//! Actual native Session state with real Named/current managed event callbacks.
use super::*;
use sl_plugin_api::{PlayerDied, RoleChangeCompleted};

#[test]
#[ignore = "one process per exact installed product and pinned PB1"]
fn installed_player_outcomes_keep_native_order() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_PLAYER_OUTCOME_CASE").expect("arm");
    let requested = matches!(case.as_str(), "green" | "green-idle");
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_PLAYER_OUTCOME_POST")
            .ok()
            .as_deref(),
        requested.then_some("1")
    );
    let log = PathBuf::from(std::env::var_os("SLFORGE_PLAYER_OUTCOME_LOG").unwrap());
    assert!(log.is_absolute() && !log.exists() && log.parent().unwrap().is_dir());
    let read = || std::fs::read_to_string(&log).unwrap();
    assert!(matches!(
        case.as_str(),
        "green" | "green-idle" | "green-off"
    ));

    let (mut f, _) = Harness::with_map_options(false);
    f.connect();
    let attacker_conn = PLAYER + 1;
    let attacker_joined = f.connect_at(attacker_conn);
    let trace = Arc::new(Mutex::new(Vec::<String>::new()));
    let record = trace.clone();
    let role_sub = f
        .server
        .plugin_events()
        .subscribe::<RoleChangeCompleted>(move |v| {
            let reason = v
                .change_reason
                .as_bytes()
                .iter()
                .map(|b| format!("{b:02X}"))
                .collect::<String>();
            record.lock().unwrap().push(format!(
                "role;{};{};{};{};{};{};{};{reason}",
                v.connection_id,
                v.net_id,
                v.player_id,
                v.player_incarnation,
                v.previous_role,
                v.new_role,
                v.spawn_flags
            ));
        })
        .unwrap();
    let record = trace.clone();
    let death_sub = f
        .server
        .plugin_events()
        .subscribe::<PlayerDied>(move |v| {
            let attacker = v.attacker.map_or("-".to_owned(), |id| {
                format!(
                    "{id};{};{};{}",
                    v.attacker_net_id, v.attacker_player_id, v.attacker_incarnation
                )
            });
            record.lock().unwrap().push(format!(
                "death;{};{};{};{};{attacker};{};{};{:016X}",
                v.connection_id,
                v.net_id,
                v.player_id,
                v.player_incarnation,
                v.kind_tag,
                v.translation,
                f64::from(v.damage).to_bits()
            ));
        })
        .unwrap();
    fn role(f: &mut Harness, conn: i32, requested: i8) {
        f.session.set_role(
            conn,
            requested,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
            &mut rand::thread_rng(),
        );
        assert_eq!(f.session.role(conn).unwrap().role, requested);
    }
    f.session.set_role(
        attacker_conn,
        role::FACILITY_GUARD,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    );
    let attacker_epoch = f.session.plugin_player_incarnation(attacker_conn);
    assert!(attacker_epoch > 0);
    f.session.config.spawn_protect.enabled = false;
    let active = matches!(case.as_str(), "green");
    let setup_row = format!(
        "role;{};{};{};{};-1;{};255;646972656374",
        attacker_conn,
        attacker_joined.net_id,
        attacker_joined.player_id,
        attacker_epoch,
        role::FACILITY_GUARD
    );
    assert_eq!(
        std::mem::take(&mut *trace.lock().unwrap()).as_slice(),
        std::slice::from_ref(&setup_row)
    );
    let mut setup_witness = vec!["enable".to_owned()];
    if active {
        setup_witness.push(format!("typed;{setup_row}"));
    }
    assert_eq!(
        read().lines().collect::<Vec<_>>(),
        setup_witness.iter().map(String::as_str).collect::<Vec<_>>()
    );
    let setup_costs = f.runtime.take_cost_snapshot();
    let setup_costs = setup_costs
        .iter()
        .filter(|cost| matches!(cost.operation.as_str(), "role_changed" | "player_died"))
        .collect::<Vec<_>>();
    if active {
        assert_eq!(setup_costs.len(), 1);
        let cost = setup_costs[0];
        assert_eq!(
            (
                cost.plugin_id.as_str(),
                cost.operation.as_str(),
                cost.calls,
                cost.rejections,
                cost.dropped_records
            ),
            ("witness.local.player-outcome", "role_changed", 1, 0, 0)
        );
    } else {
        assert!(setup_costs.is_empty());
    }
    role(&mut f, PLAYER, role::CLASS_D);
    role(&mut f, PLAYER, role::CLASS_D); // original same-role completion
    let mut before_kill = Vec::new();
    for attacker in [Some(attacker_conn), None] {
        before_kill.push(f.session.plugin_player_incarnation(PLAYER));
        assert_eq!(
            f.session.plugin_damage(
                PLAYER,
                -1.0,
                attacker,
                16,
                &f.players,
                &mut f.world,
                &mut f.server,
                f.now
            ),
            Some(true)
        );
        assert_eq!(f.session.role(PLAYER).unwrap().role, role::SPECTATOR);
        assert!(f.session.health(PLAYER).is_none_or(|h| h.health == 0.0));
        assert_ne!(
            f.session.plugin_player_incarnation(PLAYER),
            *before_kill.last().unwrap()
        );
        if attacker.is_some() {
            role(&mut f, PLAYER, role::CLASS_D);
        }
    }
    // Provisional Mirror connection without a Players entry: still a real Session assignment.
    let handleless = PLAYER + 2;
    f.server.on_connected(handleless, f.now);
    assert!(f.players.get(handleless).is_none());
    role(&mut f, handleless, role::CLASS_D);
    let native = trace.lock().unwrap().clone();
    assert_eq!(
        native
            .iter()
            .map(|row| row.split(';').next().unwrap())
            .collect::<Vec<_>>(),
        [
            "role", "role", "death", "role", "role", "death", "role", "role"
        ]
    );
    for (index, present) in [(2, true), (5, false)] {
        let parts = native[index].split(';').collect::<Vec<_>>();
        assert_eq!(
            parts[4].parse::<u64>().unwrap(),
            before_kill[if present { 0 } else { 1 }]
        );
        assert_eq!(parts[5] != "-", present);
        if present {
            let identity = [
                attacker_conn.to_string(),
                attacker_joined.net_id.to_string(),
                attacker_joined.player_id.to_string(),
                attacker_epoch.to_string(),
            ];
            assert_eq!(&parts[5..9], &identity.each_ref().map(String::as_str));
        }
        assert_eq!(parts.last(), Some(&"BFF0000000000000"));
    }
    assert!(
        native
            .last()
            .unwrap()
            .starts_with(&format!("role;{handleless};0;0;"))
    );
    let mut expected = setup_witness;
    if active {
        for row in &native {
            expected.push(format!("typed;{row}"));
        }
    }
    assert_eq!(
        read().lines().collect::<Vec<_>>(),
        expected.iter().map(String::as_str).collect::<Vec<_>>()
    );
    let mut costs = f
        .runtime
        .take_cost_snapshot()
        .into_iter()
        .filter(|cost| matches!(cost.operation.as_str(), "role_changed" | "player_died"))
        .map(|cost| {
            assert_eq!(cost.plugin_id, "witness.local.player-outcome");
            assert_eq!((cost.rejections, cost.dropped_records), (0, 0));
            (cost.operation, cost.calls)
        })
        .collect::<Vec<_>>();
    costs.sort();
    if active {
        assert_eq!(
            costs,
            [
                ("player_died".to_owned(), 2),
                ("role_changed".to_owned(), 6)
            ]
        );
    } else {
        assert!(costs.is_empty());
    }
    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown);
    expected.push("disable".into());
    role(&mut f, PLAYER, role::CLASS_D);
    assert_eq!(trace.lock().unwrap().len(), native.len() + 1);
    assert!(f.runtime.take_cost_snapshot().is_empty());
    assert_eq!(
        read().lines().collect::<Vec<_>>(),
        expected.iter().map(String::as_str).collect::<Vec<_>>()
    );
    for id in [role_sub, death_sub] {
        assert!(f.server.plugin_events().unsubscribe(id));
    }
    println!(
        "PLAYER_OUTCOME_POST_PASS case={case} native={}",
        native.len()
    );
    for row in native {
        println!("PLAYER_OUTCOME_NATIVE {row}");
    }
}
