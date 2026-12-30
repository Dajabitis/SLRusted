//! Exercise the SCP-018 activation/fuse and the SCP-2176 impact-triggered shatter.

use std::{path::Path, sync::Arc};

use mirror_proto::{
    Message, NetworkReader, NetworkWriter, function_hash, message_id, unbatch, unpack,
};
use sl_game::{
    grenades::{self, scp018},
    inventory::{Inventories, ItemData, item},
    player::{PlayerConfig, PlayerFactory},
    players::Players,
    roles::role,
    session::{Session, SessionConfig},
    spawnpoints::{HumanRoleData, RoleSpawnpoints},
    waypoints::{RelativePosition, Waypoints},
};
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::{ConnectionId, MirrorServer, ServerConfig, world::World};
use sl_physics::{Layers, PhysicsWorld, Shape, math::Affine};
use sl_proto::{Schema, Templates};

fn request(serial: u16, action: u8, pose: RelativePosition) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    w.write_u16(serial).write_u8(action);
    if matches!(action, 1 | 2) {
        w.write_bytes(&[0, 0, 0, 127]);
        pose.write(&mut w);
        for _ in 0..3 {
            w.write_f32(0.0);
        }
    }
    w.into_bytes()
}

fn is_predicted_bounce(call: &mirror_proto::RemoteCall) -> bool {
    call.function_hash == function_hash(scp018::RPC_PHYSICS)
        && NetworkReader::new(&call.payload)
            .read_bytes_and_size()
            .unwrap()
            .unwrap()
            .len()
            == 19
}

struct Rig {
    session: Session,
    world: World,
    server: MirrorServer,
    players: Players,
    templates: Templates,
    waypoints: Waypoints,
}

#[test]
fn extracted_throwable_fixture_is_usable_when_data_exists() {
    let root = std::env::var_os("SLRUSTED_TEST_DATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"));
    let paths = [
        "schema/schema.json",
        "world/identities.json",
        "world/mapgen.json",
        "world/roles.json",
        "world/items.json",
    ];
    if paths.iter().any(|path| !root.join(path).exists()) {
        eprintln!("skipped: extracted data missing");
        return;
    }
    assert!(
        Rig::new().is_some(),
        "SCP throwable fixture could not load extracted data; regenerate the world files"
    );
}

impl Rig {
    fn new() -> Option<Self> {
        Self::with_wall_distance(5.0)
    }

