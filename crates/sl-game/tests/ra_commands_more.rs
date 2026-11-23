//! The Remote Admin commands ported with the final integration pass: `setconfig`,
//! `remoteconsole`, the `elevator` group, `stare`, `096state` and `scp3114history`, through the
//! dispatcher. Needs the extracted data for the SCP fixtures (skipped otherwise).

use std::path::Path;
use std::sync::Arc;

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
    roles_data: Vec<HumanRoleData>,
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
    if paths.iter().any(|p| !p.exists()) {
        eprintln!("skipped: extracted data missing");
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
    // The console has every permission; player 2 has none.
    let p1 = roles.get_mut(1).unwrap();
    p1.permissions = perm::PLAYERS_MANAGEMENT | perm::FORCECLASS_SELF;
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
        roles_data,
    };
    f.set_role(1, role::FACILITY_GUARD);
    f.set_role(2, role::SPECTATOR);
    Some(f)
}

impl Fixture {
    fn set_role(&mut self, conn: ConnectionId, r: i8) {
        self.session.set_role(
            conn,
            r,
            &self.players,
            &mut self.world,
            &mut self.server,
            0.5,
            &mut rand::thread_rng(),
        );
    }

    fn run(&mut self, sender: &Sender, query: &str, now: f64) -> Option<String> {
        let mut ctx = Ctx {
            handlers: &self.handlers,
            handler: HandlerKind::RemoteAdmin,
            info: &self.info,
            session: &mut self.session,
            players: &self.players,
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
fn setconfig_needs_the_server_configs_permission() {
    let Some(mut f) = fixture() else { return };
    let response = f
        .run(&Sender::Player(2), "setconfig FRIENDLY_FIRE true", 1.0)
        .unwrap();
    assert!(response.contains("You don't have permissions"));
    assert!(response.contains("ServerConfigs"));
    assert!(!f.session.config.friendly_fire);
}

#[test]
fn setconfig_validates_the_option_and_the_value() {
    let Some(mut f) = fixture() else { return };
    let response = f.run(&Sender::Console, "setconfig", 1.0).unwrap();
    assert!(response.starts_with("To execute this command provide at least 2 arguments!"));
    let response = f.run(&Sender::Console, "setconfig NOPE 1", 1.0).unwrap();
    assert_eq!(response, "Invalid config NOPE");
    let response = f
        .run(&Sender::Console, "setconfig FRIENDLY_FIRE maybe", 1.0)
        .unwrap();
    assert_eq!(
        response,
        "FRIENDLY_FIRE has invalid value, maybe is not a valid bool!"
    );
}

#[test]
fn setconfig_flips_friendly_fire_with_toggle() {
    let Some(mut f) = fixture() else { return };
    let response = f
        .run(&Sender::Console, "setconfig FRIENDLY_FIRE true", 1.0)
        .unwrap();
    assert_eq!(
        response,
        "Done! Config [FRIENDLY_FIRE] has been set to [True]!"
    );
    assert!(f.session.config.friendly_fire);
    let response = f
        .run(&Sender::Console, "setconfig FRIENDLY_FIRE toggle", 1.0)
        .unwrap();
    assert_eq!(
        response,
        "Done! Config [FRIENDLY_FIRE] has been set to [False]!"
    );
    assert!(!f.session.config.friendly_fire);
}

#[test]
fn setconfig_spawn_protect_and_player_list_title() {
    let Some(mut f) = fixture() else { return };
    let response = f
        .run(
            &Sender::Console,
            "setconfig SPAWN_PROTECT_ENABLED true",
            1.0,
        )
        .unwrap();
    assert_eq!(
        response,
        "Done! Config [SPAWN_PROTECT_ENABLED] has been set to [True]!"
    );
    assert!(f.session.config.spawn_protect.enabled);
    let response = f
        .run(&Sender::Console, "setconfig SPAWN_PROTECT_TIME 12", 1.0)
        .unwrap();
    assert_eq!(
        response,
        "Done! Config [SPAWN_PROTECT_TIME] has been set to [12]!"
    );
    assert_eq!(f.session.config.spawn_protect.duration, 12.0);
    let response = f
        .run(
            &Sender::Console,
            "setconfig PLAYER_LIST_TITLE My Server",
            1.0,
        )
        .unwrap();
    assert_eq!(
        response,
        "Done! Config [PLAYER_LIST_TITLE] has been set to [My Server]!"
    );
    assert_eq!(f.session.config.player_list_title, "My Server");
    let response = f
        .run(&Sender::Console, "setconfig PD_REFRESH_EXIT true", 1.0)
        .unwrap();
    assert_eq!(
        response,
        "Done! Config [PD_REFRESH_EXIT] has been set to [True]!"
    );
}

#[test]
fn remoteconsole_runs_a_console_command_and_rejects_central_ones() {
    let Some(mut f) = fixture() else { return };
    let response = f.run(&Sender::Console, "remoteconsole lenny", 1.0).unwrap();
    assert_eq!(response, "Command \"lenny\" executed in server console!");
    let response = f
        .run(&Sender::Player(2), "remoteconsole lenny", 1.0)
        .unwrap();
    assert!(response.contains("You don't have permissions"));
    let response = f
        .run(&Sender::Console, "remoteconsole !grant", 1.0)
        .unwrap();
    assert!(response.contains("central server commands"));
    let response = f.run(&Sender::Console, "remoteconsole", 1.0).unwrap();
    assert!(response.starts_with("To execute this command provide at least 1 argument!"));
}

#[test]
fn elevator_list_names_every_group() {
    let Some(mut f) = fixture() else { return };
    // No extracted elevator chambers: every group reports itself missing.
    let response = f.run(&Sender::Console, "elevator list", 1.0).unwrap();
    assert!(response.starts_with("Detected the following elevators:"));
    assert!(response.contains("Elevator \"GateA01\" does not exist."));
    assert!(response.contains("Elevator \"GateA02\" does not exist."));
    let response = f.run(&Sender::Player(2), "elevator list", 1.0).unwrap();
    assert!(response.contains("You don't have permissions"));
    assert!(response.contains("FacilityManagement"));
    let response = f.run(&Sender::Console, "elevator lock 999", 1.0).unwrap();
    assert_eq!(response, "Elevator \"999\" not found.");
    let response = f.run(&Sender::Console, "elevator send all 1", 1.0).unwrap();
    assert!(!response.is_empty());
}

#[test]
fn stare_rejects_the_console_and_simulates_an_scp173_stare() {
    let Some(mut f) = fixture() else { return };
    let response = f.run(&Sender::Console, "stare 5", 1.0).unwrap();
    assert_eq!(response, "Only players can run this command.");
    // A human: logged, nothing replied (the original's null response).
    let response = f.run(&Sender::Player(1), "stare 5", 1.0).unwrap();
    assert!(response.is_empty());
    // SCP-173 without its tracker extracted cannot stare.
    f.set_role(1, role::SCP_173);
    let response = f.run(&Sender::Player(1), "stare 5", 1.0).unwrap();
    assert!(response.ends_with("observers tracker not found!"));
    let Some(params) = sl_game::scp173::Scp173Params::from_roles(&f.roles_data) else {
        eprintln!("skipped: roles.json predates the subroutine data");
        return;
    };
    f.session.set_scp173(params);
    f.set_role(1, role::SCP_173);
    let response = f.run(&Sender::Player(1), "stare 5", 1.0).unwrap();
    assert_eq!(response, "SCP-173 stared at successfully!");
    let response = f.run(&Sender::Player(1), "stare abc", 1.0).unwrap();
    assert!(response.starts_with("To execute this command provide the duration!"));
}

#[test]
fn state096_requires_scp096() {
    let Some(mut f) = fixture() else { return };
    let response = f.run(&Sender::Player(1), "096state", 1.0).unwrap();
    assert_eq!(response, "You must be SCP-096 to use this command.");
    let Some(params) = sl_game::scp096::Scp096Params::from_roles(&f.roles_data) else {
        eprintln!("skipped: roles.json predates the subroutine data");
        return;
    };
    f.session.set_scp096(params);
    f.set_role(1, role::SCP_096);
    let response = f.run(&Sender::Player(1), "096state", 1.0).unwrap();
    assert_eq!(
        response,
        "Your current state server-side is: RageState: Docile | AbilityState: None"
    );
}

#[test]
fn scp3114history_starts_empty() {
    let Some(mut f) = fixture() else { return };
    let response = f.run(&Sender::Console, "scp3114history", 1.0).unwrap();
    assert_eq!(
        response,
        "There are no recorded SCP-3114 instances this round."
    );
    let response = f.run(&Sender::Player(2), "scp3114history", 1.0).unwrap();
    assert!(response.contains("You don't have permissions"));
    assert!(response.contains("PlayersManagement"));
}

#[test]
fn spawn_protection_cancels_damage_after_a_role_change() {
    let Some(mut f) = fixture() else { return };
    f.session.config.spawn_protect = sl_game::spawn_protect::SpawnProtection {
        enabled: true,
        can_shoot: false,
        prevent_all: false,
        duration: 8.0,
        teams: vec![i32::from(sl_game::roles::team::CLASS_D)],
    };
    // The role change grants the effect (SpawnProtected.TryGiveProtection).
    f.set_role(2, role::CLASS_D);
    let before = f.session.health(2).unwrap().health;
    let (outcome, dealt) = f.session.deal_damage(
        2,
        sl_game::damage::DamageHandler::universal(10.0, sl_game::damage::translation::UNKNOWN),
        Some(1),
        &f.players,
        &mut f.world,
        &mut f.server,
        0.6,
    );
    assert_eq!(outcome, sl_game::damage::Outcome::Nothing);
    assert_eq!(dealt, 0.0);
    assert_eq!(f.session.health(2).unwrap().health, before);
    // A world hit is not cancelled unless prevent_all is set.
    let (_, dealt) = f.session.deal_damage(
        2,
        sl_game::damage::DamageHandler::universal(10.0, sl_game::damage::translation::UNKNOWN),
        None,
        &f.players,
        &mut f.world,
        &mut f.server,
        0.6,
    );
    assert_eq!(dealt, 10.0);
    f.session.config.spawn_protect.prevent_all = true;
    f.set_role(2, role::CLASS_D);
    let (_, dealt) = f.session.deal_damage(
        2,
        sl_game::damage::DamageHandler::universal(10.0, sl_game::damage::translation::UNKNOWN),
        None,
        &f.players,
        &mut f.world,
        &mut f.server,
        0.7,
    );
    assert_eq!(dealt, 0.0);
    // can_shoot: a protected attacker deals no damage either.
    f.session.config.spawn_protect.prevent_all = false;
    f.session.config.spawn_protect.can_shoot = true;
    f.set_role(1, role::CLASS_D);
    f.set_role(2, role::CLASS_D);
    let (_, dealt) = f.session.deal_damage(
        2,
        sl_game::damage::DamageHandler::universal(10.0, sl_game::damage::translation::UNKNOWN),
        Some(1),
        &f.players,
        &mut f.world,
        &mut f.server,
        0.8,
    );
    assert_eq!(dealt, 0.0);
}
