//! Server envelopes for one scope-owned point light; no sockets or client rendering.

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
mod scp_fixtures;

use std::sync::{Arc, Mutex, mpsc};

use mirror_proto::{Message, NetworkReader, unbatch};
use sl_game::admin_toys::PluginPrimitive;
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::session::{Session, SessionConfig};
use sl_game::slforge_sdk::*;
use sl_game::spawnpoints::RoleSpawnpoints;
use sl_net::{ConnectionId, MirrorServer, ServerConfig, world::World};
use sl_physics::data::{ColliderFile, WorldBuilder};

const A: ConnectionId = 1;
const B: ConnectionId = 2;
const START: PointLightSpec = PointLightSpec {
    position: [1.0, 2.0, 3.0],
    color: [0.25, 0.5, 0.75, 1.0],
    intensity: 1.5,
    range: 6.0,
};
const MOVED: PointLightSpec = PointLightSpec {
    position: [4.0, 5.0, 6.0],
    color: [0.75, 0.25, 0.5, 1.0],
    intensity: 0.75,
    range: 8.0,
};

type Job = Box<dyn FnOnce(&mut Game<'_>) + Send + 'static>;
type Slot = Arc<Mutex<Option<Job>>>;

struct Probe<const PRIMARY: bool>(Slot);

impl<const PRIMARY: bool> Plugin for Probe<PRIMARY> {
    const ID: &'static str = if PRIMARY {
        "point-light-owner"
    } else {
        "point-light-other"
    };

    fn register(&self, cx: &mut Registration<'_>) -> Result {
        let slot = self.0.clone();
        cx.command(Self::ID, &[], "", move |command| {
            assert!(command.is_server_console);
            let work = slot.lock().unwrap().take().expect("queued test action");
            command.defer(move |game| {
                work(game);
                Ok(())
            })?;
            Ok("queued".into())
        })
    }
}

struct Fixture {
    session: Session,
    world: World,
    players: Players,
    server: MirrorServer,
    plugins: Plugins,
    slot: Slot,
    asset: u32,
    now: f64,
}

