//! The Remote Admin commands ported with the final integration pass: `setconfig`,
//! `remoteconsole`, the `elevator` group, `stare`, `096state` and `scp3114history`, through the
//! dispatcher. Needs the extracted data for the SCP fixtures (skipped otherwise).

use std::collections::HashMap;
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

    fn panel_request(&mut self, id: i32, data: &str) -> Option<String> {
        self.requests.logs.clear();
        let mut ctx = Ctx {
            handlers: &self.handlers,
            handler: HandlerKind::RemoteAdmin,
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
            now: 1.0,
            utc: chrono::Utc::now(),
            requests: &mut self.requests,
            query: None,
        };
        admin::comms::receive(&mut ctx, &Sender::Console, id, data);
        self.requests.logs.last().map(|(text, _)| text.clone())
    }
}

/// Load the extracted item prefabs needed by inventory-dependent dummy tests.
fn install_inventory_data(f: &mut Fixture) -> bool {
    use sl_game::inventory::{Inventories, ItemData};
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let items_path = root.join("world/items.json");
    if !items_path.exists() {
        eprintln!("skipped: extracted items.json missing");
        return false;
    }
    let identities_path = root.join("world/identities.json");
    let schema_path = root.join("schema/schema.json");
    let templates = sl_proto::Templates::load(&f.schema, &identities_path).unwrap();
    let database = sl_world::ItemDatabase::load(&items_path, &schema_path).unwrap();
    let items = ItemData::parse(&std::fs::read_to_string(&items_path).unwrap()).unwrap();
    f.session.set_inventories(Inventories::new(items));
    for (&id, entry) in &database.available(0) {
        if let Some(template) = entry
            .pickup
            .as_ref()
            .and_then(|p| p.asset_id)
            .and_then(|asset| templates.prefabs.get(&asset))
        {
            f.session
                .add_pickup_template(id, template.clone(), Some(entry.weight.kg()));
        }
    }
    true
}

#[test]
fn wave_list_and_forcepause_use_dispatcher_permissions_and_sync() {
    let Some(mut f) = fixture() else { return };
    for command in ["wave list", "wave forcepause ntf"] {
        let response = f.run(&Sender::Player(2), command, 1.0).unwrap();
        assert!(response.contains("RespawnEvents"), "{response}");
    }
    f.roles.get_mut(1).unwrap().permissions |= perm::RESPAWN_EVENTS;
    assert_eq!(
        f.run(&Sender::Player(1), "wv ls", 1.0).unwrap(),
        "These are all the existing waves:\n- NtfSpawnWave\n- ChaosSpawnWave\n- NtfMiniWave\n- ChaosMiniWave"
    );
    assert_eq!(
        f.run(&Sender::Console, "wave unknown", 1.0).unwrap(),
        "Unknown subcommand.\nUsage: wave [set/get/list/spawn] [<wave>] [[type] [value]] ."
    );
    assert_eq!(
        f.run(&Sender::Console, "wave forcepause unknown", 1.0)
            .unwrap(),
        "Specified wave not found"
    );
    assert_eq!(
        f.run(&Sender::Console, "wave forcepause ntf maybe", 1.0)
            .unwrap(),
        "Unable to parse boolean value of the pause status"
    );

    f.server.flush(1.0);
    while f.server.poll_transmit().is_some() {}
    assert_eq!(
        f.run(&Sender::Player(1), "wave pauseforce mtf true", 1.1)
            .unwrap(),
        "Wave NtfSpawnWave timer is now paused."
    );
    assert!(f.session.wave_force_paused(sl_game::respawn::Wave::Ntf));
    f.server.flush(1.1);
    let mut receivers = Vec::new();
    while let Some(tx) = f.server.poll_transmit() {
        for message in mirror_proto::unbatch(&tx.data).unwrap().1 {
            let (id, payload) = mirror_proto::unpack(message).unwrap();
            if id == mirror_proto::message_id(sl_game::respawn::WAVE_UPDATE) {
                let mut reader = mirror_proto::NetworkReader::new(payload);
                if reader.read_i32().unwrap() == sl_game::respawn::Wave::Ntf as i32
                    && reader.read_u8().unwrap() == sl_game::respawn::UPDATE_NONE
                    && reader.read_bool().unwrap()
                {
                    receivers.push(tx.conn);
                }
            }
        }
    }
    receivers.sort_unstable();
    assert_eq!(receivers, [1, 2]);
    assert_eq!(
        f.run(&Sender::Console, "wave forcepause ntf", 2.0).unwrap(),
        "Wave NtfSpawnWave timer is no longer paused."
    );
    assert!(!f.session.wave_force_paused(sl_game::respawn::Wave::Ntf));
}

#[test]
fn dummies_use_real_player_identities_and_can_be_targeted_and_destroyed() {
    let Some(mut f) = fixture() else { return };
    let refused = f
        .run(&Sender::Player(2), "dummy spawn forbidden", 1.0)
        .unwrap();
    assert!(refused.contains("FacilityManagement"));
    assert!(f.players.dummies().is_empty());

    f.server.flush(1.0);
    while f.server.poll_transmit().is_some() {}
    assert_eq!(
        f.run(&Sender::Console, "dummy create Тест манекен", 1.1)
            .unwrap(),
        "A dummy has been spawned."
    );
    let dummy = f.players.dummies()[0];
    let handle = f.players.get(dummy).unwrap();
    assert!(!f.server.is_ready(dummy));
    assert_eq!(f.world.player(dummy), Some(handle.net_id));
    assert_eq!(f.auth.user_id(dummy), Some(sl_game::auth::DUMMY_USER_ID));
    assert_eq!(f.session.nickname(dummy), Some("Тест манекен"));
    let panel = f
        .panel_request(admin::comms::id::PLAYER_LIST, "0 0 0")
        .unwrap();
    assert!(panel.contains("Тест манекен"), "{panel}");
    assert!(panel.contains("<color=#fcba03>💻</color>"), "{panel}");
    assert_eq!(
        f.roles
            .get(dummy)
            .unwrap()
            .group
            .as_ref()
            .unwrap()
            .required_kick_power,
        u8::MAX
    );
    let host = f.players.host().unwrap();
    assert_eq!(
        f.world.get(handle.net_id).unwrap().asset_id,
        f.world.get(host.net_id).unwrap().asset_id
    );
    f.players.update(&mut f.world, 1.2).unwrap();
    let object = f.world.get(handle.net_id).unwrap();
    let id = f
        .players
        .factory
        .get(
            object,
            "CentralAuth.PlayerAuthenticationManager",
            "SyncedUserId",
        )
        .unwrap();
    assert_eq!(
        mirror_proto::NetworkReader::new(id)
            .read_string()
            .unwrap()
            .as_deref(),
        Some(sl_game::auth::DUMMY_USER_ID)
    );

    f.server.flush(1.2);
    let mut seen = Vec::new();
    while let Some(tx) = f.server.poll_transmit() {
        for message in mirror_proto::unbatch(&tx.data).unwrap().1 {
            if let Ok(Some(mirror_proto::Message::Spawn(spawn))) =
                mirror_proto::Message::decode(message)
                && spawn.net_id == handle.net_id
            {
                assert!(!spawn.is_owner && !spawn.is_local_player);
                seen.push(tx.conn);
            }
        }
    }
    seen.sort_unstable();
    assert_eq!(seen, [1, 2]);
    let list = f.run(&Sender::Console, "players", 1.3).unwrap();
    assert!(!list.contains("Тест манекен"));

    let force = format!("forcerole {} Scientist", handle.player_id);
    let response = f.run(&Sender::Console, &force, 1.4).unwrap();
    assert!(response.contains("Changed role of 1 player"), "{response}");
    assert_eq!(f.session.role(dummy).unwrap().role, role::SCIENTIST);
    assert_eq!(
        f.run(&Sender::Console, "dummy destroy @\"Тест манекен\".", 1.5)
            .unwrap(),
        "Done! The request affected 1 dummy!"
    );
    assert!(f.players.get(dummy).is_none());
    assert!(f.session.role(dummy).is_none());
    assert!(f.world.get(handle.net_id).is_none());
    assert!(f.players.get(1).is_some());
}

#[test]
fn dummy_destroy_all_preserves_real_players_and_default_name() {
    let Some(mut f) = fixture() else { return };
    assert_eq!(
        f.run(&Sender::Console, "dummies spawn", 1.0).unwrap(),
        "A dummy has been spawned."
    );
    let dummy = f.players.dummies()[0];
    assert_eq!(f.session.nickname(dummy), Some("Dummy"));
    let real_id = f.players.get(1).unwrap().player_id;
    assert_eq!(
        f.run(&Sender::Console, &format!("dummy destroy {real_id}"), 1.1)
            .unwrap(),
        "Done! The request affected 0 dummies!"
    );
    assert!(f.players.get(1).is_some());
    assert_eq!(f.players.dummies(), [dummy]);
    assert_eq!(
        f.run(&Sender::Console, "dummy s Another", 1.2).unwrap(),
        "A dummy has been spawned."
    );
    assert_eq!(
        f.run(&Sender::Console, "dummy remove all", 1.3).unwrap(),
        "All dummies have been destroyed."
    );
    assert!(f.players.dummies().is_empty());
    assert!(f.players.get(1).is_some());
    assert!(f.players.get(2).is_some());
}

