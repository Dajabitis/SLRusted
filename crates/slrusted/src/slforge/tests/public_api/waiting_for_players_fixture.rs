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
#[ignore = "run slforge/tests/run-scene.ps1 -WaitingForPlayersProbe with the local .NET 8 nethost"]
fn waiting_for_players_entered_reaches_coreclr_once_and_retires() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let (mut f, _) = Harness::with_map();
    assert!(f.runtime.host.as_ref().is_some_and(|host| host.is_active()));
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