    fn with_wall_distance(wall_distance: f32) -> Option<Self> {
        let root = std::env::var_os("SLRUSTED_TEST_DATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"));
        let paths = [
            "schema/schema.json",
            "world/identities.json",
            "world/mapgen.json",
            "world/roles.json",
            "world/items.json",
        ]
        .map(|p| root.join(p));
        if paths.iter().any(|p| !p.exists()) {
            return None;
        }
        let items_json = std::fs::read_to_string(&paths[4]).ok()?;
        if !items_json.contains("\"throwable\"") {
            return None;
        }
        let schema = Arc::new(Schema::load(&paths[0]).ok()?);
        let templates = Templates::load(&schema, &paths[1]).ok()?;
        let facility = MapGenerator::new(&MapGenData::load(&paths[2]).ok()?)
            .ok()?
            .generate(12345);
        let roles: Vec<HumanRoleData> =
            serde_json::from_str(&std::fs::read_to_string(&paths[3]).ok()?).ok()?;
        let items = ItemData::parse(&items_json).ok()?;
        let mut rng = rand::thread_rng();
        let waypoints = Waypoints::from_net_ids(vec![(100, [0.0; 3])]);
        let mut session = Session::new(
            SessionConfig::default(),
            schema.clone(),
            RoleSpawnpoints::new(&roles, &facility, &mut rng),
            waypoints.clone(),
            None,
            20,
        );
        session.set_inventories(Inventories::new(items));
        assert!(session.set_grenade_templates(&templates) >= 2);
        let layers = Layers {
            names: vec!["Default".into(), "Grenade".into()],
            collision_matrix: vec![3, 3],
        };
        let floor = Affine([
            [100.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, -0.5],
            [0.0, 0.0, 100.0, 0.0],
        ]);
        // A five metre box keeps the superball within the waypoint range for its eighty second
        // fuse (the real facility contains it just as well).
        let walls = [
            Affine([
                [0.5, 0.0, 0.0, wall_distance],
                [0.0, 3.0, 0.0, 1.5],
                [0.0, 0.0, 10.0, 0.0],
            ]),
            Affine([
                [0.5, 0.0, 0.0, -wall_distance],
                [0.0, 3.0, 0.0, 1.5],
                [0.0, 0.0, 10.0, 0.0],
            ]),
            Affine([
                [10.0, 0.0, 0.0, 0.0],
                [0.0, 3.0, 0.0, 1.5],
                [0.0, 0.0, 0.5, wall_distance],
            ]),
            Affine([
                [10.0, 0.0, 0.0, 0.0],
                [0.0, 3.0, 0.0, 1.5],
                [0.0, 0.0, 0.5, -wall_distance],
            ]),
        ];
        let mut colliders = vec![(Shape::Box, floor, 0, false, 0, 0)];
        colliders.extend(walls.map(|wall| (Shape::Box, wall, 0, false, 0, 0)));
        session.set_physics(PhysicsWorld::new(layers, vec![], colliders), &World::new());
        let mut server = MirrorServer::new(ServerConfig::default());
        let mut world = World::new();
        let mut players = Players::new(
            PlayerFactory::new(schema, &templates, PlayerConfig::default(), 0).ok()?,
            "salt".into(),
        );
        players.spawn_host(&mut world, &mut server, 0.0).ok()?;
        server.on_connected(1, 0.0);
        world.on_ready(&mut server, 1, 0.0);
        players
            .on_add_player(&mut world, &mut server, 1, 0.0)
            .ok()??;
        session.on_player_added(1);
        session.set_role(
            1,
            role::CLASS_D,
            &players,
            &mut world,
            &mut server,
            0.0,
            &mut rng,
        );
        assert!(session.teleport(1, [0.0, 1.0, 0.0], &mut server, 0.0));
        Some(Self {
            session,
            world,
            server,
            players,
            templates,
            waypoints,
        })
    }

    fn give_and_select(&mut self, item: i32, now: f64) -> u16 {
        let inv = self.session.inventories_mut().unwrap();
        inv.give(
            1,
            item,
            1,
            &self.players,
            &mut self.world,
            &mut self.server,
            now,
        );
        let serial = inv
            .items(1)
            .into_iter()
            .find(|&(_, kind)| kind == item)
            .unwrap()
            .0;
        assert!(
            inv.select(1, &serial.to_le_bytes(), &self.players, &mut self.world)
                .is_some()
        );
        serial
    }

    fn throw(&mut self, serial: u16, action: u8, now: f64) {
        let pose = self.waypoints.relative([0.0, 1.6, 0.0]);
        assert!(self.session.on_throwable(
            1,
            &request(serial, action, pose),
            &self.players,
            &mut self.world,
            &mut self.server,
            now
        ));
    }

    fn update(&mut self, now: f64) {
        self.session
            .update(&self.players, &mut self.world, &mut self.server, &[], now);
    }

    fn projectile(&self, prefab: &str) -> Option<u32> {
        let asset = self
            .templates
            .prefabs
            .values()
            .find(|template| template.object == prefab)?
            .asset_id;
        self.world
            .objects()
            .find(|(_, object)| object.asset_id == asset)
            .map(|(id, _)| id)
    }

    fn sync_f64(&self, id: u32, name: &str) -> Option<f64> {
        let object = self.world.get(id)?;
        let template = self.templates.prefabs.get(&object.asset_id)?;
        let component = template
            .behaviours
            .iter()
            .position(|behaviour| behaviour.sync_var_index(name).is_some())?;
        let index = template.behaviours[component].sync_var_index(name)?;
        let bytes = object.components[component].state().sync_vars.get(index);
        NetworkReader::new(bytes).read_f64().ok()
    }

    fn rpcs(&mut self, now: f64) -> Vec<mirror_proto::RemoteCall> {
        self.rpcs_by_conn(now)
            .into_iter()
            .map(|(_, call)| call)
            .collect()
    }

    fn rpcs_by_conn(&mut self, now: f64) -> Vec<(ConnectionId, mirror_proto::RemoteCall)> {
        self.server.broadcast(now, |_| Vec::new());
        let mut calls = Vec::new();
        while let Some(tx) = self.server.poll_transmit() {
            for message in unbatch(&tx.data).unwrap().1 {
                if let Ok(Some(Message::Rpc(call))) = Message::decode(message) {
                    calls.push((tx.conn, call));
                }
            }
        }
        calls
    }

    fn add_player(&mut self, conn: ConnectionId, position: [f32; 3], now: f64) {
        self.server.on_connected(conn, now);
        self.world.on_ready(&mut self.server, conn, now);
        self.players
            .on_add_player(&mut self.world, &mut self.server, conn, now)
            .unwrap();
        self.session.on_player_added(conn);
        let mut rng = rand::thread_rng();
        self.session.set_role(
            conn,
            role::CLASS_D,
            &self.players,
            &mut self.world,
            &mut self.server,
            now,
            &mut rng,
        );
        assert!(self.session.teleport(conn, position, &mut self.server, now));
    }

    /// The initial `PickupPhysicsModuleSyncData` item, as decoded by a client on spawn.
    fn initial_motion(&self, id: u32) -> Option<(RelativePosition, [f32; 3])> {
        let object = self.world.get(id)?;
        let template = self.templates.prefabs.get(&object.asset_id)?;
        let component = template
            .behaviours
            .iter()
            .position(|behaviour| behaviour.sync_var_index("_syncTargetTime").is_some())?;
        let bytes: Vec<u8> = object.components[component]
            .state()
            .lists
            .first()?
            .items()
            .iter()
            .map(|item| item[0])
            .collect();
        let mut reader = NetworkReader::new(&bytes);
        let _sequence = reader.read_u8().ok()?;
        let relative = RelativePosition::read(&mut reader).ok()?;
        for _ in 0..4 {
            let _ = reader.read_i8().ok()?;
        }
        Some((relative, reader.read_vector3().ok()?))
    }

    fn explosion_types(&mut self, now: f64) -> Vec<u8> {
        self.server.broadcast(now, |_| Vec::new());
        let mut types = Vec::new();
        while let Some(tx) = self.server.poll_transmit() {
            for message in unbatch(&tx.data).unwrap().1 {
                let (id, payload) = unpack(message).unwrap();
                if id == message_id(grenades::EXPLOSION) {
                    types.push(NetworkReader::new(payload).read_u8().unwrap());
                }
            }
        }
        types
    }
}