#[test]
fn dummy_subcommands_validate_permissions_and_arguments() {
    let Some(mut f) = fixture() else { return };
    for command in [
        "dummy spawn Unauthorized",
        "dummy destroy all",
        "dummy follow 999",
        "dummy action 999 MouseLook CurrentHorizontal+1",
    ] {
        let reply = f.run(&Sender::Player(2), command, 1.0).unwrap();
        assert!(reply.contains("FacilityManagement"), "{command}: {reply}");
    }
    assert!(f.players.dummies().is_empty());
    assert_eq!(
        f.run(&Sender::Console, "dummy unknown", 1.0).unwrap(),
        "Please specify a valid subcommand (spawn/destroy/follow)."
    );
    assert_eq!(
        f.run(&Sender::Console, "dummy destroy", 1.0).unwrap(),
        "You must specify a dummy to destroy."
    );
    assert_eq!(
        f.run(&Sender::Console, "dummy action 999 MouseLook", 1.0)
            .unwrap(),
        "You must specify all arguments! (target, module, action)"
    );
    assert_eq!(
        f.run(&Sender::Console, "dummy destroy 999", 1.0).unwrap(),
        "Done! The request affected 0 dummies!"
    );
    assert_eq!(
        f.run(
            &Sender::Console,
            "dummy action 999 MouseLook CurrentHorizontal+1",
            1.0
        )
        .unwrap(),
        "Action requested on 0 dummies!"
    );
    f.roles.get_mut(1).unwrap().permissions |= perm::FACILITY_MANAGEMENT;
    assert_eq!(
        f.run(&Sender::Player(1), "dummy follow", 1.0).unwrap(),
        "You must specify a dummy to follow."
    );
}

#[test]
fn dummy_preserves_player_join_order() {
    let Some(mut f) = fixture() else { return };
    f.auth.settings.online_mode = false;
    f.run(&Sender::Console, "dummy spawn Between", 1.0).unwrap();
    let dummy = f.players.dummies()[0];
    f.server.on_connected(3, 1.0);
    f.server.set_ready(3);
    f.players
        .on_add_player(&mut f.world, &mut f.server, 3, 1.0)
        .unwrap();
    f.session.on_player_added(3);
    f.session.set_nickname(3, "Third".to_owned());
    f.roles.on_player_added(3);
    f.join_order.push(3);
    assert_eq!(f.session.player_order(), &[1, 2, dummy, 3]);
    let panel = f
        .panel_request(admin::comms::id::PLAYER_LIST, "0 0 0")
        .unwrap();
    assert!(panel.find("Between").unwrap() < panel.find("Third").unwrap());
}

#[test]
fn dummy_follow_toggles_moves_and_cleans_up() {
    let Some(mut f) = fixture() else { return };
    f.session.waypoints = Waypoints::from_net_ids(vec![(1, [0.0; 3])]);
    f.run(&Sender::Console, "dummy spawn Follower", 1.0)
        .unwrap();
    let dummy = f.players.dummies()[0];
    let player_id = f.players.get(dummy).unwrap().player_id;
    f.set_role(dummy, role::SCIENTIST);
    f.roles.get_mut(1).unwrap().permissions |= perm::FACILITY_MANAGEMENT;
    let command = format!("dummy follow {player_id}");
    assert_eq!(
        f.run(&Sender::Console, &command, 1.1).unwrap(),
        "This command can only be executed by a physical player."
    );
    assert!(
        f.run(&Sender::Player(2), &command, 1.1)
            .unwrap()
            .contains("FacilityManagement")
    );
    assert!(
        f.session
            .teleport(dummy, [0.0, 2.0, 0.0], &mut f.server, 1.1)
    );
    assert!(f.session.teleport(1, [5.0, 2.0, 0.0], &mut f.server, 1.1));
    f.session
        .update(&f.players, &mut f.world, &mut f.server, &[], 1.1);
    assert_eq!(
        f.run(&Sender::Player(1), &command, 1.1).unwrap(),
        "Done! The request affected 1 dummy!"
    );
    f.session
        .update(&f.players, &mut f.world, &mut f.server, &[], 1.11);
    assert!(
        f.session.role(dummy).unwrap().position[0] > 0.0,
        "dummy={:?}, target={:?}, follower={:?}, fpc={:?}",
        f.session.role(dummy),
        f.session.role(1),
        f.session.dummy_follow_target(dummy),
        f.session.fpc_state(dummy)
    );
    assert_eq!(f.session.dummy_follow_target(dummy), Some(1));

    assert!(f.session.teleport(1, [30.0, 2.0, 0.0], &mut f.server, 1.2));
    f.session
        .update(&f.players, &mut f.world, &mut f.server, &[], 1.2);
    assert_eq!(f.session.role(dummy).unwrap().position, [30.0, 2.0, 0.0]);
    f.run(&Sender::Player(1), &command, 1.3).unwrap();
    assert_eq!(f.session.dummy_follow_target(dummy), None);
    f.run(&Sender::Player(1), &command, 1.4).unwrap();
    f.session
        .on_disconnected(1, f.players.get(1).map(|p| p.net_id));
    assert_eq!(f.session.dummy_follow_target(dummy), None);
}

#[test]
fn dummy_follower_uses_scaled_simulation_time() {
    let Some(mut f) = fixture() else { return };
    f.session.waypoints = Waypoints::from_net_ids(vec![(1, [0.0; 3])]);
    f.run(&Sender::Console, "dummy spawn Follower", 1.0)
        .unwrap();
    let dummy = f.players.dummies()[0];
    f.set_role(dummy, role::SCIENTIST);
    assert!(
        f.session
            .teleport(dummy, [0.0, 2.0, 0.0], &mut f.server, 1.0)
    );
    assert!(f.session.teleport(1, [5.0, 2.0, 0.0], &mut f.server, 1.0));
    f.session
        .update_with_simulation(&f.players, &mut f.world, &mut f.server, &[], 1.0, 1.0, 0.0);
    f.session.toggle_dummy_follow(dummy, 1);

    // One second of wall time at the IdleMode scale is 0.01 seconds in Unity.
    f.session.update_with_simulation(
        &f.players,
        &mut f.world,
        &mut f.server,
        &[],
        2.0,
        1.01,
        0.01,
    );
    let x = f.session.role(dummy).unwrap().position[0];
    assert!((x - 0.3).abs() < 0.01, "follower moved to x={x}");
}

#[test]
fn dummy_actions_change_movement_and_are_advertised_to_remote_admin() {
    let Some(mut f) = fixture() else { return };
    f.session.waypoints = Waypoints::from_net_ids(vec![(1, [0.0; 3])]);
    f.run(&Sender::Console, "dummy spawn Bot", 1.0).unwrap();
    let dummy = f.players.dummies()[0];
    let handle = f.players.get(dummy).unwrap();
    let no_role = f
        .panel_request(admin::comms::id::DUMMY_ACTIONS, "")
        .unwrap();
    assert_eq!(no_role, format!("$9 $9 ***{},", handle.net_id));
    f.set_role(dummy, role::SCIENTIST);
    let panel = f
        .panel_request(admin::comms::id::DUMMY_ACTIONS, "")
        .unwrap();
    assert!(
        panel.contains("___MouseLook,CurrentHorizontal-1,"),
        "{panel}"
    );
    assert!(panel.contains("___Motor,Walk left 0.05m,"), "{panel}");
    assert!(panel.contains("___FpcJumpController,Jump,"), "{panel}");
    let category = format!("dummy action {} MouseLook MouseLook", handle.player_id);
    assert_eq!(
        f.run(&Sender::Console, &category, 1.05).unwrap(),
        "Action requested on 0 dummies!"
    );
    let command = format!(
        "dummy action {} MouseLook CurrentHorizontal+45",
        handle.player_id
    );
    let old_yaw = f.session.role(dummy).unwrap().yaw;
    assert_eq!(
        f.run(&Sender::Console, &command, 1.1).unwrap(),
        "Action requested on 1 dummy!"
    );
    let new_yaw = f.session.role(dummy).unwrap().yaw;
    assert!(((new_yaw - old_yaw).rem_euclid(360.0) - 45.0).abs() < 0.001);
    assert!(
        f.session
            .teleport(dummy, [0.0, 2.0, 0.0], &mut f.server, 1.1)
    );
    f.session
        .update(&f.players, &mut f.world, &mut f.server, &[], 1.1);
    let walk = format!("dummy action {} Motor Walk_forward_0.5m", handle.player_id);
    assert_eq!(
        f.run(&Sender::Console, &walk, 1.11).unwrap(),
        "Action requested on 1 dummy!"
    );
    f.session
        .update(&f.players, &mut f.world, &mut f.server, &[], 1.12);
    let position = f.session.role(dummy).unwrap().position;
    assert!(position[0].hypot(position[2]) > 0.1, "{position:?}");
    let bad = format!("dummy action {} MouseLook Unknown", handle.player_id);
    assert_eq!(
        f.run(&Sender::Console, &bad, 1.2).unwrap(),
        "Action requested on 0 dummies!"
    );
    let jump = format!("dummy action {} FpcJumpController Jump", handle.player_id);
    assert_eq!(
        f.run(&Sender::Console, &jump, 1.3).unwrap(),
        "Action requested on 1 dummy!"
    );
    assert!(!f.session.fpc_state(dummy).unwrap().grounded);
}

