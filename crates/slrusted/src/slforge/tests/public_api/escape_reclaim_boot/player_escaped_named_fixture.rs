use super::*;
use sl_plugin_api::{PlayerEscaped, RoleChangeCompleted};

#[derive(Debug, PartialEq)]
enum Fact {
    Role(i32, u32, i32, u64, i8, i8),
    Escaped(i32, u32, i32, u64, i32, i32),
}

#[test]
#[ignore = "requires pinned PB1 data and Named PlayerEscaped witness; see test project's README"]
fn installed_named_escape_follows_real_role_commit() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_PLAYER_ESCAPED_NAMED_CASE").unwrap();
    let (backend, active) = super::super::player_transitions_boot::case_backend(&case);
    let log = PathBuf::from(std::env::var_os("SLFORGE_PLAYER_ESCAPED_NAMED_LOG").unwrap());
    assert!(log.is_absolute() && log.parent().unwrap().is_dir() && !log.exists());
    let (mut game, _) = Harness::with_managed_backend(false, backend);
    assert_eq!(game.runtime.host.is_some(), backend == ManagedBackend::Named);
    assert_eq!(game.runtime.greenfield.is_some(), backend == ManagedBackend::Greenfield);
    install_coin_asset(&mut game);
    let actor = game.connect();
    game.server.set_ready(PLAYER);

    let items = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&items);
    let drop = game
        .server
        .plugin_events()
        .subscribe(move |e: &mut ItemDropped| {
            sink.lock().unwrap().push(Observed::Drop(*e));
        })
        .unwrap();
    let sink = Arc::clone(&items);
    let pickup = game
        .server
        .plugin_events()
        .subscribe(move |e: &mut ItemPickedUp| {
            sink.lock().unwrap().push(Observed::Pickup(*e));
        })
        .unwrap();

    let facts = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&facts);
    let (actor_net, actor_player) = (actor.net_id, actor.player_id);
    let role_event = game
        .server
        .plugin_events()
        .subscribe(move |e: &mut RoleChangeCompleted| {
            if e.change_reason == "scenario"
                && (e.connection_id, e.net_id, e.player_id) == (PLAYER, actor_net, actor_player)
            {
                sink.lock().unwrap().push(Fact::Role(
                    e.connection_id,
                    e.net_id,
                    e.player_id,
                    e.player_incarnation,
                    e.previous_role,
                    e.new_role,
                ));
            }
        })
        .unwrap();
    let sink = Arc::clone(&facts);
    let escaped_event = game
        .server
        .plugin_events()
        .subscribe(move |e: &mut PlayerEscaped| {
            sink.lock().unwrap().push(Fact::Escaped(
                e.connection_id,
                e.net_id,
                e.player_id,
                e.player_incarnation,
                e.scenario,
                e.new_role,
            ));
        })
        .unwrap();
    let expected_pair = |inc| {
        [
            Fact::Role(
                PLAYER,
                actor.net_id,
                actor.player_id,
                inc,
                role::CLASS_D,
                role::CHAOS_CONSCRIPT,
            ),
            Fact::Escaped(
                PLAYER,
                actor.net_id,
                actor.player_id,
                inc,
                Scenario::ClassD as i32,
                i32::from(role::CHAOS_CONSCRIPT),
            ),
        ]
    };
    let check_cost = |game: &Harness, calls: bool| {
        let snapshot = game.runtime.take_cost_snapshot();
        let rows: Vec<_> = snapshot
            .iter()
            .filter(|row| row.operation == "player_escaped")
            .collect();
        if calls {
            assert_eq!(rows.len(), 1);
            let row = rows[0];
            assert_eq!(row.plugin_id, "witness.local.player-escaped");
            assert_eq!((row.calls, row.rejections, row.dropped_records), (1, 0, 0));
        } else {
            assert!(rows.is_empty());
        }
    };

    let first = perform_escape(&mut game, &actor, &items, &[], false);
    check_cost(&game, active);
    let inc = game.session.plugin_player_incarnation(PLAYER);
    assert_ne!(inc, 0);
    let mut expected = Vec::from(expected_pair(inc));
    assert_eq!(*facts.lock().unwrap(), expected);
    let mut expected_log = String::from("enable\n");
    if active {
        expected_log.push_str(&format!(
            "typed;39;{PLAYER};{};{};{inc};{};{}\n",
            actor.net_id,
            actor.player_id,
            Scenario::ClassD as i32,
            role::CHAOS_CONSCRIPT
        ));
    }
    assert_eq!(std::fs::read_to_string(&log).unwrap(), expected_log);
    game.tick(0.125);
    assert_eq!(*facts.lock().unwrap(), expected);
    check_cost(&game, false);

    game.runtime.shutdown_with_bus(game.server.plugin_events());
    assert!(
        game.runtime.shutdown && game.runtime.host.is_none() && game.runtime.greenfield.is_none()
    );
    assert!(!RUNTIME_ACTIVE.load(Ordering::Acquire));
    expected_log.push_str("disable\n");
    let previous = [Observed::Drop(first.0), Observed::Pickup(first.1)];
    perform_escape(&mut game, &actor, &items, &previous, false);
    let after_stop_inc = game.session.plugin_player_incarnation(PLAYER);
    assert_ne!(after_stop_inc, inc);
    expected.extend(expected_pair(after_stop_inc));
    assert_eq!(*facts.lock().unwrap(), expected);
    check_cost(&game, false);
    assert_eq!(std::fs::read_to_string(&log).unwrap(), expected_log);
    for token in [drop, pickup, role_event, escaped_event] {
        assert!(game.server.plugin_events().unsubscribe(token));
    }
    println!(
        "PLAYER_ESCAPED_NAMED_INSTALLED case={case} native=2 managed={}",
        usize::from(active)
    );
}
