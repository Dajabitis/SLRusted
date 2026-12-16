//! PB1's authored Surface wire box, driven by the normal in-memory Session update. No sockets.

use std::{path::PathBuf, sync::Arc};

use mirror_proto::{Message, NetworkWriter, function_hash, unbatch};
use sl_game::damage::{Attacker, DamageHandler, Kind, translation};
use sl_game::firearms::write_autosync;
use sl_game::inventory::{Inventories, ItemData, item};
use sl_game::jailbird::msg;
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::role;
use sl_game::scp096::Scp096Params;
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::subroutines::SubroutineMessage;
use sl_game::waypoints::Waypoints;
use sl_mapgen::Facility;
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer, ServerConfig};
use sl_physics::data::{ColliderFile, ShapeData, WorldBuilder};

const HUMAN: ConnectionId = 1;
const SHY: ConnectionId = 2;
const BARBED_WIRE: &str = "BarbedWire";
const WIRE_SCRIPT: &str = "CustomPlayerEffects.BarbedWire";
const SURFACE: &str = "room:surface-wire-test";
const WIRE_PATH: &str =
    "SurfaceZone_ArtPass/SZ_Offset/SZ_EXTERIOR/SZ_Exterior_Colliders/Barbed Wire";
const DECOY_PATH: &str = "Unrelated/Barbed Wire";
const DT: f64 = 1.0 / 120.0;

struct Fixture {
    session: Session,
    players: Players,
    world: World,
    server: MirrorServer,
    params: Scp096Params,
    wire: [f32; 3],
    decoy: [f32; 3],
    now: f64,
}

impl Fixture {
    fn new() -> Self {
        let root = std::env::var_os("SLRUSTED_TEST_DATA")
            .map(PathBuf::from)
            .expect("set SLRUSTED_TEST_DATA to the extracted PB1 datapack");
        let schema = Arc::new(sl_proto::Schema::load(&root.join("schema/schema.json")).unwrap());
        assert_eq!(schema.game_version.as_deref(), Some("15.0.0"));
        let templates =
            sl_proto::Templates::load(&schema, &root.join("world/identities.json")).unwrap();
        let roles: Vec<HumanRoleData> =
            serde_json::from_slice(&std::fs::read(root.join("world/roles.json")).unwrap()).unwrap();
        let params = Scp096Params::from_roles(&roles).expect("PB1 SCP-096 roles extract");
        // Preserve the actual PB1 collider's transform, box, layer and authored identity. Other
        // map solids are deliberately absent to isolate trigger contact from grounding.
        let mut colliders = ColliderFile::load(&root.join("world/colliders.json")).unwrap();
        let mut wires = colliders
            .prefabs
            .values()
            .flatten()
            .filter(|c| c.path == WIRE_PATH);
        let wire = wires.next().expect("PB1 Surface wire collider").clone();
        assert!(
            wires.next().is_none(),
            "expected the one authored Surface box"
        );
        assert!(wire.trigger && matches!(wire.shape, ShapeData::Box { .. }));
        assert_eq!(wire.identity.as_deref(), Some(WIRE_PATH));
        let mut decoy = wire.clone();
        decoy.path = DECOY_PATH.to_owned();
        decoy.identity = None;
        decoy.identity_source = None;
        decoy.matrix[3] += 40.0;
        colliders.prefabs.clear();
        colliders
            .prefabs
            .insert(SURFACE.to_owned(), vec![wire, decoy]);
        let mut builder = WorldBuilder::new(&colliders);
        assert!(
            builder
                .add_prefab(SURFACE, [0.0; 3], [0.0, 0.0, 0.0, 1.0], 1, |_| 0)
                .unwrap()
        );
        let physics = builder.build();
        let center = |path| {
            physics
                .instances()
                .iter()
                .find(|c| c.path == path)
                .unwrap()
                .transform
                .point([0.0; 3])
        };
        let wire = center(WIRE_PATH);
        let decoy = center(DECOY_PATH);

        let factory =
            PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap();
        assert_eq!(factory.tick_interval(WIRE_SCRIPT), Some(1.0));
        let item_data =
            ItemData::parse(&std::fs::read_to_string(root.join("world/items.json")).unwrap())
                .unwrap();
        let mut fixture = Self {
            session: Session::new(
                SessionConfig::default(),
                schema,
                RoleSpawnpoints::new(&roles, &Facility::default(), &mut rand::thread_rng()),
                Waypoints::default(),
                None,
                20,
            ),
            players: Players::new(factory, "barbed-wire".into()),
            world: World::new(),
            server: MirrorServer::new(ServerConfig::default()),
            params,
            wire,
            decoy,
            now: 0.0,
        };
        fixture.session.set_physics(physics, &fixture.world);
        fixture.session.set_scp096(fixture.params.clone());
        fixture.session.set_inventories(Inventories::new(item_data));
        fixture
            .players
            .spawn_host(&mut fixture.world, &mut fixture.server, 0.0)
            .unwrap();
        for conn in [HUMAN, SHY] {
            fixture.server.on_connected(conn, 0.0);
            fixture.server.set_ready(conn);
            fixture
                .players
                .on_add_player(&mut fixture.world, &mut fixture.server, conn, 0.0)
                .unwrap()
                .unwrap();
            fixture.session.on_player_added(conn);
            fixture.set_role(conn, role::CLASS_D);
            fixture.place(conn, fixture.decoy);
        }
        fixture
    }