#[test]
fn dummy_item_actions_equip_holster_and_drop_every_matching_item() {
    use sl_game::inventory::item;

    let Some(mut f) = fixture() else { return };
    if !install_inventory_data(&mut f) {
        return;
    }
    f.run(&Sender::Console, "dummy spawn InventoryBot", 1.0)
        .unwrap();
    let dummy = f.players.dummies()[0];
    let player_id = f.players.get(dummy).unwrap().player_id;
    f.set_role(dummy, role::CLASS_D);
    for _ in 0..2 {
        let reply = f
            .run(
                &Sender::Console,
                &format!("give {player_id} {}", item::MEDKIT),
                1.0,
            )
            .unwrap();
        assert!(!reply.contains("Failed"), "{reply}");
    }
    let medkits: Vec<_> = f
        .session
        .inventory_items(dummy)
        .into_iter()
        .filter_map(|(serial, kind)| (kind == item::MEDKIT).then_some(serial))
        .collect();
    assert_eq!(medkits.len(), 2);
    let name = f
        .schema
        .enum_name("ItemType", i64::from(item::MEDKIT))
        .unwrap()
        .to_owned();
    let panel = f
        .panel_request(admin::comms::id::DUMMY_ACTIONS, "")
        .unwrap();
    assert!(
        panel.contains(&format!("___{name} (#{}),Equip,Drop,", medkits[0])),
        "{panel}"
    );
    assert!(
        panel.contains(&format!("___{name} (ANY),Equip,Drop,")),
        "{panel}"
    );
    let item_category = panel.find(&format!("___{name} (#{})", medkits[0])).unwrap();
    let movement_category = panel.find("___MouseLook,").unwrap();
    assert!(
        item_category < movement_category,
        "Inventory must be populated before PlayerRoleManager: {panel}"
    );
    let group = format!("{name}_(#{})", medkits[0]);
    // A category header selects the following actions; it is not itself callable.
    let category_only = format!("dummy action {player_id} {group} {group}");
    assert_eq!(
        f.run(&Sender::Console, &category_only, 1.09).unwrap(),
        "Action requested on 0 dummies!"
    );
    let equip = format!("dummy action {player_id} {group} Equip");
    assert_eq!(
        f.run(&Sender::Console, &equip, 1.1).unwrap(),
        "Action requested on 1 dummy!"
    );
    assert_eq!(f.session.inventory_current(dummy), medkits[0]);
    let panel = f
        .panel_request(admin::comms::id::DUMMY_ACTIONS, "")
        .unwrap();
    assert!(
        panel.contains(&format!("___{name} (#{}),Holster,Drop,", medkits[0])),
        "{panel}"
    );
    assert!(
        panel.contains("UsableItem->Start,UsableItem->Cancel,"),
        "{panel}"
    );
    let use_item = format!("dummy action {player_id} {group} UsableItem->Start");
    assert_eq!(
        f.run(&Sender::Console, &use_item, 1.11).unwrap(),
        "Action requested on 1 dummy!"
    );
    assert!(!f.session.inventories().unwrap().allow_holster(medkits[0]));
    let cancel_use = format!("dummy action {player_id} {group} UsableItem->Cancel");
    assert_eq!(
        f.run(&Sender::Console, &cancel_use, 1.12).unwrap(),
        "Action requested on 1 dummy!"
    );
    assert!(f.session.inventories().unwrap().allow_holster(medkits[0]));
    let holster = format!("dummy action {player_id} {group} Holster");
    assert_eq!(
        f.run(&Sender::Console, &holster, 1.2).unwrap(),
        "Action requested on 1 dummy!"
    );
    assert_eq!(f.session.inventory_current(dummy), 0);

    let equip_any = format!("dummy action {player_id} {name}_(ANY) Equip");
    assert_eq!(
        f.run(&Sender::Console, &equip_any, 1.3).unwrap(),
        "Action requested on 2 dummies!"
    );
    assert_eq!(f.session.inventory_current(dummy), medkits[1]);
    let before = f.session.pickup_views(&f.world).len();
    let drop_any = format!("dummy action {player_id} {name}_(ANY) Drop");
    assert_eq!(
        f.run(&Sender::Console, &drop_any, 1.4).unwrap(),
        "Action requested on 2 dummies!"
    );
    assert!(
        !f.session
            .inventory_items(dummy)
            .iter()
            .any(|(_, kind)| *kind == item::MEDKIT)
    );
    assert_eq!(f.session.pickup_views(&f.world).len(), before + 2);
}

#[test]
fn dummy_key_actions_follow_the_original_state_machine_and_drive_items() {
    use sl_game::inventory::item;

    let Some(mut f) = fixture() else { return };
    if !install_inventory_data(&mut f) {
        return;
    }
    f.run(&Sender::Console, "dummy spawn KeyBot", 1.0).unwrap();
    let dummy = f.players.dummies()[0];
    let player_id = f.players.get(dummy).unwrap().player_id;
    f.set_role(dummy, role::SCIENTIST);
    let reply = f
        .run(
            &Sender::Console,
            &format!("give {player_id} {}", item::COIN),
            1.0,
        )
        .unwrap();
    assert!(!reply.contains("Failed"), "{reply}");
    let serial = f
        .session
        .inventory_items(dummy)
        .into_iter()
        .find(|(_, kind)| *kind == item::COIN)
        .unwrap()
        .0;
    let name = f
        .schema
        .enum_name("ItemType", i64::from(item::COIN))
        .unwrap()
        .to_owned();
    let group = format!("{name}_(#{serial})");
    assert_eq!(
        f.run(
            &Sender::Console,
            &format!("dummy action {player_id} {group} Equip"),
            1.02,
        )
        .unwrap(),
        "Action requested on 1 dummy!"
    );
    let panel = f
        .panel_request(admin::comms::id::DUMMY_ACTIONS, "")
        .unwrap();
    assert!(panel.contains("InspectItem->Hold,"), "{panel}");
    assert!(panel.contains("Shoot->Hold,"), "{panel}");
    assert!(panel.contains("Zoom->Hold,"), "{panel}");

    let click = format!("dummy action {player_id} {group} InspectItem->Click");
    assert_eq!(
        f.run(&Sender::Console, &click, 1.1).unwrap(),
        "Action requested on 1 dummy!"
    );
    f.session.update_dummy_keys(&f.players, 1.11);
    let panel = f
        .panel_request(admin::comms::id::DUMMY_ACTIONS, "")
        .unwrap();
    assert!(panel.contains("InspectItem->Release,"), "{panel}");
    let outbox = f.session.inventories_mut().unwrap().take_outbox();
    assert!(
        outbox.iter().any(|message| matches!(
            &message.effect,
            sl_game::firearms::Effect::Rpc { payload, .. } if payload.len() == 1 && payload[0] <= 1
        )),
        "the coin's empty autosync must produce a flip RPC: {outbox:?}"
    );
    f.session.update_dummy_keys(&f.players, 1.12);
    let panel = f
        .panel_request(admin::comms::id::DUMMY_ACTIONS, "")
        .unwrap();
    assert!(panel.contains("InspectItem->Hold,"), "{panel}");
    assert!(
        f.session
            .inventories_mut()
            .unwrap()
            .take_outbox()
            .is_empty(),
        "a one-frame key must not fire twice"
    );

    let hold = format!("dummy action {player_id} {group} Zoom->Hold");
    assert_eq!(
        f.run(&Sender::Console, &hold, 1.2).unwrap(),
        "Action requested on 1 dummy!"
    );
    f.session.update_dummy_keys(&f.players, 1.21);
    let panel = f
        .panel_request(admin::comms::id::DUMMY_ACTIONS, "")
        .unwrap();
    assert!(panel.contains("Zoom->Release,"), "{panel}");
    let release = format!("dummy action {player_id} {group} Zoom->Release");
    assert_eq!(
        f.run(&Sender::Console, &release, 1.3).unwrap(),
        "Action requested on 1 dummy!"
    );
    f.session.update_dummy_keys(&f.players, 1.31);
    let panel = f
        .panel_request(admin::comms::id::DUMMY_ACTIONS, "")
        .unwrap();
    assert!(panel.contains("Zoom->Hold,"), "{panel}");

    assert_eq!(
        f.run(&Sender::Console, &format!("dummy destroy {player_id}"), 1.4)
            .unwrap(),
        "Done! The request affected 1 dummy!"
    );
    f.session.update_dummy_keys(&f.players, 1.41);
    assert!(f.players.dummies().is_empty());
}