impl Fixture {
    fn new() -> Option<Self> {
        let root = scp_fixtures::root();
        let schema_path = root.join("schema/schema.json");
        let templates_path = root.join("world/identities.json");
        if !schema_path.is_file() || !templates_path.is_file() {
            scp_fixtures::missing("required extracted player and light prefabs");
            return None;
        }
        let schema = Arc::new(sl_proto::Schema::load(&schema_path).unwrap());
        let templates = sl_proto::Templates::load(&schema, &templates_path).unwrap();
        let asset = templates
            .prefabs
            .values()
            .find(|template| template.object == "LightSourceToy")
            .expect("LightSourceToy prefab")
            .asset_id;
        let world = World::new();
        let players = Players::new(
            PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap(),
            "private-point-light-fixture".into(),
        );
        let mut session = Session::new(
            SessionConfig::default(),
            schema,
            RoleSpawnpoints::new(
                &[],
                &sl_mapgen::Facility::default(),
                &mut rand::thread_rng(),
            ),
            Default::default(),
            None,
            20,
        );
        session.set_admin_toy_templates(&templates, Some(0));
        // A pickup prototype makes layer zero relevant to Rapier, but no item is spawned.
        let file: ColliderFile = serde_json::from_str(
            r#"{
            "layers":["Default"], "collision_matrix":[1], "meshes":[], "terrains":[],
            "prefabs":{"pickup:1":[{"layer":0,"path":"test","matrix":[1,0,0,0,0,1,0,0,0,0,1,0],
                 "shape":"box","center":[0,0,0],"size":[1,1,1]}]},
            "dynamics":{"gravity":[0,-9.81,0],"fixed_step":0.02,
              "pickups":{"1":{"mass":1,"linear_damping":0,"angular_damping":0,
                "gravity":true,"kinematic":false,"constraints":0}}}
        }"#,
        )
        .unwrap();
        session.set_physics(
            WorldBuilder::new(&file).build_with_dynamics().unwrap(),
            &world,
        );
        let mut f = Self {
            session,
            world,
            players,
            server: MirrorServer::new(ServerConfig::default()),
            plugins: Plugins::default(),
            slot: Slot::default(),
            asset,
            now: 0.0,
        };
        let slot = f.slot.clone();
        f.with_game(|plugins, game| {
            plugins.load(game, Probe::<true>(slot.clone())).unwrap();
            plugins.load(game, Probe::<false>(slot)).unwrap();
        });
        Some(f)
    }

    fn with_game<T>(&mut self, f: impl FnOnce(&mut Plugins, &mut Game<'_>) -> T) -> T {
        let mut game = Game::new(
            &mut self.session,
            &self.players,
            &mut self.world,
            &mut self.server,
            self.now,
        );
        f(&mut self.plugins, &mut game)
    }

    fn connect(&mut self, conn: ConnectionId) -> Player {
        self.server.on_connected(conn, self.now);
        let h = self
            .players
            .on_add_player(&mut self.world, &mut self.server, conn, self.now)
            .unwrap()
            .expect("new ready player");
        self.session.on_player_added(conn);
        self.with_game(|_, game| game.player(h.player_id).unwrap())
    }

    fn disconnect(&mut self, conn: ConnectionId) {
        self.session
            .on_disconnected(conn, self.players.get(conn).map(|p| p.net_id));
        self.players
            .on_disconnected(&mut self.world, &mut self.server, conn, self.now);
        self.server.on_disconnected(conn);
    }

    fn queue<const PRIMARY: bool>(&mut self, work: impl FnOnce(&mut Game<'_>) + Send + 'static) {
        assert!(self.slot.lock().unwrap().replace(Box::new(work)).is_none());
        let mut request = sl_plugin_api::PluginCommandAttempt {
            name: Probe::<PRIMARY>::ID.into(),
            sender_kind: sl_plugin_api::command_sender::SERVER_CONSOLE,
            ..Default::default()
        };
        self.server.plugin_events().dispatch(&mut request);
        assert!(request.handled);
        assert_eq!(request.response.as_deref(), Some("queued"));
    }

    fn call<const PRIMARY: bool, T: Send + 'static>(
        &mut self,
        f: impl FnOnce(&mut Game<'_>) -> T + Send + 'static,
    ) -> T {
        let (tx, rx) = mpsc::channel();
        self.queue::<PRIMARY>(move |game| assert!(tx.send(f(game)).is_ok()));
        assert_eq!(self.with_game(|plugins, game| plugins.drain(game)), Ok(1));
        rx.try_recv().expect("owner command did not run")
    }

    fn emitted(&mut self, ids: &[u32]) -> Vec<(ConnectionId, Message)> {
        self.now += 1.0; // Beyond the extracted light's 0.1s sync interval.
        let now = self.now;
        let world = &mut self.world;
        assert!(self.server.broadcast_packed(now, |conn, emit| {
            world.entity_states_packed(conn, now, emit)
        }));
        let mut envelopes = Vec::new();
        while let Some(t) = self.server.poll_transmit() {
            for bytes in unbatch(&t.data).unwrap().1 {
                if let Some(message) = Message::decode(bytes).unwrap()
                    && match &message {
                        Message::Spawn(s) => s.asset_id == self.asset || ids.contains(&s.net_id),
                        Message::EntityState { net_id, .. } | Message::ObjectDestroy { net_id } => {
                            ids.contains(net_id)
                        }
                        _ => false,
                    }
                {
                    envelopes.push((t.conn, message));
                }
            }
        }
        envelopes
    }

    fn no_body(&self, net: u32, position: [f32; 3]) {
        assert!(!self.session.admin_toy_handles(net));
        let physics = self.session.physics().unwrap();
        assert_eq!(self.session.physics_collider_count(), 0);
        assert_eq!(physics.dynamic_count(), 0);
        assert_eq!(physics.dynamics().unwrap().collider_count(), 0);
        let [x, y, z] = position;
        assert!(
            physics
                .raycast([x, y, z - 2.0], [0.0, 0.0, 1.0], 4.0, 1u32)
                .is_none()
        );
    }
}

fn component(payload: &[u8]) -> NetworkReader<'_> {
    let mut r = NetworkReader::new(payload);
    assert_eq!(r.read_var_u64().unwrap(), 1, "one LightSourceToy component");
    assert_eq!(
        usize::from(r.read_u8().unwrap()),
        r.remaining(),
        "component guard"
    );
    r
}

