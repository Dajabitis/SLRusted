//! SCP: Secret Laboratory dedicated server written in Rust.
//!
//! Runs the facility as far as it is ported: the Central Server's token key, preauthentication,
//! the Mirror server with the Facility scene objects and the host player, players joining with
//! the map seed, and authentication. The server is not registered on the server list; players
//! join by address.

use std::cell::RefCell;
use std::collections::HashMap;
use std::error::Error;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use chrono::Utc;
use litenet::Config as TransportConfig;
use mirror_proto::{NetworkReader, function_hash, message_id, pack};
use rand::Rng;
use sl_admin::{AdminData, AdminPaths};
use sl_auth::auth::random_string;
use sl_auth::central::{
    CentralConfig, REFRESH_INTERVAL, TokenKey, parse_public_key_response,
    select_and_fetch_token_key,
};
use sl_auth::preauth::{
    BanDetails, Decision, Preauth, PreauthConfig, Preauthenticated, ServerView,
};
use sl_config::Config;
use sl_console::{Console, ConsoleColor, Logger, OutputCode, ServerArgs};
use sl_game::admin::{self, Ctx, Handlers, NextRoundAction, Requests, ServerRoles};
use sl_game::auth::{AuthSettings, Authentication, ConnectionInfo, FIXED_DELTA_TIME};
use sl_game::collision::build_collisions;
use sl_game::damage::Ragdolls;
use sl_game::distribution::{Distribution, door_names};
use sl_game::doors::{Doors, Interactor};
use sl_game::elevators::{ElevatorData, Elevators};
use sl_game::idle::{IdleMode, Settings as IdleSettings, Transition as IdleTransition};
use sl_game::inventory::{Inventories, ItemData};
use sl_game::lockers::LockerInteraction;
use sl_game::map::{apply_spawn_state, map_objects};
use sl_game::objects::{SceneConfig, spawn_scene_objects};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::scp173::Scp173Params;
use sl_game::session::{NickCommand, Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::waypoints::Waypoints;
use sl_mapgen::{MapGenData, MapGenerator};
use sl_metrics::{Metrics, Probe};
use sl_net::driver::{NetDriver, NetHandler, RequestAnswer};
use sl_net::server::RELIABLE;
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer, ServerConfig, ServerEvent};
use sl_physics::data::ColliderFile;
use sl_proto::{Schema, Templates};

const SEED_MESSAGE: &str = "MapGeneration.SeedSynchronizer+SeedMessage";
const ROUND_RESTART_MESSAGE: &str = "RoundRestarting.RoundRestartMessage";
// RoundRestartType.FastRestart has no fields after the type byte.
const FAST_RESTART: u8 = 1;
/// `RoundRestartType.FullRestart`.
const FULL_RESTART: u8 = 0;
/// `RoundRestartType.RedirectRestart`.
const REDIRECT_RESTART: u8 = 2;
/// `RoundRestart.ChangeLevel`: redirected players reconnect after 0.1 s.
const REDIRECT_DELAY: f32 = 0.1;
/// `full_restart_rejoin_time`: seconds clients wait before rejoining a restarted server.
const FULL_RESTART_REJOIN_TIME: f32 = 25.0;
/// `ServerLogs.AppendLog` writes queued entries every 100 ms.
const SERVER_LOGS_FLUSH_INTERVAL: Duration = Duration::from_millis(100);
/// `CustomNetworkManager.FastRestartDelay`.
const FAST_RESTART_DELAY: f64 = 3.2;
/// Keep transport and preauthentication responsive while idle without spinning at the game rate.
const IDLE_POLL_INTERVAL: Duration = Duration::from_millis(20);
const POLL_INTERVAL: Duration = Duration::from_millis(1);
/// `ServerStatic.ProcessServerArgs` arguments followed by a separate value.
const OFFICIAL_ARGS_WITH_VALUE: [&str; 4] =
    ["-appdatapath", "-configpath", "-txbuffer", "-rxbuffer"];
const USAGE: &str =
    "usage: slrusted [--config FILE] [--bind IP] [--port N] [--data DIR] [--seed N] [--slots N] \
[--tickrate N] [--title TEXT] [--offline]

Settings come from the config file (slrusted.toml by default, created with every setting
documented when missing); the flags override it.";

fn round_seed(config: &Config) -> i32 {
    config
        .seed()
        .unwrap_or_else(|| rand::thread_rng().gen_range(1..i32::MAX))
}

fn send_seed(server: &mut MirrorServer, conn: ConnectionId, seed: i32, now: f64) {
    server.send_packed(
        conn,
        &pack(message_id(SEED_MESSAGE), &seed.to_le_bytes()),
        RELIABLE,
        now,
    );
}

/// The collision world with the `WallableSmallNodeRoomConnector` wall bitmasks detected against it
/// and the extracted collider file (the admin toys' bodies read their meshes and layers from it).
type CollisionWorld = (sl_physics::PhysicsWorld, Vec<(u32, u8)>, Arc<ColliderFile>);

/// Builds the collision world in the background (it takes a moment); it arrives on the channel
/// together with the `WallableSmallNodeRoomConnector` wall bitmasks detected against it.
fn load_collisions(
    path: PathBuf,
    facility: sl_mapgen::Facility,
    owners: HashMap<(usize, String), u32>,
    structures: Vec<sl_mapgen::SpawnedStructure>,
    chambers: Vec<(u32, String)>,
    door_panels: sl_game::collision::DoorPanelMap,
) -> Option<mpsc::Receiver<CollisionWorld>> {
    if !path.exists() {
        log("no world/colliders.json: walls do not block sight (re-run tools/asset-extract)");
        return None;
    }
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let started = Instant::now();
        let extras = sl_game::collision::Extras {
            structures: &structures,
            chambers: &chambers,
            door_panels: Some(&door_panels),
        };
        let built = ColliderFile::load(&path).and_then(|data| {
            let (mut physics, missing) = build_collisions(&data, &facility, &owners, extras)?;
            let walls =
                sl_game::collision::detect_connector_walls(&data, &facility, &owners, &mut physics);
            Ok::<_, sl_physics::data::DataError>((physics, missing, walls, data))
        });
        match built {
            Ok((physics, missing, walls, data)) => {
                for m in &missing {
                    log(format!("WARNING: no colliders for {m}"));
                }
                log(format!(
                    "collision world: {} colliders, {} triangles ({} ms)",
                    physics.instances().len(),
                    physics.triangle_count(),
                    started.elapsed().as_millis()
                ));
                if let Some(dynamics) = physics.dynamics() {
                    log(format!(
                        "Rapier: {} map colliders, {} shared mesh variants, {} pickup/projectile prototypes, {} skipped shapes",
                        dynamics.collider_count(),
                        dynamics.shared_mesh_count(),
                        dynamics.pickup_prefab_count(),
                        dynamics.skipped_shape_count(),
                    ));
                } else {
                    log("no rigid-body data: regenerate world/colliders.json to enable Rapier");
                }
                let _ = tx.send((physics, walls, Arc::new(data)));
            }
            Err(e) => log(format!("collision world not loaded: {e}")),
        }
    });
    Some(rx)
}

/// The configuration file, then command line overrides.
fn load_config() -> Result<Config, Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        std::process::exit(0);
    }
    let mut path = PathBuf::from("slrusted.toml");
    let mut overrides = Vec::new();
    // Single-dash arguments are the official server's (LocalAdmin passes them, some with a
    // value after them); ServerArgs reads those.
    let mut ours = Vec::new();
    let mut official = args.into_iter();
    while let Some(arg) = official.next() {
        if arg.starts_with("--") || !arg.starts_with('-') {
            ours.push(arg);
        } else if OFFICIAL_ARGS_WITH_VALUE.contains(&arg.as_str()) {
            official.next();
        }
    }
    let mut it = ours.into_iter();
    while let Some(arg) = it.next() {
        if arg == "--offline" {
            overrides.push((arg, String::new()));
            continue;
        }
        let value = it
            .next()
            .ok_or_else(|| format!("{arg} needs a value\n{USAGE}"))?;
        if arg == "--config" {
            path = PathBuf::from(value);
        } else {
            overrides.push((arg, value));
        }
    }
    let (mut config, created) = Config::load_or_create(&path)?;
    if created {
        log(format!(
            "created {} with the default settings",
            path.display()
        ));
    } else {
        log(format!("loaded {}", path.display()));
    }
    let bad = |flag: &str, e: &dyn std::fmt::Display| format!("{flag}: {e}\n{USAGE}");
    for (flag, value) in overrides {
        match flag.as_str() {
            "--bind" => config.network.bind = value.parse().map_err(|e| bad(&flag, &e))?,
            "--port" => config.network.port = value.parse().map_err(|e| bad(&flag, &e))?,
            "--slots" => config.network.slots = value.parse().map_err(|e| bad(&flag, &e))?,
            "--tickrate" => config.network.tickrate = value.parse().map_err(|e| bad(&flag, &e))?,
            "--offline" => config.network.online = false,
            "--data" => config.world.data = PathBuf::from(value),
            "--seed" => config.world.seed = value.parse().map_err(|e| bad(&flag, &e))?,
            "--title" => config.lobby.player_list_title = value,
            _ => return Err(USAGE.into()),
        }
    }
    Ok(config)
}

/// The server console's output (`ServerConsole.AddLog`): LocalAdmin or stdout.
static LOGGER: OnceLock<Logger> = OnceLock::new();

fn log(text: impl AsRef<str>) {
    log_color(text, ConsoleColor::Gray);
}

fn log_color(text: impl AsRef<str>, color: ConsoleColor) {
    match LOGGER.get() {
        Some(logger) => logger.log(text.as_ref(), color),
        None => println!("{}", text.as_ref()),
    }
}

fn send_code(code: OutputCode) {
    if let Some(logger) = LOGGER.get() {
        logger.send_code(code);
    }
}

fn log_idle_transition(transition: IdleTransition) {
    match transition {
        IdleTransition::Entered => {
            send_code(OutputCode::IdleEnter);
            log("Server has entered the idle mode.")
        }
        IdleTransition::Exited => {
            send_code(OutputCode::IdleExit);
            log("Server has exited the idle mode.")
        }
    }
}

