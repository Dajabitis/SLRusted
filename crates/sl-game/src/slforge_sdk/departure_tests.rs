use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use sl_proto::{Schema, Templates};

use super::*;
use crate::player::PlayerFactory;
use crate::spawnpoints::RoleSpawnpoints;

const CONN: sl_net::ConnectionId = 7;

struct CleanupProbe(Arc<Mutex<Vec<PlayerIncarnation>>>);

impl Plugin for CleanupProbe {
    const ID: &'static str = "player-departure-key-probe";

    fn register(&self, cx: &mut Registration<'_>) -> Result {
        let report = self.0.clone();
        cx.on_leaving(move |key| {
            report.lock().unwrap().push(key);
            Ok(())
        })
    }
}

struct Fixture {
    session: Session,
    world: World,
    players: Players,
    server: MirrorServer,
    now: f64,
}

impl Fixture {
    fn new() -> Self {
        let data = std::env::var_os("SLRUSTED_TEST_DATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"));
        let schema = Arc::new(Schema::load(&data.join("schema/schema.json")).expect("PB1 schema"));
        let templates =
            Templates::load(&schema, &data.join("world/identities.json")).expect("PB1 identities");
        let factory = PlayerFactory::new(schema.clone(), &templates, Default::default(), 0)
            .expect("real PB1 player template");
        let session = Session::new(
            Default::default(),
            schema,
            RoleSpawnpoints::new(&[], &Default::default(), &mut rand::thread_rng()),
            Default::default(),
            None,
            20,
        );
        Self {
            session,
            world: World::new(),
            players: Players::new(factory, "player-departure-probe".into()),
            server: MirrorServer::new(Default::default()),
            now: 0.0,
        }
    }

    fn game(&mut self) -> Game<'_> {
        Game::new(
            &mut self.session,
            &self.players,
            &mut self.world,
            &mut self.server,
            self.now,
        )
    }

    fn add_player(&mut self) -> Player {
        self.now += 0.1;
        self.server.on_connected(CONN, self.now);
        let handle = self
            .players
            .on_add_player(&mut self.world, &mut self.server, CONN, self.now)
            .expect("add local fixture player")
            .expect("unused fixture slot");
        self.session.on_player_added(CONN);
        self.game().player(handle.player_id).expect("tracked life")
    }

    fn disconnect(&mut self) {
        self.now += 0.1;
        let handle = self.players.get(CONN).expect("tracked player");
        self.server.on_disconnected(CONN);
        // Supply the same after-admission bus observation as the owner loop,
        // before running the actual registry teardown. No sockets or client.
        self.server
            .plugin_events()
            .dispatch(&mut raw::PlayerLeaving {
                connection_id: CONN,
                net_id: handle.net_id,
                player_id: handle.player_id,
                player_incarnation: self.session.plugin_player_incarnation(CONN),
            });
        self.session.on_disconnected(CONN, Some(handle.net_id));
        self.players
            .on_disconnected(&mut self.world, &mut self.server, CONN, self.now);
    }
}

#[test]
fn departure_keeps_retired_life_key_across_slot_reuse_and_unload() {
    let mut f = Fixture::new();
    let mut plugins = Plugins::default();
    let before_reload = Arc::new(Mutex::new(Vec::new()));
    plugins
        .load(&mut f.game(), CleanupProbe(before_reload.clone()))
        .unwrap();

    let first = f.add_player();
    assert!(!plugins.has_pending(), "adding a life is not a departure");
    f.disconnect();
    assert!(plugins.has_pending());
    assert!(before_reload.lock().unwrap().is_empty());

    let second = f.add_player();
    assert!(!first.is_current(&f.game()));
    assert!(second.is_current(&f.game()));
    assert_ne!(first.incarnation_key(), second.incarnation_key());
    assert_eq!(plugins.drain(&mut f.game()), Ok(1));
    assert_eq!(&*before_reload.lock().unwrap(), &[first.incarnation_key()]);
    assert_eq!(plugins.drain(&mut f.game()), Ok(0));

    f.disconnect();
    assert!(plugins.has_pending());
    plugins.unload::<CleanupProbe>(&mut f.game()).unwrap();
    let after_reload = Arc::new(Mutex::new(Vec::new()));
    plugins
        .load(&mut f.game(), CleanupProbe(after_reload.clone()))
        .unwrap();
    assert_eq!(plugins.drain(&mut f.game()), Ok(0));
    assert_eq!(&*before_reload.lock().unwrap(), &[first.incarnation_key()]);
    assert!(after_reload.lock().unwrap().is_empty());

    let third = f.add_player();
    assert_ne!(third.incarnation_key(), second.incarnation_key());
    f.disconnect();
    assert_eq!(plugins.drain(&mut f.game()), Ok(1));
    assert_eq!(&*after_reload.lock().unwrap(), &[third.incarnation_key()]);
    assert_eq!(plugins.drain(&mut f.game()), Ok(0));
    plugins.shutdown(&mut f.game());
    println!("PB1_RUST_DEPARTURE_KEY_REUSE_UNLOAD_OK=1");
}