#[test]
fn scp018_activates_on_a_hard_bounce_and_detonates_after_its_fuse() {
    let Some(mut rig) = Rig::new() else {
        return;
    };
    let serial = rig.give_and_select(item::SCP018, 0.1);
    rig.throw(serial, 0, 0.2);
    rig.throw(serial, 1, 1.0);
    let id = rig
        .projectile("Scp018Projectile")
        .expect("the superball was spawned");
    let launch_deadline = rig.sync_f64(id, "_syncTargetTime").unwrap();
    assert_eq!(launch_deadline, 81.0, "ServerThrow starts the fuse");

    let mut now = 1.0;
    let mut target = None;
    while now < 10.0 {
        now += 0.5;
        rig.update(now);
        if let Some(value) = rig.sync_f64(id, "_syncTargetTime")
            && value > launch_deadline
        {
            target = Some(value);
            break;
        }
    }
    let target = target.expect("the ball started its fuse after a hard bounce");
    assert!(target > now, "the fuse runs for eighty seconds: {target}");
    assert!(
        rig.world.get(id).is_some(),
        "an activated ball keeps bouncing"
    );

    rig.update(target + 0.05);
    assert!(rig.world.get(id).is_none(), "the fuse destroys the ball");
    assert!(
        rig.explosion_types(target + 0.1)
            .contains(&(item::GRENADE_HE as u8)),
        "`ExplosionUtils.ServerSpawnEffect` uses the HE item id"
    );
}

#[test]
fn scp018_sends_the_bounce_sound_and_the_predicted_physics_rpcs() {
    // The nearby walls produce future bounce RPCs on the activation frame itself.
    let Some(mut rig) = Rig::with_wall_distance(0.65) else {
        return;
    };
    let serial = rig.give_and_select(item::SCP018, 0.1);
    rig.throw(serial, 0, 0.2);
    rig.throw(serial, 1, 1.0);
    let id = rig
        .projectile("Scp018Projectile")
        .expect("the superball was spawned");

    let bounce_hash = function_hash(scp018::RPC_BOUNCE);
    let standard_hash = function_hash(scp018::RPC_PHYSICS);
    let mut heard_bounce = false;
    let mut predicted = false;
    let mut standard_after_custom = false;
    let mut bounce_sound_after_custom = false;
    for step in 1..=360 {
        let now = 1.0 + step as f64 * 0.25;
        rig.update(now);
        for call in rig.rpcs(now) {
            if call.net_id != id {
                continue;
            }
            match call.function_hash {
                hash if hash == bounce_hash => {
                    assert_eq!(call.payload.len(), 4, "RpcPlayBounce(float)");
                    if predicted {
                        bounce_sound_after_custom = true;
                    }
                    heard_bounce = true;
                }
                _ if is_predicted_bounce(&call) => {
                    let mut reader = NetworkReader::new(&call.payload);
                    assert_eq!(reader.read_u32().unwrap(), 20, "RpcSize = 19 + size prefix");
                    assert_eq!(reader.remaining(), 19);
                    predicted = true;
                }
                hash if hash == standard_hash && predicted => standard_after_custom = true,
                _ => {}
            }
        }
        if predicted && heard_bounce {
            break;
        }
    }
    assert!(
        heard_bounce,
        "the pre-activation collision plays a bounce sound"
    );
    assert!(
        predicted,
        "the custom module sends Scp018Physics bounce data"
    );
    assert!(
        !standard_after_custom,
        "PickupStandardPhysics RPCs stop once SetupModule replaces the module"
    );
    assert!(
        !bounce_sound_after_custom,
        "ProcessCollision sends RpcPlayBounce before the first custom physics packet"
    );
}

