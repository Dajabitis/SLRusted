use std::path::PathBuf;

use sl_proto::{Schema, Templates};

use super::*;
use crate::player::PlayerFactory;
use crate::session::SessionConfig;
use crate::spawnpoints::RoleSpawnpoints;

#[test]
fn lobby_state_reads_owner_countdown_and_separate_lock() {
    use LobbyPhase::*;

    let data = std::env::var_os("SLRUSTED_TEST_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"));
    let schema = Arc::new(Schema::load(&data.join("schema/schema.json")).expect("PB1 schema"));
    let templates =
        Templates::load(&schema, &data.join("world/identities.json")).expect("PB1 identities");
    let factory = PlayerFactory::new(schema.clone(), &templates, Default::default(), 0).unwrap();
    let players = Players::new(factory, "lobby-state-probe".into());
    let mut world = World::new();
    let mut server = MirrorServer::new(Default::default());
    let mut session = Session::new(
        SessionConfig {
            lobby_waiting_time: 3,
            ..Default::default()
        },
        schema,
        RoleSpawnpoints::new(&[], &Default::default(), &mut rand::thread_rng()),
        Default::default(),
        None,
        20,
    );
    // The native round state machine below gets ordinary ready-player counts;
    // the facade only reads committed state, even with an unrelated view time.
    let mut read = |session: &mut Session| {
        let game = Game::new(session, &players, &mut world, &mut server, 1_000.0);
        (game.lobby_state(), game.round())
    };
    let state = |phase, locked| LobbyState { phase, locked };

    let _ = session.round.update(0.0, 1);
    assert_eq!(read(&mut session).0, state(Waiting, false));
    let _ = session.round.update(1.0, 2);
    assert_eq!(read(&mut session).0, state(Countdown { seconds: 2 }, false));

    session.round.lobby_lock = true;
    let (lobby, round) = read(&mut session);
    assert_eq!(lobby, state(Countdown { seconds: 2 }, true));
    assert!(!round.locked, "lobby lock is not the round-summary lock");
    let _ = session.round.update(2.0, 2);
    assert_eq!(read(&mut session).0, state(Waiting, true));

    session.round.lobby_lock = false;
    for now in [3.0, 4.0, 5.0] {
        let _ = session.round.update(now, 2);
    }
    assert_eq!(read(&mut session).0, state(Countdown { seconds: 0 }, false));
    let _ = session.round.update(6.0, 2);
    assert_eq!(read(&mut session).0, state(StartPending, false));
    let _ = session.round.update(6.5, 1);
    assert_eq!(read(&mut session).0, state(StartPending, false));
    let _ = session.round.update(7.0, 1);
    assert_eq!(session.round.timer(), -1);
    assert_eq!(read(&mut session).0, state(Started, false));

    // A nonstandard negative configured timer is not a duration.
    session.round = crate::round::Round::new(-3, 20);
    let _ = session.round.update(0.0, 2);
    assert!(session.round.timer() < -2);
    assert_eq!(read(&mut session).0, state(Unavailable, false));
    println!("PB1_RUST_LOBBY_STATE_SNAPSHOT_OK=1");
}

/// The SDK facade reads only Session.round owner state; this sibling deliberately
/// has no live player template, fixture root, server socket or client. Preserve
/// the historical extracted-fixture test above as its own acceptance gate.
#[test]
fn lobby_state_owner_facade_is_fixture_independent() {
    use LobbyPhase::*;

    let schema = Arc::new(
        serde_json::from_value::<Schema>(serde_json::json!({
            "messages": [], "behaviours": [], "writers": {}, "generated_writers": {}
        }))
        .expect("explicit minimal schema for owner round state only"),
    );
    let players = Players::test_roster(&[]);
    let mut world = World::new();
    let mut server = MirrorServer::new(Default::default());
    let mut session = Session::new(
        SessionConfig {
            lobby_waiting_time: 3,
            ..Default::default()
        },
        schema,
        RoleSpawnpoints::new(&[], &Default::default(), &mut rand::thread_rng()),
        Default::default(),
        None,
        20,
    );
    // The native round state machine below gets ordinary ready-player counts;
    // the facade only reads committed state, even with an unrelated view time.
    let mut read = |session: &mut Session| {
        let game = Game::new(session, &players, &mut world, &mut server, 1_000.0);
        (game.lobby_state(), game.round())
    };
    let state = |phase, locked| LobbyState { phase, locked };

    let _ = session.round.update(0.0, 1);
    assert_eq!(read(&mut session).0, state(Waiting, false));
    let _ = session.round.update(1.0, 2);
    assert_eq!(read(&mut session).0, state(Countdown { seconds: 2 }, false));

    session.round.lobby_lock = true;
    let (lobby, round) = read(&mut session);
    assert_eq!(lobby, state(Countdown { seconds: 2 }, true));
    assert!(!round.locked, "lobby lock is not the round-summary lock");
    let _ = session.round.update(2.0, 2);
    assert_eq!(read(&mut session).0, state(Waiting, true));

    session.round.lobby_lock = false;
    for now in [3.0, 4.0, 5.0] {
        let _ = session.round.update(now, 2);
    }
    assert_eq!(read(&mut session).0, state(Countdown { seconds: 0 }, false));
    let _ = session.round.update(6.0, 2);
    assert_eq!(read(&mut session).0, state(StartPending, false));
    let _ = session.round.update(6.5, 1);
    assert_eq!(read(&mut session).0, state(StartPending, false));
    let _ = session.round.update(7.0, 1);
    assert_eq!(session.round.timer(), -1);
    assert_eq!(read(&mut session).0, state(Started, false));

    // A nonstandard negative configured timer is not a duration.
    session.round = crate::round::Round::new(-3, 20);
    let _ = session.round.update(0.0, 2);
    assert!(session.round.timer() < -2);
    assert_eq!(read(&mut session).0, state(Unavailable, false));
    println!("SDK_OWNER_LOBBY_STATE_NO_FIXTURES_OK=1");
}
