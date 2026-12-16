//! The name commands (`setname`, `name`, `custominfo`) and `scalechange` through the Remote
//! Admin dispatcher: display names sync through NicknameSync, CombinedName carries the
//! custom-name marker, and the scale message reaches every ready client. Needs the
//! extracted data for the player fixtures.

mod fixture_guard;

use std::path::Path;
use std::sync::Arc;

use mirror_proto::{NetworkReader, message_id, unbatch};
use sl_admin::permissions::perm;
use sl_game::admin::{self, Ctx, HandlerKind, Handlers, Requests, Sender, ServerInfo, ServerRoles};
use sl_game::auth::{AuthSettings, Authentication};
use sl_game::doors::Doors;
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::role;
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::waypoints::Waypoints;
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer, ServerConfig};

const SCALE_MESSAGE: &str = "PlayerRoles.FirstPersonControl.SyncedScaleMessages+ScaleMessage";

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

fn fixture() -> Option<Fixture> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let names = [
        "schema/schema.json",
        "world/identities.json",
        "world/mapgen.json",
        "world/roles.json",
    ];
    let paths: Vec<_> = names.iter().map(|n| root.join(n)).collect();
    if let Some(path) = paths.iter().find(|p| !p.exists()) {
        fixture_guard::missing(path.display());
        return None;
    }
    let schema = Arc::new(sl_proto::Schema::load(&paths[0]).unwrap());
    let templates = sl_proto::Templates::load(&schema, &paths[1]).unwrap();
    let facility = MapGenerator::new(&MapGenData::load(&paths[2]).unwrap())
        .unwrap()
        .generate(12345);
    let roles_data: Vec<HumanRoleData> =
        serde_json::from_str(&std::fs::read_to_string(&paths[3]).unwrap()).unwrap();
    let factory =
        PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap();
    let mut players = Players::new(factory, "salt".into());
    let mut world = World::new();
    let mut server = MirrorServer::new(ServerConfig::default());
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    let spawnpoints = RoleSpawnpoints::new(&roles_data, &facility, &mut rand::thread_rng());
    let mut session = Session::new(
        SessionConfig::default(),
        schema.clone(),
        spawnpoints,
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
        session.set_nickname(conn, format!("Player{conn}"));
        roles.on_player_added(conn);
        join_order.push(conn);
    }
    let p1 = roles.get_mut(1).unwrap();
    p1.permissions = perm::PLAYERS_MANAGEMENT;
    p1.remote_admin = true;
    let p2 = roles.get_mut(2).unwrap();
    p2.permissions = 0;
    p2.remote_admin = true;
    let mut f = Fixture {
        handlers: Handlers::new(),
        info: ServerInfo::default(),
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
    };
    // Deterministic roles: a guard (FPC) and a spectator (no FPC).
    f.session.set_role(
        1,
        role::FACILITY_GUARD,
        &f.players,
        &mut f.world,
        &mut f.server,
        0.5,
        &mut rand::thread_rng(),
    );
    f.session.set_role(
        2,
        role::SPECTATOR,
        &f.players,
        &mut f.world,
        &mut f.server,
        0.5,
        &mut rand::thread_rng(),
    );
    Some(f)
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

    /// ScaleMessage payloads sent to `conn`: (player id, scale).
    fn scale_messages(&mut self, conn: ConnectionId, now: f64) -> Vec<(i32, [f32; 3])> {
        self.scale_deliveries(now)
            .into_iter()
            .filter_map(|(recipient, id, scale)| (recipient == conn).then_some((id, scale)))
            .collect()
    }

    fn scale_deliveries(&mut self, now: f64) -> Vec<(ConnectionId, i32, [f32; 3])> {
        self.server.flush(now);
        let wanted = message_id(SCALE_MESSAGE);
        let mut out = Vec::new();
        while let Some(t) = self.server.poll_transmit() {
            for m in unbatch(&t.data).unwrap().1 {
                if let Ok((id, payload)) = mirror_proto::unpack(m)
                    && id == wanted
                {
                    let mut r = NetworkReader::new(payload);
                    let pid = sl_game::fpc::read_player_id(&mut r).unwrap();
                    let scale = [
                        r.read_f32().unwrap(),
                        r.read_f32().unwrap(),
                        r.read_f32().unwrap(),
                    ];
                    out.push((t.conn, pid, scale));
                }
            }
        }
        out
    }
}

#[test]
fn setname_sets_and_resets_the_display_name() {
    let Some(mut f) = fixture() else { return };
    let response = f
        .run(
            &Sender::Console,
            &format!("setname {} New Name", f.pid(1)),
            1.0,
        )
        .unwrap();
    assert!(response.starts_with("Set "));
    assert!(response.ends_with("'s display name to: New Name"));
    // CombinedName: the cleaned name with the marker, then the nick in parentheses.
    assert_eq!(
        f.session.combined_name(1),
        "New Name<color=#855439>*</color> (Player1)"
    );
    // The `name` command shows it.
    let response = f
        .run(&Sender::Console, &format!("name {}", f.pid(1)), 1.0)
        .unwrap();
    assert!(response.contains("New Name<color=#855439>*</color> (Player1)"));
    // Reset: no text argument.
    let response = f
        .run(&Sender::Console, &format!("setnick {}", f.pid(1)), 2.0)
        .unwrap();
    assert!(response.starts_with("Reset "));
    assert_eq!(f.session.combined_name(1), "Player1");
    // `NicknameSync.UpdateCustomName` + `Misc.SanitizeRichText`: the angle brackets are
    // replaced, not the whole tag, so `<b>` becomes `b`; the result is cut to 48 units.
    f.run(
        &Sender::Console,
        &format!("setname {} <b>{}</b>", f.pid(1), "x".repeat(60)),
        3.0,
    );
    let combined = f.session.combined_name(1);
    let mut expected = String::from("b");
    expected.push_str(&"x".repeat(47));
    assert!(combined.starts_with(&expected), "{combined}");
    assert!(combined.ends_with("<color=#855439>*</color> (Player1)"));
}

