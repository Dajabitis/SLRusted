//! Actual lobby commit through the same Rust bus and CoreCLR, no sockets or client.
use super::*;
use sl_game::slforge_sdk::{Game, Plugin, Plugins, Registration, Result as PluginResult};

struct NativeLobbyProbe(Arc<Mutex<Vec<u64>>>);

impl Plugin for NativeLobbyProbe {
    const ID: &'static str = "native-waiting-for-players-probe";

    fn register(&self, cx: &mut Registration<'_>) -> PluginResult {
        let captured = self.0.clone();
        cx.on_waiting_for_players_entered(move |game, event| {
            assert!(!game.round().started);
            captured.lock().unwrap().push(event.scene_id);
            Ok(())
        })
    }
}

fn game(f: &mut Harness) -> Game<'_> {
    Game::new(
        &mut f.session,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
    )
}

fn drain_native_lobby(
    f: &mut Harness,
    native: &mut Plugins,
    captured: &Mutex<Vec<u64>>,
    expected_scene: u64,
) {
    assert_eq!(f.session.world_id(), expected_scene);
    assert!(f.session.physics().is_some());
    let previous = captured.lock().unwrap().len();
    assert_eq!(native.drain(&mut game(f)), Ok(1));
    assert_eq!(&captured.lock().unwrap()[previous..], &[expected_scene]);
}

fn tick(f: &mut Harness) {
    f.now += 0.1;
    f.session
        .update(&f.players, &mut f.world, &mut f.server, &[], f.now);
}

fn start_host(f: &mut Harness) {
    f.players.update(&mut f.world, f.now).unwrap();
}

fn install_collisions(f: &mut Harness) {
    f.session.set_physics(
        sl_physics::PhysicsWorld::new(
            sl_physics::Layers {
                names: vec!["Default".to_owned()],
                collision_matrix: vec![1],
            },
            Vec::new(),
            Vec::new(),
        ),
        &f.world,
    );
}

fn replace_scene(f: &mut Harness, templates: &sl_proto::Templates) -> u64 {
    f.world.clear_scene();
    f.doors = Doors::new(f.schema.clone());
    let factory = PlayerFactory::new(f.schema.clone(), templates, PlayerConfig::default(), 0)
        .expect("local host prefab");
    f.players = Players::new(factory, "offline-lobby-probe".to_owned());
    let mut scene = Session::new(
        Default::default(),
        f.schema.clone(),
        RoleSpawnpoints::new(&[], &Default::default(), &mut rand::thread_rng()),
        Default::default(),
        None,
        20,
    );
    scene.carry_resource_lifecycle(&f.session);
    assert!(scene.note_round_restarted());
    assert_ne!(scene.world_id(), f.session.world_id());
    f.session = scene;
    f.players
        .spawn_host(&mut f.world, &mut f.server, f.now)
        .unwrap();
    f.session.world_id()
}

fn rows(scenes: &[u64]) -> String {
    scenes.iter().map(|id| format!("scene\t{id}\n")).collect()
}

#[test]
#[ignore = "run slforge/tests/run-scene.ps1 -WaitingForPlayersProbe with the local .NET 10 nethost"]
fn waiting_for_players_entered_reaches_coreclr_once_and_retires() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let (mut f, _) = Harness::with_map();
    assert!(f.runtime.greenfield.is_some());
    const REPORT: &str = "waiting-for-players-probe/lobby.tsv";
    let log = f.root.join("data").join(REPORT);
    assert!(!log.exists(), "use an empty local evidence directory");
    let data = PathBuf::from(std::env::var_os("SLRUSTED_TEST_DATA").expect("pinned PB1 fixtures"));
    let templates = sl_proto::Templates::load(&f.schema, &data.join("world/identities.json"))
        .expect("pinned PB1 host and identity extraction");

    let captured = Arc::new(Mutex::new(Vec::new()));
    let mut native = Plugins::default();
    native
        .load(&mut game(&mut f), NativeLobbyProbe(captured.clone()))
        .unwrap();

    let initial = f.session.world_id();
    install_collisions(&mut f);
    tick(&mut f);
    assert!(!native.has_pending() && !f.runtime.has_pending_work() && !log.exists());
    start_host(&mut f);
    for _ in 0..3 {
        tick(&mut f);
    }
    assert!(native.has_pending() && f.runtime.has_pending_work() && !log.exists());
    drain_native_lobby(&mut f, &mut native, &captured, initial);
    f.drain();
    assert_eq!(f.read(REPORT), rows(&[initial]));

    let retiring = replace_scene(&mut f, &templates);
    start_host(&mut f);
    tick(&mut f);
    assert!(!native.has_pending() && !f.runtime.has_pending_work());
    install_collisions(&mut f);
    tick(&mut f);
    assert!(native.has_pending() && f.runtime.has_pending_work());
    f.host("slforge reload waiting-for-players-probe");
    drain_native_lobby(&mut f, &mut native, &captured, retiring);
    tick(&mut f);
    f.drain();
    assert_eq!(
        f.read(REPORT),
        rows(&[initial]),
        "retired or replayed lobby callback"
    );
    assert!(!native.has_pending() && !f.runtime.has_pending_work());

    let reloaded = replace_scene(&mut f, &templates);
    install_collisions(&mut f);
    start_host(&mut f);
    tick(&mut f);
    assert!(native.has_pending() && f.runtime.has_pending_work());
    drain_native_lobby(&mut f, &mut native, &captured, reloaded);
    f.drain();
    let managed = rows(&[initial, reloaded]);
    assert_eq!(f.read(REPORT), managed);

    f.host("slforge unload waiting-for-players-probe");
    let unloaded = replace_scene(&mut f, &templates);
    install_collisions(&mut f);
    start_host(&mut f);
    tick(&mut f);
    assert!(native.has_pending(), "ordinary Rust subscriber still works");
    assert!(
        !f.runtime.has_pending_work(),
        "unloaded C# scope received an event"
    );
    drain_native_lobby(&mut f, &mut native, &captured, unloaded);
    f.drain();
    assert_eq!(f.read(REPORT), managed);
    assert_eq!(
        *captured.lock().unwrap(),
        [initial, retiring, reloaded, unloaded]
    );

    native.shutdown(&mut game(&mut f));
    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown);
    println!("SLFORGE_WAITING_FOR_PLAYERS_CORECLR_RUST_LIFETIME_OK=1");
}

