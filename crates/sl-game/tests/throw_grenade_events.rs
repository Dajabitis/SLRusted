//! Stock throwable and grenade facts through the real `Session`, observed only on
//! the native plugin EventBus. No producers are changed and no event is injected.
//!
//! Covers the two native #49 producers (`on_throwable` full/weak/cooked and the
//! primed drop in `on_drop`), the #65 HE/Flash producers (SCP-018/SCP-2176 and
//! Cola exclusion are source-inspected only), exact payload identities, FIFO
//! order, route independence and duplicate-free removal, negative/unknown/cancel/
//! early controls, and the #65 disconnected/replaced actor sentinel.
//!
//! Scope limits: the queued #49 drop-on-disconnect arm does not claim
//! current-occupant separation for a reused connection; the #65 replacement
//! before fuse arm is distinct. Snowball quiet only covers the observed tick
//! window (projectile completion is not independently proven). Position values
//! are checked finite, not compared with an independent projectile-state oracle.
//! Explicitly selected strict PB1 fixture: missing data or a digest mismatch
//! fails. Ordinary data-free test discovery leaves these tests ignored.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use mirror_proto::NetworkWriter;
use sha2::{Digest, Sha256};
use sl_game::inventory::{Inventories, ItemData, item};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::role;
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::waypoints::{RelativePosition, Waypoints};
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer, ServerConfig};
use sl_plugin_api::{GrenadeExploded, ThrowableThrown};

type ThrowTrace = Arc<Mutex<Vec<ThrowableThrown>>>;
type BoomTrace = Arc<Mutex<Vec<GrenadeExploded>>>;

fn request(serial: u16, action: u8, pose: RelativePosition) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    w.write_u16(serial).write_u8(action);
    if matches!(action, 1 | 2) {
        // Low-precision identity quaternion `[0, 0, 0, 127]` + pose + zero velocity.
        w.write_bytes(&[0, 0, 0, 127]);
        pose.write(&mut w);
        for _ in 0..3 {
            w.write_f32(0.0);
        }
    }
    w.into_bytes()
}

fn drop_request(serial: u16) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    w.write_u16(serial).write_bool(false);
    w.into_bytes()
}

/// Exact PB1 15.0 extraction pins (five required files). Any missing file or
/// digest mismatch is a hard failure; this fixture has no optional-data skip.
const PB1_PINS: [(&str, &str); 5] = [
    (
        "schema/schema.json",
        "07f8d82b084e9a84fae4d08c60473715ff00b0fb885cefa1880ba0b0bff92eff",
    ),
    (
        "world/identities.json",
        "2ce6546ace20bca2e183f24ecd4fae0130ae9563d050dcd136e99bfd672db9c5",
    ),
    (
        "world/mapgen.json",
        "0e71cb2351fca1732bc044b50f1699fec59e8452468b519f7e6c2589b7a43cc7",
    ),
    (
        "world/roles.json",
        "b84eff64ef8cb479c256ed6bf9a0cf16e24e720860108653585d9b783f82add2",
    ),
    (
        "world/items.json",
        "184c24d380aca04adec15a1860c9de0e9899bdf4d21f3963850e9d4a977f8218",
    ),
];

fn pinned_data_root() -> PathBuf {
    assert_eq!(
        std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
        Ok("1"),
        "throw/grenade native fixture requires SLRUSTED_STRICT_FIXTURES=1; missing data must fail"
    );
    let root = PathBuf::from(
        std::env::var_os("SLRUSTED_TEST_DATA")
            .expect("throw/grenade native fixture requires absolute SLRUSTED_TEST_DATA"),
    );
    assert!(
        root.is_absolute() && root.is_dir(),
        "pinned PB1 data root must be an absolute directory: {}",
        root.display()
    );
    for (relative, expected) in PB1_PINS {
        let path = root.join(relative);
        let bytes = std::fs::read(&path).unwrap_or_else(|error| {
            panic!("missing required PB1 file {}: {error}", path.display())
        });
        let actual = format!("{:x}", Sha256::digest(&bytes));
        assert_eq!(
            actual,
            expected,
            "PB1 digest mismatch for {}",
            path.display()
        );
    }
    root
}

struct Fixture {
    session: Session,
    players: Players,
    world: World,
    server: MirrorServer,
    now: f64,
    pose: RelativePosition,
    item_types: BTreeSet<i32>,
}

