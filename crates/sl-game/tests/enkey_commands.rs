//! `KeyCommand` (`enkey`) through the Remote Admin dispatcher: four permissions are required,
//! the command is disabled without `enable_crypto_debug`, and with it the keys are printed
//! as BitConverter hex. No extracted data needed beyond schema/identities.

// Strict fixture mode (REV-0601): a missing fixture must fail instead of
// reporting a silent PASS; the default developer run still records the skip.
macro_rules! strict_fixture_missing {
    () => {{
        assert_ne!(
            std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
            Ok("1"),
            "missing fixture under SLRUSTED_STRICT_FIXTURES=1"
        );
        eprintln!("skipped: missing fixture");
    }};
}
use std::path::Path;
use std::sync::Arc;

use sl_admin::permissions::perm;
use sl_game::admin::{self, Ctx, HandlerKind, Handlers, Requests, Sender, ServerInfo, ServerRoles};
use sl_game::auth::{AuthSettings, Authentication};
use sl_game::doors::Doors;
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::RoleSpawnpoints;
use sl_game::waypoints::Waypoints;
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer, ServerConfig};

struct Fixture {
    handlers: Handlers,
    info: ServerInfo,
    session: Session,
    players: Players,
    world: World,
    server: MirrorServer,
    doors: Doors,
    auth: Authentication,
    roles: ServerRoles,
    data: sl_admin::AdminData,
    join_order: Vec<ConnectionId>,
    schema: Arc<sl_proto::Schema>,
    requests: Requests,
}

const ALL_FOUR: u64 = perm::SERVER_CONSOLE_COMMANDS
    | perm::PERMISSIONS_MANAGEMENT
    | perm::PLAYER_SENSITIVE_DATA_ACCESS
    | perm::SERVER_CONFIGS;

fn fixture(crypto_debug: bool) -> Option<Fixture> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let (schema_path, identities_path) = (
        root.join("schema/schema.json"),
        root.join("world/identities.json"),
    );
    if !schema_path.exists() || !identities_path.exists() {
        eprintln!("skipped: extracted data missing");
        return None;
    }
    let schema = Arc::new(sl_proto::Schema::load(&schema_path).unwrap());
    let templates = sl_proto::Templates::load(&schema, &identities_path).unwrap();
    let factory =
        PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap();
    let mut players = Players::new(factory, "salt".into());
    let mut world = World::new();
    let mut server = MirrorServer::new(ServerConfig::default());
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    let mut session = Session::new(
        SessionConfig::default(),
        schema.clone(),
        RoleSpawnpoints::new(
            &[],
            &sl_mapgen::Facility::default(),
            &mut rand::thread_rng(),
        ),
        Waypoints::default(),
        None,
        20,
    );
    let mut roles = ServerRoles::default();
    let mut join_order = Vec::new();
    for conn in [1, 2] {
        server.on_connected(conn, 0.0);
        server.set_ready(conn);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap();
        session.on_player_added(conn);
        roles.on_player_added(conn);
        join_order.push(conn);
    }
    let p1 = roles.get_mut(1).unwrap();
    p1.permissions = ALL_FOUR;
    p1.remote_admin = true;
    let p2 = roles.get_mut(2).unwrap();
    p2.permissions = ALL_FOUR & !perm::SERVER_CONFIGS;
    p2.remote_admin = true;
    Some(Fixture {
        handlers: Handlers::new(),
        info: ServerInfo {
            crypto_debug,
            ..Default::default()
        },
        session,
        players,
        world,
        server,
        doors: Doors::new(schema.clone()),
        auth: Authentication::new(AuthSettings::default(), None),
        roles,
        data: sl_admin::AdminData::in_memory(),
        join_order,
        schema,
        requests: Requests::default(),
    })
}

impl Fixture {
    fn pid(&self, conn: ConnectionId) -> i32 {
        self.players.get(conn).unwrap().player_id
    }

    fn run(&mut self, sender: &Sender, query: &str, now: f64) -> Option<String> {
        let mut ctx = Ctx {
            handlers: &self.handlers,
            handler: HandlerKind::RemoteAdmin,
            invoked_as: String::new(),
            info: &self.info,
            session: &mut self.session,
            players: &mut self.players,
            world: &mut self.world,
            server: &mut self.server,
            doors: &mut self.doors,
            auth: &mut self.auth,
            roles: &mut self.roles,
            data: &mut self.data,
            join_order: &self.join_order,
            schema: &self.schema,
            now,
            utc: chrono::Utc::now(),
            requests: &mut self.requests,
            query: None,
        };
        admin::execute_command(&mut ctx, sender, query)
    }
}

#[test]
fn enkey_is_disabled_without_crypto_debug() {
    let Some(mut f) = fixture(false) else {
        strict_fixture_missing!();
        return;
    };
    let response = f.run(&Sender::Console, "enkey 1", 0.0).unwrap();
    assert!(response.starts_with("This command is disabled on this server!"));
    assert!(response.contains("SECURITY RISK"));
    // Even the console with every permission cannot run it.
    let response = f
        .run(&Sender::Player(1), &format!("enkey {}", f.pid(2)), 0.0)
        .unwrap();
    assert!(response.starts_with("This command is disabled on this server!"));
}

#[test]
fn enkey_needs_all_four_permissions() {
    let Some(mut f) = fixture(true) else {
        strict_fixture_missing!();
        return;
    };
    // Player 2 lacks ServerConfigs.
    let response = f
        .run(&Sender::Player(2), &format!("enkey {}", f.pid(1)), 0.0)
        .unwrap();
    assert!(response.contains("You don't have permissions"));
    assert!(response.contains("ServerConfigs"));
}

#[test]
fn enkey_prints_null_keys_and_targets_the_sender() {
    let Some(mut f) = fixture(true) else {
        strict_fixture_missing!();
        return;
    };
    // No key exchange happened: both keys are null.
    let response = f
        .run(&Sender::Console, &format!("enkey {}", f.pid(1)), 0.0)
        .unwrap();
    assert!(response.starts_with("Encryption keys:\n"));
    assert!(response.contains(": (null)\n"));
    // A player sender with no argument targets itself.
    let response = f.run(&Sender::Player(1), "enkey", 0.0).unwrap();
    assert!(response.starts_with("Encryption keys:\n"));
    assert_eq!(response.lines().count(), 2);
    // No players specified.
    assert_eq!(
        f.run(&Sender::Console, "enkey", 0.0).unwrap(),
        "No players specified!"
    );
    // Unknown ids affect nobody.
    assert_eq!(
        f.run(&Sender::Console, "enkey 99", 0.0).unwrap(),
        "No players specified!"
    );
}

#[test]
fn enkey_is_hidden_from_the_command_list() {
    let h = Handlers::new();
    let def = h.remote_admin.get("enkey").expect("enkey registered");
    assert!(def.hidden);
}
