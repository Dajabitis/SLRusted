//! SCP: Secret Laboratory dedicated server written in Rust.
//!
//! Runs the facility as far as it is ported: the Central Server's token key, preauthentication,
//! the Mirror server with the Facility scene objects and the host player, players joining with
//! the map seed, and authentication. The server is not registered on the server list; players
//! join by address.

use std::collections::HashMap;
use std::error::Error;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use chrono::Utc;
use litenet::Config as TransportConfig;
use mirror_proto::{NetworkReader, function_hash, message_id, pack};
use rand::Rng;
use sl_auth::auth::random_string;
use sl_auth::central::{
    CentralConfig, REFRESH_INTERVAL, TokenKey, parse_public_key_response,
    select_and_fetch_token_key,
};
use sl_auth::preauth::{
    BanDetails, Decision, Preauth, PreauthConfig, Preauthenticated, ServerView,
};
use sl_config::Config;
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
use sl_game::roles::{is_supported, parse_role, role_name};
use sl_game::scp173::Scp173Params;
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::waypoints::Waypoints;
use sl_mapgen::{MapGenData, MapGenerator};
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
/// `CustomNetworkManager.FastRestartDelay`.
const FAST_RESTART_DELAY: f64 = 3.2;
/// Keep transport and preauthentication responsive while idle without spinning at the game rate.
const IDLE_POLL_INTERVAL: Duration = Duration::from_millis(20);
const POLL_INTERVAL: Duration = Duration::from_millis(1);
const USAGE: &str =
    "usage: slrusted [--config FILE] [--bind IP] [--port N] [--data DIR] [--seed N] [--slots N] \
[--tickrate N] [--title TEXT] [--offline]

Settings come from the config file (slrusted.toml by default, created with every setting
documented when missing); the flags override it.";

/// A player by connection or player id, as `players` lists them.
fn find_player(
    join_order: &[ConnectionId],
    players: &Players,
    target: &str,
) -> Option<ConnectionId> {
    let n = target.parse::<i32>().ok()?;
    join_order.iter().copied().find(|c| *c == n).or_else(|| {
        join_order
            .iter()
            .copied()
            .find(|c| players.get(*c).is_some_and(|h| h.player_id == n))
    })
}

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