impl Fixture {
    fn new(actors: &[(ConnectionId, i8, [f32; 3])], required_items: &[i32]) -> Self {
        let root = pinned_data_root();
        let schema = Arc::new(sl_proto::Schema::load(&root.join("schema/schema.json")).unwrap());
        let templates =
            sl_proto::Templates::load(&schema, &root.join("world/identities.json")).unwrap();
        let facility =
            MapGenerator::new(&MapGenData::load(&root.join("world/mapgen.json")).unwrap())
                .unwrap()
                .generate(12345);
        let roles: Vec<HumanRoleData> =
            serde_json::from_slice(&std::fs::read(root.join("world/roles.json")).unwrap()).unwrap();
        let items_text = std::fs::read_to_string(root.join("world/items.json")).unwrap();
        let items_json: serde_json::Value = serde_json::from_str(&items_text).unwrap();
        let item_types = items_json["items"]
            .as_array()
            .expect("items array")
            .iter()
            .filter_map(|entry| entry["item_type"].as_i64().map(|value| value as i32))
            .collect::<BTreeSet<_>>();
        let items = ItemData::parse(&items_text).unwrap();
        let waypoints = Waypoints::from_net_ids(vec![(100, [0.0, 0.0, 0.0])]);
        let mut session = Session::new(
            SessionConfig::default(),
            schema.clone(),
            RoleSpawnpoints::new(&roles, &facility, &mut rand::thread_rng()),
            waypoints.clone(),
            None,
            20,
        );
        session.set_inventories(Inventories::new(items));
        assert!(session.set_grenade_templates(&templates) >= 2);
        let factory = PlayerFactory::new(schema, &templates, PlayerConfig::default(), 0).unwrap();
        let mut players = Players::new(factory, "salt".into());
        let mut world = World::new();
        let mut server = MirrorServer::new(ServerConfig::default());
        players.spawn_host(&mut world, &mut server, 0.0).unwrap();
        let mut fixture = Self {
            session,
            players,
            world,
            server,
            now: 0.0,
            pose: waypoints.relative([0.0, 1.6, 0.0]),
            item_types,
        };
        for &(conn, actor_role, position) in actors {
            fixture.add_player(conn, actor_role, position);
        }
        for &item_type in required_items {
            assert!(
                fixture.has_item(item_type),
                "pinned PB1 extraction has no stock item {item_type}"
            );
        }
        fixture
    }

    fn has_item(&self, item_type: i32) -> bool {
        self.item_types.contains(&item_type)
    }

    fn add_player(&mut self, conn: ConnectionId, actor_role: i8, position: [f32; 3]) {
        self.server.on_connected(conn, self.now);
        self.players
            .on_add_player(&mut self.world, &mut self.server, conn, self.now)
            .unwrap()
            .expect("new stock player");
        self.session.on_player_added(conn);
        self.session.set_role(
            conn,
            actor_role,
            &self.players,
            &mut self.world,
            &mut self.server,
            self.now,
            &mut rand::thread_rng(),
        );
        if self
            .session
            .role(conn)
            .is_some_and(|state| state.is_alive())
        {
            assert!(
                self.session
                    .teleport(conn, position, &mut self.server, self.now)
            );
        }
    }

    fn actor(&self, conn: ConnectionId) -> (u32, i32, u64) {
        let handle = self.players.get(conn).expect("connected stock player");
        let incarnation = self.session.plugin_player_incarnation(conn);
        assert!(handle.net_id > 0 && handle.player_id > 0 && incarnation > 0);
        (handle.net_id, handle.player_id, incarnation)
    }

    fn disconnect(&mut self, conn: ConnectionId) {
        let net_id = self.players.get(conn).map(|handle| handle.net_id);
        self.session.on_disconnected(conn, net_id);
        self.players
            .on_disconnected(&mut self.world, &mut self.server, conn, self.now);
        self.server.on_disconnected(conn);
    }

    fn give(&mut self, conn: ConnectionId, item_type: i32) -> u16 {
        let inv = self.session.inventories_mut().expect("stock inventories");
        let given = inv
            .give(
                conn,
                item_type,
                1,
                &self.players,
                &mut self.world,
                &mut self.server,
                self.now,
            )
            .expect("stock item serial");
        let serial = inv
            .items(conn)
            .into_iter()
            .find(|&(_, ty)| ty == item_type)
            .expect("given item is in the stock inventory")
            .0;
        assert_eq!(serial, given);
        assert!(
            inv.select(conn, &serial.to_le_bytes(), &self.players, &mut self.world)
                .is_some()
        );
        serial
    }