#[test]
fn dummy_firearm_key_click_fires_through_the_normal_command_handler() {
    use sl_game::inventory::item;

    let Some(mut f) = fixture() else { return };
    if !install_inventory_data(&mut f) {
        return;
    }
    f.run(&Sender::Console, "dummy spawn GunBot", 1.0).unwrap();
    let dummy = f.players.dummies()[0];
    let player_id = f.players.get(dummy).unwrap().player_id;
    f.set_role(dummy, role::CLASS_D);
    let reply = f
        .run(
            &Sender::Console,
            &format!("give {player_id} {}", item::GUN_COM15),
            1.0,
        )
        .unwrap();
    assert!(!reply.contains("Failed"), "{reply}");
    let serial = f
        .session
        .inventory_items(dummy)
        .into_iter()
        .find(|(_, kind)| *kind == item::GUN_COM15)
        .unwrap()
        .0;
    let name = f
        .schema
        .enum_name("ItemType", i64::from(item::GUN_COM15))
        .unwrap()
        .to_owned();
    let group = format!("{name}_(#{serial})");
    assert_eq!(
        f.run(
            &Sender::Console,
            &format!("dummy action {player_id} {group} Equip"),
            1.02,
        )
        .unwrap(),
        "Action requested on 1 dummy!"
    );
    let panel = f
        .panel_request(admin::comms::id::DUMMY_ACTIONS, "")
        .unwrap();
    assert!(panel.contains("Shoot->Hold,"), "{panel}");
    assert!(panel.contains("Reload->Click,"), "{panel}");
    // Let the draw animation finish; the original chambers at the end of the draw.
    f.session.inventories_mut().unwrap().update(1.8);
    f.session.inventories_mut().unwrap().take_outbox();
    let click = format!("dummy action {player_id} {group} Shoot->Click");
    assert_eq!(
        f.run(&Sender::Console, &click, 1.9).unwrap(),
        "Action requested on 1 dummy!"
    );
    f.session.update_dummy_keys(&f.players, 1.91);
    f.session.inventories_mut().unwrap().update(1.91);
    let outbox = f.session.inventories_mut().unwrap().take_outbox();
    assert!(
        outbox.iter().any(|message| matches!(
            message.effect,
            sl_game::firearms::Effect::Shot(_)
                | sl_game::firearms::Effect::Audio(_)
                | sl_game::firearms::Effect::AmmoChanged
        )),
        "the first trigger pull must chamber and fire: {outbox:?}"
    );
    // The rate limiter needs the original's inter-shot delay before another pull.
    f.session.inventories_mut().unwrap().update(2.5);
    assert_eq!(
        f.run(&Sender::Console, &click, 2.6).unwrap(),
        "Action requested on 1 dummy!"
    );
    f.session.update_dummy_keys(&f.players, 2.61);
    f.session.inventories_mut().unwrap().update(2.61);
    let outbox = f.session.inventories_mut().unwrap().take_outbox();
    assert!(
        outbox.iter().any(|message| matches!(
            message.effect,
            sl_game::firearms::Effect::Shot(_)
                | sl_game::firearms::Effect::Audio(_)
                | sl_game::firearms::Effect::AmmoChanged
        )),
        "a dummy's Shoot key must reach the firearm handler: {outbox:?}"
    );
}

#[test]
fn dummy_late_join_uses_shared_user_id_after_round_start() {
    let Some(mut f) = fixture() else { return };
    f.session.config.late_join_time = 100.0;
    f.session.config.team_queue = "1".to_owned();
    assert!(f.session.force_start(&mut f.world));
    let ready: Vec<_> = f
        .join_order
        .iter()
        .map(|&conn| (conn, format!("ID_{conn}")))
        .collect();
    f.session
        .update(&f.players, &mut f.world, &mut f.server, &ready, 1.0);
    assert!(f.session.round_started());
    f.run(&Sender::Console, "dummy spawn First", 2.0).unwrap();
    let first = f.players.dummies()[0];
    assert_eq!(f.session.role(first).unwrap().role, role::CLASS_D);
    f.run(&Sender::Console, "dummy spawn Second", 3.0).unwrap();
    let second = f.players.dummies()[1];
    assert_eq!(f.session.role(second).unwrap().role, role::SPECTATOR);
    f.run(&Sender::Console, "dummy destroy all", 4.0).unwrap();
    f.run(&Sender::Console, "dummy spawn Third", 5.0).unwrap();
    assert_eq!(
        f.session.role(f.players.dummies()[0]).unwrap().role,
        role::SPECTATOR
    );
}

