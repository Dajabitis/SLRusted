use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use sl_physics::{Layers, PhysicsWorld};
use sl_proto::{Schema, Templates};

use super::*;
use crate::player::PlayerFactory;
use crate::spawnpoints::RoleSpawnpoints;
use crate::waypoints::Waypoints;

struct ObserveLobby(Arc<Mutex<Vec<WaitingForPlayersEntered>>>);

impl Plugin for ObserveLobby {
    const ID: &'static str = "lobby-entry-probe";

    fn register(&self, cx: &mut Registration<'_>) -> Result {
        let captured = self.0.clone();
        cx.on_waiting_for_players_entered(move |game, event| {
            assert_eq!(game.session.world_id(), event.scene_id);
            assert!(!game.round().started);
            assert!(game.session.physics().is_some());
            captured.lock().unwrap().push(event);
            Ok(())
        })
    }
}

fn scene(schema: &Arc<Schema>, templates: &Templates) -> (Session, Players) {
    let players = Players::new(
        PlayerFactory::new(schema.clone(), templates, Default::default(), 0).unwrap(),
        "lobby-entry".into(),
    );
    let session = Session::new(
        Default::default(),
        schema.clone(),
        RoleSpawnpoints::new(&[], &Default::default(), &mut rand::thread_rng()),
        Waypoints::default(),
        None,
        20,
    );
    (session, players)
}

fn collisions() -> PhysicsWorld {
    PhysicsWorld::new(
        Layers {
            names: vec!["Default".into()],
            collision_matrix: vec![1],
        },
        vec![],
        vec![],
    )
}

#[test]
fn waiting_for_players_uses_live_host_and_collisions_once_per_scene() {
    // Real extracted host components; no network, server executable, or client.
    let data = std::env::var_os("SLRUSTED_TEST_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"));
    let schema = Arc::new(Schema::load(&data.join("schema/schema.json")).expect("PB1 schema"));
    let templates =
        Templates::load(&schema, &data.join("world/identities.json")).expect("PB1 identities");

    let captured = Arc::new(Mutex::new(Vec::new()));
    let mut plugins = Plugins::default();
    let mut server = MirrorServer::new(Default::default());
    let mut world = World::new();
    let (mut session, mut players) = scene(&schema, &templates);
    let initial = WaitingForPlayersEntered {
        scene_id: session.world_id(),
    };
    plugins
        .load(
            &mut Game::new(&mut session, &players, &mut world, &mut server, 0.0),
            ObserveLobby(captured.clone()),
        )
        .unwrap();
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();

    // The host hub and collision geometry are not enough until host Start commits.
    session.set_physics(collisions(), &world);
    session.update(&players, &mut world, &mut server, &[], 0.0);
    assert!(!plugins.has_pending());
    players.update(&mut world, 0.1).unwrap();
    for now in [0.1, 0.2, 1.0, 2.0] {
        session.update(&players, &mut world, &mut server, &[], now);
    }
    assert!(plugins.has_pending());
    assert!(captured.lock().unwrap().is_empty());
    assert_eq!(
        plugins.drain(&mut Game::new(
            &mut session,
            &players,
            &mut world,
            &mut server,
            2.0
        )),
        Ok(1)
    );
    assert_eq!(&*captured.lock().unwrap(), &[initial]);

    // Replacing a scene always rebuilds its Session and host, not its Rust plugin scope.
    world.clear_scene();
    let (mut next, mut players) = scene(&schema, &templates);
    next.carry_resource_lifecycle(&session);
    assert!(next.note_round_restarted());
    players.spawn_host(&mut world, &mut server, 3.0).unwrap();
    players.update(&mut world, 3.0).unwrap();
    next.update(&players, &mut world, &mut server, &[], 3.0);
    assert!(
        !plugins.has_pending(),
        "host startup alone cannot enter the lobby"
    );
    next.set_physics(collisions(), &world);
    next.update(&players, &mut world, &mut server, &[], 3.1);
    assert!(plugins.has_pending());

    // A callback still pending at replacement must not configure the new lobby.
    world.clear_scene();
    let (mut last, mut players) = scene(&schema, &templates);
    last.carry_resource_lifecycle(&next);
    assert!(last.note_round_restarted());
    assert_eq!(
        plugins.drain(&mut Game::new(
            &mut last,
            &players,
            &mut world,
            &mut server,
            4.0
        )),
        Ok(1),
        "the old queue entry is processed, not delivered"
    );
    assert_eq!(&*captured.lock().unwrap(), &[initial]);
    let fresh = WaitingForPlayersEntered {
        scene_id: last.world_id(),
    };
    assert_ne!(fresh.scene_id, initial.scene_id);
    players.spawn_host(&mut world, &mut server, 4.0).unwrap();
    players.update(&mut world, 4.0).unwrap();
    last.set_physics(collisions(), &world);
    for now in [4.0, 4.1, 5.0] {
        last.update(&players, &mut world, &mut server, &[], now);
    }
    assert_eq!(
        plugins.drain(&mut Game::new(
            &mut last,
            &players,
            &mut world,
            &mut server,
            5.0
        )),
        Ok(1)
    );
    assert_eq!(&*captured.lock().unwrap(), &[initial, fresh]);
}