    fn throw(&mut self, conn: ConnectionId, serial: u16, action: u8) -> bool {
        self.session.on_throwable(
            conn,
            &request(serial, action, self.pose),
            &self.players,
            &mut self.world,
            &mut self.server,
            self.now,
        )
    }

    fn drain(&mut self) {
        self.session
            .drain_pending_events(&mut self.server, &self.players);
    }

    fn tick_without_drain_at(&mut self, dt: f64) {
        // `Session::update` drains pending world events at the end of the frame.
        self.now += dt;
        self.session.update(
            &self.players,
            &mut self.world,
            &mut self.server,
            &[],
            self.now,
        );
    }
}

fn subscribe(server: &mut MirrorServer) -> (ThrowTrace, BoomTrace) {
    let throws = Arc::new(Mutex::new(Vec::new()));
    let booms = Arc::new(Mutex::new(Vec::new()));
    let record = throws.clone();
    server
        .plugin_events()
        .subscribe::<ThrowableThrown>(move |value| record.lock().unwrap().push(*value))
        .unwrap();
    let record = booms.clone();
    server
        .plugin_events()
        .subscribe::<GrenadeExploded>(move |value| record.lock().unwrap().push(*value))
        .unwrap();
    (throws, booms)
}

fn advance_until_one_more_boom(f: &mut Fixture, booms: &BoomTrace, baseline: usize) -> f64 {
    let deadline = f.now + 12.0;
    while booms.lock().unwrap().len() <= baseline && f.now < deadline {
        f.tick_without_drain_at(0.05);
    }
    assert!(
        booms.lock().unwrap().len() > baseline,
        "stock projectile fuse did not produce GrenadeExploded before {deadline}"
    );
    f.now
}

#[test]
#[ignore = "requires exact pinned PB1 assets and explicit strict fixture mode"]
fn full_throw_and_he_explosion_deliver_exact_native_facts_once() {
    let mut f = Fixture::new(&[(1, role::CLASS_D, [0.0, 1.0, 0.0])], &[item::GRENADE_HE]);
    let (throws, booms) = subscribe(&mut f.server);
    let serial = f.give(1, item::GRENADE_HE);
    let identity = f.actor(1);
    assert!(f.throw(1, serial, 0), "begin is accepted");
    assert!(throws.lock().unwrap().is_empty() && booms.lock().unwrap().is_empty());
    f.tick_without_drain_at(2.0);
    assert!(
        f.throw(1, serial, 2),
        "full is accepted after the throw wind-up"
    );
    // The world event is queued by the producer; only the owner drain dispatches it.
    assert!(throws.lock().unwrap().is_empty());
    f.drain();
    let got = std::mem::take(&mut *throws.lock().unwrap());
    assert_eq!(
        got.len(),
        1,
        "one ThrowableThrown for the accepted full throw"
    );
    let throw = got[0];
    assert_eq!(throw.connection_id, 1);
    assert_eq!(
        (throw.net_id, throw.player_id, throw.player_incarnation),
        identity
    );
    assert_eq!(
        (throw.serial, throw.item_type, throw.full, throw.cooked),
        (u32::from(serial), item::GRENADE_HE, true, false)
    );
    assert!(
        throw.projectile_net_id > 0,
        "the spawned projectile has a network id"
    );
    assert!(
        booms.lock().unwrap().is_empty(),
        "no explosion before the fuse"
    );
    f.drain();
    assert!(
        throws.lock().unwrap().is_empty(),
        "redrain must not duplicate"
    );
    advance_until_one_more_boom(&mut f, &booms, 0);
    let got = std::mem::take(&mut *booms.lock().unwrap());
    assert_eq!(got.len(), 1, "one GrenadeExploded per detonated projectile");
    let boom = got[0];
    assert_eq!(
        (
            boom.attacker_connection_id,
            boom.attacker_net_id,
            boom.attacker_player_id,
            boom.attacker_incarnation
        ),
        (1, identity.0, identity.1, identity.2)
    );
    assert!(boom.position.iter().all(|value| value.is_finite()));
    assert!(
        f.world.get(throw.projectile_net_id).is_none(),
        "the projectile was destroyed"
    );
    for _ in 0..10 {
        f.tick_without_drain_at(0.1);
    }
    assert!(
        throws.lock().unwrap().is_empty(),
        "no second ThrowableThrown"
    );
    assert!(
        booms.lock().unwrap().is_empty(),
        "no duplicate explosion after removal"
    );
}