/// What preauthentication needs to know about the server.
struct View<'a> {
    peers: usize,
    slots: usize,
    /// `BanHandler.QueryBan` drops expired bans as it reads, hence the cell.
    data: RefCell<&'a mut AdminData>,
    online: bool,
}

/// `BanDetails` as preauthentication reports it to the client.
fn ban_for_client(ban: sl_admin::BanDetails) -> BanDetails {
    BanDetails {
        expires: ban.expires,
        reason: ban.reason,
    }
}

impl ServerView for View<'_> {
    fn query_ban(
        &self,
        user_id: Option<&str>,
        ip: &str,
    ) -> (Option<BanDetails>, Option<BanDetails>) {
        match self
            .data
            .borrow_mut()
            .bans
            .query_ban(user_id, Some(ip), Utc::now())
        {
            Ok((user, ip)) => (user.map(ban_for_client), ip.map(ban_for_client)),
            Err(e) => {
                log(format!("reading the ban lists failed: {e}"));
                (None, None)
            }
        }
    }
    fn is_whitelisted(&self, user_id: &str) -> bool {
        self.data.borrow().whitelist.is_whitelisted(user_id)
    }
    fn is_on_whitelist(&self, user_id: &str) -> bool {
        self.data.borrow().whitelist.is_on_whitelist(user_id)
    }
    fn has_reserved_slot(&self, user_id: &str) -> bool {
        self.data
            .borrow()
            .reserved_slots
            .has_reserved_slot(user_id, self.online)
    }
    fn ban_team_slots(&self) -> bool {
        self.data.borrow().permissions.ban_team_slots()
    }
    fn ban_team_bypass_geo(&self) -> bool {
        self.data.borrow().permissions.ban_team_bypass_geo()
    }
    fn connected_peers(&self) -> usize {
        self.peers
    }
    fn slots(&self) -> usize {
        self.slots
    }
    fn reserved_slots(&self) -> usize {
        // CustomNetworkManager.ReservedMaxPlayers: no slots beyond max_players are configured.
        0
    }
}

/// The driver's view of the game during one poll.
struct Frame<'a> {
    preauth: &'a mut Preauth,
    view: View<'a>,
    preauthenticated: &'a mut HashMap<SocketAddr, Preauthenticated>,
    world: &'a mut World,
    idle: &'a mut IdleMode,
}

impl NetHandler for Frame<'_> {
    fn connection_request(
        &mut self,
        addr: SocketAddr,
        data: &[u8],
        pending: usize,
    ) -> RequestAnswer {
        if let Some(transition) = self.idle.preauth_attempt(Instant::now()) {
            log_idle_transition(transition);
        }
        match self
            .preauth
            .process(addr, data, pending, Utc::now().timestamp(), &self.view)
        {
            Decision::Accept(p) => {
                let who = if p.user_id.is_empty() {
                    "(offline)".to_owned()
                } else {
                    p.user_id.clone()
                };
                log(format!("preauthenticated {who} from {addr}"));
                self.preauthenticated.insert(addr, p);
                RequestAnswer::Accept
            }
            Decision::Reject { data, force } => {
                log(format!(
                    "rejected connection from {addr} (reason {})",
                    data.first().copied().unwrap_or(0)
                ));
                RequestAnswer::Reject { data, force }
            }
            Decision::Ignore => RequestAnswer::Ignore,
        }
    }

    fn entity_states(&mut self, conn: ConnectionId, now: f64) -> Vec<mirror_proto::Message> {
        self.world.entity_states(conn, now)
    }
}

/// The send tick's view: only the entity states (no connection requests arrive here).
struct SendFrame<'a> {
    world: &'a mut World,
}

impl NetHandler for SendFrame<'_> {
    fn connection_request(
        &mut self,
        _addr: SocketAddr,
        _data: &[u8],
        _pending: usize,
    ) -> RequestAnswer {
        RequestAnswer::Ignore
    }

    fn entity_states(&mut self, conn: ConnectionId, now: f64) -> Vec<mirror_proto::Message> {
        self.world.entity_states(conn, now)
    }
}

/// Where the last verified `publickey.php` response is kept between runs.
const KEY_CACHE: &str = "cache/central_token_key.json";

/// The cached token key, verified with the master key again (a tampered cache is ignored).
fn load_cached_key(data: &std::path::Path, master_pem: &str) -> Option<TokenKey> {
    let body = std::fs::read_to_string(data.join(KEY_CACHE)).ok()?;
    let master = sl_crypto::PublicKey::from_pem(master_pem).ok()?;
    parse_public_key_response(&body, &master).ok()
}

/// Fetches the token key off the game loop: right away, then every `REFRESH_INTERVAL` like
/// `ServerConsole.RefreshPublicKey`. Each verified key is cached and handed to the game.
fn spawn_key_refresh(master_pem: String, data: PathBuf) -> mpsc::Receiver<TokenKey> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        loop {
            let mut central = CentralConfig::default();
            match select_and_fetch_token_key(&mut central, &master_pem) {
                Ok(key) => {
                    log(format!(
                        "Central Server {}: token key SHA-256 {}",
                        central.server, key.sha256
                    ));
                    let path = data.join(KEY_CACHE);
                    if let Some(dir) = path.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    if let Err(e) = std::fs::write(&path, &key.response) {
                        log(format!("could not cache the token key: {e}"));
                    }
                    if tx.send(key).is_err() {
                        return;
                    }
                }
                Err(e) => log(format!("getting the Central Server key failed: {e}")),
            }
            std::thread::sleep(REFRESH_INTERVAL);
        }
    });
    rx
}

fn main() {
    if let Err(e) = run() {
        eprintln!("slrusted: {e}");
        std::process::exit(1);
    }
}

struct RoundScene {
    players: Players,
    session: Session,
    doors: Doors,
    distribution: Distribution,
    collisions: Option<mpsc::Receiver<CollisionWorld>>,
}