#[test]
fn scp018_predicted_points_are_bounces_not_gravity_steps() {
    let Some(mut rig) = Rig::new() else {
        return;
    };
    let serial = rig.give_and_select(item::SCP018, 0.1);
    rig.throw(serial, 0, 0.2);
    rig.throw(serial, 1, 1.0);
    let id = rig
        .projectile("Scp018Projectile")
        .expect("the superball was spawned");
    let bounce_hash = function_hash(scp018::RPC_BOUNCE);
    let mut activated = false;
    let mut sound_rpcs = 0;
    let mut point_rpcs = 0;
    for step in 1..=400 {
        let now = 1.0 + step as f64 * 0.05;
        rig.update(now);
        for call in rig.rpcs(now) {
            if call.net_id != id {
                continue;
            }
            if call.function_hash == bounce_hash {
                sound_rpcs += 1;
            } else if is_predicted_bounce(&call) {
                point_rpcs += 1;
                activated = true;
            }
        }
        if activated && now > 12.0 {
            break;
        }
    }
    assert!(
        activated,
        "the custom module must start sending predicted bounce points"
    );
    assert_eq!(
        sound_rpcs, 1,
        "only the activation collision sends RpcPlayBounce; the client plays later bounces locally"
    );
    assert!(
        point_rpcs < 40,
        "0.1 s gravity steps must not be sent as bounce points: {point_rpcs} RPCs"
    );
}

#[test]
fn scp018_sends_rest_spawn_and_extracted_throw_velocity_on_first_update() {
    let Some(mut rig) = Rig::new() else {
        return;
    };
    let serial = rig.give_and_select(item::SCP018, 0.1);
    rig.throw(serial, 0, 0.2);
    rig.throw(serial, 2, 1.0);
    let id = rig
        .projectile("Scp018Projectile")
        .expect("the superball was spawned");
    assert_eq!(rig.sync_f64(id, "_syncTargetTime"), Some(81.0));

    let (relative, velocity) = rig.initial_motion(id).expect("the spawn SyncList snapshot");
    assert!(!relative.out_of_range);
    assert_eq!(
        velocity, [0.0; 3],
        "native sequence zero precedes PropelBody"
    );
    assert!(
        !rig.rpcs(1.0)
            .iter()
            .any(|call| call.net_id == id && is_predicted_bounce(call)),
        "the custom module only appears after the activation bounce"
    );
    rig.update(1.0);
    let call = rig
        .rpcs(1.02)
        .into_iter()
        .find(|call| call.net_id == id && call.function_hash == function_hash(scp018::RPC_PHYSICS))
        .expect("the first active update uses the overriding RPC even before activation");
    assert!(!is_predicted_bounce(&call));
    let mut envelope = NetworkReader::new(&call.payload);
    let mut motion = NetworkReader::new(envelope.read_bytes_and_size().unwrap().unwrap());
    assert_eq!(motion.read_u8().unwrap(), 1);
    RelativePosition::read(&mut motion).unwrap();
    motion.read_bytes(4).unwrap();
    let velocity = motion.read_vector3().unwrap();
    assert_eq!(velocity, [0.0, 3.0, 15.0], "full throw after PropelBody");
}