#[test]
#[ignore = "requires exact pinned PB1 assets and explicit strict fixture mode"]
fn weak_throw_marks_full_false_and_explodes_with_the_same_actor() {
    let mut f = Fixture::new(&[(1, role::CLASS_D, [0.0, 1.0, 0.0])], &[item::GRENADE_HE]);
    let (throws, booms) = subscribe(&mut f.server);
    let serial = f.give(1, item::GRENADE_HE);
    let identity = f.actor(1);
    assert!(f.throw(1, serial, 0));
    f.tick_without_drain_at(2.0);
    assert!(f.throw(1, serial, 1), "weak is accepted after wind-up");
    f.drain();
    let got = std::mem::take(&mut *throws.lock().unwrap());
    assert_eq!(got.len(), 1);
    assert_eq!(
        (got[0].serial, got[0].item_type, got[0].full, got[0].cooked),
        (u32::from(serial), item::GRENADE_HE, false, false)
    );
    assert!(got[0].projectile_net_id > 0);
    advance_until_one_more_boom(&mut f, &booms, 0);
    let got = std::mem::take(&mut *booms.lock().unwrap());
    assert_eq!(got.len(), 1);
    assert_eq!(
        (
            got[0].attacker_connection_id,
            got[0].attacker_net_id,
            got[0].attacker_player_id,
            got[0].attacker_incarnation
        ),
        (1, identity.0, identity.1, identity.2)
    );
    assert!(throws.lock().unwrap().is_empty());
}

#[test]
#[ignore = "requires exact pinned PB1 assets and explicit strict fixture mode"]
fn primed_drop_releases_a_non_full_non_cooked_projectile() {
    let mut f = Fixture::new(&[(1, role::CLASS_D, [0.0, 1.0, 0.0])], &[item::GRENADE_HE]);
    let (throws, booms) = subscribe(&mut f.server);
    let serial = f.give(1, item::GRENADE_HE);
    let identity = f.actor(1);
    assert!(f.throw(1, serial, 0));
    f.tick_without_drain_at(2.0);
    // A voluntary drop is ignored while the equipped throwable is locked.
    let dropped = drop_request(serial);
    assert!(
        f.session
            .on_drop(1, &dropped, &f.players, &mut f.world, &mut f.server, f.now)
    );
    assert_eq!(
        f.session.inventories().unwrap().current(1),
        Some((serial, item::GRENADE_HE)),
        "voluntary drop must leave the primed item equipped"
    );
    f.drain();
    assert!(throws.lock().unwrap().is_empty());
    assert!(booms.lock().unwrap().is_empty());

    // Forced disarm releases the primed projectile without replacing its actor.
    assert!(
        f.session
            .admin_disarm(1, &f.players, &mut f.world, &mut f.server, f.now)
    );
    assert!(
        f.session
            .inventories()
            .unwrap()
            .items(1)
            .into_iter()
            .all(|(held_serial, _)| held_serial != serial),
        "forced release consumed the primed inventory serial"
    );
    f.drain();
    let got = std::mem::take(&mut *throws.lock().unwrap());
    assert_eq!(got.len(), 1, "primed drop is one ThrowableThrown");
    assert_eq!(
        (got[0].serial, got[0].item_type, got[0].full, got[0].cooked),
        (u32::from(serial), item::GRENADE_HE, false, false)
    );
    assert!(got[0].projectile_net_id > 0);
    assert!(booms.lock().unwrap().is_empty());
    advance_until_one_more_boom(&mut f, &booms, 0);
    let got = std::mem::take(&mut *booms.lock().unwrap());
    assert_eq!(got.len(), 1);
    assert_eq!(
        (
            got[0].attacker_connection_id,
            got[0].attacker_net_id,
            got[0].attacker_player_id,
            got[0].attacker_incarnation
        ),
        (1, identity.0, identity.1, identity.2)
    );
    assert!(throws.lock().unwrap().is_empty());
}