#[allow(clippy::too_many_arguments)]
fn build_round(
    config: &Config,
    schema: &Arc<Schema>,
    templates: &Templates,
    mapgen: &MapGenData,
    world: &mut World,
    server: &mut MirrorServer,
    seed: i32,
    now: f64,
) -> Result<RoundScene, Box<dyn Error>> {
    let scene_config = SceneConfig {
        player_list_title: config.lobby.player_list_title.clone(),
    };
    let scene = spawn_scene_objects(schema, &templates.scene, &scene_config, world, server, now)?;
    log(format!("spawned {} scene objects", scene.len()));

    // The facility: the client generates the same rooms from the seed; the server spawns their
    // networked objects and the room connectors.
    let facility = MapGenerator::new(mapgen)?.generate(seed);
    for warning in &facility.warnings {
        log(format!("map generation: {warning}"));
    }
    let (mut map, missing) = map_objects(&facility, templates);
    for m in &missing {
        log(format!("WARNING: no template for map object {m}"));
    }
    let mut door_id_clock = 0;
    apply_spawn_state(schema, &mut map, &mut door_id_clock)?;
    let map_count = map.len();
    let mut anchors = Vec::new();
    let mut warhead_objects = Vec::new();
    let mut facility_objects = Vec::new();
    let mut doors = Doors::new(schema.clone());
    // (prefab instance, identity path) -> net id, for the door panels of the collision world.
    let mut owners: HashMap<(usize, String), u32> = HashMap::new();
    let mut elevators = match ElevatorData::load(&config.world.data.join("world/elevators.json")) {
        Ok(data) => Elevators::new(data),
        Err(e) => {
            log(format!("no elevators ({e}): re-run tools/asset-extract"));
            Elevators::default()
        }
    };
    for o in map {
        let owner_key = (o.instance, o.path.clone());
        let has_waypoint = o.template.net_id_waypoint;
        let position = o.world_position;
        let net_id = world.spawn(server, o.object, None, now);
        facility_objects.push((
            net_id,
            o.template.clone(),
            o.world_position,
            o.world_rotation,
            Some(o.instance),
        ));
        owners.insert(owner_key, net_id);
        doors.add(net_id, &o.template, o.world_position, o.world_rotation);
        doors.set_room(net_id, o.instance);
        doors.set_object_path(net_id, o.path.clone());
        elevators.add_door(net_id, &o.template, o.world_position, o.world_rotation);
        if [
            sl_game::warhead::INTERNAL_PANEL,
            sl_game::warhead::ACTIVATION_PANEL,
            "BlastDoor",
        ]
        .iter()
        .any(|s| o.template.behaviour_index(s).is_some())
        {
            warhead_objects.push((
                net_id,
                o.template.clone(),
                o.world_position,
                o.world_rotation,
            ));
        }
        if has_waypoint {
            anchors.push((net_id, position));
        }
    }
    doors.initialize_airlocks(world, &owners);
    let waypoints = Waypoints::from_net_ids(anchors);
    // ElevatorManager.SpawnAllChambers, once the map is generated.
    for w in elevators.spawn_chambers(
        schema,
        templates,
        world,
        server,
        &mut rand::thread_rng(),
        now,
    ) {
        log(format!("WARNING: {w}"));
    }
    log(format!("{} elevator chambers", elevators.chamber_count()));
    log(format!(
        "generated {} rooms, spawned {map_count} map objects",
        facility.rooms.len()
    ));

    let player_config = PlayerConfig {
        slots: config.network.slots,
        ..Default::default()
    };
    let factory = PlayerFactory::new(schema.clone(), templates, player_config, 0)?;
    let server_random = random_string(32);
    log(format!("generated random salt: {server_random}"));
    let mut players = Players::new(factory, server_random);
    players.spawn_host(world, server, now)?;

    let roles: Vec<HumanRoleData> = serde_json::from_str(&std::fs::read_to_string(
        config.world.data.join("world/roles.json"),
    )?)?;
    let spawnpoints = RoleSpawnpoints::new(&roles, &facility, &mut rand::thread_rng());
    let round_start = templates
        .scene
        .iter()
        .zip(&scene)
        .find(|(t, _)| t.behaviour_index("GameCore.RoundStart").is_some())
        .map(|(t, id)| (*id, t.clone()));
    log(format!(
        "{} relative positioning waypoints",
        waypoints.len()
    ));
    let mut session = Session::new(
        SessionConfig {
            online_mode: config.network.online,
            dms_enabled: config.warhead.dms_enabled,
            dms_activation_time: config.warhead.dms_activation_time,
            team_queue: config.roles.team_queue.clone(),
            allow_scp_overflow: config.roles.allow_scp_overflow,
            lobby_waiting_time: config.lobby.waiting_time,
            late_join_time: config.roles.late_join_time,
            friendly_fire_multiplier: config.gameplay.effective_friendly_fire(),
            end_round_on_one_player: config.gameplay.end_round_on_one_player,
            auto_round_restart_time: config.gameplay.auto_round_restart_time,
            keep_items_after_escaping: config.gameplay.keep_items_after_escaping,
            cuffed_escape_changes_team: config.gameplay.cuffed_escape_changes_team,
            allow_disarmed_interaction: config.gameplay.allow_disarmed_interaction,
            stamina: sl_game::motor::StaminaSettings {
                use_rate: config.gameplay.stamina_balance_use,
                spawn_immunity: config.gameplay.stamina_balance_immunity,
                regen_cooldown: config.gameplay.stamina_balance_regen_cd,
                regen_speed: config.gameplay.stamina_balance_regen_speed,
            },
        },
        schema.clone(),
        spawnpoints,
        waypoints,
        round_start,
        config.network.slots as usize,
    );
    session.set_tickrate(config.network.tickrate);
    // At ParentRoomRegistration, the facility's original SCP-079 interactables already own IDs.
    let scp079_map_count = facility.rooms.iter().try_fold(0u16, |total, room| {
        total.checked_add(mapgen.room(&room.room).scp079_interactables?)
    });
    if scp079_map_count.is_none() {
        log("WARNING: missing SCP-079 interactable counts (re-run tools/asset-extract colliders)");
    }
    let (toys, missing_toys) = session.set_admin_toy_templates(templates, scp079_map_count);
    if missing_toys.is_empty() {
        log(format!("{toys} admin toy prefabs"));
    } else {
        log(format!(
            "WARNING: no usable admin toy prefab for {} (re-run tools/asset-extract identities)",
            missing_toys.join(", ")
        ));
    }
    session.configure_waves(
        config.respawning.enabled(),
        config.respawning.primary_sizes(),
    );
    if let Some((template, &id)) = templates
        .scene
        .iter()
        .zip(&scene)
        .find(|(t, _)| t.behaviour_index(sl_game::round_end::COMPONENT).is_some())
    {
        session.set_round_summary(id, template.clone(), now);
    }
    session.set_elevators(elevators);
    session.set_rooms(sl_game::zones::Rooms::new(&facility));
    let poses = config.world.data.join("world/hitbox_poses.json");
    match std::fs::read(&poses) {
        Ok(bytes) => match sl_game::hitboxes::locomotion::LocomotionPoses::parse(&bytes) {
            Ok(poses) => {
                let roles = session.set_locomotion_poses(poses);
                log(format!(
                    "hitbox locomotion captures for {roles} human roles"
                ));
            }
            Err(error) => log(format!("WARNING: {}: {error}", poses.display())),
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => log(format!("WARNING: {}: {error}", poses.display())),
    }
    for (template, &id) in templates.scene.iter().zip(&scene) {
        session.register_facility_object(
            id,
            template,
            template.local_position,
            template.local_rotation,
            None,
            world,
        );
        if template
            .behaviour_index(sl_game::warhead::COMPONENT)
            .is_some()
        {
            let w = &config.warhead;
            if !session.set_warhead(
                id,
                template,
                sl_game::warhead::Config {
                    start_duration: w.warhead_tminus_start_duration,
                    cooldown: f64::from(w.warhead_cooldown),
                    open_doors: w.open_doors_on_countdown,
                    lock_gates: w.lock_gates_on_countdown,
                    isolate_checkpoints: w.isolate_zones_on_countdown,
                    auto_start: w.auto_warhead_start_minutes * 60.0,
                    auto_lock: w.auto_warhead_lock,
                },
                world,
            ) {
                log("no Alpha Warhead scenarios: re-run tools/asset-extract identities");
            }
        }
        session.add_warhead_object(
            id,
            template,
            template.local_position,
            template.local_rotation,
            now,
        );
    }
    for (id, template, position, rotation, room) in &facility_objects {
        session.register_facility_object(*id, template, *position, *rotation, *room, world);
    }
    for (id, template, position, rotation, _) in &facility_objects {
        if template
            .behaviour_index("Scp914.Scp914Controller")
            .is_some()
            && let Err(e) = session.add_scp914(*id, template, *position, *rotation)
        {
            log(format!("SCP-914 unavailable: {e}"));
        }
    }
    if config.warhead.dms_enabled && session.warhead().is_some_and(|w| !w.deadman_available()) {
        log("Deadman Switch scenario missing: re-run tools/asset-extract identities");
    }
    for (id, template, position, rotation) in warhead_objects {
        session.add_warhead_object(id, &template, position, rotation, now);
    }
    match templates.scene.iter().zip(&scene).find(|(t, _)| {
        t.behaviour_index(sl_game::decontamination::COMPONENT)
            .is_some()
    }) {
        Some((template, &id)) if session.set_decontamination(id, template) => {
            // DecontaminationController.Start: disable_decontamination.
            if config.gameplay.disable_decontamination {
                session.set_decontamination_status(
                    sl_game::decontamination::Status::Disabled,
                    world,
                    &mut doors,
                );
                log("LCZ decontamination is disabled");
            }
        }
        _ => log("no LCZ decontamination phases: re-run tools/asset-extract identities"),
    }
    if let Some((template, &net_id)) = templates
        .scene
        .iter()
        .zip(&scene)
        .find(|(t, _)| t.behaviour_index("Broadcast").is_some())
    {
        session.set_decontamination_broadcast(sl_game::decontamination::AutoBroadcast {
            enabled: config.gameplay.auto_decon_broadcast_enabled,
            text: config.gameplay.auto_decon_broadcast_message.clone(),
            duration: config.gameplay.auto_decon_broadcast_time,
            net_id,
            component_index: template
                .behaviour_index("Broadcast")
                .expect("selected Broadcast template") as u8,
        });
    }

    let items_json = std::fs::read_to_string(config.world.data.join("world/items.json"))?;
    let item_data = ItemData::parse(&items_json)?;
    log(format!(
        "{} keycards, {} firearms",
        item_data.keycard_permissions.len(),
        item_data.firearms.len()
    ));
    let inventories = Inventories::new(item_data);
    let recipe_data: serde_json::Value = serde_json::from_str(&items_json)?;
    session.set_scp914_recipes(sl_game::scp914::Recipes::from_items_value(&recipe_data)?);
    let db = sl_world::ItemDatabase::load(
        config.world.data.join("world/items.json"),
        config.world.data.join("schema/schema.json"),
    )?;
    let available = db.available(0);
    for (&item_type, item) in &available {
        if let Some(t) = item
            .pickup
            .as_ref()
            .and_then(|p| p.asset_id)
            .and_then(|a| templates.prefabs.get(&a))
        {
            session.add_pickup_template(item_type, t.clone(), Some(item.weight.kg()));
        }
    }
    session.set_inventories(inventories);
    if let Err(error) =
        session.spawn_scp244b(&facility, &mut rand::thread_rng(), world, server, now)
    {
        log(format!("SCP-244b spawn: {error}"));
    }
    log(format!(
        "{} throwable grenades",
        session.set_grenade_templates(templates)
    ));
    // The distributors: structures (lockers, pedestals, wall medkits, generators, workstations),
    // locker contents and floor items. They run on UnityEngine.Random in the game, not the seed.
    let mut rng = sl_mapgen::DotNetRandom::new(rand::random());
    let structures = sl_mapgen::distribute_structures(mapgen, &facility, &mut rng)?;
    let structure_colliders = structures.clone();
    let contents = sl_mapgen::fill_lockers(
        &sl_mapgen::locker_instances(mapgen, &facility, &structures),
        &available,
        &mut rng,
    );
    let floor = sl_mapgen::distribute_items(mapgen, &facility, &available, &mut rng);
    let names = door_names(mapgen, &facility, &owners);
    doors.set_names(names.clone());
    let mut distribution = Distribution::new(structures, contents, names);
    let in_rooms = distribution.add_room_lockers(
        mapgen,
        &facility,
        templates,
        &owners,
        &mut session,
        world,
        server,
        now,
    );
    let placed = distribution.spawn(
        mapgen,
        schema,
        templates,
        floor,
        &mut session,
        world,
        server,
        now,
    );
    for w in std::mem::take(&mut distribution.warnings) {
        log(format!("WARNING: {w}"));
    }
    log(format!(
        "spawned {} structures, {} lockers ({} in rooms), {} pickups; {} wait for their doors",
        placed.structures,
        placed.lockers + in_rooms.lockers,
        in_rooms.lockers,
        placed.pickups + in_rooms.pickups,
        placed.waiting
    ));
    match Scp173Params::from_roles(&roles) {
        Some(p) => session.set_scp173(p),
        None => log("roles.json has no SCP-173 subroutines: re-run tools/asset-extract"),
    }
    session.set_ragdolls(Ragdolls::new(&roles, templates));
    // Explosion door damage measures the distance to the door object; doors never move.
    session.set_door_targets(doors.damageable_components());
    session.register_fog_doors(&doors);
    let collisions = load_collisions(
        config.world.data.join("world/colliders.json"),
        facility,
        owners,
        structure_colliders,
        session.elevators().chamber_prefabs(),
        doors.panel_motions(),
    );
    Ok(RoundScene {
        players,
        session,
        doors,
        distribution,
        collisions,
    })
}

fn run() -> Result<(), Box<dyn Error>> {
    // ServerStatic.ProcessServerArgs: what LocalAdmin passes (-console, -port, -appdatapath...).
    let server_args = ServerArgs::parse(std::env::args())?;
    let mut console = Console::from_args(&server_args)?;
    let _ = LOGGER.set(console.logger());
    let mut config = load_config()?;
    if let Some(port) = server_args.port {
        config.network.port = port;
    }
    if let Some(path) = &server_args.app_data_path {
        config.admin.app_folder = PathBuf::from(path);
    }
    log(format!("slrusted {}", env!("CARGO_PKG_VERSION")));

    let schema = Arc::new(Schema::load(&config.world.data.join("schema/schema.json"))?);
    let templates = Templates::load(&schema, &config.world.data.join("world/identities.json"))?;
    log(format!(
        "loaded the schema of SCP:SL {} and {} networked object templates",
        schema.game_version.as_deref().unwrap_or("?"),
        templates.scene.len() + templates.prefabs.len()
    ));

    // The Central Server key that signs player tokens; nobody can authenticate without it. The
    // cached one is used at once; a fresh one is fetched in the background.
    let mut token_key = None;
    let mut key_updates = None;
    if config.network.online {
        let master = schema
            .central_master_key_pem
            .clone()
            .ok_or("the schema has no Central Server master key")?;
        match load_cached_key(&config.world.data, &master) {
            Some(key) => {
                log(format!(
                    "cached Central Server token key SHA-256 {}",
                    key.sha256
                ));
                token_key = Some(key.key);
            }
            None => {
                log("no cached Central Server key; players can authenticate once it is downloaded")
            }
        }
        key_updates = Some(spawn_key_refresh(master, config.world.data.clone()));
    } else {
        log("offline mode: players are not authenticated");
    }

    let mut seed = round_seed(&config);
    log(format!("map seed {seed}"));

    let bind = config.bind_address();
    let server_config = ServerConfig {
        send_rate: config.network.tickrate,
        max_connections: config.network.slots as usize,
        ..Default::default()
    };
    let mut driver = NetDriver::bind(bind, TransportConfig::default(), server_config)?;
    for id in schema.game_message_ids() {
        driver.mirror.register(id);
    }

    // Local performance measurement and metrics export (off by default).
    let metrics = Arc::new(Metrics::default());
    metrics.set_enabled(config.metrics.enabled);
    driver.udp.host.set_metrics(metrics.clone());
    driver.mirror.set_metrics(metrics.clone());
    let mut metrics_endpoint = None;
    if !config.metrics.prometheus_bind.is_empty() {
        let addr: SocketAddr = config.metrics.prometheus_bind.parse()?;
        match sl_metrics::http::spawn(addr, metrics.clone()) {
            Ok((bound, _handle)) => {
                log(format!("metrics endpoint on http://{bound}/metrics"));
                metrics_endpoint = Some(bound);
            }
            Err(e) => log(format!("metrics endpoint not started: {e}")),
        }
    }
    let _ = metrics_endpoint;
    let mut last_metrics_report = Instant::now();

    let mapgen = MapGenData::load(config.world.data.join("world/mapgen.json"))?;
    let mut world = World::new();
    let now = driver.now();
    let RoundScene {
        mut players,
        mut session,
        mut doors,
        mut distribution,
        mut collisions,
    } = build_round(
        &config,
        &schema,
        &templates,
        &mapgen,
        &mut world,
        &mut driver.mirror,
        seed,
        now,
    )?;
    let monotonic_now = Instant::now();
    let mut idle = IdleMode::new(
        IdleSettings {
            enabled: config.idle.idle_mode_enabled,
            idle_time_ms: config.idle.idle_mode_time,
            preauth_time_ms: config.idle.idle_mode_preauth_time,
            tickrate: config.idle.idle_mode_tickrate,
        },
        monotonic_now,
    );
    idle.facility_loaded(monotonic_now);
    idle.set_normal_tickrate(config.network.tickrate);
    let mut join_order: Vec<ConnectionId> = Vec::new();

    // Remote Admin: groups, bans, lists and logs under the app folder.
    let admin_paths = AdminPaths::new(&config.admin.app_folder, config.network.port);
    log(format!(
        "Config files loaded from {}",
        admin_paths.config.display()
    ));
    let mut admin_data = AdminData::load(admin_paths, config.admin.enable_whitelist, Utc::now())?;
    for w in admin_data.permissions.warnings() {
        log_color(w, ConsoleColor::Yellow);
    }
    let named_colors = match admin::roles::load_named_colors(
        &config.world.data.join("world/server_roles.json"),
    ) {
        Ok(colors) => colors,
        Err(e) => {
            log(format!(
                "no world/server_roles.json ({e}): badges use the default colour (re-run tools/asset-extract server_roles)"
            ));
            Vec::new()
        }
    };
    let mut roles = ServerRoles::new(named_colors);
    roles.metrics = Some(metrics.clone());
    players.override_password_enabled = admin_data.permissions.override_enabled();
    if let Some(refusal) = admin_data.permissions.override_refusal() {
        log(refusal);
    }
    roles.rate_limit = (
        config.admin.ratelimit_commands_threshold,
        f64::from(config.admin.ratelimit_commands_window),
    );
    roles.rate_limit_kick = config.admin.ratelimit_kick;
    let handlers = Handlers::new();
    let mut server_info = admin::ServerInfo {
        started: Instant::now(),
        tickrate: config.network.tickrate,
        tps: f64::from(config.network.tickrate),
        port: config.network.port,
        seed,
        online: config.network.online,
        max_players: u32::from(config.network.slots),
        server_name: config.lobby.player_list_title.clone(),
        whitelist: config.admin.enable_whitelist,
        args: std::env::args().skip(1).collect(),
        ip: config.network.bind.to_string(),
        config_seed: config.world.seed,
        contact_email: config.admin.contact_email.clone(),
        bans: admin::BanSettings {
            ip_banning: config.admin.ip_banning,
            broadcast_kicks: config.admin.broadcast_kicks,
            broadcast_kick_text: config.admin.broadcast_kick_text.clone(),
            broadcast_kick_duration: config.admin.broadcast_kick_duration,
            broadcast_bans: config.admin.broadcast_bans,
            broadcast_ban_text: config.admin.broadcast_ban_text.clone(),
            broadcast_ban_duration: config.admin.broadcast_ban_duration,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut requests = Requests::default();
    let mut restart_by_admin = false;
    let mut deferred_commands: Vec<String> = Vec::new();
    let mut last_logs_flush = Instant::now();
    let log_start = sl_admin::logs::LogStartInfo::default();
    if let Err(e) = admin_data
        .logs
        .start_logging(chrono::Local::now().fixed_offset(), &log_start)
    {
        log(format!("server logs: {e}"));
    }
    send_code(OutputCode::RoundRestart);

    let auth_settings = AuthSettings {
        online_mode: config.network.online,
        timeout: config.authentication.timeout,
        use_global_bans: config.authentication.use_global_bans,
        enforce_same_ip: config.authentication.enforce_same_ip,
        skip_enforcement_for_local: config.authentication.skip_enforcement_for_local,
        allow_same_account: config.authentication.same_account_joining,
        ..Default::default()
    };
    let mut auth = Authentication::new(auth_settings, token_key.clone());
    auth.metrics = Some(metrics.clone());
    let preauth_config = PreauthConfig {
        online_mode: config.network.online,
        use_global_bans: config.authentication.use_global_bans,
        ..Default::default()
    };
    let mut preauth = Preauth::new(preauth_config, token_key);
    preauth.metrics = Some(metrics.clone());
    // CharacterClassManager.Start on the host stops delaying connections.
    preauth.delay_connections = false;

    // Names for the log: what clients send that is not handled yet.
    let message_names: HashMap<u16, String> = schema
        .messages
        .iter()
        .map(|m| (m.id, m.name.clone()))
        .collect();
    let command_names: HashMap<u16, String> = schema
        .behaviours
        .iter()
        .flat_map(|b| b.remote_calls.iter().map(|r| (r.hash, r.signature.clone())))
        .collect();
    let mut seen: std::collections::HashSet<(ConnectionId, u16)> = std::collections::HashSet::new();
    let aspect_ratio_hash =
        function_hash("System.Void AspectRatioSync::CmdSetAspectRatio(System.Single)");
    let tag_preferences_hash = function_hash(admin::roles::CMD_SET_LOCAL_TAG_PREFERENCES);
    let password_hash = function_hash(sl_game::auth::CMD_HANDLE_PASSWORD_AUTHENTICATION);
    let set_nick_hash = function_hash(sl_game::nickname::CMD_SET_NICK);
    let mut preauthenticated: HashMap<SocketAddr, Preauthenticated> = HashMap::new();
    let mut addresses: HashMap<ConnectionId, SocketAddr> = HashMap::new();
    let mut connection_info = HashMap::<ConnectionId, ConnectionInfo>::new();
    let mut restart_at = None;
    let mut fixed_time = now;
    let mut last_tick = Instant::now();
    let mut last_gameplay_simulation_time = 0.0;
    log(format!(
        "listening on UDP {} ({} slots, tickrate {})",
        bind, config.network.slots, config.network.tickrate
    ));
    log("waiting for players... (type help for the console commands, /help for Remote Admin)");

    // The Remote Admin's view of the server for one query.
    macro_rules! admin_ctx {
        ($now:expr) => {
            Ctx {
                handlers: &handlers,
                handler: admin::HandlerKind::RemoteAdmin,
                info: &server_info,
                session: &mut session,
                players: &players,
                world: &mut world,
                server: &mut driver.mirror,
                doors: &mut doors,
                auth: &mut auth,
                roles: &mut roles,
                data: &mut admin_data,
                join_order: &join_order,
                schema: &schema,
                now: $now,
                utc: Utc::now(),
                requests: &mut requests,
            }
        };
    }

    loop {
        let frame_start = Instant::now();
        if let Some(rx) = &key_updates {
            while let Ok(key) = rx.try_recv() {
                preauth.central_key = Some(key.key.clone());
                auth.token_key = Some(key.key);
            }
        }

        server_info.idle = idle.active();
        server_info.seed = seed;
        // ServerConsole: commands typed while the Facility reloads wait for the new lobby.
        deferred_commands.extend(console.poll_commands());
        if restart_at.is_none() {
            for line in std::mem::take(&mut deferred_commands) {
                let trimmed = line.trim();
                // SLRusted diagnostics: the metric registry's local report.
                if trimmed == "metrics" || trimmed == "metrics prometheus" {
                    if trimmed == "metrics prometheus" {
                        for l in sl_metrics::prometheus(&metrics).lines() {
                            log(l);
                        }
                    } else {
                        for l in metrics_report(&metrics) {
                            log(l);
                        }
                    }
                    continue;
                }
                let now = driver.now();
                admin::console_command(&mut admin_ctx!(now), trimmed);
            }
        }
        if console.local_admin_lost().is_some() {
            // ServerStatic.OnConsoleExited.
            log("LocalAdmin closed the console connection; shutting down.");
            return Ok(());
        }

        let phase_start = Instant::now();
        {
            let view = View {
                peers: addresses.len(),
                slots: config.network.slots as usize,
                data: RefCell::new(&mut admin_data),
                online: config.network.online,
            };
            idle.simulation_time(Instant::now());
            let mut frame = Frame {
                preauth: &mut preauth,
                view,
                preauthenticated: &mut preauthenticated,
                world: &mut world,
                idle: &mut idle,
            };
            // Accumulate using the state that governed the elapsed interval. A transition
            // handled later in this iteration affects only the next interval.
            driver.poll_receive(&mut frame)?;
        }
        metrics.record(Probe::NetPoll, phase_start.elapsed());
        let now = driver.now();

        let phase_start = Instant::now();
        while let Some(event) = driver.mirror.poll_event() {
            if restart_at.is_some()
                && !matches!(
                    event,
                    ServerEvent::Connected(_) | ServerEvent::Disconnected(_)
                )
            {
                continue;
            }
            match event {
                ServerEvent::Connected(conn) => {
                    let addr = driver.peer_addr(conn);
                    if let Some(addr) = addr {
                        addresses.insert(conn, addr);
                    }
                    log(format!(
                        "connection {conn} from {}",
                        addr.map_or("?".into(), |a| a.to_string())
                    ));
                    let pre = addr.and_then(|a| preauthenticated.remove(&a));
                    connection_info.insert(
                        conn,
                        ConnectionInfo {
                            address: addr.map_or_else(String::new, |a| a.ip().to_string()),
                            preauth_user_id: pre.map(|p| p.user_id).filter(|u| !u.is_empty()),
                            fast_reload: false,
                        },
                    );
                    if restart_at.is_none() {
                        // SeedSynchronizer.OnNewPlayerConnected, after the scene message.
                        send_seed(&mut driver.mirror, conn, seed, now);
                    }
                }
                ServerEvent::Ready(conn) => world.on_ready(&mut driver.mirror, conn, now),
                ServerEvent::AddPlayer(conn) => {
                    match players.on_add_player(&mut world, &mut driver.mirror, conn, now)? {
                        Some(handle) => {
                            if let Some(transition) = idle.player_added(Instant::now()) {
                                log_idle_transition(transition);
                            }
                            let info = connection_info.get(&conn).cloned().unwrap_or_default();
                            auth.on_player_added(conn, info);
                            session.on_player_added(conn);
                            roles.on_player_added(conn);
                            join_order.push(conn);
                            if !config.network.online {
                                // PlayerAuthenticationManager.Start: offline players are ready clients.
                                if let Some(l) = session.on_ready_client(
                                    conn,
                                    &players,
                                    &mut world,
                                    &mut driver.mirror,
                                    now,
                                ) {
                                    log(l);
                                }
                            }
                            log(format!(
                                "player {} joined on connection {conn} (net id {})",
                                handle.player_id, handle.net_id
                            ));
                        }
                        None => log(format!("connection {conn} asked for a second player")),
                    }
                }
                ServerEvent::Message { conn, id, payload }
                    if id
                        == message_id(
                            sl_game::session::spectating::SPECTATED_NET_ID_SYNC_MESSAGE,
                        ) =>
                {
                    if !session.on_spectated_net_id(
                        conn,
                        &payload,
                        &players,
                        &mut driver.mirror,
                        now,
                    ) {
                        driver.mirror.disconnect(conn);
                    }
                }
                ServerEvent::Message { conn, id, .. }
                    if id == message_id(sl_game::session::admin::NOCLIP_TOGGLE_MESSAGE) =>
                {
                    if let Some(text) =
                        session.on_noclip_toggle(conn, &players, &mut driver.mirror, now)
                    {
                        auth.console(&mut driver.mirror, conn, text, "yellow", now);
                    }
                }
                ServerEvent::Message { conn, id, payload }
                    if id == message_id(sl_game::disarming::REQUEST) =>
                {
                    if !session.on_disarm(conn, &payload, &players, &mut driver.mirror, now) {
                        driver.mirror.disconnect(conn);
                    }
                }
                ServerEvent::Message { conn, id, payload }
                    if id == message_id(sl_game::voice::MESSAGE) =>
                {
                    if !session.on_voice(conn, &payload, &players, &mut driver.mirror, now, |c| {
                        !config.network.online || auth.user_id(c).is_some()
                    }) {
                        driver.mirror.disconnect(conn);
                    }
                }
                ServerEvent::Message { conn, id, payload }
                    if id == message_id(sl_game::voice::GROUP_MUTE) =>
                {
                    if !session.on_voice_preferences(conn, &payload) {
                        driver.mirror.disconnect(conn);
                    }
                }
                ServerEvent::Message { conn, id, payload }
                    if id == message_id(sl_game::voice::OVERWATCH_SETTINGS) =>
                {
                    if !session.on_overwatch_settings(conn, &payload) {
                        driver.mirror.disconnect(conn);
                    }
                }
                ServerEvent::Message { conn, id, payload } if id == message_id("TeslaHitMsg") => {
                    let mut reader = NetworkReader::new(&payload);
                    match reader.read_u32() {
                        Ok(gate) if reader.remaining() == 0 => {
                            if !session.on_tesla_hit_message(
                                conn,
                                gate,
                                &players,
                                &mut world,
                                &mut driver.mirror,
                                now,
                            ) {
                                driver.mirror.disconnect(conn);
                            }
                        }
                        _ => driver.mirror.disconnect(conn),
                    }
                }
                ServerEvent::Message { conn, id, payload }
                    if id == message_id(sl_game::pickups::SEARCH_REQUEST)
                        || id == message_id(sl_game::pickups::SEARCH_INVALIDATION) =>
                {
                    if !session.on_search(conn, id, &payload, &mut world, &mut driver.mirror, now) {
                        driver.mirror.disconnect(conn);
                    }
                }
                ServerEvent::Message { conn, id, payload }
                    if id == message_id(sl_game::grenades::REQUEST) =>
                {
                    if !session.on_throwable(
                        conn,
                        &payload,
                        &players,
                        &mut world,
                        &mut driver.mirror,
                        now,
                    ) {
                        driver.mirror.disconnect(conn);
                    }
                }
                ServerEvent::Message { conn, id, payload }
                    if id == message_id(sl_game::scp330::SELECT) =>
                {
                    if !session.on_candy_selection(
                        conn,
                        &payload,
                        &players,
                        &mut world,
                        &mut driver.mirror,
                        now,
                    ) {
                        driver.mirror.disconnect(conn);
                    }
                }
                ServerEvent::Message { conn, id, payload }
                    if id == message_id(sl_game::medicines::STATUS) =>
                {
                    if !session.on_usable(conn, &payload, &mut driver.mirror, now) {
                        driver.mirror.disconnect(conn);
                    }
                }
                ServerEvent::Message { conn, id, payload }
                    if id == message_id(sl_game::item_states::RADIO_COMMAND)
                        || id == message_id(sl_game::item_states::LIGHT_MESSAGE) =>
                {
                    if !session.on_item_state_message(conn, id, &payload) {
                        driver.mirror.disconnect(conn);
                    }
                }
                ServerEvent::Message { conn, id, payload } if id == session.preferences_id() => {
                    if !session.on_preferences(conn, &payload) {
                        driver.mirror.disconnect(conn);
                    }
                }
                ServerEvent::Message { conn, id, payload } if id == session.autosync_id() => {
                    let now = driver.now();
                    if !session.on_autosync(conn, &payload, now) {
                        driver.mirror.disconnect(conn);
                    }
                }
                ServerEvent::Message { conn, id, payload }
                    if id == session.attachment_preference_id() =>
                {
                    if !session.on_attachment_preference(conn, &payload) {
                        driver.mirror.disconnect(conn);
                    }
                }
                ServerEvent::Message { conn, id, payload }
                    if id
                        == message_id(
                            "InventorySystem.Items.Firearms.Attachments.AttachmentsChangeRequest",
                        ) =>
                {
                    if !session.on_attachment_change(conn, &payload) {
                        driver.mirror.disconnect(conn);
                    }
                }
                ServerEvent::Message { conn, id, payload } if id == session.subroutine_id() => {
                    match session.on_subroutine(
                        conn,
                        &payload,
                        &players,
                        &mut world,
                        &mut driver.mirror,
                        now,
                    ) {
                        Ok(logs) => logs.into_iter().for_each(log),
                        Err(_) => driver.mirror.disconnect(conn),
                    }
                }
                ServerEvent::Message { conn, id, payload }
                    if id == message_id("VoiceChat.VoiceChatPrivacySettings+VcPrivacyMessage") =>
                {
                    if !session.on_vc_privacy(conn, &payload, &players) {
                        driver.mirror.disconnect(conn);
                    }
                }
                ServerEvent::Message { conn, id, payload }
                    if id == message_id(sl_game::session::scp1344::STATUS_MESSAGE) =>
                {
                    if !session.on_scp1344_status(conn, &payload, &players, &mut driver.mirror, now)
                    {
                        driver.mirror.disconnect(conn);
                    }
                }
                ServerEvent::Message { conn, id, payload }
                    if id == message_id(sl_game::sss::CLIENT_RESPONSE) =>
                {
                    let permissions: HashMap<ConnectionId, u64> = join_order
                        .iter()
                        .map(|c| (*c, roles.get(*c).map_or(0, |p| p.permissions)))
                        .collect();
                    let logged_names: HashMap<ConnectionId, String> = join_order
                        .iter()
                        .map(|c| {
                            (
                                *c,
                                format!(
                                    "{} ({})",
                                    session.nickname(*c).unwrap_or_default(),
                                    auth.user_id(*c).unwrap_or_default()
                                ),
                            )
                        })
                        .collect();
                    if !session.sss_on_response(
                        conn,
                        &payload,
                        &permissions,
                        &logged_names,
                        &players,
                        &mut world,
                        &mut driver.mirror,
                        now,
                    ) {
                        log(format!(
                            "connection {conn}: malformed SSSClientResponse ({} bytes), disconnecting",
                            payload.len()
                        ));
                        driver.mirror.disconnect(conn);
                    }
                }
                ServerEvent::Message { conn, id, payload }
                    if id == message_id(sl_game::sss::STATUS_REPORT) =>
                {
                    if !session.sss_on_status(conn, &payload) {
                        log(format!(
                            "connection {conn}: malformed SSSUserStatusReport ({} bytes), disconnecting",
                            payload.len()
                        ));
                        driver.mirror.disconnect(conn);
                    }
                }
                ServerEvent::Message { conn, id, payload }
                    if id == session.fpc_from_client_id() =>
                {
                    if !session.on_fpc_from_client(conn, &payload) {
                        // A message that does not deserialize disconnects the client in Mirror.
                        driver.mirror.disconnect(conn);
                    }
                }
                ServerEvent::Message { conn, id, payload } => {
                    if !auth.message_ids().contains(&id) && seen.insert((conn, id)) {
                        let name = message_names.get(&id).map_or("?", String::as_str);
                        log(format!(
                            "connection {conn} sent {name} (not handled yet; logged once)"
                        ));
                    }
                    let bans = RefCell::new(&mut admin_data.bans);
                    // PlayerAuthenticationManager.CheckBans: a local user id ban.
                    let is_user_banned = |user_id: &str| {
                        bans.borrow_mut()
                            .query_ban(Some(user_id), None, Utc::now())
                            .is_ok_and(|(ban, _)| ban.is_some())
                    };
                    let joined = auth.on_message(
                        &mut players,
                        &mut world,
                        &mut driver.mirror,
                        conn,
                        id,
                        &payload,
                        now,
                        Utc::now(),
                        &is_user_banned,
                    );
                    for (from, channel, content) in auth.take_inbox() {
                        admin::on_channel_message(&mut admin_ctx!(now), from, channel, &content);
                    }
                    if let Some(j) = joined {
                        log(format!(
                            "{} authenticated as {:?} (connection {})",
                            j.user_id, j.nickname, j.conn
                        ));
                        session.set_nickname(j.conn, j.nickname.clone());
                        // VoiceChatMutes flags, then ServerRoles.RefreshPermissions and the
                        // real id for admins.
                        let mutes = admin_data.mutes.flags_on_auth(
                            &j.user_id,
                            j.global_mute.as_deref().unwrap_or_default(),
                            true,
                            true,
                            false,
                            j.bypass_bans,
                        );
                        session.set_mute_flags(j.conn, mutes, &mut driver.mirror, now);
                        {
                            let mut ctx = admin_ctx!(now);
                            admin::roles::refresh_permissions(&mut ctx, j.conn, false);
                            admin::roles::refresh_real_id(&mut ctx, j.conn);
                        }
                        // ServerSpecificSettingsSync: the settings pack once authenticated.
                        session.sss_on_authenticated(j.conn, &mut driver.mirror, now);
                        if let Some(l) = session.on_ready_client(
                            j.conn,
                            &players,
                            &mut world,
                            &mut driver.mirror,
                            now,
                        ) {
                            log(l);
                        }
                    }
                }
                ServerEvent::Command { conn, call }
                    if call.function_hash == doors.command_hash()
                        && call.payload.len() >= 4
                        && session.elevator_handles(u32::from_le_bytes(
                            call.payload[..4].try_into().unwrap(),
                        )) =>
                {
                    let own = players.get(conn).is_some_and(|h| h.net_id == call.net_id);
                    let target = u32::from_le_bytes(call.payload[..4].try_into().unwrap());
                    if own {
                        let moved = session.elevator_interact(conn, target, &mut world, &doors);
                        log(format!(
                            "connection {conn}: elevator {}",
                            if moved { "called" } else { "not ready" }
                        ));
                    }
                }
                ServerEvent::Command { conn, call }
                    if call.function_hash == doors.command_hash()
                        && call.payload.len() == 5
                        && session.locker_handles(u32::from_le_bytes(
                            call.payload[..4].try_into().unwrap(),
                        )) =>
                {
                    // CmdServerInteract on a locker: the collider id is the chamber.
                    let own = players.get(conn).is_some_and(|h| h.net_id == call.net_id);
                    let target = u32::from_le_bytes(call.payload[..4].try_into().unwrap());
                    if own {
                        let result = session.locker_interact(
                            conn,
                            target,
                            call.payload[4],
                            &mut world,
                            &mut driver.mirror,
                            now,
                        );
                        match result {
                            LockerInteraction::Toggled {
                                chamber,
                                open,
                                spawn,
                                ..
                            } => log(format!(
                                "connection {conn}: locker {target} chamber {chamber} {}{}",
                                if open { "opened" } else { "closed" },
                                if spawn.is_empty() {
                                    String::new()
                                } else {
                                    format!(", {} items spawned", spawn.len())
                                }
                            )),
                            LockerInteraction::Denied => {
                                log(format!("connection {conn}: locker {target} denied"))
                            }
                            LockerInteraction::Ignored => {}
                        }
                    }
                }
                ServerEvent::Command { conn, call }
                    if call.function_hash == doors.command_hash() =>
                {
                    if call.payload.len() != 5 {
                        driver.mirror.disconnect(conn);
                        continue;
                    }
                    // A command needs authority: only the player's own object.
                    let own = players.get(conn).is_some_and(|h| h.net_id == call.net_id);
                    let role = session.role(conn).unwrap_or_default();
                    if own {
                        let target = u32::from_le_bytes([
                            call.payload[0],
                            call.payload[1],
                            call.payload[2],
                            call.payload[3],
                        ]);
                        if session.admin_toy_handles(target) {
                            let permitted = roles.get(conn).is_some_and(|r| {
                                sl_admin::PermissionsHandler::is_permitted(
                                    r.permissions,
                                    sl_admin::permissions::perm::FACILITY_MANAGEMENT,
                                )
                            });
                            let result = session.interact_admin_toy(
                                conn,
                                target,
                                call.payload[4],
                                permitted,
                                &players,
                                &mut world,
                                &mut driver.mirror,
                                now,
                            );
                            log(format!("connection {conn}: toy interaction {result:?}"));
                            continue;
                        }
                        if session.candy_bowl_handles(target) {
                            session.interact_candy_bowl(
                                conn,
                                target,
                                call.payload[4],
                                &players,
                                &mut world,
                                &mut driver.mirror,
                                now,
                            );
                            continue;
                        }
                        if session.generator_handles(target) {
                            let result = session.interact_generator(
                                conn,
                                target,
                                call.payload[4],
                                &players,
                                &mut world,
                                &mut driver.mirror,
                                now,
                            );
                            log(format!("connection {conn}: generator {result:?}"));
                            continue;
                        }
                        if session.coffee_handles(target) {
                            session.interact_coffee(conn, target, call.payload[4], &mut world);
                            continue;
                        }
                        if session.workstation_handles(target) {
                            if !session.on_workstation_interact(conn, &mut world, &call.payload) {
                                driver.mirror.disconnect(conn);
                            }
                            continue;
                        }
                        if session.scp914_handles(target) {
                            session.interact_scp914(
                                conn,
                                target,
                                call.payload[4],
                                &players,
                                &mut world,
                                &mut driver.mirror,
                                now,
                            );
                            continue;
                        }
                        if session.warhead_handles(target) {
                            session.interact_warhead(
                                conn,
                                target,
                                call.payload[4],
                                &mut world,
                                &mut driver.mirror,
                                now,
                            );
                            continue;
                        }
                        let player = Interactor {
                            position: role.position,
                            alive: session.can_interact(conn),
                            permissions: session.door_permissions(conn),
                            bypass: session.has_admin_flag(
                                conn,
                                sl_game::session::admin::admin_flag::BYPASS_MODE,
                            ),
                        };
                        let result = doors.interact(
                            &mut world,
                            &mut driver.mirror,
                            &call.payload,
                            player,
                            now,
                        );
                        log(format!("connection {conn}: door interaction {result:?}"));
                    }
                }
                ServerEvent::Command { conn, call }
                    if call.function_hash == Inventories::command_hash() =>
                {
                    let own = players.get(conn).is_some_and(|h| h.net_id == call.net_id);
                    if own
                        && !session.has_severed_hands(conn)
                        && let Some((serial, item)) = session.on_select_item(
                            conn,
                            &call.payload,
                            &players,
                            &mut world,
                            &mut driver.mirror,
                            now,
                        )
                    {
                        log(format!(
                            "connection {conn} holds item {item} (serial {serial})"
                        ));
                    }
                }
                ServerEvent::Command { conn, call }
                    if call.function_hash == function_hash(sl_game::inventory::CMD_DROP_AMMO) =>
                {
                    if players.get(conn).is_some_and(|p| p.net_id == call.net_id)
                        && !session.on_drop_ammo(
                            conn,
                            &call.payload,
                            &players,
                            &mut world,
                            &mut driver.mirror,
                            now,
                        )
                    {
                        driver.mirror.disconnect(conn);
                    }
                }
                ServerEvent::Command { conn, call }
                    if call.function_hash == function_hash(sl_game::inventory::CMD_DROP_ITEM) =>
                {
                    if players.get(conn).is_some_and(|p| p.net_id == call.net_id)
                        && !session.on_drop(
                            conn,
                            &call.payload,
                            &players,
                            &mut world,
                            &mut driver.mirror,
                            now,
                        )
                    {
                        driver.mirror.disconnect(conn);
                    }
                }
                ServerEvent::Command { conn, call }
                    if call.function_hash
                        == function_hash(sl_game::inventory::CMD_CONFIRM_ACQUISITION) =>
                {
                    if players.get(conn).is_some_and(|p| p.net_id == call.net_id)
                        && let Some(inventories) = session.inventories_mut()
                        && !inventories.confirm_acquisition(
                            conn,
                            &call.payload,
                            &players,
                            &mut world,
                            &mut driver.mirror,
                            now,
                        )
                    {
                        driver.mirror.disconnect(conn);
                    }
                }
                ServerEvent::Command { conn, call } if call.function_hash == set_nick_hash => {
                    let own = players.get(conn).is_some_and(|h| h.net_id == call.net_id);
                    if own {
                        match session.on_set_nick(conn, &call.payload, &players, &mut world) {
                            Some(NickCommand::Empty) => auth.kick(
                                &players,
                                &world,
                                &mut driver.mirror,
                                conn,
                                "You may not have an empty name.",
                                now,
                            ),
                            Some(_) => {}
                            // A payload that does not deserialize disconnects the caller.
                            None => driver.mirror.disconnect(conn),
                        }
                    }
                }
                ServerEvent::Command { conn, call } if call.function_hash == password_hash => {
                    let own = players.get(conn).is_some_and(|h| h.net_id == call.net_id);
                    if own
                        && !admin::password::on_password_authentication(
                            &mut admin_ctx!(now),
                            conn,
                            &call.payload,
                        )
                    {
                        driver.mirror.disconnect(conn);
                    }
                }
                ServerEvent::Command { conn, call }
                    if call.function_hash == tag_preferences_hash =>
                {
                    let own = players.get(conn).is_some_and(|h| h.net_id == call.net_id);
                    if own
                        && !admin::roles::on_tag_preferences(
                            &mut admin_ctx!(now),
                            conn,
                            &call.payload,
                        )
                    {
                        driver.mirror.disconnect(conn);
                    }
                }
                ServerEvent::Command { conn, call } if call.function_hash == aspect_ratio_hash => {
                    let own = players.get(conn).is_some_and(|h| h.net_id == call.net_id);
                    if own && !session.on_aspect_ratio(conn, &call.payload) {
                        driver.mirror.disconnect(conn);
                    }
                }
                ServerEvent::Command { conn, call } => {
                    if seen.insert((conn, call.function_hash)) {
                        let name = command_names
                            .get(&call.function_hash)
                            .map_or("?", String::as_str);
                        log(format!(
                            "connection {conn} called {name} (not handled yet; logged once)"
                        ));
                    }
                }
                ServerEvent::EntityState { .. } => {}
                ServerEvent::Disconnected(conn) => {
                    metrics.disconnections.inc();
                    let net_id = players.get(conn).map(|handle| handle.net_id);
                    let had_player = net_id.is_some();
                    session.on_disconnected(conn, net_id);
                    players.on_disconnected(&mut world, &mut driver.mirror, conn, now);
                    auth.on_disconnected(conn);
                    roles.on_disconnected(conn);
                    join_order.retain(|c| *c != conn);
                    connection_info.remove(&conn);
                    // The "logged once" set must not accumulate entries for gone connections
                    // across a long session with many reconnects.
                    seen.retain(|(c, _)| *c != conn);
                    let addr = addresses.remove(&conn);
                    log(format!(
                        "connection {conn} ({}) disconnected",
                        addr.map_or("?".into(), |a| a.to_string())
                    ));
                    let idle_now = Instant::now();
                    if had_player
                        && join_order.len() <= 1
                        && let Some(transition) =
                            idle.player_removed(join_order.len() + 1, idle_now)
                    {
                        log_idle_transition(transition);
                    } else if addresses.is_empty()
                        && let Some(transition) = idle.peers_empty(idle_now)
                    {
                        log_idle_transition(transition);
                    }
                }
            }
        }

        metrics.record(Probe::Events, phase_start.elapsed());
        let phase_start = Instant::now();
        driver.poll_send(&mut SendFrame { world: &mut world })?;
        metrics.record(Probe::NetSend, phase_start.elapsed());

        if let Some(transition) = idle.update(Instant::now(), join_order.len() + 1) {
            log_idle_transition(transition);
        }
        let simulation_now = idle.simulation_time(Instant::now());

        if let Some(at) = restart_at {
            if now >= at {
                seed = round_seed(&config);
                log(format!("reloading Facility, map seed {seed}"));
                // RoundRestart.ChangeLevel destroys every admin toy with the scene; remove
                // their collision bodies before the old world goes away.
                let toys = session.clear_admin_toys(&mut world, &mut driver.mirror, now);
                if toys > 0 {
                    log(format!("round restart removed {toys} admin toys"));
                }
                world.clear_scene();
                auth.clear_scene();
                roles.clear();
                join_order.clear();
                seen.clear();
                let build_start = Instant::now();
                let mut next = build_round(
                    &config,
                    &schema,
                    &templates,
                    &mapgen,
                    &mut world,
                    &mut driver.mirror,
                    seed,
                    now,
                )?;
                metrics.record(Probe::RoundBuild, build_start.elapsed());
                metrics.round_restarts.inc();
                next.session.carry_role_history(&mut session);
                // RoundSummary.RoundLock and RoundStart.LobbyLock are static: they outlive
                // the round.
                next.session.set_round_locked(session.round_locked());
                next.session.round.lobby_lock = session.round.lobby_lock;
                RoundScene {
                    players,
                    session,
                    doors,
                    distribution,
                    collisions,
                } = next;
                players.override_password_enabled = admin_data.permissions.override_enabled();
                let now = driver.now();
                driver.mirror.finish_scene_reload(now);
                let connections: Vec<_> = driver.mirror.connections().collect();
                for conn in connections {
                    send_seed(&mut driver.mirror, conn, seed, now);
                }
                preauth.delay_connections = false;
                restart_at = None;
                fixed_time = now;
                idle.facility_loaded(Instant::now());
                last_gameplay_simulation_time = idle.simulation_time(Instant::now());
                // CharacterClassManager.Start on the new host.
                if let Err(e) = admin_data
                    .logs
                    .start_logging(chrono::Local::now().fixed_offset(), &log_start)
                {
                    log(format!("server logs: {e}"));
                }
                send_code(OutputCode::RoundRestart);
                server_info.rounds += 1;
                log("new lobby ready");
            }
            let tick = Instant::now();
            preauth.tick(tick - last_tick, tick);
            last_tick = tick;
            std::thread::sleep(if idle.active() {
                IDLE_POLL_INTERVAL
            } else {
                POLL_INTERVAL
            });
            continue;
        }

        while fixed_time + FIXED_DELTA_TIME as f64 <= now {
            fixed_time += FIXED_DELTA_TIME as f64;
            auth.fixed_update(&players, &world, &mut driver.mirror, now);
        }
        let gameplay_due = idle.gameplay_due(Instant::now());
        let simulation_dt = (simulation_now - last_gameplay_simulation_time).max(0.0);
        let game_start = Instant::now();
        if gameplay_due {
            // Time.smoothDeltaTime, roughly: an average over the last few frames.
            if simulation_dt > 0.0 {
                server_info.tps += (1.0 / simulation_dt - server_info.tps) * 0.1;
            }
            last_gameplay_simulation_time = simulation_now;
            players.update(&mut world, now)?;
            doors.update(&mut world, simulation_dt as f32);
            for message in session.update_scp914(
                &players,
                &mut world,
                &mut driver.mirror,
                &mut doors,
                now,
                simulation_dt,
            ) {
                log(message);
            }
            if let Some(l) = session.update_map_with_simulation(
                &mut world,
                &mut doors,
                now,
                simulation_dt as f32,
            ) {
                log(l);
            }
        }
        if let Some((physics, walls, colliders)) =
            collisions.as_ref().and_then(|c| c.try_recv().ok())
        {
            session.set_admin_toy_colliders(Some(colliders));
            session.set_physics(physics, &world);
            session.sync_doors(doors.open_states(&world));
            for (net_id, bitmask) in walls {
                doors.set_wall_bitmask(&mut world, net_id, bitmask);
            }
            session.register_fog_doors(&doors);
            // Report how many door groups got animated panels registered (a door with none keeps
            // static colliders and would block when open).
            if let Some(physics) = session.physics() {
                let mut ids: Vec<u32> = doors.object_ids().collect();
                ids.sort_unstable();
                ids.dedup();
                let with_panels = ids
                    .iter()
                    .filter(|&&id| physics.has_group_panels(id))
                    .count();
                log(format!(
                    "door panels: {with_panels}/{} door groups animated",
                    ids.len()
                ));
            }
        }
        if gameplay_due {
            for pass in 0..2 {
                let changed = doors.take_changed(&world);
                for &(door, open) in &changed {
                    if open {
                        session.on_door_opened(door, &mut world);
                        let spawned = distribution.on_door_opened(
                            door,
                            &mapgen,
                            &schema,
                            &templates,
                            &mut session,
                            &mut world,
                            &mut driver.mirror,
                            now,
                        );
                        if spawned != Default::default() {
                            log(format!(
                                "door {door} opened: spawned {} structures, {} pickups",
                                spawned.structures, spawned.pickups
                            ));
                        }
                        for w in std::mem::take(&mut distribution.warnings) {
                            log(format!("WARNING: {w}"));
                        }
                    }
                }
                if !changed.is_empty() {
                    session.sync_doors(changed);
                }
                if pass == 0 {
                    let ready_clients: Vec<(ConnectionId, String)> = join_order
                        .iter()
                        .filter_map(|c| match auth.user_id(*c) {
                            Some(u) => Some((*c, u.to_owned())),
                            None if !config.network.online => Some((*c, format!("ID_Offline_{c}"))),
                            None => None,
                        })
                        .collect();
                    // The SSS examples validate FacilityManagement per action.
                    session.set_sss_permissions(
                        join_order
                            .iter()
                            .map(|c| (*c, roles.get(*c).map_or(0, |p| p.permissions)))
                            .collect(),
                    );
                    for l in session.update_with_doors(
                        &players,
                        &mut world,
                        &mut driver.mirror,
                        &ready_clients,
                        Some(&doors),
                        now,
                        simulation_now,
                        simulation_dt,
                    ) {
                        log(l);
                    }
                    session.flush_door_ops(&mut world, &mut doors);
                }
            }
        }
        if gameplay_due {
            metrics.record(Probe::GameTick, game_start.elapsed());
        }
        for (admin, text) in session.take_admin_toy_console(&players) {
            auth.console(&mut driver.mirror, admin, &text, "green", now);
        }
        // What the commands asked for.
        for (text, color) in std::mem::take(&mut requests.logs) {
            log_color(text, color);
        }
        if std::mem::take(&mut requests.reload_admin_data) {
            for e in admin_data.reload(config.admin.enable_whitelist, Utc::now()) {
                log_color(e, ConsoleColor::Red);
            }
            players.override_password_enabled = admin_data.permissions.override_enabled();
            if let Some(refusal) = admin_data.permissions.override_refusal() {
                log(refusal);
            }
        }
        if let Some(state) = requests.idle.take() {
            // IdleMode.SetIdleMode.
            if let Some(transition) = idle.set_active(state, Instant::now()) {
                log_idle_transition(transition);
            }
        }
        if let Some(port) = requests.redirect_port.take() {
            server_info.redirect_port = port;
        }
        if let Some(action) = requests.next_round.take() {
            server_info.next_round = action;
            send_code(match action {
                NextRoundAction::DoNothing => OutputCode::ExitActionReset,
                NextRoundAction::Restart => OutputCode::ExitActionRestart,
                NextRoundAction::Shutdown => OutputCode::ExitActionShutdown,
            });
        }
        if std::mem::take(&mut requests.shutdown) {
            // ServerShutdown: players are told the server is going down (a full restart
            // without reconnecting).
            send_code(OutputCode::ExitActionShutdown);
            let mut payload = vec![FULL_RESTART, 0];
            payload.extend_from_slice(&0f32.to_le_bytes());
            let msg = pack(message_id(ROUND_RESTART_MESSAGE), &payload);
            let connections: Vec<_> = driver.mirror.connections().collect();
            for conn in connections {
                driver.mirror.send_packed(conn, &msg, RELIABLE, now);
            }
            let _ = driver.flush();
            let _ = admin_data.logs.flush();
            log("Shutting down the server...");
            return Ok(());
        }
        if std::mem::take(&mut requests.restart_round) && restart_at.is_none() {
            restart_by_admin = true;
        }
        if last_logs_flush.elapsed() >= SERVER_LOGS_FLUSH_INTERVAL {
            last_logs_flush = Instant::now();
            if let Err(e) = admin_data.logs.flush() {
                log(format!("server logs: {e}"));
            }
        }

        if (session.take_restart_request() || std::mem::take(&mut restart_by_admin))
            && restart_at.is_none()
        {
            // RoundRestart.ChangeLevel: StopNextRound decides whether the server restarts or
            // quits instead of loading a new round.
            if server_info.next_round != NextRoundAction::DoNothing {
                let restart = server_info.next_round == NextRoundAction::Restart;
                if restart {
                    send_code(OutputCode::ExitActionRestart);
                    log("Restarting the server (RestartNextRound command was used)...");
                } else {
                    send_code(OutputCode::ExitActionShutdown);
                    log("Shutting down the server (StopNextRound command was used)...");
                }
                // FullRestart with reconnect when restarting; RedirectRestart to another port or
                // a plain shutdown otherwise.
                let port = server_info.redirect_port;
                let mut payload = if restart {
                    vec![FULL_RESTART, 1, 1]
                } else if port != 0 {
                    log(format!("Redirecting players to port {port}..."));
                    let mut p = vec![REDIRECT_RESTART];
                    p.extend_from_slice(&port.to_le_bytes());
                    p.push(0);
                    p
                } else {
                    vec![FULL_RESTART, 0]
                };
                let offset = if restart {
                    FULL_RESTART_REJOIN_TIME
                } else if port != 0 {
                    REDIRECT_DELAY
                } else {
                    0.0
                };
                payload.extend_from_slice(&offset.to_le_bytes());
                let msg = pack(message_id(ROUND_RESTART_MESSAGE), &payload);
                let connections: Vec<_> = driver.mirror.connections().collect();
                for conn in connections {
                    driver.mirror.send_packed(conn, &msg, RELIABLE, now);
                }
                let _ = driver.flush();
                let _ = admin_data.logs.flush();
                return Ok(());
            }
            let msg = pack(message_id(ROUND_RESTART_MESSAGE), &[FAST_RESTART]);
            let connections: Vec<_> = driver.mirror.connections().collect();
            for conn in connections {
                driver.mirror.send_packed(conn, &msg, RELIABLE, now);
            }
            driver.mirror.begin_scene_reload(now);
            preauth.delay_connections = true;
            restart_at = Some(now + FAST_RESTART_DELAY);
        }

        let tick = Instant::now();
        preauth.tick(tick - last_tick, tick);
        metrics.record(Probe::Preauth, tick.elapsed());
        last_tick = tick;
        metrics.record(Probe::Frame, frame_start.elapsed());
        refresh_gauges(&metrics, &driver, &world, &session, join_order.len() + 1);
        if config.metrics.enabled
            && config.metrics.report_interval > 0
            && last_metrics_report.elapsed()
                >= Duration::from_secs(config.metrics.report_interval.into())
        {
            last_metrics_report = Instant::now();
            for l in metrics_report(&metrics) {
                log(l);
            }
        }
        std::thread::sleep(if idle.active() {
            IDLE_POLL_INTERVAL
        } else {
            POLL_INTERVAL
        });
    }
}

/// Refreshes the point-in-time gauges from the live server state. Cheap: a few len() reads.
fn refresh_gauges(
    metrics: &Metrics,
    driver: &NetDriver,
    world: &World,
    session: &Session,
    players: usize,
) {
    if !metrics.enabled() {
        return;
    }
    metrics.players.set(players as u64);
    metrics.net_objects.set(world.objects().count() as u64);
    metrics
        .physics_bodies
        .set(session.physics().map_or(0, |p| p.instances().len()) as u64);
    let (datagrams, bytes) = driver.udp.host.transmit_queue();
    metrics.send_queue_datagrams.set(datagrams as u64);
    metrics.send_queue_bytes.set(bytes as u64);
    metrics
        .pending_requests
        .set(driver.udp.host.pending_requests() as u64);
    metrics
        .resident_bytes
        .set(process_resident_bytes().unwrap_or(0));
}

/// The process's resident set size, for the memory gauge and reports.
fn process_resident_bytes() -> Option<u64> {
    #[cfg(windows)]
    {
        psapi_working_set()
    }
    #[cfg(not(windows))]
    {
        let status = std::fs::read_to_string("/proc/self/status").ok()?;
        let line = status.lines().find(|l| l.starts_with("VmRSS:"))?;
        let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
        Some(kb * 1024)
    }
}

#[cfg(windows)]
fn psapi_working_set() -> Option<u64> {
    #[repr(C)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
        private_usage: usize,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        #[link_name = "K32GetProcessMemoryInfo"]
        fn get_process_memory_info(
            process: isize,
            counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
    }
    let mut counters = ProcessMemoryCounters {
        cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
        page_fault_count: 0,
        peak_working_set_size: 0,
        working_set_size: 0,
        quota_peak_paged_pool_usage: 0,
        quota_paged_pool_usage: 0,
        quota_peak_non_paged_pool_usage: 0,
        quota_non_paged_pool_usage: 0,
        pagefile_usage: 0,
        peak_pagefile_usage: 0,
        private_usage: 0,
    };
    let ok = unsafe {
        get_process_memory_info(
            GetCurrentProcess(),
            &mut counters,
            std::mem::size_of::<ProcessMemoryCounters>() as u32,
        )
    };
    (ok != 0).then_some(counters.working_set_size as u64)
}

/// The `metrics` console command's text: histograms and the live gauges/counters.
fn metrics_report(metrics: &Metrics) -> Vec<String> {
    let mut out = Vec::new();
    if !metrics.enabled() {
        out.push("metrics: disabled (set [metrics] enabled = true in slrusted.toml)".into());
        return out;
    }
    for (probe, snap) in metrics.histograms() {
        if snap.count > 0 {
            out.push(snap.format_us(probe.name()));
        }
    }
    out.push(format!(
        "players {} | net objects {} | physics colliders {} | send queue {} datagrams / {} bytes | pending requests {}",
        metrics.players.get(),
        metrics.net_objects.get(),
        metrics.physics_bodies.get(),
        metrics.send_queue_datagrams.get(),
        metrics.send_queue_bytes.get(),
        metrics.pending_requests.get(),
    ));
    out.push(format!(
        "net in {} datagrams / {} bytes, out {} / {} | batches in {} out {} | messages in {} out {}",
        metrics.datagrams_in.get(),
        metrics.bytes_in.get(),
        metrics.datagrams_out.get(),
        metrics.bytes_out.get(),
        metrics.batches_in.get(),
        metrics.batches_out.get(),
        metrics.messages_in.get(),
        metrics.messages_out.get(),
    ));
    out.push(format!(
        "connections {} | disconnects {} | auth ok {} failed {} | preauth challenges {} rejected {} | rate limited {} | malformed disconnects {} | round restarts {}",
        metrics.connections.get(),
        metrics.disconnections.get(),
        metrics.auth_ok.get(),
        metrics.auth_failed.get(),
        metrics.preauth_challenges.get(),
        metrics.preauth_rejected.get(),
        metrics.rate_limited.get(),
        metrics.malformed_disconnects.get(),
        metrics.round_restarts.get(),
    ));
    out.push(format!(
        "resident memory {:.1} MiB",
        metrics.resident_bytes.get() as f64 / (1024.0 * 1024.0)
    ));
    out
}