#[test]
fn scp018_flyby_damages_a_player_in_the_predicted_path() {
    let Some(mut rig) = Rig::new() else {
        return;
    };
    // The ball leaves [0, 1.6, 0] at [0, 3, 15] and bounces off the z=5 wall near y=2.05.
    // Put the second player on the outgoing segment, after the handoff to prediction.
    rig.add_player(2, [0.0, 2.05, 3.8], 0.5);
    let before = rig.session.health(2).expect("the victim is alive").health;
    let serial = rig.give_and_select(item::SCP018, 0.1);
    rig.throw(serial, 0, 0.2);
    rig.throw(serial, 2, 1.0);

    // The fixture is a fresh spawn, so the vanilla spawn protection would swallow every hit;
    // friendly fire is enabled to exercise the SCP-018 detector path.
    rig.session.config.spawn_protect.enabled = false;
    rig.session.config.friendly_fire = true;

    let mut now = 1.0;
    let mut after = before;
    for _step in 1..=160 {
        now += 0.05;
        rig.update(now);
        after = rig.session.health(2).map_or(0.0, |hp| hp.health);
        if after < before {
            break;
        }
    }
    assert!(
        after < before,
        "the activated ball swept through the player"
    );
}

#[test]
fn scp018_custom_rpcs_reach_a_late_joining_client() {
    let Some(mut rig) = Rig::new() else {
        return;
    };
    let serial = rig.give_and_select(item::SCP018, 0.1);
    rig.throw(serial, 0, 0.2);
    rig.throw(serial, 1, 1.0);
    let id = rig
        .projectile("Scp018Projectile")
        .expect("the superball was spawned");
    let mut now = 1.0;
    let mut activated = false;
    for _step in 1..=160 {
        now += 0.05;
        rig.update(now);
        if rig
            .rpcs(now)
            .iter()
            .any(|call| call.net_id == id && is_predicted_bounce(call))
        {
            activated = true;
            break;
        }
    }
    assert!(activated, "the ball activated before the late join");

    rig.add_player(2, [8.0, 1.0, 0.0], now);
    let mut seen_by_late = false;
    for _step in 1..=40 {
        now += 0.05;
        rig.update(now);
        if rig
            .rpcs_by_conn(now)
            .iter()
            .any(|(conn, call)| *conn == 2 && call.net_id == id && is_predicted_bounce(call))
        {
            seen_by_late = true;
            break;
        }
    }
    assert!(
        seen_by_late,
        "new bounce points are sent to an observer that joined mid-flight"
    );
}

#[test]
fn scp018_despawn_stops_the_predicted_module_and_keeps_the_explosion() {
    let Some(mut rig) = Rig::new() else {
        return;
    };
    let serial = rig.give_and_select(item::SCP018, 0.1);
    rig.throw(serial, 0, 0.2);
    rig.throw(serial, 1, 1.0);
    let id = rig
        .projectile("Scp018Projectile")
        .expect("the superball was spawned");
    let launch_deadline = rig.sync_f64(id, "_syncTargetTime").unwrap();
    let mut now = 1.0;
    let mut target = None;
    while now < 10.0 {
        now += 0.5;
        rig.update(now);
        if let Some(value) = rig.sync_f64(id, "_syncTargetTime")
            && value > launch_deadline
        {
            target = Some(value);
            break;
        }
    }
    let target = target.expect("the first bounce reset the fuse");
    rig.update(target + 0.05);
    assert!(rig.world.get(id).is_none());

    // Drain the despawn frame first; the next frame must not carry stale physics RPCs.
    let _ = rig.rpcs(target + 0.05);
    rig.update(target + 0.15);
    let calls = rig.rpcs(target + 0.15);
    assert!(
        !calls.iter().any(|call| call.net_id == id),
        "no physics RPC is emitted after the despawn"
    );
}

/// Extracted colliders with a bare room of 60 x 60 m, and one with a wall close to its middle.
fn drop_rooms() -> Option<sl_physics::data::ColliderFile> {
    let path = std::env::var_os("SLRUSTED_TEST_DATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"))
        .join("world/colliders.json");
    if !path.exists() || Rig::new().is_none() {
        eprintln!("skipped: extracted data missing");
        return None;
    }
    let part = |center: [f32; 3], size: [f32; 3]| {
        serde_json::json!({
            "layer": 0, "matrix": [1,0,0,0, 0,1,0,0, 0,0,1,0], "identity": null,
            "path": "part", "shape": "box", "center": center, "size": size
        })
    };
    let floor = part([0.0, -0.5, 0.0], [60.0, 1.0, 60.0]);
    let wall = part([0.0, 5.0, 1.0626], [60.0, 10.0, 1.0]);
    let rooms: sl_physics::data::ColliderFile = serde_json::from_value(serde_json::json!({
        "layers": [], "collision_matrix": [], "meshes": [], "terrains": [],
        "prefabs": {"room:bare": [floor], "room:wall": [floor, wall]}
    }))
    .unwrap();
    let mut data = sl_physics::data::ColliderFile::load(&path).unwrap();
    data.prefabs.extend(rooms.prefabs);
    Some(data)
}