#[test]
#[ignore = "requires exact pinned PB1 assets and explicit strict fixture mode"]
fn cooked_snowball_emits_throwable_thrown_and_stays_quiet_in_observed_window() {
    let mut f = Fixture::new(&[(1, role::CLASS_D, [0.0, 1.0, 0.0])], &[item::SNOWBALL]);
    assert!(
        f.has_item(item::SNOWBALL),
        "pinned PB1 extraction includes Snowball(56)"
    );
    let (throws, booms) = subscribe(&mut f.server);
    let serial = f.give(1, item::SNOWBALL);
    let identity = f.actor(1);
    assert!(f.throw(1, serial, 0));
    // `SnowballItem.ProcessRequest`: primed longer than four seconds is cooked.
    f.tick_without_drain_at(4.6);
    assert!(f.throw(1, serial, 2), "cooked full throw is accepted");
    f.drain();
    let got = std::mem::take(&mut *throws.lock().unwrap());
    assert_eq!(got.len(), 1);
    assert_eq!(
        (got[0].serial, got[0].item_type, got[0].full, got[0].cooked),
        (u32::from(serial), item::SNOWBALL, true, true)
    );
    assert_eq!(
        (got[0].net_id, got[0].player_id, got[0].player_incarnation),
        identity
    );
    assert_eq!(got[0].connection_id, 1);
    assert!(got[0].projectile_net_id > 0);
    // The flyby blast has no GrenadeExploded producer in the native session.
    // Only the observed owner-tick window is checked; snowball completion/despawn
    // is not independently proven by this arm.
    for _ in 0..120 {
        f.tick_without_drain_at(0.05);
    }
    assert!(
        throws.lock().unwrap().is_empty(),
        "no duplicate ThrowableThrown"
    );
    assert!(
        booms.lock().unwrap().is_empty(),
        "no GrenadeExploded observed during the window (completion not independently proven)"
    );
}

#[test]
#[ignore = "requires exact pinned PB1 assets and explicit strict fixture mode"]
fn flash_grenade_uses_the_same_grenade_exploded_producer() {
    let mut f = Fixture::new(
        &[(1, role::CLASS_D, [0.0, 1.0, 0.0])],
        &[item::GRENADE_FLASH],
    );
    let (throws, booms) = subscribe(&mut f.server);
    let serial = f.give(1, item::GRENADE_FLASH);
    let identity = f.actor(1);
    assert!(f.throw(1, serial, 0));
    f.tick_without_drain_at(2.0);
    assert!(f.throw(1, serial, 2));
    f.drain();
    let got = std::mem::take(&mut *throws.lock().unwrap());
    assert_eq!(got.len(), 1);
    assert_eq!(
        (got[0].serial, got[0].item_type, got[0].full, got[0].cooked),
        (u32::from(serial), item::GRENADE_FLASH, true, false)
    );
    advance_until_one_more_boom(&mut f, &booms, 0);
    let got = std::mem::take(&mut *booms.lock().unwrap());
    assert_eq!(got.len(), 1, "flashbang detonation raises GrenadeExploded");
    assert_eq!(
        (
            got[0].attacker_connection_id,
            got[0].attacker_net_id,
            got[0].attacker_player_id,
            got[0].attacker_incarnation
        ),
        (1, identity.0, identity.1, identity.2)
    );
    assert!(got[0].position.iter().all(|value| value.is_finite()));
    assert!(throws.lock().unwrap().is_empty());
}

