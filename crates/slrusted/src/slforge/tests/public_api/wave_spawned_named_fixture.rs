//! Actual Named wave through ordinary console and Session; no event injection.
use super::*;
use sl_game::respawn::Wave;
use sl_plugin_api::{RoleChangeCompleted, WaveSpawned};

#[test]
#[ignore = "requires exact Named Host, test package and pinned PB1 scene"]
fn installed_named_wave_counts_only_committed_roles() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let data = PathBuf::from(std::env::var_os("SLRUSTED_TEST_DATA").expect("pinned PB1 data"));
    assert!(data.is_absolute() && data.is_dir());
    let log =
        PathBuf::from(std::env::var_os("SLFORGE_WAVE_SPAWNED_LOG").expect("fresh managed log"));
    assert!(log.is_absolute() && !log.exists() && log.parent().unwrap().is_dir());
    let read = || {
        std::fs::read_to_string(&log)
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let case = std::env::var("SLFORGE_WAVE_SPAWNED_CASE").expect("explicit paired case");
    let (backend, delivers) = super::round_observations_boot::case_backend(&case);
    use sl_config::slforge::ManagedBackend;
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_PLAYER_OUTCOME_POST").ok().as_deref(),
        (backend == ManagedBackend::Greenfield).then_some("1"),
    );
    let (mut f, _) = Harness::with_managed_backend(false, backend);
    assert_eq!(f.runtime.host.is_some(), backend == ManagedBackend::Named);
    assert_eq!(f.runtime.greenfield.is_some(), backend == ManagedBackend::Greenfield);
    assert_eq!(read(), ["enable"]);
    let joined = f.connect();
    let connected = read();
    assert!(connected.iter().all(|row| !row.contains(";wave;")));
    for requested in [role::CLASS_D, role::SPECTATOR] {
        f.session.set_role(
            PLAYER,
            requested,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
            &mut rand::thread_rng(),
        );
        assert_eq!(f.session.role(PLAYER).unwrap().role, requested);
    }
    let before = f.session.plugin_player_incarnation(PLAYER);
    assert!(before > 0);
    let mut expected = read();
    assert_eq!(expected.len(), connected.len() + 2, "{expected:?}");
    assert_eq!(&expected[..connected.len()], connected.as_slice());
    assert!(expected[connected.len()..].iter().all(|row| row.starts_with("typed;role;")));
    let setup_costs = f.runtime.take_cost_snapshot();
    assert!(
        !setup_costs
            .iter()
            .any(|cost| cost.operation == "wave_spawned")
    );

    let trace = Arc::new(Mutex::new(Vec::<String>::new()));
    let record = trace.clone();
    let role_sub = f
        .server
        .plugin_events()
        .subscribe::<RoleChangeCompleted>(move |v| {
            record.lock().unwrap().push(format!(
                "role;{};{};{};{};{};{};{};{}",
                v.connection_id,
                v.net_id,
                v.player_id,
                v.player_incarnation,
                v.previous_role,
                v.new_role,
                v.spawn_flags,
                v.change_reason
            ));
        })
        .unwrap();
    let record = trace.clone();
    let wave_sub = f
        .server
        .plugin_events()
        .subscribe::<WaveSpawned>(move |v| {
            record
                .lock()
                .unwrap()
                .push(format!("wave;{};{}", v.wave, v.spawned));
        })
        .unwrap();

    let ntf_before = f.session.wave_debug(Wave::Ntf, f.now).tokens;
    assert_eq!(
        f.command(Sender::Console, "wave spawn ntf true"),
        "Action completed, NtfSpawnWave was force spawned."
    );
    let state = f.session.role(PLAYER).unwrap();
    assert_eq!(state.role, role::NTF_PRIVATE);
    assert!(state.is_alive());
    let after = f.session.plugin_player_incarnation(PLAYER);
    assert!(after > 0);
    assert_ne!(before, after);
    let ntf = f.session.wave_debug(Wave::Ntf, f.now);
    assert_eq!(
        (ntf.tokens, ntf.elapsed, ntf.interval),
        (ntf_before - 1, 0.0, 340.0)
    );
    let native = trace.lock().unwrap().clone();
    assert_eq!(
        native,
        [
            format!(
                "role;{PLAYER};{};{};{after};{};{};255;ntf",
                joined.net_id,
                joined.player_id,
                role::SPECTATOR,
                role::NTF_PRIVATE
            ),
            "wave;0;1".to_owned(),
        ]
    );
    expected.push(format!("typed;{}", native[0]));
    if delivers { expected.push("typed;wave;0;1".to_owned()); }
    assert_eq!(read(), expected);

    let chaos_before = f.session.wave_debug(Wave::Chaos, f.now).tokens;
    assert_eq!(
        f.command(Sender::Console, "wave spawn chaos true"),
        "Action completed, ChaosSpawnWave was force spawned."
    );
    assert_eq!(f.session.role(PLAYER).unwrap().role, role::NTF_PRIVATE);
    assert_eq!(f.session.plugin_player_incarnation(PLAYER), after);
    let chaos = f.session.wave_debug(Wave::Chaos, f.now);
    assert_eq!(
        (chaos.tokens, chaos.elapsed, chaos.interval),
        (chaos_before - 1, 0.0, 330.0)
    );
    assert_eq!(&trace.lock().unwrap()[2..], ["wave;1;0"]);
    if delivers { expected.push("typed;wave;1;0".to_owned()); }
    assert_eq!(read(), expected);

    let mut costs = f
        .runtime
        .take_cost_snapshot()
        .into_iter()
        .filter(|cost| matches!(cost.operation.as_str(), "wave_spawned" | "role_changed"))
        .map(|cost| {
            assert_eq!(cost.plugin_id, "witness.local.wave-spawned-named");
            assert_eq!((cost.rejections, cost.dropped_records), (0, 0));
            (cost.operation, cost.calls)
        })
        .collect::<Vec<_>>();
    costs.sort();
    let mut wanted = vec![("role_changed".to_owned(), 1)];
    if delivers { wanted.push(("wave_spawned".to_owned(), 2)); }
    assert_eq!(costs, wanted);
    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown);
    expected.push("disable".to_owned());
    assert_eq!(read(), expected);
    assert_eq!(
        f.command(Sender::Console, "wave spawn ntf true"),
        "Action completed, NtfSpawnWave was force spawned."
    );
    assert_eq!(&trace.lock().unwrap()[3..], ["wave;0;0"]);
    assert_eq!(read(), expected);
    assert!(f.runtime.take_cost_snapshot().iter().all(|row| row.operation != "wave_spawned"));
    for id in [role_sub, wave_sub] {
        assert!(f.server.plugin_events().unsubscribe(id));
    }
    println!(
        "WAVE_SPAWNED_NAMED_PASS case={case} actor={PLAYER};{};{};{before};{after} counts=1,0",
        joined.net_id, joined.player_id
    );
}