/// A player as high above the floor as on the original server drops an item, or throws it away
/// with T, at one second. Returns its network id.
fn drop_in_room(
    data: &sl_physics::data::ColliderFile,
    room: &str,
    item: i32,
    prefab: &str,
    weight: f32,
    throw: bool,
) -> (Rig, u32) {
    const PLAYER_HEIGHT: f32 = 0.96;
    const NOW: f64 = 1.0;
    let mut rig = Rig::new().unwrap();
    let mut builder = sl_physics::data::WorldBuilder::new(data);
    assert!(
        builder
            .add_prefab(room, [0.0; 3], [0.0, 0.0, 0.0, 1.0], 1, |_| 0)
            .unwrap()
    );
    rig.session
        .set_physics(builder.build_with_dynamics().unwrap(), &rig.world);
    let template = rig
        .templates
        .prefabs
        .values()
        .find(|template| template.object == prefab)
        .unwrap()
        .clone();
    rig.session
        .add_pickup_template(item, template, Some(weight));
    assert!(
        rig.session
            .teleport(1, [0.0, PLAYER_HEIGHT, 0.0], &mut rig.server, NOW)
    );
    // A role spawns with a random yaw: look straight ahead, along +z.
    const LEVEL: u16 = 32768;
    let mut look = NetworkWriter::new();
    sl_game::fpc::SyncData {
        movement_state: 0,
        position: None,
        rotation: Some((0, LEVEL)),
        custom: false,
    }
    .write(&mut look);
    assert!(rig.session.on_fpc_from_client(1, look.as_bytes()));
    let serial = rig.give_and_select(item, NOW);
    rig.update(NOW);
    rig.rpcs(NOW);
    let mut payload = NetworkWriter::new();
    payload.write_u16(serial).write_bool(throw);
    assert!(rig.session.on_drop(
        1,
        payload.as_bytes(),
        &rig.players,
        &mut rig.world,
        &mut rig.server,
        NOW,
    ));
    let id = rig.projectile(prefab).unwrap();
    (rig, id)
}

impl Rig {
    fn is_pickup(&self, id: u32) -> bool {
        self.session
            .pickup_views(&self.world)
            .iter()
            .any(|pickup| pickup.net_id == id)
    }
}

/// `Inventory.CmdDropItem` of SCP-018, against eight drops of each kind recorded on the original
/// 15.0 server: thrown away (T) it hits the floor at 9 m/s after 0.52 s and starts to bounce on
/// its own. Dropped by a standing player it reaches 3.92 m/s, below the 4 m/s it needs.
#[test]
fn a_dropped_scp018_activates_only_when_it_hits_hard_enough() {
    const FUSE: f64 = 80.0;
    let Some(data) = drop_rooms() else {
        return;
    };
    for throw in [false, true] {
        let (mut rig, id) = drop_in_room(
            &data,
            "room:bare",
            item::SCP018,
            "Scp018Projectile",
            0.5,
            throw,
        );
        let mut bounces = 0;
        for frame in 1..=240 {
            let now = 1.0 + f64::from(frame) / 60.0;
            rig.update(now);
            bounces += rig
                .rpcs(now)
                .iter()
                .filter(|call| call.net_id == id && is_predicted_bounce(call))
                .count();
        }
        assert!(rig.world.get(id).is_some(), "it keeps its network object");
        let target = rig.sync_f64(id, "_syncTargetTime").unwrap();
        if throw {
            assert!(!rig.is_pickup(id), "an active ball cannot be picked up");
            // On a bare floor it leaves at 5.3 m/s, so one bounce takes 1.1 s.
            assert!(bounces >= 2, "{bounces} predicted bounces");
            let activated = target - FUSE - 1.0;
            assert!((activated - 0.52).abs() < 0.04, "after {activated} s");
        } else {
            assert!(rig.is_pickup(id), "it stays an ordinary item");
            assert_eq!((bounces, target), (0, 0.0));
        }
    }
}