#[test]
#[ignore = "requires exact pinned PB1 assets and explicit strict fixture mode"]
fn invalid_unknown_early_cancel_and_queued_disconnect_stay_quiet() {
    let mut f = Fixture::new(
        &[
            (1, role::CLASS_D, [0.0, 1.0, 0.0]),
            (2, role::SCP_173, [4.0, 1.0, 0.0]),
        ],
        &[item::GRENADE_HE, item::MEDKIT],
    );
    let (throws, booms) = subscribe(&mut f.server);
    let serial = f.give(1, item::GRENADE_HE);
    assert!(
        f.give(2, item::GRENADE_HE) > 0,
        "SCP actor has a selected stock item"
    );
    // Unknown connection and non-human actor are ignored without an event or panic.
    assert!(f.throw(99, serial, 0));
    assert!(f.throw(99, serial, 2));
    assert!(f.throw(2, serial, 0));
    f.tick_without_drain_at(2.0);
    assert!(f.throw(2, serial, 2));
    // Wrong serial, non-throwable held item, and Full before Begin are ignored.
    assert!(f.throw(1, serial.wrapping_add(1), 2));
    let medkit = f.give(1, item::MEDKIT);
    assert!(f.throw(1, medkit, 0));
    f.tick_without_drain_at(2.0);
    assert!(f.throw(1, medkit, 2));
    f.drain();
    assert!(
        throws.lock().unwrap().is_empty(),
        "negative controls never queue #49"
    );
    assert!(booms.lock().unwrap().is_empty());
    // Restore the HE selection and exercise early Full, early Cancel and a real Cancel.
    let inv = f.session.inventories_mut().unwrap();
    assert!(
        inv.select(1, &serial.to_le_bytes(), &f.players, &mut f.world)
            .is_some()
    );
    let start = f.now;
    assert!(f.throw(1, serial, 0));
    assert!(
        f.throw(1, serial, 2),
        "Full during wind-up is quietly ignored"
    );
    assert!(
        f.throw(1, serial, 3),
        "Cancel during wind-up is quietly ignored"
    );
    f.drain();
    assert!(throws.lock().unwrap().is_empty());
    f.now = start + 2.0;
    assert!(
        f.throw(1, serial, 3),
        "Cancel inside the ready window is accepted"
    );
    f.drain();
    assert!(
        throws.lock().unwrap().is_empty(),
        "a cancel never spawns a projectile"
    );
    for _ in 0..50 {
        f.tick_without_drain_at(0.1);
    }
    assert_eq!(
        f.session.inventories().unwrap().current(1),
        Some((serial, item::GRENADE_HE)),
        "cancel returns the primed item without consuming it"
    );
    assert!(throws.lock().unwrap().is_empty());
    // A throw queued but not drained before disconnect is dropped by the session.
    // This proves disconnect-before-drain removal only; it does not claim
    // drain-time separation from a later occupant that might reuse the connection.
    assert!(f.throw(1, serial, 0));
    f.tick_without_drain_at(2.0);
    assert!(f.throw(1, serial, 2));
    f.disconnect(1);
    f.drain();
    assert!(
        throws.lock().unwrap().is_empty(),
        "disconnect before drain drops pending #49 (no current-occupant claim)"
    );
    assert!(booms.lock().unwrap().is_empty());
    // The already-spawned projectile still detonates with the exact absent sentinel.
    advance_until_one_more_boom(&mut f, &booms, 0);
    let got = std::mem::take(&mut *booms.lock().unwrap());
    assert_eq!(got.len(), 1);
    assert_eq!(
        (
            got[0].attacker_connection_id,
            got[0].attacker_net_id,
            got[0].attacker_player_id,
            got[0].attacker_incarnation
        ),
        (-1, 0, 0, 0)
    );
    assert!(got[0].position.iter().all(|value| value.is_finite()));
    assert!(throws.lock().unwrap().is_empty());
}