    fn set_role(&mut self, conn: ConnectionId, role: i8) {
        self.session.set_role(
            conn,
            role,
            &self.players,
            &mut self.world,
            &mut self.server,
            self.now,
            &mut rand::thread_rng(),
        );
        self.session
            .set_gravity(conn, [0.0; 3], &self.players, &mut self.server, self.now);
    }

    fn place(&mut self, conn: ConnectionId, position: [f32; 3]) {
        assert!(
            self.session
                .teleport(conn, position, &mut self.server, self.now)
        );
    }

    fn step(&mut self, count: usize) {
        self.step_with_dt(count, DT);
    }

    fn step_with_dt(&mut self, count: usize, dt: f64) {
        for _ in 0..count {
            self.now += dt;
            self.session.update_with_simulation(
                &self.players,
                &mut self.world,
                &mut self.server,
                &[],
                self.now,
                self.now,
                dt,
            );
        }
    }

    fn intensity(&self, conn: ConnectionId) -> u8 {
        self.session.effect_intensity(conn, BARBED_WIRE)
    }

    fn health(&self, conn: ConnectionId) -> f32 {
        self.session.health(conn).unwrap().health
    }

    fn pulses(&mut self, conn: ConnectionId) -> usize {
        let net_id = self.players.get(conn).unwrap().net_id;
        let effect = u8::try_from(self.players.factory.effect_index(WIRE_SCRIPT).unwrap()).unwrap();
        let function = function_hash(
            "System.Void PlayerEffectsController::TargetRpcReceivePulse(Mirror.NetworkConnection,System.Byte)",
        );
        self.server.broadcast(self.now, |_| vec![]);
        let mut count = 0;
        while let Some(transmit) = self.server.poll_transmit() {
            if transmit.conn != conn {
                continue;
            }
            for bytes in unbatch(&transmit.data).unwrap().1 {
                if let Ok(Some(Message::Rpc(call))) = Message::decode(bytes)
                    && call.net_id == net_id
                    && call.function_hash == function
                    && call.payload.as_slice() == [effect]
                {
                    assert_eq!(transmit.channel, sl_net::server::RELIABLE);
                    count += 1;
                }
            }
        }
        count
    }

    fn jailbird(&mut self, serial: u16, header: u8) {
        let mut payload = NetworkWriter::new();
        write_autosync(&mut payload, serial, item::JAILBIRD, &[header]);
        assert!(
            self.session
                .on_autosync(HUMAN, payload.as_bytes(), self.now)
        );
    }

    fn shy(&mut self, index: u8) {
        let cmd = SubroutineMessage {
            index,
            target: self.players.get(SHY).unwrap().player_id,
            role: role::SCP_096,
            payload: Vec::new(),
        };
        let mut payload = NetworkWriter::new();
        cmd.write(&mut payload);
        self.session
            .on_subroutine(
                SHY,
                payload.as_bytes(),
                &self.players,
                &mut self.world,
                &mut self.server,
                self.now,
            )
            .unwrap();
    }
}