/// `Inventory.CmdDropItem` of SCP-2176, recorded the same way: thrown away (T) it shatters on the
/// floor after 0.52 s at 9 m/s. On a wall right in front, at 7.5 m/s, it only starts its fuse.
/// Dropped it stays an ordinary item.
#[test]
fn a_dropped_scp2176_shatters_or_activates_like_the_original() {
    const FUSE: f64 = 10.0;
    let Some(data) = drop_rooms() else {
        return;
    };
    let drop =
        |room, throw| drop_in_room(&data, room, item::SCP2176, "Scp2176Projectile", 0.5, throw);

    let (mut rig, id) = drop("room:bare", false);
    for frame in 1..=120 {
        rig.update(1.0 + f64::from(frame) / 60.0);
    }
    assert!(rig.is_pickup(id), "it stays an ordinary item");
    assert_eq!(rig.sync_f64(id, "_syncTargetTime"), Some(0.0));

    let (mut rig, id) = drop("room:bare", true);
    let mut shattered = None;
    for frame in 1..=60 {
        let now = 1.0 + f64::from(frame) / 60.0;
        rig.update(now);
        if rig.explosion_types(now).contains(&(item::SCP2176 as u8)) {
            assert_eq!(shattered.replace(now - 1.0), None, "it shatters once");
        }
    }
    let shattered = shattered.expect("it shatters on the floor");
    assert!((shattered - 0.52).abs() < 0.04, "after {shattered} s");
    assert!(rig.world.get(id).is_none() && !rig.is_pickup(id));

    let (mut rig, id) = drop("room:wall", true);
    let mut sounds = 0;
    for frame in 1..=540 {
        let now = 1.0 + f64::from(frame) / 60.0;
        rig.update(now);
        sounds += rig
            .rpcs(now)
            .iter()
            .filter(|call| call.function_hash == function_hash(grenades::scp2176::RPC_MAKE_SOUND))
            .count();
    }
    assert!(!rig.is_pickup(id), "an active one cannot be picked up");
    assert_eq!(sounds, 1);
    let activated = rig.sync_f64(id, "_syncTargetTime").unwrap() - FUSE - 1.0;
    assert!((activated - 0.06).abs() < 0.04, "after {activated} s");
    for frame in 541..=660 {
        rig.update(1.0 + f64::from(frame) / 60.0);
    }
    assert!(rig.world.get(id).is_none(), "its fuse ends");
}

/// `Scp244Item` only overrides how its pickup is created. `Inventory.ServerDropItem` then throws
/// it with T like any other item: from the camera, at
/// `6 * (InverseLerp(7, 0.1, 3.9) + 0.3)` = 4.5 m/s. Without T it falls at the feet.
#[test]
fn a_jar_thrown_away_flies_forward_and_a_dropped_one_falls_at_the_feet() {
    const WEIGHT: f32 = 3.9;
    let Some(data) = drop_rooms() else {
        return;
    };
    for throw in [false, true] {
        let (mut rig, id) = drop_in_room(
            &data,
            "room:bare",
            item::SCP244A,
            "SCP244APickup Variant",
            WEIGHT,
            throw,
        );
        let mut position = [0.0; 3];
        for frame in 1..=20 {
            rig.update(1.0 + f64::from(frame) / 60.0);
            position = rig.world.get(id).unwrap().position;
        }
        assert!(rig.is_pickup(id));
        if throw {
            // A third of a second in the air, less the interval of the position updates.
            assert!((1.0..1.6).contains(&position[2]), "at {position:?}");
        } else {
            assert!(position[2].abs() < 0.3, "at {position:?}");
        }
        assert!(position[0].abs() < 0.3, "at {position:?}");
    }
}

#[test]
fn scp2176_shatters_on_a_full_throw_and_destroys_itself() {
    let Some(mut rig) = Rig::new() else {
        return;
    };
    let serial = rig.give_and_select(item::SCP2176, 0.1);
    rig.throw(serial, 0, 0.2);
    rig.throw(serial, 2, 1.0);
    let id = rig
        .projectile("Scp2176Projectile")
        .expect("the Ghostlight was spawned");
    assert_eq!(rig.sync_f64(id, "_syncTargetTime"), Some(11.0));
    let object = rig.world.get(id).unwrap();
    let template = &rig.templates.prefabs[&object.asset_id];
    let (component, info) = template
        .behaviours
        .iter()
        .enumerate()
        .find_map(|(index, b)| b.sync_var_index("Info").map(|var| (index, var)))
        .unwrap();
    assert_eq!(
        object.components[component].state().sync_vars.get(info)[7] & 1,
        1
    );

    let mut now = 1.0;
    while rig.world.get(id).is_some() {
        now += 0.05;
        rig.update(now);
        assert!(
            now < 11.0,
            "the full throw shatters before the fuse expires"
        );
    }
    assert!(
        rig.explosion_types(now + 0.1)
            .contains(&(item::SCP2176 as u8)),
        "`EffectGrenade.ServerFuseEnd` spawns the item's effect"
    );
}