#[test]
fn custominfo_sets_and_resets_the_info_string() {
    let Some(mut f) = fixture() else { return };
    let response = f
        .run(
            &Sender::Console,
            &format!("custominfo {} some info text", f.pid(2)),
            1.0,
        )
        .unwrap();
    assert!(response.ends_with("'s custom info to: some info text"));
    let response = f
        .run(&Sender::Console, &format!("cinfo {}", f.pid(2)), 2.0)
        .unwrap();
    assert!(response.ends_with("'s custom info."));
    // Unknown players.
    assert_eq!(
        f.run(&Sender::Console, "custominfo 99", 2.0).unwrap(),
        "Cannot find player! Try using the player ID!"
    );
}

#[test]
fn name_commands_require_players_management() {
    let Some(mut f) = fixture() else { return };
    for cmd in ["setname 1 x", "name 1", "custominfo 1 x"] {
        let response = f.run(&Sender::Player(2), cmd, 1.0).unwrap();
        assert!(response.contains("You don't have permissions"), "{cmd}");
    }
    // Missing arguments keep the usage text.
    assert!(
        f.run(&Sender::Console, "setname", 1.0)
            .unwrap()
            .contains("provide at least 1 argument")
    );
}

#[test]
fn scalechange_sends_the_scale_to_every_ready_client() {
    let Some(mut f) = fixture() else { return };
    // No permission check in the original: player 2 (no permissions) may run it.
    let response = f
        .run(
            &Sender::Player(2),
            &format!("scalechange {} 2 3 2", f.pid(1)),
            1.0,
        )
        .unwrap();
    assert_eq!(response, "Sucessfully scaled 1/1 player");
    assert_eq!(f.session.scale(1), [2.0, 3.0, 2.0]);
    // Both ready clients got the message with the target's player id.
    let msgs = f.scale_messages(2, 1.0);
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0], (f.pid(1), [2.0, 3.0, 2.0]));
    // A spectator has no FPC role: not scaled.
    let response = f
        .run(
            &Sender::Console,
            &format!("changescale {} 2 2 2", f.pid(2)),
            2.0,
        )
        .unwrap();
    assert_eq!(response, "Sucessfully scaled 0/1 player");
    assert_eq!(f.session.scale(2), [1.0; 3]);
    // Bad numbers and missing arguments.
    assert_eq!(
        f.run(
            &Sender::Console,
            &format!("scalechange {} x 1 1", f.pid(1)),
            3.0
        )
        .unwrap(),
        "Unable to parse x for X scale"
    );
    assert_eq!(
        f.run(&Sender::Console, "scalechange 1 2 3", 3.0).unwrap(),
        "Please enter 4 arguments."
    );
    assert_eq!(
        f.run(&Sender::Console, "scalechange 99 1 1 1", 3.0)
            .unwrap(),
        "No player(s) found"
    );
}

#[test]
fn ready_client_gets_default_and_custom_fpc_scales_only() {
    let mut f = fixture().expect("extracted map and player fixtures must exist");
    let existing_default = 1;
    let existing_spectator = 2;
    let existing_custom = 3;
    let newcomer = 4;
    let now = 1.0;
    f.server.on_connected(existing_custom, now);
    f.server.set_ready(existing_custom);
    f.players
        .on_add_player(&mut f.world, &mut f.server, existing_custom, now)
        .unwrap()
        .unwrap();
    f.session.on_player_added(existing_custom);
    f.session.set_role(
        existing_custom,
        role::FACILITY_GUARD,
        &f.players,
        &mut f.world,
        &mut f.server,
        now,
        &mut rand::thread_rng(),
    );
    let custom = [2.0, 3.0, 2.0];
    f.session
        .set_scale(existing_custom, custom, &f.players, &mut f.server, now);
    f.session
        .set_scale(existing_spectator, custom, &f.players, &mut f.server, now);
    let _ = f.scale_deliveries(now);

    let now = 2.0;
    f.server.on_connected(newcomer, now);
    f.server.set_ready(newcomer);
    f.players
        .on_add_player(&mut f.world, &mut f.server, newcomer, now)
        .unwrap()
        .unwrap();
    f.session.on_player_added(newcomer);
    f.session
        .on_ready_client(newcomer, &f.players, &mut f.world, &mut f.server, now);

    assert_eq!(
        f.scale_deliveries(now),
        [
            (newcomer, f.pid(existing_default), [1.0; 3]),
            (newcomer, f.pid(existing_custom), custom),
        ],
    );
}
