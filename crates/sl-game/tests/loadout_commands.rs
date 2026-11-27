//! `GiveLoadoutCommand` through the Remote Admin dispatcher: the role's starting inventory
//! replaces (or extends) the target's items, only the ten defined roles work, the round must
//! be started, and GivingItems is required. Needs the extracted data.

use std::path::Path;
use std::sync::Arc;

use sl_admin::permissions::perm;
use sl_game::admin::{self, Ctx, HandlerKind, Handlers, Requests, Sender, ServerInfo, ServerRoles};
use sl_game::auth::{AuthSettings, Authentication};
use sl_game::doors::Doors;
use sl_game::inventory::{Inventories, ItemData, item};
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
}

fn fixture(start_round: bool) -> Option<Fixture> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let names = [
        "schema/schema.json",
        "world/identities.json",
        "world/mapgen.json",
        "world/roles.json",
        "world/items.json",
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
    let items = ItemData::parse(&std::fs::read_to_string(&paths[4]).unwrap()).unwrap();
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
    session.set_inventories(Inventories::new(items));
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
    p1.permissions = perm::GIVING_ITEMS;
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
    let ready = f.ready();
    f.session
        .update(&f.players, &mut f.world, &mut f.server, &ready, 0.0);
    if start_round {
        f.session.force_start(&mut f.world);
        f.session
            .update(&f.players, &mut f.world, &mut f.server, &ready, 1.0);
    }
    Some(f)
}

impl Fixture {
    fn ready(&self) -> Vec<(ConnectionId, String)> {
        self.join_order
            .iter()
            .map(|&c| (c, format!("ID_Offline_{c}")))
            .collect()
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

    fn pid(&self, conn: ConnectionId) -> i32 {
        self.players.get(conn).unwrap().player_id
    }

    fn items(&self, conn: ConnectionId) -> Vec<i32> {
        self.session
            .inventories()
            .unwrap()
            .items(conn)
            .iter()
            .map(|(_, t)| *t)
            .collect()
    }
}

#[test]
fn giveloadout_replaces_the_inventory_with_the_roles_loadout() {
    let Some(mut f) = fixture(true) else { return };
    // A guard first, so there is something to replace.
    f.session.set_role(
        1,
        role::FACILITY_GUARD,
        &f.players,
        &mut f.world,
        &mut f.server,
        1.5,
        &mut rand::thread_rng(),
    );
    assert!(f.items(1).contains(&item::KEYCARD_GUARD));
    assert_eq!(
        f.run(
            &Sender::Console,
            &format!("giveloadout {} NtfCaptain", f.pid(1)),
            2.0
        )
        .unwrap(),
        "Done! Given NtfCaptain's loadout to 1 player!"
    );
    let items = f.items(1);
    assert_eq!(
        items,
        vec![
            item::KEYCARD_MTF_CAPTAIN,
            item::GUN_FRMG0,
            item::ADRENALINE,
            item::MEDKIT,
            item::GRENADE_HE,
            item::RADIO,
            item::ARMOR_HEAVY
        ]
    );
    // The role itself did not change.
    assert_eq!(f.session.role(1).unwrap().role, role::FACILITY_GUARD);
    // The reserve ammo is the captain's minus the FRMG0's starting magazine (100).
    assert_eq!(
        f.session
            .inventories()
            .unwrap()
            .reserve_ammo(1, item::AMMO_556),
        130
    );
    // Aliases work.
    assert!(
        f.run(
            &Sender::Console,
            &format!("grantloadout {} scientist", f.pid(2)),
            3.0
        )
        .unwrap()
        .starts_with("Done! Given Scientist's loadout")
    );
    assert_eq!(f.items(2), vec![item::KEYCARD_SCIENTIST, item::MEDKIT]);
}

#[test]
fn spawn_flags_control_the_reset() {
    let Some(mut f) = fixture(true) else { return };
    f.session.set_role(
        1,
        role::FACILITY_GUARD,
        &f.players,
        &mut f.world,
        &mut f.server,
        1.5,
        &mut rand::thread_rng(),
    );
    // Flags 2 (UseSpawnpoint only): AssignInventory is off, items are added on top.
    assert!(
        f.run(
            &Sender::Console,
            &format!("giveloadout {} scientist 2", f.pid(1)),
            2.0
        )
        .unwrap()
        .starts_with("Done!")
    );
    let items = f.items(1);
    assert!(items.contains(&item::KEYCARD_GUARD), "kept the guard items");
    assert!(
        items.contains(&item::KEYCARD_SCIENTIST),
        "added the loadout"
    );
    // Flags 1 (AssignInventory): reset.
    f.run(
        &Sender::Console,
        &format!("giveloadout {} scientist 1", f.pid(1)),
        3.0,
    );
    assert_eq!(f.items(1), vec![item::KEYCARD_SCIENTIST, item::MEDKIT]);
}

#[test]
fn only_defined_roles_and_a_started_round_work() {
    let Some(mut f) = fixture(false) else { return };
    assert_eq!(
        f.run(&Sender::Console, "giveloadout 1 NtfCaptain", 0.5)
            .unwrap(),
        "Please start round before using this command."
    );
    let Some(mut f) = fixture(true) else { return };
    assert_eq!(
        f.run(&Sender::Console, "giveloadout 1 ClassD", 2.0)
            .unwrap(),
        "Specified role does not have a defined inventory."
    );
    assert_eq!(
        f.run(&Sender::Console, "giveloadout 1 Scp173", 2.0)
            .unwrap(),
        "Specified role does not have a defined inventory."
    );
    assert_eq!(
        f.run(&Sender::Console, "giveloadout 1 NotARole", 2.0)
            .unwrap(),
        "Invalid role ID / name."
    );
    // Missing arguments keep the usage text.
    assert!(
        f.run(&Sender::Console, "giveloadout 1", 2.0)
            .unwrap()
            .contains("provide at least 2 arguments")
    );
}

#[test]
fn giveloadout_requires_giving_items() {
    let Some(mut f) = fixture(true) else { return };
    let response = f
        .run(
            &Sender::Player(2),
            &format!("giveloadout {} scientist", f.pid(1)),
            2.0,
        )
        .unwrap();
    assert!(response.contains("You don't have permissions"));
    assert!(f.items(1).is_empty());
    // The permitted player may run it; a numeric role id works too (Scientist = 6).
    assert!(
        f.run(
            &Sender::Player(1),
            &format!("giveloadout {} 6", f.pid(2)),
            2.0
        )
        .unwrap()
        .starts_with("Done! Given Scientist's loadout")
    );
}