#[test]
fn pb2_scp018_inspect_never_primes_or_throws() {
    let Some(_) = std::env::var_os("SLRUSTED_TEST_DATA") else {
        eprintln!("skipped: set SLRUSTED_TEST_DATA for PB2");
        return;
    };
    let mut rig = Rig::new().expect("PB2 throwable fixtures");
    let serial = rig.give_and_select(item::SCP018, 0.1);
    for now in [0.2, 0.3] {
        rig.throw(serial, 4, now);
        assert!(rig.projectile("Scp018Projectile").is_none());
        let inv = rig.session.inventories_mut().unwrap();
        assert_eq!(inv.current(1), Some((serial, item::SCP018)));
        inv.select(1, &0u16.to_le_bytes(), &rig.players, &mut rig.world)
            .unwrap();
        inv.select(1, &serial.to_le_bytes(), &rig.players, &mut rig.world)
            .unwrap();
    }
    rig.throw(serial, 2, 1.3);
    assert!(rig.projectile("Scp018Projectile").is_none());
}

/// What a plugin finds with a ray straight down onto the middle of the room.
fn aim_down(rig: &Rig, at: [f32; 3]) -> sl_game::session::plugins::aim::Aim {
    let doors = sl_game::doors::Doors::new(Arc::new(
        Schema::load(&data_root().join("schema/schema.json")).unwrap(),
    ));
    rig.session
        .plugin_aim(
            [at[0], at[1] + 1.0, at[2]],
            [0.0, -2.0, 0.0],
            5.0,
            u32::MAX,
            &doors,
            &rig.world,
        )
        .expect("the floor at least")
}

fn data_root() -> std::path::PathBuf {
    std::env::var_os("SLRUSTED_TEST_DATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"))
}

#[test]
fn plugins_find_dropped_throwables_and_change_them() {
    use sl_game::session::plugins::{aim::AimKind, items::ThrowableChange};
    const REST: f64 = 3.0;
    let Some(data) = drop_rooms() else {
        return;
    };
    let lying = |item, prefab, weight| {
        let (mut rig, id) = drop_in_room(&data, "room:bare", item, prefab, weight, false);
        for frame in 1..=120 {
            rig.update(1.0 + f64::from(frame) / 60.0);
        }
        rig.rpcs(REST);
        let at = rig.world.get(id).unwrap().position;
        let aim = aim_down(&rig, at);
        assert_eq!((aim.kind, aim.net_id), (AimKind::Pickup, id));
        assert_eq!((aim.part, aim.name.as_str()), (item, prefab));
        assert!(aim.distance < 1.0 && aim.normal[1] > 0.5, "{aim:?}");
        (rig, id, at)
    };
    let change = |rig: &mut Rig, id, change| {
        rig.session.plugin_change_throwable(
            id,
            change,
            &rig.players,
            &mut rig.world,
            &mut rig.server,
            REST,
        )
    };

    // A fuse starts the ball, which then goes off when the plugin wants.
    let (mut rig, id, at) = lying(item::SCP018, "Scp018Projectile", 0.5);
    assert!(change(&mut rig, id, ThrowableChange::Fuse(2.0)));
    assert!(!rig.is_pickup(id), "an active ball cannot be picked up");
    rig.update(REST + 0.02);
    assert_eq!(rig.sync_f64(id, "_syncTargetTime"), Some(REST + 2.0));
    let missed = aim_down(&rig, [at[0] + 3.0, at[1], at[2]]);
    assert_eq!((missed.kind, missed.net_id), (AimKind::Map, 0));
    rig.update(REST + 2.05);
    assert!(rig.world.get(id).is_none(), "its fuse ends");

    let (mut rig, id, _) = lying(item::SCP2176, "Scp2176Projectile", 0.5);
    assert!(change(&mut rig, id, ThrowableChange::Shatter));
    rig.update(REST + 0.02);
    assert!(
        rig.explosion_types(REST + 0.02)
            .contains(&(item::SCP2176 as u8))
    );
    assert!(rig.world.get(id).is_none());
    assert!(
        !change(&mut rig, id, ThrowableChange::Shatter),
        "it is gone"
    );

    let (mut rig, id, _) = lying(item::SCP244A, "SCP244APickup Variant", 3.9);
    assert!(change(&mut rig, id, ThrowableChange::Shatter));
    assert!(!rig.is_pickup(id), "a broken jar cannot be picked up");
}
