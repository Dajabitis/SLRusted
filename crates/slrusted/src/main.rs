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
use mirror_proto::{NetworkWriter, function_hash, message_id, pack};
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
use sl_game::decontamination::{Decontamination, DecontaminationData};
use sl_game::distribution::{Distribution, door_names};
use sl_game::doors::{Doors, Interactor};
use sl_game::elevators::{ElevatorData, Elevators};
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
use sl_game::tesla::{TESLA_HIT_MSG, TeslaData, Teslas};
use sl_game::warhead::{self, Event as WarheadEvent, Warhead, WarheadData};
use sl_game::waypoints::Waypoints;
use sl_game::zones::Zones;
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::driver::{NetDriver, NetHandler, RequestAnswer};
use sl_net::server::RELIABLE;
use sl_net::world::World;
use sl_net::{ConnectionId, ServerConfig, ServerEvent};
use sl_physics::data::ColliderFile;
use sl_proto::{Schema, Templates};

const SEED_MESSAGE: &str = "MapGeneration.SeedSynchronizer+SeedMessage";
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

/// Builds the collision world in the background (it takes a moment); it arrives on the channel.
fn load_collisions(
    path: PathBuf,
    facility: sl_mapgen::Facility,
    owners: HashMap<(usize, String), u32>,
) -> Option<mpsc::Receiver<sl_physics::PhysicsWorld>> {
    if !path.exists() {
        log("no world/colliders.json: walls do not block sight (re-run tools/asset-extract)");
        return None;
    }
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let started = Instant::now();
        let built =
            ColliderFile::load(&path).and_then(|data| build_collisions(&data, &facility, &owners));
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
}

