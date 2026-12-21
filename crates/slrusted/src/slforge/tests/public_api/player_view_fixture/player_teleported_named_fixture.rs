use super::*;
use sl_config::slforge::ManagedBackend;
use sl_plugin_api::PlayerTeleported;
use std::sync::Mutex;

#[test]
#[ignore = "requires pinned PB1 data and Named PlayerTeleported witness; see test project's README"]
fn installed_named_teleport_is_deferred_after_position_override() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_PLAYER_TELEPORTED_NAMED_CASE").unwrap();
    let (backend, active) = super::super::player_transitions_boot::case_backend(&case);
    let log = PathBuf::from(std::env::var_os("SLFORGE_PLAYER_TELEPORTED_NAMED_LOG").unwrap());
    assert!(log.is_absolute() && log.parent().unwrap().is_dir() && !log.exists());
    let (mut game, _) = Harness::with_managed_backend(false, backend);
    assert_eq!(game.runtime.host.is_some(), backend == ManagedBackend::Named);
    assert_eq!(game.runtime.greenfield.is_some(), backend == ManagedBackend::Greenfield);
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    let watch = game
        .server
        .plugin_events()
        .subscribe(move |e: &mut PlayerTeleported| {
            sink.lock().unwrap().push((
                e.connection_id,
                e.net_id,
                e.player_id,
                e.player_incarnation,
                e.from.map(f32::to_bits),
                e.to.map(f32::to_bits),
            ));
        })
        .unwrap();

    let check_cost = |game: &Harness, calls: bool| {
        let snapshot = game.runtime.take_cost_snapshot();
        let rows: Vec<_> = snapshot
            .iter()
            .filter(|row| row.operation == "player_teleported")
            .collect();
        if calls {
            assert_eq!(rows.len(), 1);
            let row = rows[0];
            assert_eq!(row.plugin_id, "witness.local.player-teleported");
            assert_eq!((row.calls, row.rejections, row.dropped_records), (1, 0, 0));
        } else {
            assert!(rows.is_empty());
        }
    };
    let actor = game.connect();
    game.server.set_ready(PLAYER);
    set_test_role(&mut game, PLAYER, role::SCIENTIST);
    game.tick(0.0);
    assert!(seen.lock().unwrap().is_empty(), "spawn is not a teleport");
    check_cost(&game, false);
    assert_eq!(std::fs::read_to_string(&log).unwrap(), "enable\n");

    let from = game.session.role(PLAYER).unwrap().position;
    let to = [8.125_001, 9.25, 10.375];
    assert_ne!(from, to);
    assert!(
        !game
            .session
            .teleport(PLAYER, [f32::NAN, 1.0, 2.0], &mut game.server, game.now)
    );
    assert!(
        !game
            .session
            .teleport(PLAYER + 100, to, &mut game.server, game.now)
    );
    assert_eq!(game.session.role(PLAYER).unwrap().position, from);
    game.tick(0.0);
    assert!(seen.lock().unwrap().is_empty());
    check_cost(&game, false);
    let inc = game.session.plugin_player_incarnation(PLAYER);
    assert_ne!(inc, 0);
    move_player(&mut game, PLAYER, to);
    assert!(
        seen.lock().unwrap().is_empty(),
        "state commits before delivery"
    );
    assert_eq!(std::fs::read_to_string(&log).unwrap(), "enable\n");
    check_cost(&game, false);

    game.tick(0.0);
    let first = (
        PLAYER,
        actor.net_id,
        actor.player_id,
        inc,
        from.map(f32::to_bits),
        to.map(f32::to_bits),
    );
    assert_eq!(seen.lock().unwrap().as_slice(), &[first]);
    check_cost(&game, active);
    let mut expected = String::from("enable\n");
    if active {
        let coords = from
            .into_iter()
            .chain(to)
            .map(|v| (v.to_bits() as i32).to_string())
            .collect::<Vec<_>>()
            .join(";");
        expected.push_str(&format!(
            "typed;40;{PLAYER};{};{};{inc};{coords}\n",
            actor.net_id, actor.player_id
        ));
    }
    game.tick(0.0);
    assert_eq!(seen.lock().unwrap().as_slice(), &[first]);
    check_cost(&game, false);
    assert_eq!(std::fs::read_to_string(&log).unwrap(), expected);

    game.runtime.shutdown_with_bus(game.server.plugin_events());
    assert!(
        game.runtime.shutdown && game.runtime.host.is_none() && game.runtime.greenfield.is_none()
    );
    assert!(!RUNTIME_ACTIVE.load(Ordering::Acquire));
    expected.push_str("disable\n");
    let retired_from = game.session.role(PLAYER).unwrap().position;
    let retired_to = [12.5, 14.25, 16.125];
    assert_ne!(retired_from, retired_to);
    move_player(&mut game, PLAYER, retired_to);
    assert_eq!(seen.lock().unwrap().as_slice(), &[first]);
    game.tick(0.0);
    let retired = (
        PLAYER,
        actor.net_id,
        actor.player_id,
        inc,
        retired_from.map(f32::to_bits),
        retired_to.map(f32::to_bits),
    );
    assert_eq!(seen.lock().unwrap().as_slice(), &[first, retired]);
    check_cost(&game, false);
    assert_eq!(std::fs::read_to_string(&log).unwrap(), expected);
    assert!(game.server.plugin_events().unsubscribe(watch));
    println!(
        "PLAYER_TELEPORTED_NAMED_INSTALLED case={case} native=2 managed={}",
        usize::from(active)
    );
}