fn assert_spawn(
    messages: &[(ConnectionId, Message)],
    asset: u32,
    light: PrivatePointLight,
    spec: PointLightSpec,
) {
    let [(A, Message::Spawn(s))] = messages else {
        panic!("expected only A's light spawn: {messages:?}")
    };
    assert_eq!(s.asset_id, asset);
    assert_eq!(s.net_id, light.net_id());
    assert_eq!(s.scene_id, 0);
    assert!(!s.is_owner && !s.is_local_player);
    assert_eq!(s.position, spec.position);
    let mut r = component(s.payload.as_deref().unwrap());
    assert_eq!(r.read_vector3().unwrap(), spec.position);
    assert_eq!(r.read_quaternion().unwrap(), [0.0, 0.0, 0.0, 1.0]);
    assert_eq!(r.read_vector3().unwrap(), [1.0; 3]);
    assert_eq!(r.read_u8().unwrap(), 60, "movement smoothing");
    assert!(!r.read_bool().unwrap(), "dynamic");
    assert_eq!(r.read_f32().unwrap(), spec.intensity);
    assert_eq!(r.read_f32().unwrap(), spec.range);
    assert_eq!(r.read_quaternion().unwrap(), spec.color, "RGBA");
    assert_eq!(r.read_i32().unwrap(), 0, "Unity LightShadows.None");
    let _shadow_strength = r.read_f32().unwrap();
    assert_eq!(r.read_i32().unwrap(), 2, "Unity LightType.Point");
    let _shape = r.read_i32().unwrap();
    let _spot_angle = r.read_f32().unwrap();
    let _inner_angle = r.read_f32().unwrap();
    assert_eq!(r.read_u32().unwrap(), 0, "unparented AdminToyBase tail");
    assert_eq!(r.remaining(), 0);
}