impl NetHandler for Frame<'_> {
    fn connection_request(
        &mut self,
        addr: SocketAddr,
        data: &[u8],
        pending: usize,
    ) -> RequestAnswer {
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

    let seed = config
        .seed()
        .unwrap_or_else(|| rand::thread_rng().gen_range(1..i32::MAX));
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

    let scene_config = SceneConfig {
        player_list_title: config.lobby.player_list_title.clone(),
    };
    let mut world = World::new();
    let now = driver.now();
    let scene = spawn_scene_objects(
        &schema,
        &templates.scene,
        &scene_config,
        &mut world,
        &mut driver.mirror,
        now,
    )?;
    log(format!("spawned {} scene objects", scene.len()));

    // The facility: the client generates the same rooms from the seed; the server spawns their
    // networked objects and the room connectors.
    let mapgen = MapGenData::load(config.world.data.join("world/mapgen.json"))?;
    let facility = MapGenerator::new(&mapgen)?.generate(seed);
    for warning in &facility.warnings {
        log(format!("map generation: {warning}"));
    }
    let (mut map, missing) = map_objects(&facility, &templates);
    for m in &missing {
        log(format!("WARNING: no template for map object {m}"));
    }
    let mut door_id_clock = 0;
    apply_spawn_state(&schema, &mut map, &mut door_id_clock)?;
    let map_count = map.len();
    // The Alpha Warhead: its controller is a scene object, its panels and blast doors are map
    // objects.
    let warhead_data = match WarheadData::load(&config.world.data.join("world/identities.json")) {
        Ok(d) => d,
        Err(e) => {
            log(format!("no warhead data ({e}): re-run tools/asset-extract"));
            WarheadData::default()
        }
    };
    let warhead_controller = templates
        .scene
        .iter()
        .zip(&scene)
        .find(|(t, _)| t.behaviour_index(warhead::CONTROLLER).is_some())
        .map(|(t, id)| (*id, t.clone()));
    let mut warhead = Warhead::new(
        warhead_controller,
        warhead_data,
        sl_game::warhead::Settings {
            cooldown: config.warhead.cooldown,
            tminus_start_duration: config.warhead.tminus_start_duration,
            auto_start_minutes: config.warhead.auto_start_minutes,
            auto_lock: config.warhead.auto_lock,
            open_doors: config.warhead.open_doors,
            isolate_checkpoints: config.warhead.isolate_checkpoints,
        },
    );
    let zones = Zones::new(facility.rooms.iter().map(|r| (r.position, r.zone)));
    // The LCZ decontamination's controller is a scene object.
    let decon_data =
        match DecontaminationData::load(&config.world.data.join("world/identities.json")) {
            Ok(d) => d,
            Err(e) => {
                log(format!(
                    "no decontamination data ({e}): re-run tools/asset-extract"
                ));
                DecontaminationData::default()
            }
        };
    let decon_controller = templates
        .scene
        .iter()
        .zip(&scene)
        .find(|(t, _)| {
            t.behaviour_index(sl_game::decontamination::CONTROLLER)
                .is_some()
        })
        .map(|(t, id)| (*id, t.clone()));
    let mut decon =
        Decontamination::new(decon_controller, decon_data, config.decontamination.disable);
    // The Tesla gates: the extracted parameters are the same for every gate.
    let gate_data = match TeslaData::load(&config.world.data.join("world/identities.json")) {
        Ok(d) => d.gate.unwrap_or_default(),
        Err(e) => {
            log(format!("no tesla data ({e}): re-run tools/asset-extract"));
            Default::default()
        }
    };
    let mut teslas = Teslas::new();
    let mut anchors = Vec::new();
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
        let net_id = world.spawn(&mut driver.mirror, o.object, None, now);
        owners.insert(owner_key, net_id);
        doors.add(net_id, &o.template, o.world_position, o.world_rotation);
        elevators.add_door(net_id, &o.template, o.world_position, o.world_rotation);
        warhead.add(net_id, &o.template, o.world_position, o.world_rotation);
        teslas.add(net_id, &o.template, o.world_position, gate_data);
        if has_waypoint {
            anchors.push((net_id, position));
        }
    }
    doors.initialize_airlocks(&mut world, &owners);
    let waypoints = Waypoints::from_net_ids(anchors);
    // ElevatorManager.SpawnAllChambers, once the map is generated.
    for w in elevators.spawn_chambers(
        &schema,
        &templates,
        &mut world,
        &mut driver.mirror,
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
    let factory = PlayerFactory::new(schema.clone(), &templates, player_config, 0)?;
    let server_random = random_string(32);
    log(format!("generated random salt: {server_random}"));
    let mut players = Players::new(factory, server_random);
    players.spawn_host(&mut world, &mut driver.mirror, now)?;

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
            team_queue: config.roles.team_queue.clone(),
            allow_scp_overflow: config.roles.allow_scp_overflow,
            lobby_waiting_time: config.lobby.waiting_time,
            late_join_time: config.roles.late_join_time,
            friendly_fire_multiplier: config.gameplay.effective_friendly_fire(),
        },
        schema.clone(),
        spawnpoints,
        waypoints,
        round_start,
        config.network.slots as usize,
    );
    session.set_tickrate(config.network.tickrate);
    session.set_elevators(elevators);
    session.set_zones(zones.clone());
    let item_data = ItemData::parse(&std::fs::read_to_string(
        config.world.data.join("world/items.json"),
    )?)?;
    log(format!(
        "{} keycards, {} firearms",
        item_data.keycard_permissions.len(),
        item_data.firearms.len()
    ));
    let inventories = Inventories::new(item_data);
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
    // The distributors: structures (lockers, pedestals, wall medkits, generators, workstations),
    // locker contents and floor items. They run on UnityEngine.Random in the game, not the seed.
    let mut rng = sl_mapgen::DotNetRandom::new(rand::random());
    let structures = sl_mapgen::distribute_structures(&mapgen, &facility, &mut rng)?;
    let contents = sl_mapgen::fill_lockers(
        &sl_mapgen::locker_instances(&mapgen, &facility, &structures),
        &available,
        &mut rng,
    );
    let floor = sl_mapgen::distribute_items(&mapgen, &facility, &available, &mut rng);
    let mut distribution = Distribution::new(
        structures,
        contents,
        door_names(&mapgen, &facility, &owners),
    );
    let in_rooms = distribution.add_room_lockers(
        &mapgen,
        &facility,
        &templates,
        &owners,
        &mut session,
        &mut world,
        &mut driver.mirror,
        now,
    );
    let placed = distribution.spawn(
        &mapgen,
        &schema,
        &templates,
        floor,
        &mut session,
        &mut world,
        &mut driver.mirror,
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
    session.set_ragdolls(Ragdolls::new(&roles, &templates));
    let collisions = load_collisions(
        config.world.data.join("world/colliders.json"),
        facility.clone(),
        owners,
    );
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

    let seed_id = message_id(SEED_MESSAGE);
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
    let mut fixed_time = now;
    let mut last_frame = now;
    let mut last_tick = Instant::now();
    log(format!(
        "listening on UDP {} ({} slots, tickrate {})",
        bind, config.network.slots, config.network.tickrate
    ));
    log("waiting for players... (console: forcestart, forceclass, give, tp, players, help, quit)");

    loop {
        if let Some(rx) = &key_updates {
            while let Ok(key) = rx.try_recv() {
                preauth.central_key = Some(key.key.clone());
                auth.token_key = Some(key.key);
            }
        }

        while let Ok(line) = console.try_recv() {
            let words: Vec<&str> = line.split_whitespace().collect();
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
                "warhead start" => {
                    let now = driver.now();
                    if warhead.start_detonation(&schema, &mut world, false, now) {
                        log("the warhead countdown started");
                    } else {
                        log("the warhead cannot start (in progress, cooling down or locked)");
                    }
                }
                "warhead cancel" => {
                    let now = driver.now();
                    if warhead.cancel_detonation(
                        &schema,
                        &mut world,
                        &mut doors,
                        &zones,
                        &join_order,
                        &mut driver.mirror,
                        now,
                    ) {
                        log("the warhead countdown cancelled");
                    } else {
                        log("no cancellable countdown");
                    }
                }
                "warhead enable" | "warhead disable" => {
                    let now = driver.now();
                    let enabled = line.ends_with("enable");
                    if warhead.set_enabled(&schema, &mut world, &mut driver.mirror, enabled, now) {
                        log(format!(
                            "the warhead site is {}",
                            if enabled { "on" } else { "off" }
                        ));
                    } else {
                        log("the warhead site is already in that state");
                    }
                }
                "warhead lock" | "warhead unlock" => {
                    let locked = line.ends_with("lock") && !line.ends_with("unlock");
                    if warhead.set_locked(locked) {
                        log(format!(
                            "the warhead controls are {}",
                            if locked { "locked" } else { "unlocked" }
                        ));
                    } else {
                        log("the warhead controls are already in that state");
                    }
                }
                "warhead status" => {
                    log(format!("warhead: {}", warhead.status(driver.now())));
                }
                "decon force" => {
                    use sl_game::decontamination::status;
                    if decon.override_is(status::DISABLED) {
                        log("the decontamination is disabled by config or the warhead");
                    } else {
                        decon.set_override(status::FORCED);
                        log("the decontamination is forced");
                    }
                }
                "decon enable" | "decon disable" => {
                    use sl_game::decontamination::status;
                    let value = if line.ends_with("disable") {
                        status::DISABLED
                    } else {
                        status::NONE
                    };
                    decon.set_override(value);
                    log(format!(
                        "the decontamination override is {}",
                        if value == status::DISABLED {
                            "disabled"
                        } else {
                            "none"
                        }
                    ));
                }
                "decon status" => {
                    log(format!("decontamination: {}", decon.status_text()));
                }
                "help" => log(
                    "commands: forcestart (fs), forceclass <player> <role>, give <player> <item> [ammo amount], tp <player> <to player>, players (list), warhead start|cancel|enable|disable|lock|unlock|status, decon force|enable|disable|status, quit (exit, stop)",
                ),
                other => log(format!("unknown command: {other} (try help)")),
            }
        }

        let view = View {
            peers: addresses.len(),
            slots: config.network.slots as usize,
        };
        let mut frame = Frame {
            preauth: &mut preauth,
            view,
            preauthenticated: &mut preauthenticated,
            world: &mut world,
        };
        driver.poll(&mut frame)?;
        let now = driver.now();

        while let Some(event) = driver.mirror.poll_event() {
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
                    // SeedSynchronizer.OnNewPlayerConnected, after the scene message.
                    let mut w = NetworkWriter::new();
                    w.write_i32(seed);
                    driver
                        .mirror
                        .send_packed(conn, &pack(seed_id, w.as_bytes()), RELIABLE, now);
                }
                ServerEvent::Ready(conn) => world.on_ready(&mut driver.mirror, conn, now),
                ServerEvent::AddPlayer(conn) => {
                    match players.on_add_player(&mut world, &mut driver.mirror, conn, now)? {
                        Some(handle) => {
                            let addr = addresses.get(&conn).copied();
                            let pre = addr.and_then(|a| preauthenticated.remove(&a));
                            let info = ConnectionInfo {
                                address: addr.map_or_else(String::new, |a| a.ip().to_string()),
                                preauth_user_id: pre
                                    .as_ref()
                                    .map(|p| p.user_id.clone())
                                    .filter(|u| !u.is_empty()),
                                fast_reload: false,
                            };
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
                    if id == message_id(sl_game::pickups::SEARCH_REQUEST)
                        || id == message_id(sl_game::pickups::SEARCH_INVALIDATION) =>
                {
                    if !session.on_search(conn, id, &payload, &mut world, &mut driver.mirror, now) {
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
                ServerEvent::Message { conn, id, payload } if id == message_id(TESLA_HIT_MSG) => {
                    // TeslaGateController.ServerReceiveMessage.
                    if !teslas.on_hit(
                        conn,
                        &payload,
                        &mut session,
                        &players,
                        &mut world,
                        &mut driver.mirror,
                        now,
                    ) {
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
                        && call.payload.len() >= 5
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
                    if call.function_hash == doors.command_hash()
                        && call.payload.len() >= 5
                        && warhead
                            .handles(u32::from_le_bytes(call.payload[..4].try_into().unwrap())) =>
                {
                    // CmdServerInteract on a warhead activation or nukesite panel.
                    let own = players.get(conn).is_some_and(|h| h.net_id == call.net_id);
                    if own {
                        let role = session.role(conn).unwrap_or_default();
                        let player = Interactor {
                            position: role.position,
                            alive: role.is_alive(),
                            permissions: session
                                .inventories()
                                .map_or(0, |i| i.held_permissions(conn)),
                        };
                        let result = warhead.interact(
                            &schema,
                            &mut world,
                            &mut driver.mirror,
                            &mut doors,
                            &zones,
                            u32::from_le_bytes(call.payload[..4].try_into().unwrap()),
                            call.payload[4],
                            &player,
                            &join_order,
                            now,
                        );
                        log(format!(
                            "connection {conn}: warhead panel interaction {result:?}"
                        ));
                    }
                }
                ServerEvent::Command { conn, call }
                    if call.function_hash == doors.command_hash() =>
                {
                    // A command needs authority: only the player's own object.
                    let own = players.get(conn).is_some_and(|h| h.net_id == call.net_id);
                    let role = session.role(conn).unwrap_or_default();
                    if own {
                        let player = Interactor {
                            position: role.position,
                            alive: role.is_alive(),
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
                    players.on_disconnected(&mut world, &mut driver.mirror, conn, now);
                    auth.on_disconnected(conn);
                    session.on_disconnected(conn);
                    join_order.retain(|c| *c != conn);
                    let addr = addresses.remove(&conn);
                    log(format!(
                        "connection {conn} ({}) disconnected",
                        addr.map_or("?".into(), |a| a.to_string())
                    ));
                }
            }
        }

        while fixed_time + FIXED_DELTA_TIME as f64 <= now {
            fixed_time += FIXED_DELTA_TIME as f64;
            auth.fixed_update(&players, &world, &mut driver.mirror, now);
        }
        players.update(&mut world, now)?;
        doors.update(&mut world, (now - last_frame) as f32);
        // AlphaWarheadController.ServerUpdate: the automatic start, the blast doors, the door
        // triggers and the detonation.
        let warhead_events = warhead.update(
            &schema,
            &mut world,
            &mut driver.mirror,
            &mut doors,
            session.elevators(),
            &zones,
            session.round_started_at().is_some(),
            session.round_started_at(),
            (now - last_frame) as f32,
            now,
        );
        // TeslaGateController.FixedUpdate: the idle loop and the trigger of every gate.
        teslas.update(
            &mut world,
            &mut driver.mirror,
            session.alive_positions(),
            (now - last_frame) as f32,
            now,
        );
        for e in warhead_events {
            match e {
                WarheadEvent::Detonate => {
                    let killed =
                        session.warhead_detonate(&players, &mut world, &mut driver.mirror, now);
                    log(format!("the warhead detonated, {killed} killed"));
                }
                WarheadEvent::DisableDecontamination => {
                    use sl_game::decontamination::status;
                    if !decon.override_is(status::DISABLED) {
                        decon.set_override(status::DISABLED);
                        log("the detonation disabled the LCZ decontamination");
                    }
                }
            }
        }
        if let Some(l) = session.update_map(&mut world, &mut doors, now) {
            log(l);
        }
        if let Some(physics) = collisions.as_ref().and_then(|c| c.try_recv().ok()) {
            session.set_physics(physics);
            session.sync_doors(doors.open_states(&world));
        }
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
        let frame_dt = (now - last_frame) as f32;
        last_frame = now;
        let ready_clients: Vec<(ConnectionId, String)> = join_order
            .iter()
            .filter_map(|c| match auth.user_id(*c) {
                Some(u) => Some((*c, u.to_owned())),
                None if !config.network.online => Some((*c, format!("ID_Offline_{c}"))),
                None => None,
            })
            .collect();
        let ready_conns: Vec<ConnectionId> = ready_clients.iter().map(|(c, _)| *c).collect();
        let round_started = session.round_started_at();
        // DecontaminationController.Update: the phase triggers and the LCZ gas.
        for l in decon.update(
            &schema,
            &mut world,
            &mut driver.mirror,
            &mut doors,
            &mut session,
            &players,
            &ready_conns,
            round_started.is_some(),
            frame_dt,
            now,
        ) {
            log(l);
        }
        for l in session.update(
            &players,
            &mut world,
            &mut driver.mirror,
            &ready_clients,
            now,
        ) {
            log(l);
        }

        let tick = Instant::now();
        preauth.tick(tick - last_tick, tick);
        last_tick = tick;
        std::thread::sleep(Duration::from_millis(1));
    }
}