/// A paired stock-build witness, distinct from the lightweight Named lifecycle fixture.
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
#[test]
#[ignore = "opt-in local CoreCLR/PB1 stock-collision fixture"]
fn waiting_for_players_stock_named_synchronous_start_and_replacement() {
    use sl_plugin_api::{RoundRestarted, WaitingForPlayersEntered};
    use std::time::Duration;

    const PLUGIN: &str = "stock-waiting-for-players-probe";
    const REPORT: &str = "stock-waiting-for-players-probe/sync.tsv";
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_STOCK_LOBBY_CASE").expect("explicit paired case");
    let delivers = super::round_observations_boot::case_delivers(&case);

    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_ROUND_COHORT")
            .ok()
            .as_deref(),
        Some("1"),
    );
    let (mut f, _) = Harness::with_map_options(false);
    assert!(f.runtime.greenfield.is_some());
    let report = f.root.join("data").join(REPORT);
    assert_eq!(f.read(REPORT), "enable\n");

    let data = PathBuf::from(std::env::var_os("SLRUSTED_TEST_DATA").expect("pinned PB1 assets"));
    let mut config = sl_config::Config::default();
    config.world.data = data.clone();
    config.network.online = false;
    config.central_server.refresh_keys = false;
    config.central_server.listing = false;
    let templates =
        sl_proto::Templates::load(&f.schema, &data.join("world/identities.json")).unwrap();
    let mapgen = crate::MapGenData::load(data.join("world/mapgen.json")).unwrap();
    let assets = crate::RoundAssets::load(&data).unwrap();
    let native = Arc::new(Mutex::new(Vec::<String>::new()));
    let restarts = native.clone();
    let lobby = native.clone();
    let restarted = f
        .server
        .plugin_events()
        .subscribe(move |_: &mut RoundRestarted| {
            restarts.lock().unwrap().push("restart".into());
        })
        .unwrap();
    let entered = f
        .server
        .plugin_events()
        .subscribe(move |event: &mut WaitingForPlayersEntered| {
            lobby
                .lock()
                .unwrap()
                .push(format!("lobby\t{}", event.scene_id));
        })
        .unwrap();
    let mut expected = Vec::<String>::new();
    let mut managed = vec!["enable".to_owned()];
    let mut previous = None;

    for index in 0..3 {
        if index == 2 {
            f.runtime.shutdown_with_bus(f.server.plugin_events());
            assert!(f.runtime.shutdown);
            managed.push("disable".into());
            assert_eq!(f.read(REPORT), format!("{}\n", managed.join("\n")));
        }
        let assert_before_lobby =
            |f: &mut Harness, expected: &mut Vec<String>, managed: &mut Vec<String>| {
                // The replacement is already committed. Its legacy restart edge
                // can drain while either prerequisite for the separate Lobby edge is missing.
                if index != 0 {
                    expected.push("restart".into());
                }
                if index == 1 {
                    managed.push("restart".into());
                }
                assert_eq!(&*native.lock().unwrap(), expected);
                assert_eq!(f.read(REPORT), format!("{}\n", managed.join("\n")));
                let charges = f.runtime.take_cost_snapshot();
                let scoped = charges
                    .iter()
                    .filter(|r| r.plugin_id == PLUGIN)
                    .map(|r| {
                        (
                            r.operation.as_str(),
                            r.calls,
                            r.rejections,
                            r.dropped_records,
                        )
                    })
                    .collect::<Vec<_>>();
                let wanted = if index == 1 {
                    vec![("round_restarted", 1, 0, 0)]
                } else {
                    Vec::new()
                };
                assert_eq!(
                    scoped, wanted,
                    "only the already committed restart can charge before Lobby"
                );
            };
        // This is the stock scene-building entry point, not Harness::with_map's
        // small bootstrap scene, an event dispatch or an empty physics world.
        f.now += 1.0;
        f.world.begin_scene_reload(&mut f.server, f.now);
        f.world.clear_scene();
        let mut next = crate::build_round(
            &config,
            &f.schema,
            &templates,
            &mapgen,
            &assets,
            &mut f.world,
            &mut f.server,
            12345,
            f.now,
            None,
        )
        .expect("stock PB1 scene");
        assert!(next.players.host().is_some());
        if index != 0 {
            next.session.carry_resource_lifecycle(&f.session);
            assert!(next.session.note_round_restarted());
            next.session.queue_round_restarted();
        }
        f.session.drain_pending_events(&mut f.server, &f.players);
        f.players = next.players;
        f.session = next.session;
        f.doors = next.doors;
        f.server.finish_scene_reload(f.now);
        let id = f.session.world_id();
        assert_ne!(id, 0);
        assert!(previous.is_none_or(|old| id > old));
        previous = Some(id);
        let (physics, walls, colliders, chopper, generation) = next
            .collisions
            .take()
            .expect("stock collision receiver")
            .recv_timeout(Duration::from_secs(90))
            .expect("stock collider worker result");
        assert_eq!(generation, crate::current_collision_generation());
        let physics = physics.expect("real built stock collision world");
        assert!(
            crate::collider_world_fatal_reason(&physics, config.generation_disabled()).is_none()
        );

        // Cover both prerequisites independently without ticking a fabricated
        // scene. Scene A has collisions first; its replacement has Start first.
        if index == 1 {
            start_host(&mut f);
            tick(&mut f);
            assert_before_lobby(&mut f, &mut expected, &mut managed);
        }
        for pending in next.pending_pocket_teleports {
            if let Some(radius) = crate::pocket_teleport_radius(
                &colliders,
                &pending.room_prefab,
                &pending.identity_path,
            ) {
                f.session.add_pocket_teleport(
                    pending.net_id,
                    &pending.template,
                    pending.position,
                    pending.rotation,
                    radius,
                );
            }
        }
        f.session.set_admin_toy_colliders(Some(colliders));
        f.session.set_physics(physics, &f.world);
        if let Some(file) = chopper {
            f.session.set_chopper(file);
        }
        f.session.sync_doors(f.doors.open_states(&f.world));
        f.session.sync_door_physics(&f.world, &f.doors);
        f.session.sync_locker_physics();
        for (net_id, bitmask) in walls {
            f.doors.set_wall_bitmask(&mut f.world, net_id, bitmask);
        }
        f.session.register_fog_doors(&f.doors);
        if index != 1 {
            tick(&mut f);
            assert_before_lobby(&mut f, &mut expected, &mut managed);
            start_host(&mut f);
        }

        expected.push(format!("lobby\t{id}"));
        tick(&mut f);
        assert_eq!(&*native.lock().unwrap(), &expected);
        // No managed owner-post/drain runs before either equality assertion.
        if index != 2 && delivers {
            managed.push(format!("lobby\t{id}"));
        }
        assert_eq!(f.read(REPORT), format!("{}\n", managed.join("\n")));
        let charges = f.runtime.take_cost_snapshot();
        let mut scoped = charges
            .iter()
            .filter(|r| r.plugin_id == PLUGIN)
            .map(|r| {
                (
                    r.operation.as_str(),
                    r.calls,
                    r.rejections,
                    r.dropped_records,
                )
            })
            .collect::<Vec<_>>();
        let mut wanted = Vec::new();
        if index != 2 && delivers {
            wanted.push(("waiting_for_players_entered", 1, 0, 0));
        }
        scoped.sort_unstable();
        assert_eq!(scoped, wanted);

        let after = std::fs::read_to_string(&report).ok();
        for _ in 0..3 {
            tick(&mut f);
        }
        f.session.drain_pending_events(&mut f.server, &f.players);
        assert_eq!(&*native.lock().unwrap(), &expected);
        assert_eq!(std::fs::read_to_string(&report).ok(), after);
        assert!(
            f.runtime
                .take_cost_snapshot()
                .iter()
                .all(|r| r.plugin_id != PLUGIN)
        );
        println!("SLFORGE_STOCK_LOBBY_EDGE:{index}:{id}:{}", index != 2);
    }
    assert!(f.server.plugin_events().unsubscribe(restarted));
    assert!(f.server.plugin_events().unsubscribe(entered));
    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown);
    println!("SLFORGE_STOCK_LOBBY_NAMED_SYNCHRONOUS_OK=1 case={case}");
}