#[test]
#[ignore = "requires exact pinned PB1 assets and explicit strict fixture mode"]
fn replaced_actor_does_not_own_the_old_projectile_and_new_actor_does() {
    let mut f = Fixture::new(&[(1, role::CLASS_D, [0.0, 1.0, 0.0])], &[item::GRENADE_HE]);
    let (throws, booms) = subscribe(&mut f.server);
    let old = f.actor(1);
    let serial = f.give(1, item::GRENADE_HE);
    assert!(f.throw(1, serial, 0));
    f.tick_without_drain_at(2.0);
    assert!(f.throw(1, serial, 2));
    f.drain();
    assert_eq!(std::mem::take(&mut *throws.lock().unwrap()).len(), 1);
    // Replace the same connection while the old projectile is still in flight.
    // This is the distinct #65 replacement-before-fuse check (net-id comparison),
    // not a #49 current-occupant separation control.
    f.disconnect(1);
    f.add_player(1, role::CLASS_D, [30.0, 1.0, 0.0]);
    let replacement = f.actor(1);
    assert_ne!(replacement.0, old.0);
    assert_ne!(replacement.2, old.2);
    assert!(
        f.players.get(1).is_some(),
        "connection id was reused by a fresh player"
    );
    advance_until_one_more_boom(&mut f, &booms, 0);
    let got = std::mem::take(&mut *booms.lock().unwrap());
    assert_eq!(got.len(), 1);
    assert_eq!(
        (
            got[0].attacker_connection_id,
            got[0].attacker_net_id,
            got[0].attacker_player_id,
            got[0].attacker_incarnation
        ),
        (-1, 0, 0, 0),
        "the old projectile owner net id does not match the replacement player"
    );
    assert!(f.session.teleport(1, [0.0, 1.0, 0.0], &mut f.server, f.now));
    let serial = f.give(1, item::GRENADE_HE);
    assert!(f.throw(1, serial, 0));
    f.tick_without_drain_at(2.0);
    assert!(f.throw(1, serial, 2));
    f.drain();
    let got = std::mem::take(&mut *throws.lock().unwrap());
    assert_eq!(got.len(), 1);
    assert_eq!(
        (got[0].net_id, got[0].player_id, got[0].player_incarnation),
        replacement
    );
    advance_until_one_more_boom(&mut f, &booms, 0);
    let got = std::mem::take(&mut *booms.lock().unwrap());
    assert_eq!(got.len(), 1);
    assert_eq!(
        (
            got[0].attacker_connection_id,
            got[0].attacker_net_id,
            got[0].attacker_player_id,
            got[0].attacker_incarnation
        ),
        (1, replacement.0, replacement.1, replacement.2)
    );
}

#[test]
#[ignore = "requires exact pinned PB1 assets and explicit strict fixture mode"]
fn two_players_keep_fifo_order_across_independent_routes_without_duplicates() {
    let mut f = Fixture::new(
        &[
            (1, role::CLASS_D, [-3.0, 1.0, 0.0]),
            (2, role::SCIENTIST, [3.0, 1.0, 0.0]),
        ],
        &[item::GRENADE_HE],
    );
    let (throws, booms) = subscribe(&mut f.server);
    let one = f.actor(1);
    let two = f.actor(2);
    let serial_one = f.give(1, item::GRENADE_HE);
    let serial_two = f.give(2, item::GRENADE_HE);
    assert!(f.throw(1, serial_one, 0));
    assert!(f.throw(2, serial_two, 0));
    f.tick_without_drain_at(2.0);
    // Queue both throws at the same native time in explicit call order.
    assert!(f.throw(1, serial_one, 2));
    assert!(f.throw(2, serial_two, 2));
    f.drain();
    let got = std::mem::take(&mut *throws.lock().unwrap());
    assert_eq!(got.len(), 2, "both actors have one ThrowableThrown");
    assert_eq!(
        (
            got[0].connection_id,
            got[0].net_id,
            got[0].player_id,
            got[0].player_incarnation
        ),
        (1, one.0, one.1, one.2)
    );
    assert_eq!(
        (
            got[1].connection_id,
            got[1].net_id,
            got[1].player_id,
            got[1].player_incarnation
        ),
        (2, two.0, two.1, two.2)
    );
    assert_ne!(got[0].projectile_net_id, got[1].projectile_net_id);
    assert!(
        booms.lock().unwrap().is_empty(),
        "explosions wait for their fuse"
    );
    advance_until_one_more_boom(&mut f, &booms, 1);
    for _ in 0..10 {
        if booms.lock().unwrap().len() >= 2 {
            break;
        }
        f.tick_without_drain_at(0.05);
    }
    let got = std::mem::take(&mut *booms.lock().unwrap());
    assert_eq!(got.len(), 2, "each projectile detonates exactly once");
    assert_eq!(
        (
            got[0].attacker_connection_id,
            got[0].attacker_net_id,
            got[0].attacker_player_id,
            got[0].attacker_incarnation
        ),
        (1, one.0, one.1, one.2)
    );
    assert_eq!(
        (
            got[1].attacker_connection_id,
            got[1].attacker_net_id,
            got[1].attacker_player_id,
            got[1].attacker_incarnation
        ),
        (2, two.0, two.1, two.2)
    );
    assert!(
        got.iter()
            .all(|boom| boom.position.iter().all(|value| value.is_finite()))
    );
    for _ in 0..10 {
        f.tick_without_drain_at(0.1);
    }
    assert!(throws.lock().unwrap().is_empty(), "no extra throw event");
    assert!(booms.lock().unwrap().is_empty(), "no duplicate explosion");
}