#[test]
fn replacement_round_restarted_precedes_lobby_entry_once() {
    #[derive(Debug, Eq, PartialEq)]
    enum Notice {
        Restarted,
        Lobby(u64),
    }

    let data = std::env::var_os("SLRUSTED_TEST_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"));
    let schema = Arc::new(Schema::load(&data.join("schema/schema.json")).expect("PB1 schema"));
    let templates =
        Templates::load(&schema, &data.join("world/identities.json")).expect("PB1 identities");
    let mut server = MirrorServer::new(Default::default());
    let mut world = World::new();

    // Compare the two synchronous Rust notices. A deferred typed lobby
    // callback on its own could make reversed publication look correct.
    let order = Arc::new(Mutex::new(Vec::new()));
    let restarts = order.clone();
    server
        .plugin_events()
        .subscribe(move |_: &mut raw::RoundRestarted| {
            restarts.lock().unwrap().push(Notice::Restarted);
        })
        .unwrap();
    let lobbies = order.clone();
    server
        .plugin_events()
        .subscribe(move |event: &mut WaitingForPlayersEntered| {
            lobbies.lock().unwrap().push(Notice::Lobby(event.scene_id));
        })
        .unwrap();

    let captured = Arc::new(Mutex::new(Vec::new()));
    let mut plugins = Plugins::default();
    let (mut initial, mut players) = scene(&schema, &templates);
    let first = initial.world_id();
    plugins
        .load(
            &mut Game::new(&mut initial, &players, &mut world, &mut server, 0.0),
            ObserveLobby(captured.clone()),
        )
        .unwrap();
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    players.update(&mut world, 0.1).unwrap();
    initial.set_physics(collisions(), &world);
    initial.update(&players, &mut world, &mut server, &[], 0.1);
    assert_eq!(&*order.lock().unwrap(), &[Notice::Lobby(first)]);
    assert_eq!(
        plugins.drain(&mut Game::new(
            &mut initial,
            &players,
            &mut world,
            &mut server,
            0.1,
        )),
        Ok(1)
    );

    // The real reload queues the after-build event on its replacement Session.
    // No remote connections, Ready messages or intervening generic drain.
    world.clear_scene();
    let (mut next, mut players) = scene(&schema, &templates);
    next.carry_resource_lifecycle(&initial);
    assert!(next.note_round_restarted());
    next.queue_round_restarted();
    let replacement = next.world_id();
    assert_ne!(replacement, first);
    players.spawn_host(&mut world, &mut server, 1.0).unwrap();
    players.update(&mut world, 1.1).unwrap();
    next.set_physics(collisions(), &world);
    assert_eq!(&*order.lock().unwrap(), &[Notice::Lobby(first)]);
    next.update(&players, &mut world, &mut server, &[], 1.1);

    let expected = [
        Notice::Lobby(first),
        Notice::Restarted,
        Notice::Lobby(replacement),
    ];
    assert_eq!(&*order.lock().unwrap(), &expected);
    next.drain_pending_events(&mut server, &players);
    next.update(&players, &mut world, &mut server, &[], 1.2);
    assert_eq!(&*order.lock().unwrap(), &expected);

    let mut game = Game::new(&mut next, &players, &mut world, &mut server, 1.2);
    assert_eq!(plugins.drain(&mut game), Ok(1));
    assert_eq!(
        &*captured.lock().unwrap(),
        &[
            WaitingForPlayersEntered { scene_id: first },
            WaitingForPlayersEntered {
                scene_id: replacement,
            },
        ]
    );
    assert!(!plugins.has_pending());
    plugins.shutdown(&mut game);
    println!("PB1_RESTARTED_BEFORE_LOBBY_ONCE=1");
}