#[test]
fn private_point_light_checks_owner_and_recipient_and_emits_only_to_its_viewer() {
    let Some(mut f) = Fixture::new() else {
        strict_fixture_missing!();
        return;
    };
    let a = f.connect(A);
    f.connect(B);
    assert!(f.emitted(&[]).is_empty());

    assert_eq!(
        f.with_game(|_, game| game.spawn_private_point_light(START, a)),
        Err(Error::Unavailable)
    );
    let light = f.call::<true, _>(move |game| {
        assert_eq!(
            game.spawn_private_point_light(
                PointLightSpec {
                    range: 101.0,
                    ..START
                },
                a
            ),
            Err(Error::Invalid)
        );
        game.spawn_private_point_light(START, a).unwrap()
    });
    let old = light.net_id();
    assert_spawn(&f.emitted(&[old]), f.asset, light, START);
    f.no_body(old, START.position);
    // Even a ready late join gets no copy of an existing private light.
    f.connect(3);
    assert!(f.emitted(&[old]).is_empty());

    f.call::<false, _>(move |game| {
        assert_eq!(light.update(game, MOVED), Err(Error::Rejected));
        assert_eq!(light.destroy(game), Err(Error::Rejected));
        let primitive = PluginPrimitive {
            shape: 3,
            position: MOVED.position,
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
            color: MOVED.color,
            flags: 2,
        };
        // Neither the old primitive facade nor the typed light facade grants
        // another owner authority over a private light by its numeric id.
        assert_eq!(
            game.update_private_primitive(old, primitive, a),
            Err(Error::Rejected)
        );
        assert_eq!(game.destroy_private_primitive(old, a), Err(Error::Rejected));
        let genuine = game.spawn_private_primitive(primitive, a).unwrap();
        assert_eq!(game.destroy_private_primitive(genuine, a), Ok(()));
    });
    f.call::<true, _>(move |game| {
        assert_eq!(
            light.update(
                game,
                PointLightSpec {
                    intensity: f32::NAN,
                    ..MOVED
                }
            ),
            Err(Error::Invalid)
        );
    });
    assert!(f.emitted(&[old]).is_empty());
    assert_eq!(f.world.get(old).unwrap().position, START.position);

    assert_eq!(
        f.call::<true, _>(move |game| light.update(game, MOVED)),
        Ok(())
    );
    let states = f.emitted(&[old]);
    let [(A, Message::EntityState { net_id, payload })] = states.as_slice() else {
        panic!("expected only A's light delta: {states:?}");
    };
    assert_eq!(*net_id, old);
    let mut r = component(payload);
    assert_eq!(r.read_u64().unwrap(), 0, "no dirty SyncObjects");
    // Weaver repeats the global mask per declaring class; only these four vars changed.
    let mask = 1 | (1 << 5) | (1 << 6) | (1 << 7);
    assert_eq!(r.read_u64().unwrap(), mask);
    assert_eq!(r.read_vector3().unwrap(), MOVED.position);
    assert_eq!(r.read_u64().unwrap(), mask);
    assert_eq!(r.read_f32().unwrap(), MOVED.intensity);
    assert_eq!(r.read_f32().unwrap(), MOVED.range);
    assert_eq!(r.read_quaternion().unwrap(), MOVED.color);
    assert_eq!(r.remaining(), 0);
    f.no_body(old, MOVED.position);

    // Reuse the transport slot while an old owner action is queued.
    f.queue::<true>(move |game| {
        assert_eq!(light.update(game, START), Err(Error::Stale));
        assert_eq!(game.spawn_private_point_light(START, a), Err(Error::Stale));
    });
    f.disconnect(A);
    let a2 = f.connect(A);
    assert_ne!(a2, a);
    assert!(f.world.get(old).is_none());
    assert_eq!(f.with_game(|plugins, game| plugins.drain(game)), Ok(1));
    assert!(
        f.emitted(&[old]).is_empty(),
        "old light reached replacement A"
    );

    // Fresh authority works, explicit close emits one destroy, then unload
    // removes exactly the new owned light and preserves another plugin's.
    let fresh = f.call::<true, _>(move |game| game.spawn_private_point_light(START, a2).unwrap());
    assert_ne!(fresh.net_id(), old);
    assert_spawn(&f.emitted(&[old, fresh.net_id()]), f.asset, fresh, START);
    f.call::<true, _>(move |game| {
        assert_eq!(fresh.destroy(game), Ok(()));
        assert_eq!(fresh.destroy(game), Err(Error::Stale));
    });
    assert_eq!(
        f.emitted(&[old, fresh.net_id()]),
        [(
            A,
            Message::ObjectDestroy {
                net_id: fresh.net_id()
            }
        )]
    );

    let own = f.call::<true, _>(move |game| game.spawn_private_point_light(START, a2).unwrap());
    assert_spawn(&f.emitted(&[own.net_id()]), f.asset, own, START);
    let other = f.call::<false, _>(move |game| game.spawn_private_point_light(MOVED, a2).unwrap());
    assert_spawn(
        &f.emitted(&[own.net_id(), other.net_id()]),
        f.asset,
        other,
        MOVED,
    );
    f.queue::<true>(|_| panic!("retired owner callback ran"));
    f.with_game(|plugins, game| {
        plugins.unload::<Probe<true>>(game).unwrap();
        assert_eq!(plugins.drain(game), Ok(0));
        assert_eq!(own.update(game, MOVED), Err(Error::Stale));
    });
    assert_eq!(
        f.emitted(&[own.net_id(), other.net_id()]),
        [(
            A,
            Message::ObjectDestroy {
                net_id: own.net_id()
            }
        )]
    );
    assert_eq!(f.world.private_visual_recipient(other.net_id()), Some(A));
    f.no_body(other.net_id(), MOVED.position);
    f.with_game(|plugins, game| plugins.shutdown(game));
    assert_eq!(
        f.emitted(&[own.net_id(), other.net_id()]),
        [(
            A,
            Message::ObjectDestroy {
                net_id: other.net_id()
            }
        )]
    );
    println!("SLFORGE_RUST_PRIVATE_POINT_LIGHT_VERIFIED=1");
}