/// Builds the collision world in the background (it takes a moment); it arrives on the channel.
fn load_collisions(
    path: PathBuf,
    facility: sl_mapgen::Facility,
    owners: HashMap<(usize, String), u32>,
    structures: Vec<sl_mapgen::SpawnedStructure>,
    chambers: Vec<(u32, String)>,
) -> Option<mpsc::Receiver<sl_physics::PhysicsWorld>> {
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
        };
        let built = ColliderFile::load(&path)
            .and_then(|data| build_collisions(&data, &facility, &owners, extras));
        match built {
            Ok((physics, missing)) => {
                for m in &missing {
                    log(format!("WARNING: no colliders for {m}"));
                }
                log(format!(
                    "collision world: {} colliders, {} triangles ({} ms)",
                    physics.instances().len(),
                    physics.triangle_count(),
                    started.elapsed().as_millis()
                ));
                let _ = tx.send(physics);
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
    let mut it = args.into_iter();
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

fn log(text: impl AsRef<str>) {
    println!(
        "[{}] {}",
        chrono::Local::now().format("%H:%M:%S%.3f"),
        text.as_ref()
    );
}

fn log_idle_transition(transition: IdleTransition) {
    match transition {
        IdleTransition::Entered => log("server entered idle mode"),
        IdleTransition::Exited => log("server exited idle mode"),
    }
}

/// What preauthentication needs to know about the server. No bans, whitelist or reserved slots
/// are configured yet.
struct View {
    peers: usize,
    slots: usize,
}

impl ServerView for View {
    fn query_ban(&self, _: Option<&str>, _: &str) -> (Option<BanDetails>, Option<BanDetails>) {
        (None, None)
    }
    fn is_whitelisted(&self, _: &str) -> bool {
        true
    }
    fn is_on_whitelist(&self, _: &str) -> bool {
        false
    }
    fn has_reserved_slot(&self, _: &str) -> bool {
        false
    }
    fn ban_team_slots(&self) -> bool {
        false
    }
    fn ban_team_bypass_geo(&self) -> bool {
        false
    }
    fn connected_peers(&self) -> usize {
        self.peers
    }
    fn slots(&self) -> usize {
        self.slots
    }
    fn reserved_slots(&self) -> usize {
        0
    }
}

/// The driver's view of the game during one poll.
struct Frame<'a> {
    preauth: &'a mut Preauth,
    view: View,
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

/// Lines typed into the server console.
fn spawn_console() -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        let mut line = String::new();
        while stdin.read_line(&mut line).is_ok_and(|n| n > 0) {
            if tx.send(line.trim().to_owned()).is_err() {
                return;
            }
            line.clear();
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
    collisions: Option<mpsc::Receiver<sl_physics::PhysicsWorld>>,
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
            let weight = match item.weight {
                sl_world::ItemWeight::Known(w) => Some(w),
                sl_world::ItemWeight::Firearm => None,
            };
            session.add_pickup_template(item_type, t.clone(), weight);
        }
    }
    session.set_inventories(inventories);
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
    let collisions = load_collisions(
        config.world.data.join("world/colliders.json"),
        facility,
        owners,
        structure_colliders,
        session.elevators().chamber_prefabs(),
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
    let config = load_config()?;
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
    let console = spawn_console();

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
    let preauth_config = PreauthConfig {
        online_mode: config.network.online,
        use_global_bans: config.authentication.use_global_bans,
        ..Default::default()
    };
    let mut preauth = Preauth::new(preauth_config, token_key);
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
    log(
        "waiting for players... (console: forcestart, forcewave, decontamination, forceclass, give, tp, players, help, quit)",
    );

    loop {
        if let Some(rx) = &key_updates {
            while let Ok(key) = rx.try_recv() {
                preauth.central_key = Some(key.key.clone());
                auth.token_key = Some(key.key);
            }
        }

        while let Ok(line) = console.try_recv() {
            let words: Vec<&str> = line.split_whitespace().collect();
            if restart_at.is_some() && !matches!(words.first(), Some(&("quit" | "exit" | "stop"))) {
                log("round is restarting");
                continue;
            }
            if let [cmd, side] = words[..]
                && cmd.eq_ignore_ascii_case("forcewave")
            {
                let wave = match side.to_ascii_lowercase().as_str() {
                    "ntf" => Some(sl_game::respawn::Wave::Ntf),
                    "chaos" => Some(sl_game::respawn::Wave::Chaos),
                    "ntf-mini" => Some(sl_game::respawn::Wave::NtfMini),
                    "chaos-mini" => Some(sl_game::respawn::Wave::ChaosMini),
                    _ => None,
                };
                match wave {
                    Some(wave) if session.force_wave(wave) => {
                        log(format!("queued a {wave:?} wave"))
                    }
                    Some(_) => {
                        log("no wave can be queued now (round phase, pending wave or tokens)")
                    }
                    None => log("usage: forcewave <ntf|chaos|ntf-mini|chaos-mini>"),
                }
                continue;
            }
            if let [cmd, "time", value] = words[..]
                && cmd.eq_ignore_ascii_case("decontamination")
            {
                match value.parse::<f32>().ok().filter(|v| v.is_finite()) {
                    Some(value)
                        if session.set_decontamination_time_offset(
                            value,
                            &mut world,
                            driver.now(),
                        ) =>
                    {
                        log(format!("LCZ time offset set to {value} seconds"))
                    }
                    _ => log("usage: decontamination time <finite offset seconds>"),
                }
                continue;
            }
            if let [cmd, action] = words[..]
                && cmd.eq_ignore_ascii_case("decontamination")
            {
                use sl_game::decontamination::Status;
                // CommandSystem.Commands.RemoteAdmin.Decontamination: force keeps a disabled
                // countdown disabled; repeating the current state does nothing.
                let current = session.decontamination().map(|d| d.status());
                let status = match action.to_ascii_lowercase().as_str() {
                    "force" | "f" => Some(Status::Forced),
                    "disable" | "d" | "0" | "off" => Some(Status::Disabled),
                    "enable" | "e" | "1" | "on" => Some(Status::None),
                    _ => None,
                };
                match (current, status) {
                    (_, None) => log(
                        "usage: decontamination <force|disable|enable> or decontamination time <seconds>",
                    ),
                    (None, _) => log("LCZ decontamination is not available"),
                    (Some(c), Some(s))
                        if c == s || (s == Status::Forced && c == Status::Disabled) =>
                    {
                        log(format!("LCZ decontamination stays {c:?}"))
                    }
                    (Some(_), Some(s)) => {
                        session.set_decontamination_status(s, &mut world, &mut doors);
                        log(format!("LCZ decontamination set to {s:?}"));
                    }
                }
                continue;
            }
            if let [cmd, who, x, y, z] = words[..]
                && cmd.eq_ignore_ascii_case("tp")
            {
                let position = [x, y, z].map(|v| v.parse::<f32>().ok().filter(|v| v.is_finite()));
                match (find_player(&join_order, &players, who), position) {
                    (None, _) => log(format!("no player {who} (see players)")),
                    (Some(conn), [Some(x), Some(y), Some(z)]) => {
                        let now = driver.now();
                        if session.teleport(conn, [x, y, z], &mut driver.mirror, now) {
                            log(format!("connection {conn} teleported to {x} {y} {z}"));
                        } else {
                            log(format!("connection {conn} is not alive"));
                        }
                    }
                    _ => log("usage: tp <player> <x> <y> <z>"),
                }
                continue;
            }
            if let [cmd, action] = words[..]
                && cmd.eq_ignore_ascii_case("warhead")
            {
                let result = match action.to_ascii_lowercase().as_str() {
                    "start" => session.start_warhead(&mut world, now),
                    "cancel" => session.cancel_warhead(&mut world, now),
                    _ => {
                        log("usage: warhead <start|cancel>");
                        continue;
                    }
                };
                log(format!(
                    "warhead {action}: {}",
                    if result {
                        "accepted"
                    } else {
                        "unavailable or blocked by state"
                    }
                ));
                continue;
            }
            if let [cmd, who, to] = words[..]
                && cmd.eq_ignore_ascii_case("tp")
            {
                let from = find_player(&join_order, &players, who);
                let dest = find_player(&join_order, &players, to)
                    .and_then(|c| session.role(c))
                    .filter(|r| r.is_alive());
                match (from, dest) {
                    (None, _) => log(format!("no player {who} (see players)")),
                    (_, None) => log(format!("player {to} is not alive")),
                    (Some(conn), Some(r)) => {
                        let now = driver.now();
                        if session.teleport(conn, r.position, &mut driver.mirror, now) {
                            log(format!("connection {conn} teleported to player {to}"));
                        } else {
                            log(format!("connection {conn} is not alive"));
                        }
                    }
                }
                continue;
            }
            if let [cmd, target, item, settings] = words[..]
                && cmd.eq_ignore_ascii_case("givecard")
            {
                let now = driver.now();
                let result = (|| -> Result<u16, Box<dyn std::error::Error>> {
                    let conn =
                        find_player(&join_order, &players, target).ok_or("no such player")?;
                    let item_type =
                        schema.enum_value("ItemType", item).ok_or("unknown item")? as i32;
                    let options = serde_json::from_str::<sl_game::keycards::CardOptions>(
                        &std::fs::read_to_string(settings)?,
                    )?;
                    Ok(session
                        .inventories_mut()
                        .ok_or("inventories unavailable")?
                        .give_card(
                            conn,
                            item_type,
                            &options,
                            &players,
                            &mut world,
                            &mut driver.mirror,
                            now,
                        )?)
                })();
                match result {
                    Ok(s) => log(format!("custom card given (serial {s})")),
                    Err(e) => log(format!("givecard: {e}")),
                }
                continue;
            }
            if let [cmd, target, item, ref rest @ ..] = words[..]
                && cmd.eq_ignore_ascii_case("give")
                && rest.len() <= 1
            {
                let conn = find_player(&join_order, &players, target);
                let amount = rest
                    .first()
                    .and_then(|a| a.parse::<u16>().ok())
                    .unwrap_or(30);
                match (conn, schema.enum_value("ItemType", item)) {
                    (None, _) => log(format!("no player {target} (see players)")),
                    (_, None) => log(format!("unknown item {item}")),
                    (Some(conn), Some(t)) => {
                        let now = driver.now();
                        let name = schema.enum_name("ItemType", t).unwrap_or("?").to_owned();
                        let given = session.inventories_mut().and_then(|inv| {
                            inv.give(
                                conn,
                                t as i32,
                                amount,
                                &players,
                                &mut world,
                                &mut driver.mirror,
                                now,
                            )
                        });
                        match given {
                            Some(0) => log(format!("connection {conn} got {amount} {name}")),
                            Some(serial) => {
                                log(format!("connection {conn} got {name} (serial {serial})"))
                            }
                            None => log(format!("connection {conn} has no room for {name}")),
                        }
                    }
                }
                continue;
            }
            if let [cmd, target, class] = words[..]
                && cmd.eq_ignore_ascii_case("forceclass")
            {
                let conn = find_player(&join_order, &players, target);
                match (conn, parse_role(class)) {
                    (None, _) => log(format!("no player {target} (see players)")),
                    (_, None) => log(format!("unknown role {class}")),
                    (Some(_), Some(r)) if !is_supported(r) => {
                        log(format!("role {} is not ported yet", role_name(r)))
                    }
                    (Some(conn), Some(r)) => {
                        let now = driver.now();
                        let mut rng = rand::thread_rng();
                        session.set_role(
                            conn,
                            r,
                            &players,
                            &mut world,
                            &mut driver.mirror,
                            now,
                            &mut rng,
                        );
                        log(format!("connection {conn} is now {}", role_name(r)));
                    }
                }
                continue;
            }
            match line.to_lowercase().as_str() {
                "" => {}
                "forcestart" | "fs" => {
                    if session.force_start(&mut world) {
                        log("the round will start");
                    } else {
                        log("the round has already started");
                    }
                }
                "players" | "list" => {
                    log(format!("{} player(s)", join_order.len()));
                    for conn in &join_order {
                        let user = auth.user_id(*conn).unwrap_or("(not authenticated)");
                        let r = session.role(*conn).map_or(-1, |r| r.role);
                        let id = players.get(*conn).map_or(0, |h| h.player_id);
                        log(format!(
                            "  connection {conn}, player id {id}: {user}, {}",
                            role_name(r)
                        ));
                    }
                }
                "quit" | "exit" | "stop" => {
                    log("shutting down");
                    return Ok(());
                }
                "help" => log(
                    "commands: forcestart (fs), forcewave <ntf|chaos|ntf-mini|chaos-mini>, decontamination <force|disable|enable> or decontamination time <seconds>, warhead <start|cancel>, forceclass <player> <role>, give <player> <item> [ammo amount], tp <player> <to player | x y z>, players (list), quit (exit, stop)",
                ),
                other => log(format!("unknown command: {other} (try help)")),
            }
        }

        let view = View {
            peers: addresses.len(),
            slots: config.network.slots as usize,
        };
        idle.simulation_time(Instant::now());
        let mut frame = Frame {
            preauth: &mut preauth,
            view,
            preauthenticated: &mut preauthenticated,
            world: &mut world,
            idle: &mut idle,
        };
        // Accumulate using the state that governed the elapsed interval. A transition handled
        // later in this iteration affects only the next interval.
        driver.poll(&mut frame)?;
        let now = driver.now();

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
                    let joined = auth.on_message(
                        &mut players,
                        &mut world,
                        &mut driver.mirror,
                        conn,
                        id,
                        &payload,
                        now,
                        Utc::now(),
                        &|_| false,
                    );
                    if let Some(j) = joined {
                        log(format!(
                            "{} authenticated as {:?} (connection {})",
                            j.user_id, j.nickname, j.conn
                        ));
                        session.set_nickname(j.conn, j.nickname.clone());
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
                            permissions: session
                                .inventories()
                                .map_or(0, |i| i.held_permissions(conn)),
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
                        && let Some(inventories) = session.inventories_mut()
                        && let Some((serial, item)) =
                            inventories.select(conn, &call.payload, &players, &mut world)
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
                    let net_id = players.get(conn).map(|handle| handle.net_id);
                    let had_player = net_id.is_some();
                    session.on_disconnected(conn, net_id);
                    players.on_disconnected(&mut world, &mut driver.mirror, conn, now);
                    auth.on_disconnected(conn);
                    join_order.retain(|c| *c != conn);
                    connection_info.remove(&conn);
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

        if let Some(transition) = idle.update(Instant::now(), join_order.len() + 1) {
            log_idle_transition(transition);
        }
        let simulation_now = idle.simulation_time(Instant::now());

        if let Some(at) = restart_at {
            if now >= at {
                seed = round_seed(&config);
                log(format!("reloading Facility, map seed {seed}"));
                world.clear_scene();
                auth.clear_scene();
                join_order.clear();
                seen.clear();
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
                next.session.carry_role_history(&mut session);
                RoundScene {
                    players,
                    session,
                    doors,
                    distribution,
                    collisions,
                } = next;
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
        if gameplay_due {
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
        if let Some(physics) = collisions.as_ref().and_then(|c| c.try_recv().ok()) {
            session.set_physics(physics);
            session.sync_doors(doors.open_states(&world));
        }
        if gameplay_due {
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
        }
        if gameplay_due {
            let ready_clients: Vec<(ConnectionId, String)> = join_order
                .iter()
                .filter_map(|c| match auth.user_id(*c) {
                    Some(u) => Some((*c, u.to_owned())),
                    None if !config.network.online => Some((*c, format!("ID_Offline_{c}"))),
                    None => None,
                })
                .collect();
            for l in session.update_with_simulation(
                &players,
                &mut world,
                &mut driver.mirror,
                &ready_clients,
                now,
                simulation_now,
                simulation_dt,
            ) {
                log(l);
            }
        }
        if session.take_restart_request() {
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
        last_tick = tick;
        std::thread::sleep(if idle.active() {
            IDLE_POLL_INTERVAL
        } else {
            POLL_INTERVAL
        });
    }
}