#[test]
fn dummy_present_at_round_start_counts_as_previously_spawned() {
    let Some(mut f) = fixture() else { return };
    f.session.config.late_join_time = 100.0;
    f.session.config.team_queue = "1".to_owned();
    f.run(&Sender::Console, "dummy spawn Original", 0.5)
        .unwrap();
    let original = f.players.dummies()[0];
    assert!(f.session.force_start(&mut f.world));
    let ready = vec![(original, sl_game::auth::DUMMY_USER_ID.to_owned())];
    f.session
        .update(&f.players, &mut f.world, &mut f.server, &ready, 1.0);
    assert!(sl_game::roles::is_human(
        f.session.role(original).unwrap().role
    ));
    f.run(&Sender::Console, "dummy spawn Late", 2.0).unwrap();
    assert_eq!(
        f.session.role(f.players.dummies()[1]).unwrap().role,
        role::SPECTATOR
    );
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

#[test]
fn plugin_damage_hook_modifies_or_cancels_the_real_damage_pipeline() {
    use sl_plugin_api::{BeforeDamage, Cancellable};

    let Some(mut f) = fixture() else { return };
    f.set_role(2, role::CLASS_D);
    let initial = f.session.health(2).unwrap().health;
    let group = f.server.plugin_events().new_group().unwrap();
    f.server
        .plugin_events()
        .subscribe_with_priority::<BeforeDamage>(Some(group), 0, |event| {
            assert_eq!(event.victim(), 2);
            assert!(!event.set_damage(f32::NAN));
            assert!(!event.set_damage(-2.0));
            assert!(!event.set_damage(f32::MAX));
            assert!(event.set_damage(5.0));
        })
        .unwrap();
    let hit =
        || sl_game::damage::DamageHandler::universal(10.0, sl_game::damage::translation::UNKNOWN);
    let (outcome, dealt) =
        f.session
            .deal_damage(2, hit(), None, &f.players, &mut f.world, &mut f.server, 1.0);
    assert!(matches!(outcome, sl_game::damage::Outcome::Damaged { .. }));
    assert_eq!(dealt, 5.0);
    assert_eq!(f.session.health(2).unwrap().health, initial - 5.0);
    f.server.plugin_events().unsubscribe_group(group);
    f.server
        .plugin_events()
        .subscribe::<BeforeDamage>(|event| event.cancel())
        .unwrap();
    let (outcome, dealt) =
        f.session
            .deal_damage(2, hit(), None, &f.players, &mut f.world, &mut f.server, 2.0);
    assert_eq!(outcome, sl_game::damage::Outcome::Nothing);
    assert_eq!(dealt, 0.0);
    assert_eq!(f.session.health(2).unwrap().health, initial - 5.0);
}

#[test]
fn managed_plugin_changes_real_session_damage() {
    let (Some(dir), Some(nethost), Some(plugin)) = (
        std::env::var_os("SLFORGE_INPROCESS_DIR"),
        std::env::var_os("SLFORGE_NETHOST"),
        std::env::var_os("SLFORGE_INPROCESS_PLUGIN"),
    ) else {
        eprintln!("skipped: configure the managed in-process fixture");
        return;
    };
    let Some(mut f) = fixture() else { return };
    let dir = std::path::PathBuf::from(dir);
    let plugin = std::path::PathBuf::from(plugin);
    // SAFETY: the test script builds the matching managed component and official nethost.
    let host = unsafe {
        slforge_inprocess::production::Host::start(
            std::path::Path::new(&nethost),
            &dir.join("SLForge.InProcess.dll"),
            &dir.join("SLForge.InProcess.runtimeconfig.json"),
            None,
            None,
        )
    }
    .unwrap();
    host.command(1, plugin.to_str().unwrap()).unwrap();
    slforge_inprocess::production::attach(f.server.plugin_events(), &host).unwrap();
    f.set_role(2, role::CLASS_D);
    let initial = f.session.health(2).unwrap().health;
    let hit = |amount| {
        sl_game::damage::DamageHandler::universal(amount, sl_game::damage::translation::UNKNOWN)
    };
    let (outcome, dealt) = f.session.deal_damage(
        2,
        hit(10.0),
        None,
        &f.players,
        &mut f.world,
        &mut f.server,
        1.0,
    );
    assert!(matches!(outcome, sl_game::damage::Outcome::Damaged { .. }));
    assert_eq!(dealt, 5.0);
    assert_eq!(f.session.health(2).unwrap().health, initial - 5.0);
    let (outcome, _) = f.session.deal_damage(
        2,
        hit(20.0),
        None,
        &f.players,
        &mut f.world,
        &mut f.server,
        2.0,
    );
    assert_eq!(outcome, sl_game::damage::Outcome::Nothing);
    assert_eq!(f.session.health(2).unwrap().health, initial - 5.0);
    host.command(2, "fixture").unwrap();
    let (_, dealt) = f.session.deal_damage(
        2,
        hit(10.0),
        None,
        &f.players,
        &mut f.world,
        &mut f.server,
        3.0,
    );
    assert_eq!(dealt, 10.0);
    host.shutdown().unwrap();
}

// --- Friendly Fire Detector -------------------------------------------------------------

/// A config with only the Respawn detector live, for the wiring tests.
fn only_spawn_detector(
    action: sl_game::friendly_fire::Action,
    damage: f32,
) -> sl_game::friendly_fire::Config {
    let mut config = sl_game::friendly_fire::Config::default();
    for d in &mut config.detectors {
        d.enabled = false;
    }
    let spawn = &mut config.detectors[3];
    spawn.enabled = true;
    spawn.action = action;
    spawn.damage = damage;
    spawn.kills = 0;
    config
}

impl Fixture {
    fn attacker(&self, conn: ConnectionId, role: i8) -> sl_game::damage::Attacker {
        let handle = self.players.get(conn).unwrap();
        sl_game::damage::Attacker {
            net_id: handle.net_id,
            player_id: handle.player_id,
            nickname: format!("Player{conn}"),
            role,
        }
    }

    fn hurt(
        &mut self,
        victim: ConnectionId,
        attacker: sl_game::damage::Attacker,
        damage: f32,
        kind: sl_game::damage::Kind,
        now: f64,
    ) -> (sl_game::damage::Outcome, f32) {
        let handler = sl_game::damage::DamageHandler {
            attacker: Some(attacker),
            damage,
            kind,
        };
        // Friendly damage is zeroed while `friendly_fire` is off; the detector counts the
        // post-multiplier damage the victim actually takes.
        self.session.config.friendly_fire = true;
        self.session.config.friendly_fire_multiplier = 1.0;
        self.session.deal_damage(
            victim,
            handler,
            Some(1),
            &self.players,
            &mut self.world,
            &mut self.server,
            now,
        )
    }
}

#[test]
fn friendly_fire_detector_counts_friendly_damage_for_the_main_loop() {
    let Some(mut f) = fixture() else { return };
    f.set_role(1, role::FACILITY_GUARD);
    f.set_role(2, role::FACILITY_GUARD);
    f.session.set_friendly_fire_config(only_spawn_detector(
        sl_game::friendly_fire::Action::Kick,
        5.0,
    ));
    let attacker = f.attacker(1, role::FACILITY_GUARD);
    let (outcome, _) = f.hurt(
        2,
        attacker,
        10.0,
        sl_game::damage::Kind::Scp { translation: 16 },
        1.0,
    );
    assert!(matches!(outcome, sl_game::damage::Outcome::Damaged { .. }));
    let triggers = f.session.take_friendly_fire_triggers();
    assert_eq!(triggers.len(), 1);
    assert_eq!(triggers[0].detector, "Respawn");
    assert_eq!(triggers[0].action, sl_game::friendly_fire::Action::Kick);
    assert_eq!(triggers[0].nickname, "Player1");
    assert_eq!(triggers[0].role, role::FACILITY_GUARD);
    assert!(triggers[0].user_id.is_none());
}

#[test]
fn friendly_fire_detector_skips_other_factions_and_immunity() {
    let Some(mut f) = fixture() else { return };
    f.set_role(1, role::CHAOS_CONSCRIPT);
    f.set_role(2, role::FACILITY_GUARD);
    f.session.set_friendly_fire_config(only_spawn_detector(
        sl_game::friendly_fire::Action::Kill,
        1.0,
    ));
    let attacker = f.attacker(1, role::CHAOS_CONSCRIPT);
    let _ = f.hurt(
        2,
        attacker,
        10.0,
        sl_game::damage::Kind::Scp { translation: 16 },
        1.0,
    );
    assert!(f.session.take_friendly_fire_triggers().is_empty());

    // Same faction, but the attacker carries FriendlyFireDetectorImmunity.
    f.set_role(1, role::FACILITY_GUARD);
    let attacker = f.attacker(1, role::FACILITY_GUARD);
    f.session.set_sss_permissions(
        [(
            1,
            sl_admin::permissions::perm::FRIENDLY_FIRE_DETECTOR_IMMUNITY,
        )]
        .into_iter()
        .collect(),
    );
    let _ = f.hurt(
        2,
        attacker,
        10.0,
        sl_game::damage::Kind::Scp { translation: 16 },
        2.0,
    );
    assert!(f.session.take_friendly_fire_triggers().is_empty());

    // Without the bit the hit counts again.
    f.session.set_sss_permissions(HashMap::new());
    let attacker = f.attacker(1, role::FACILITY_GUARD);
    let _ = f.hurt(
        2,
        attacker,
        10.0,
        sl_game::damage::Kind::Scp { translation: 16 },
        3.0,
    );
    assert_eq!(f.session.take_friendly_fire_triggers().len(), 1);
}

#[test]
fn friendly_fire_detector_ignores_class_d_teamkills_when_configured() {
    let Some(mut f) = fixture() else { return };
    f.set_role(1, role::CLASS_D);
    f.set_role(2, role::CLASS_D);
    let mut config = only_spawn_detector(sl_game::friendly_fire::Action::Kill, 1.0);
    config.ignore_class_d = true;
    f.session.set_friendly_fire_config(config.clone());
    let attacker = f.attacker(1, role::CLASS_D);
    let _ = f.hurt(
        2,
        attacker,
        10.0,
        sl_game::damage::Kind::Scp { translation: 16 },
        1.0,
    );
    assert!(f.session.take_friendly_fire_triggers().is_empty());

    // A staff attacker on a Class-D victim is not friendly fire at all (factions differ).
    f.set_role(1, role::FACILITY_GUARD);
    let attacker = f.attacker(1, role::FACILITY_GUARD);
    let _ = f.hurt(
        2,
        attacker,
        10.0,
        sl_game::damage::Kind::Scp { translation: 16 },
        2.0,
    );
    assert!(f.session.take_friendly_fire_triggers().is_empty());

    // With the setting off, Class-D on Class-D counts again.
    f.set_role(1, role::CLASS_D);
    config.ignore_class_d = false;
    f.session.set_friendly_fire_config(config);
    let attacker = f.attacker(1, role::CLASS_D);
    let _ = f.hurt(
        2,
        attacker,
        10.0,
        sl_game::damage::Kind::Scp { translation: 16 },
        3.0,
    );
    assert_eq!(f.session.take_friendly_fire_triggers().len(), 1);
}

#[test]
fn friendly_fire_detector_ignores_marshmallow_and_scp018() {
    let Some(mut f) = fixture() else { return };
    f.set_role(1, role::FACILITY_GUARD);
    f.set_role(2, role::FACILITY_GUARD);
    f.session.set_friendly_fire_config(only_spawn_detector(
        sl_game::friendly_fire::Action::Kill,
        1.0,
    ));
    let attacker = f.attacker(1, role::FACILITY_GUARD);
    let _ = f.hurt(
        2,
        attacker,
        10.0,
        sl_game::damage::Kind::Scp1509 {
            move_direction: [0.0; 3],
        },
        1.0,
    );
    assert!(f.session.take_friendly_fire_triggers().is_empty());
}

#[test]
fn explosion_after_disconnecting_reports_a_disconnected_attacker() {
    let Some(mut f) = fixture() else { return };
    f.set_role(2, role::FACILITY_GUARD);
    let mut config = sl_game::friendly_fire::Config::default();
    config.explosion.action = sl_game::friendly_fire::Action::Ban;
    config.explosion.ban_time = 42;
    f.session.set_friendly_fire_config(config);
    // The grenade's owner is gone: net id 999 is not connected.
    let ghost = sl_game::damage::Attacker {
        net_id: 999,
        player_id: 7,
        nickname: "Gone".into(),
        role: role::CHAOS_CONSCRIPT,
    };
    let handler = sl_game::damage::DamageHandler {
        attacker: Some(ghost),
        damage: sl_game::damage::KILL,
        kind: sl_game::damage::Kind::Explosion {
            force: [0.0; 3],
            explosion_type: 0,
        },
    };
    let (outcome, _) = f.session.deal_damage(
        2,
        handler,
        None,
        &f.players,
        &mut f.world,
        &mut f.server,
        1.0,
    );
    assert_eq!(outcome, sl_game::damage::Outcome::Death);
    let triggers = f.session.take_friendly_fire_triggers();
    // The hurt event sees a hub-less attacker and only the death event reports.
    assert_eq!(triggers.len(), 1);
    assert_eq!(triggers[0].conn, None);
    assert_eq!(triggers[0].detector, "Explosion After Disconnection");
    assert_eq!(triggers[0].ban_time, 42);
    assert_eq!(triggers[0].nickname, "Gone");
}

#[test]
fn friendly_fire_detector_command_status_pause_and_stats() {
    let Some(mut f) = fixture() else { return };
    let response = f
        .run(&Sender::Player(2), "friendlyfiredetector status", 1.0)
        .unwrap();
    assert!(response.contains("You don't have permissions"));
    assert!(response.contains("PlayersManagement"));

    let response = f.run(&Sender::Console, "ffd status", 1.0).unwrap();
    assert_eq!(
        response,
        "FFD#Friendly fire detector is currently **NOT** paused."
    );
    let response = f.run(&Sender::Console, "ffd pause", 1.0).unwrap();
    assert_eq!(response, "Friendly fire detector has been paused.");
    let response = f.run(&Sender::Console, "ffd pause", 1.0).unwrap();
    assert_eq!(response, "Friendly fire detector is already paused.");
    let response = f.run(&Sender::Console, "ffd status", 1.0).unwrap();
    assert_eq!(response, "FFD#Friendly fire detector is currently paused.");

    // A paused detector counts nothing.
    f.set_role(1, role::FACILITY_GUARD);
    f.set_role(2, role::FACILITY_GUARD);
    f.session.set_friendly_fire_config(only_spawn_detector(
        sl_game::friendly_fire::Action::Kill,
        1.0,
    ));
    let attacker = f.attacker(1, role::FACILITY_GUARD);
    let _ = f.hurt(
        2,
        attacker,
        10.0,
        sl_game::damage::Kind::Scp { translation: 16 },
        1.0,
    );
    assert!(f.session.take_friendly_fire_triggers().is_empty());

    let response = f.run(&Sender::Console, "ffd unpause", 1.0).unwrap();
    assert_eq!(response, "Friendly fire detector has been unpaused.");
    let response = f.run(&Sender::Console, "ffd unpause", 1.0).unwrap();
    assert_eq!(response, "Friendly fire detector is not paused.");

    let id = f.players.get(1).unwrap().player_id;
    let response = f.run(&Sender::Console, &format!("ffd {id}"), 1.0).unwrap();
    assert!(response.starts_with(
        "--- Friendly Fire Detector Stats ---\nKills - Damage dealt\n\nRound: 0 - 0\nLife: 0 - 0\nWindow: 0 - 0 [Window: 180s]\nRespawn: 0 - 0 [Window: 120s]"
    ));
    let response = f.run(&Sender::Console, "ffd 999", 1.0).unwrap();
    assert_eq!(
        response,
        "The specified player was not found! \nUsage: FFD <Player ID or Name/status/pause/unpause>"
    );
    let ids = format!(
        "{}.{}",
        f.players.get(1).unwrap().player_id,
        f.players.get(2).unwrap().player_id
    );
    let response = f.run(&Sender::Console, &format!("ffd {ids}"), 1.0).unwrap();
    assert_eq!(
        response,
        "FFD command requires exact one selected player, not an array of players!"
    );
    let response = f.run(&Sender::Console, "ffd", 1.0).unwrap();
    assert!(response.starts_with("To execute this command provide at least 1 argument!"));
}

#[test]
fn multiple_dummies_share_the_dummy_id_with_distinct_identities() {
    let Some(mut f) = fixture() else { return };
    f.run(&Sender::Console, "dummy spawn Alpha", 1.0).unwrap();
    f.run(&Sender::Console, "dummy spawn Beta", 1.1).unwrap();
    let dummies = f.players.dummies().to_vec();
    assert_eq!(dummies.len(), 2);
    let first = f.players.get(dummies[0]).unwrap();
    let second = f.players.get(dummies[1]).unwrap();
    assert_ne!(dummies[0], dummies[1]);
    assert_ne!(first.net_id, second.net_id);
    assert_ne!(first.player_id, second.player_id);
    assert_eq!(
        f.auth.user_id(dummies[0]),
        Some(sl_game::auth::DUMMY_USER_ID)
    );
    assert_eq!(
        f.auth.user_id(dummies[1]),
        Some(sl_game::auth::DUMMY_USER_ID)
    );

    // Both dummies are addressed by the RA dummy action feed and the player list, while the
    // shared `ID_Dummy` targets both when a command names either nickname.
    let panel = f
        .panel_request(admin::comms::id::DUMMY_ACTIONS, "")
        .unwrap();
    assert!(panel.contains(&format!("***{},", first.net_id)), "{panel}");
    assert!(panel.contains(&format!("***{},", second.net_id)), "{panel}");
    let list = f
        .panel_request(admin::comms::id::PLAYER_LIST, "0 0 0")
        .unwrap();
    assert!(list.contains("Alpha"), "{list}");
    assert!(list.contains("Beta"), "{list}");
    let players = f.run(&Sender::Console, "players", 1.2).unwrap();
    assert!(players.contains("List of players (4):"), "{players}");
    assert!(!players.contains("Alpha"), "{players}");
    assert!(!players.contains("Beta"), "{players}");

    let reply = f.run(&Sender::Console, "dummy destroy Alpha", 1.3).unwrap();
    assert_eq!(reply, "Done! The request affected 1 dummy!");
    assert_eq!(f.players.dummies(), [dummies[1]]);
    assert!(f.world.get(first.net_id).is_none());
    assert!(f.world.get(second.net_id).is_some());
}

#[test]
fn late_joining_observer_receives_the_existing_dummy() {
    let Some(mut f) = fixture() else { return };
    f.run(&Sender::Console, "dummy spawn LateBot", 1.0).unwrap();
    let dummy = f.players.dummies()[0];
    let net_id = f.players.get(dummy).unwrap().net_id;
    f.server.flush(1.0);
    while f.server.poll_transmit().is_some() {}

    let late = 3;
    f.server.on_connected(late, 2.0);
    f.server.set_ready(late);
    f.players
        .on_add_player(&mut f.world, &mut f.server, late, 2.0)
        .unwrap();
    f.session.on_player_added(late);
    f.roles.on_player_added(late);
    f.server.flush(2.0);
    let mut seen = false;
    while let Some(tx) = f.server.poll_transmit() {
        if tx.conn != late {
            continue;
        }
        for message in mirror_proto::unbatch(&tx.data).unwrap().1 {
            if let Ok(Some(mirror_proto::Message::Spawn(spawn))) =
                mirror_proto::Message::decode(message)
                && spawn.net_id == net_id
            {
                assert!(!spawn.is_owner && !spawn.is_local_player);
                seen = true;
            }
        }
    }
    assert!(seen, "the late joiner did not receive the dummy spawn");
}

#[test]
fn dummy_takes_damage_and_dies_into_spectator() {
    let Some(mut f) = fixture() else { return };
    f.session.config.spawn_protect.enabled = false;
    f.run(&Sender::Console, "dummy spawn Target", 1.0).unwrap();
    let dummy = f.players.dummies()[0];
    f.set_role(dummy, role::CLASS_D);
    let before = f.session.health(dummy).unwrap().health;
    let (outcome, dealt) = f.session.deal_damage(
        dummy,
        sl_game::damage::DamageHandler::universal(10.0, sl_game::damage::translation::UNKNOWN),
        None,
        &f.players,
        &mut f.world,
        &mut f.server,
        1.1,
    );
    assert!(matches!(outcome, sl_game::damage::Outcome::Damaged { .. }));
    assert_eq!(dealt, 10.0);
    assert!((f.session.health(dummy).unwrap().health - (before - 10.0)).abs() < 0.01);
    assert_eq!(f.session.role(dummy).unwrap().role, role::CLASS_D);

    let (outcome, _) = f.session.deal_damage(
        dummy,
        sl_game::damage::DamageHandler::universal(1000.0, sl_game::damage::translation::UNKNOWN),
        None,
        &f.players,
        &mut f.world,
        &mut f.server,
        1.2,
    );
    assert_eq!(outcome, sl_game::damage::Outcome::Death);
    assert_eq!(f.session.role(dummy).unwrap().role, role::SPECTATOR);
    assert!(f.players.is_dummy(dummy));
}

#[test]
fn dummy_candy_actions_eat_and_drop_confirm_the_bag_contents() {
    use sl_game::inventory::item;

    let Some(mut f) = fixture() else { return };
    if !install_inventory_data(&mut f) {
        return;
    }
    f.run(&Sender::Console, "dummy spawn CandyBot", 1.0)
        .unwrap();
    let dummy = f.players.dummies()[0];
    let player_id = f.players.get(dummy).unwrap().player_id;
    f.set_role(dummy, role::CLASS_D);
    let reply = f
        .run(
            &Sender::Console,
            &format!("give {player_id} {}", item::SCP330),
            1.0,
        )
        .unwrap();
    assert!(!reply.contains("Failed"), "{reply}");
    let serial = f
        .session
        .inventory_items(dummy)
        .into_iter()
        .find_map(|(serial, kind)| (kind == item::SCP330).then_some(serial))
        .unwrap();
    let name = f
        .schema
        .enum_name("ItemType", i64::from(item::SCP330))
        .unwrap()
        .to_owned();
    let group = format!("{name}_(#{serial})");
    let equip = format!("dummy action {player_id} {group} Equip");
    assert_eq!(
        f.run(&Sender::Console, &equip, 1.1).unwrap(),
        "Action requested on 1 dummy!"
    );
    let candies = f
        .session
        .inventories()
        .unwrap()
        .candies(dummy, serial)
        .unwrap()
        .to_vec();
    assert!(!candies.is_empty());
    let candy = candies[0];
    let panel = f
        .panel_request(admin::comms::id::DUMMY_ACTIONS, "")
        .unwrap();
    assert!(
        panel.contains(&format!("Scp330Bag->Eat_0_{candy:?}")),
        "{panel}"
    );
    assert!(
        panel.contains(&format!("Scp330Bag->Drop_0_{candy:?}")),
        "{panel}"
    );
    assert!(!panel.contains("UsableItem->Start"), "{panel}");

    let before = f.session.pickup_views(&f.world).len();
    let drop = format!("dummy action {player_id} {group} Scp330Bag->Drop_0_{candy:?}");
    assert_eq!(
        f.run(&Sender::Console, &drop, 1.2).unwrap(),
        "Action requested on 1 dummy!"
    );
    assert_eq!(f.session.pickup_views(&f.world).len(), before + 1);
    let remaining = f
        .session
        .inventories()
        .unwrap()
        .candies(dummy, serial)
        .map(<[_]>::len)
        .unwrap_or(0);
    assert_eq!(remaining, candies.len() - 1);

    // The eat action only starts the use; the candy disappears after the bag's use time.
    if remaining > 0 {
        let second = f
            .session
            .inventories()
            .unwrap()
            .candies(dummy, serial)
            .unwrap()[0];
        let eat = format!("dummy action {player_id} {group} Scp330Bag->Eat_0_{second:?}");
        assert_eq!(
            f.run(&Sender::Console, &eat, 1.3).unwrap(),
            "Action requested on 1 dummy!"
        );
        f.session
            .update(&f.players, &mut f.world, &mut f.server, &[], 10.0);
        let after = f
            .session
            .inventories()
            .unwrap()
            .candies(dummy, serial)
            .map(<[_]>::len)
            .unwrap_or(0);
        assert!(after < remaining, "candy was not eaten");
    }
}

#[test]
fn wave_debug_prints_the_original_field_layout() {
    let Some(mut f) = fixture() else { return };
    let denied = f.run(&Sender::Player(2), "wave debug ntf", 1.0).unwrap();
    assert!(denied.contains("RespawnEvents"), "{denied}");
    assert_eq!(
        f.run(&Sender::Console, "wave debug", 1.0).unwrap(),
        "You must specify a wave to get the information from."
    );
    let expected = concat!(
        "<b>Instance:</b> NtfSpawnWave (IAnimatedWave, ILimitedWave, IAnnouncedWave)",
        "\n<b>Time Passed:</b> 0",
        "\n<b>Time Left:</b> 330",
        "\n<b>Spawns after</b> 330 <b>seconds.</b>",
        "\n<b>Timer is <u>NOT</u> paused.</b>",
        "\n<b>Wave is <u>NOT</u> ready to spawn.</b>",
        "\n<b>Wave Size:</b> 2",
        "\n<b>Wave has</b> 1 <b>tokens.</b>",
        "\n<b>Wave starts with</b> 1 <b>tokens.</b>",
        "\nFoundationStaff <b>has</b> 0 <b>points.</b>"
    );
    assert_eq!(
        f.run(&Sender::Console, "wave get NtfSpawnWave", 1.0)
            .unwrap(),
        expected
    );

    let mini = f.run(&Sender::Console, "wave g NtfMiniWave", 1.0).unwrap();
    assert!(
        mini.starts_with(
            "<b>Instance:</b> NtfMiniWave (IMiniWave, ILimitedWave, IAnimatedWave, IAnnouncedWave)"
        ),
        "{mini}"
    );
    assert!(
        mini.contains("\n<b>Spawns after</b> 150 <b>seconds.</b>"),
        "{mini}"
    );
    // A miniwave starts without a token, so its timer reads as paused/out of respawns.
    assert!(
        mini.contains("\n<b>Timer <u>IS</u> paused for</b> 0<b>.</b>"),
        "{mini}"
    );
    assert!(mini.contains("\n<b>Wave Size:</b> 1"), "{mini}");
    assert!(
        mini.contains("\n<b>Wave has</b> 0 <b>tokens.</b>"),
        "{mini}"
    );
    assert!(
        mini.contains("\n<b>Wave starts with</b> 0 <b>tokens.</b>"),
        "{mini}"
    );
    assert!(!mini.contains("<b>points.</b>"), "{mini}");

    // The class-name substring match can return more than one wave.
    let both = f.run(&Sender::Console, "wave debug spawn", 1.0).unwrap();
    let blocks: Vec<_> = both.split("\n\n").collect();
    assert_eq!(blocks.len(), 2, "{both}");
    assert!(
        blocks[0].starts_with("<b>Instance:</b> NtfSpawnWave"),
        "{both}"
    );
    assert!(
        blocks[1].starts_with("<b>Instance:</b> ChaosSpawnWave"),
        "{both}"
    );
    assert_eq!(f.run(&Sender::Console, "wave debug none", 1.0).unwrap(), "");
}

#[test]
fn wave_set_changes_timers_tokens_pause_and_influence() {
    use sl_game::respawn::Wave;

    let Some(mut f) = fixture() else { return };
    let denied = f
        .run(&Sender::Player(2), "wave set ntf timer 5", 1.0)
        .unwrap();
    assert!(denied.contains("RespawnEvents"), "{denied}");
    let syntax = |context: &str| {
        format!(
            "{context}. The correct syntax is \"wave set <wave> <flag> <value>\". Available flags:\n- Pause\n- Timer\n- Tokens\n- Trigger\n- None"
        )
    };
    assert_eq!(
        f.run(&Sender::Console, "wave set ntf timer", 1.0).unwrap(),
        syntax("Not enough arguments")
    );
    assert_eq!(
        f.run(&Sender::Console, "wave set ntf bogus 1", 1.0)
            .unwrap(),
        syntax("Specified flag does not exist")
    );
    assert_eq!(
        f.run(&Sender::Console, "wave set ntf spawn 1", 1.0)
            .unwrap(),
        syntax("Specified flag has no specified action")
    );
    assert_eq!(
        f.run(&Sender::Console, "wave set unknown timer 5", 1.0)
            .unwrap(),
        syntax("No wave was found")
    );
    assert_eq!(
        f.run(&Sender::Console, "wave set ntf timer abc", 1.0)
            .unwrap(),
        syntax("No wave was found")
    );

    assert_eq!(
        f.run(&Sender::Console, "wave set ntf timer 100", 1.0)
            .unwrap(),
        "Set NtfSpawnWave's Timer to 100."
    );
    assert_eq!(f.session.wave_debug(Wave::Ntf, 1.0).elapsed, 100.0);
    assert_eq!(
        f.run(&Sender::Console, "wave set ntf timer +50", 1.0)
            .unwrap(),
        "Set NtfSpawnWave's Timer to +50."
    );
    assert_eq!(f.session.wave_debug(Wave::Ntf, 1.0).elapsed, 150.0);
    f.run(&Sender::Console, "wave set ntf timer -20", 1.0)
        .unwrap();
    assert_eq!(f.session.wave_debug(Wave::Ntf, 1.0).elapsed, 130.0);
    assert_eq!(
        f.run(&Sender::Console, "wave set ci tokens 3", 1.0)
            .unwrap(),
        "Set ChaosSpawnWave's Tokens to 3."
    );
    assert_eq!(f.session.wave_debug(Wave::Chaos, 1.0).tokens, 3);
    f.run(&Sender::Console, "wave set ci tokens -1", 1.0)
        .unwrap();
    assert_eq!(f.session.wave_debug(Wave::Chaos, 1.0).tokens, 2);
    f.run(&Sender::Console, "wave set ci tokens -99", 1.0)
        .unwrap();
    assert_eq!(f.session.wave_debug(Wave::Chaos, 1.0).tokens, 0);
    // Enum.TryParse also accepts the numeric flag value.
    assert_eq!(
        f.run(&Sender::Console, "wave set ntf 8 4", 1.0).unwrap(),
        "Set NtfSpawnWave's Tokens to 4."
    );
    assert_eq!(f.session.wave_debug(Wave::Ntf, 1.0).tokens, 4);

    assert_eq!(
        f.run(&Sender::Console, "wave set ntf pause 10", 1.0)
            .unwrap(),
        "Set NtfSpawnWave's Pause to 10."
    );
    let paused = f.session.wave_debug(Wave::Ntf, 1.0);
    assert_eq!(paused.pause_time_left, 10.0);
    assert!(paused.paused);
    assert!(!f.session.wave_debug(Wave::Ntf, 12.0).paused);
    assert_eq!(f.session.wave_debug(Wave::Ntf, 12.0).pause_time_left, 0.0);
    assert_eq!(
        f.run(&Sender::Console, "wave set ntf influence 5", 1.0)
            .unwrap(),
        "Set NtfSpawnWave's None to 5."
    );
    assert_eq!(f.session.wave_debug(Wave::Ntf, 1.0).influence, 5.0);
    f.run(&Sender::Console, "wave set ntf influence +2.5", 1.0)
        .unwrap();
    assert_eq!(f.session.wave_debug(Wave::Ntf, 1.0).influence, 7.5);
    assert_eq!(
        f.run(&Sender::Console, "wave set ntf trigger now", 1.0)
            .unwrap(),
        "Set NtfSpawnWave's Trigger to now."
    );
    assert_eq!(
        f.run(&Sender::Console, "wave set minintf tokens 1", 1.0)
            .unwrap(),
        "Set NtfMiniWave's Tokens to 1."
    );
    assert!(!f.session.wave_debug(Wave::NtfMini, 1.0).paused);

    // Every change is broadcast immediately to the ready clients.
    f.server.flush(1.0);
    let mut receivers = Vec::new();
    while let Some(tx) = f.server.poll_transmit() {
        for message in mirror_proto::unbatch(&tx.data).unwrap().1 {
            let Ok((id, payload)) = mirror_proto::unpack(message) else {
                continue;
            };
            if id != mirror_proto::message_id(sl_game::respawn::WAVE_UPDATE) {
                continue;
            }
            let mut reader = mirror_proto::NetworkReader::new(payload);
            if reader.read_i32().unwrap() == Wave::NtfMini as i32
                && reader.read_u8().unwrap() == 8
                && reader.read_i32().unwrap() == 1
            {
                receivers.push(tx.conn);
            }
        }
    }
    receivers.sort_unstable();
    assert_eq!(receivers, [1, 2]);
}

#[test]
fn wave_spawn_true_force_spawns_and_updates_the_timer_bookkeeping() {
    use sl_game::respawn::Wave;

    let Some(mut f) = fixture() else { return };
    f.server.flush(1.0);
    while f.server.poll_transmit().is_some() {}
    assert_eq!(
        f.run(&Sender::Console, "wave spawn ntf true", 1.1).unwrap(),
        "Action completed, NtfSpawnWave was force spawned."
    );
    // Player 2 was the only spectator and becomes an NTF private immediately.
    assert_eq!(f.session.role(2).unwrap().role, role::NTF_PRIVATE);
    let ntf = f.session.wave_debug(Wave::Ntf, 1.1);
    assert_eq!(ntf.tokens, 0);
    assert_eq!(ntf.elapsed, 0.0);
    // TimeBasedWave.OnAnyWaveSpawned adds 10 seconds per spawned player.
    assert_eq!(ntf.interval, 340.0);
    // SpawnableWaveBase.OnWaveSpawned resets every primary timer.
    assert_eq!(f.session.wave_debug(Wave::Chaos, 1.1).elapsed, 0.0);

    f.server.flush(1.1);
    let mut receivers = Vec::new();
    while let Some(tx) = f.server.poll_transmit() {
        for message in mirror_proto::unbatch(&tx.data).unwrap().1 {
            let Ok((id, payload)) = mirror_proto::unpack(message) else {
                continue;
            };
            if id != mirror_proto::message_id(sl_game::respawn::WAVE_UPDATE) {
                continue;
            }
            let mut reader = mirror_proto::NetworkReader::new(payload);
            if reader.read_i32().unwrap() == Wave::Ntf as i32 && reader.read_u8().unwrap() & 16 != 0
            {
                receivers.push(tx.conn);
            }
        }
    }
    receivers.sort_unstable();
    assert_eq!(receivers, [1, 2]);

    // A forced spawn has no spectator/token guard, as WaveManager.Spawn has none.
    assert_eq!(
        f.run(&Sender::Console, "wave spawn chaos true", 1.2)
            .unwrap(),
        "Action completed, ChaosSpawnWave was force spawned."
    );
    assert_eq!(f.session.wave_debug(Wave::Chaos, 1.2).tokens, 0);
    // A forced miniwave spawn unlocks and immediately spends its token, so it stays at zero.
    assert_eq!(
        f.run(&Sender::Console, "wave spawn minintf true", 1.3)
            .unwrap(),
        "Action completed, NtfMiniWave was force spawned."
    );
    let mini = f.session.wave_debug(Wave::NtfMini, 1.3);
    assert_eq!(mini.tokens, 0);
    // MiniWaveBase.OnAnyWaveSpawned subtracts the 60-second penalty from the main wave.
    assert_eq!(f.session.wave_debug(Wave::Ntf, 1.3).elapsed, -60.0);
    assert_eq!(
        f.run(&Sender::Console, "wave spawn chaos false", 1.4)
            .unwrap(),
        "Action completed, ChaosSpawnWave was spawned."
    );
}

#[test]
fn subscribe_and_unsubscribe_manage_live_feeds() {
    let Some(mut f) = fixture() else { return };
    for command in ["subscribe", "unsubscribe"] {
        assert_eq!(
            f.run(&Sender::Console, command, 1.0).unwrap(),
            format!("Usage: {command} <feed>\nAvailable feeds: console/log/all")
        );
    }
    let denied = f.run(&Sender::Player(2), "subscribe log", 1.0).unwrap();
    assert!(denied.contains("ServerLogLiveFeed"), "{denied}");
    assert_eq!(
        f.run(&Sender::Console, "subscribe nope", 1.0).unwrap(),
        "Invalid feed name."
    );
    assert_eq!(
        f.run(&Sender::Console, "unsubscribe nope", 1.0).unwrap(),
        "Invalid feed name."
    );

    // The server console cannot receive its own console feed but can hold the log feed.
    assert_eq!(
        f.run(&Sender::Console, "subscribe console", 1.0).unwrap(),
        "Console feed is not available for server or client console."
    );
    assert_eq!(
        f.run(&Sender::Console, "subscribe all", 1.0).unwrap(),
        "Console feed is not available for server or client console."
    );
    assert_eq!(
        f.run(&Sender::Console, "subscribe log", 1.0).unwrap(),
        "Subscribed to log feed."
    );
    assert!(f.requests.log_feed_console);
    assert_eq!(
        f.run(&Sender::Console, "sub log", 1.0).unwrap(),
        "You are already subscribed to this feed."
    );
    assert_eq!(
        f.run(&Sender::Console, "unsub log", 1.0).unwrap(),
        "Unsubscribed from log feed."
    );
    assert!(!f.requests.log_feed_console);
    assert_eq!(
        f.run(&Sender::Console, "unsubscribe log", 1.0).unwrap(),
        "You are not subscribed to that feed."
    );

    f.roles.get_mut(1).unwrap().permissions |=
        perm::SERVER_LOG_LIVE_FEED | perm::SERVER_CONSOLE_COMMANDS;
    assert_eq!(
        f.run(&Sender::Player(1), "subscribe console", 1.0).unwrap(),
        "Subscribed to console feed."
    );
    assert!(f.requests.console_feed_players.contains(&1));
    assert_eq!(
        f.run(&Sender::Player(1), "subscribe console", 1.0).unwrap(),
        "You are already subscribed to this feed."
    );
    assert_eq!(
        f.run(&Sender::Player(1), "subscribe log", 1.0).unwrap(),
        "Subscribed to log feed."
    );
    assert_eq!(
        f.run(&Sender::Player(1), "subscribe all", 1.0).unwrap(),
        "Subscribed to all feeds."
    );
    assert!(f.requests.console_feed_players.contains(&1));
    assert!(f.requests.log_feed_players.contains(&1));
    assert_eq!(
        f.run(&Sender::Player(1), "unsubscribe all", 1.0).unwrap(),
        "Unsubscribed from all feeds."
    );
    assert!(!f.requests.console_feed_players.contains(&1));
    assert!(!f.requests.log_feed_players.contains(&1));

    // The console feed needs ServerConsoleCommands in addition to ServerLogLiveFeed.
    f.roles.get_mut(1).unwrap().permissions = perm::SERVER_LOG_LIVE_FEED;
    let response = f.run(&Sender::Player(1), "subscribe console", 1.0).unwrap();
    assert!(response.contains("ServerConsoleCommands"), "{response}");
    // Unsubscribe has no permission check in the original.
    assert_eq!(
        f.run(&Sender::Player(2), "unsubscribe all", 1.0).unwrap(),
        "Unsubscribed from all feeds."
    );
}