#[test]
#[ignore = "requires extracted PB1 datapack via SLRUSTED_TEST_DATA"]
fn authored_barbed_wire_refreshes_timed_contact_and_pulses_only_in_the_real_box() {
    let mut f = Fixture::new();
    let max = f.session.health(HUMAN).unwrap().max_health;
    let initial = f.health(HUMAN);
    f.step(130);
    assert_eq!(
        (f.intensity(HUMAN), f.health(HUMAN), f.pulses(HUMAN)),
        (0, initial, 0)
    );

    f.place(HUMAN, f.wire);
    f.step(1);
    assert_eq!(f.intensity(HUMAN), 1);
    f.step(118);
    assert_eq!((f.health(HUMAN), f.pulses(HUMAN)), (initial, 0));
    f.step(5);
    let after_one_tick = initial - max / 10.0;
    assert_eq!((f.health(HUMAN), f.pulses(HUMAN)), (after_one_tick, 1));
    assert_eq!(f.intensity(SHY), 0);

    f.place(HUMAN, f.decoy);
    f.step(2);
    assert_eq!(
        f.intensity(HUMAN),
        1,
        "retain the short duration after exit"
    );
    f.step(8);
    assert_eq!(f.intensity(HUMAN), 0);
    f.step(125);
    assert_eq!((f.health(HUMAN), f.pulses(HUMAN)), (after_one_tick, 0));

    // Re-enter as the same life; a new one-second clock, not the previous contact's timer.
    f.place(HUMAN, f.wire);
    f.step(119);
    assert_eq!(
        (f.intensity(HUMAN), f.health(HUMAN), f.pulses(HUMAN)),
        (1, after_one_tick, 0)
    );
    println!("PB1_BARBED_WIRE_CONTACT_VERIFIED=1");
}

#[test]
#[ignore = "requires extracted PB1 datapack via SLRUSTED_TEST_DATA"]
fn authored_barbed_wire_respects_both_stock_charge_exemptions() {
    let mut f = Fixture::new();
    let serial = f
        .session
        .inventories_mut()
        .unwrap()
        .give(
            HUMAN,
            item::JAILBIRD,
            1,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .unwrap();
    assert_eq!(
        f.session.on_select_item(
            HUMAN,
            &serial.to_le_bytes(),
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        ),
        Some((serial, item::JAILBIRD))
    );
    // Merely holding the item does not exempt the player.
    f.place(HUMAN, f.wire);
    f.step(1);
    assert_eq!(f.intensity(HUMAN), 1);
    f.place(HUMAN, f.decoy);
    f.jailbird(serial, msg::CHARGE_LOAD_TRIGGERED);
    f.step(276);
    f.jailbird(serial, msg::CHARGE_STARTED);
    assert!(
        f.session
            .inventories()
            .unwrap()
            .jailbirds
            .movement_override(serial)
    );
    f.place(HUMAN, f.wire);
    f.step(1);
    assert_eq!(f.intensity(HUMAN), 0);
    f.place(HUMAN, f.decoy);

    f.set_role(SHY, role::SCP_096);
    f.place(SHY, f.wire);
    f.step(1);
    assert_eq!(f.intensity(SHY), 1, "docile SCP-096 is not exempt");
    f.place(SHY, f.decoy);
    let aggressor = f.players.get(HUMAN).unwrap();
    f.session.deal_damage(
        SHY,
        DamageHandler {
            attacker: Some(Attacker {
                net_id: aggressor.net_id,
                player_id: aggressor.player_id,
                nickname: "Fixture human".to_owned(),
                role: role::CLASS_D,
                unit_name_id: 0,
            }),
            damage: 10.0,
            kind: Kind::Universal {
                translation: translation::UNKNOWN,
                cassie: None,
            },
        },
        Some(HUMAN),
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
    );
    f.shy(f.params.rage_cycle);
    assert_eq!(f.session.scp096_state(SHY), Some(("Distressed", "None")));
    // The existing rage update is gated by this session's 20 Hz position dispatch, and
    // receives the most recent frame's delta. Advance it at that cadence for setup only;
    // contact assertions still use the 120 Hz simulation frames.
    f.step_with_dt(120, 0.06);
    assert_eq!(f.session.scp096_state(SHY), Some(("Enraged", "None")));
    f.shy(f.params.charge);
    assert_eq!(f.session.scp096_state(SHY), Some(("Enraged", "Charging")));
    f.place(SHY, f.wire);
    f.step(1);
    assert_eq!(f.intensity(SHY), 0);
    println!("PB1_BARBED_WIRE_EXEMPTIONS_VERIFIED=1");
}
