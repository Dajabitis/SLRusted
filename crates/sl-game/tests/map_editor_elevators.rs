//! The map editor's elevator with the game's cabin and doors: it carries players and items between
//! two places, and tells clients where it is. Needs the extracted data.

mod scp_fixtures;

use std::sync::Arc;

use mirror_proto::{Message, NetworkWriter, unbatch};
use rand::{SeedableRng, rngs::StdRng};
use sl_game::doors::Doors;
use sl_game::elevators::{ElevatorData, Elevators};
use sl_game::fpc::SyncData;
use sl_game::inventory::{Inventories, ItemData, item};
use sl_game::motor::state;
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::role;
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::waypoints::{RelativePosition, Waypoints};
use sl_map_editor::{MapEditor, TransformPart};
use sl_net::world::World;
use sl_net::{MirrorServer, ServerConfig};
use sl_physics::Filter;
use sl_physics::data::{ColliderFile, WorldBuilder};

const RIDER: i32 = 1;
const WATCHER: i32 = 2;
const DT: f64 = 1.0 / 60.0;
const BOTTOM: [f32; 3] = [0.0, 5.0, 0.0];
const RISE: f32 = 10.0;

struct Game {
    session: Session,
    players: Players,
    doors: Doors,
    world: World,
    server: MirrorServer,
    now: f64,
    folder: std::path::PathBuf,
    /// What the rider's client keeps saying: where it stands, and in which frame.
    stands: Option<RelativePosition>,
    /// Who was told where which object is.
    poses: Vec<(i32, u32, [f32; 3])>,
}

impl Drop for Game {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn game() -> Option<Game> {
    let root = scp_fixtures::root();
    let files = [
        "schema/schema.json",
        "world/identities.json",
        "world/colliders.json",
        "world/elevators.json",
        "world/items.json",
        "world/roles.json",
    ]
    .map(|file| root.join(file));
    if files.iter().any(|file| !file.exists()) {
        scp_fixtures::missing("the extracted world data is required");
        return None;
    }
    let mut rng = StdRng::seed_from_u64(7);
    let schema = Arc::new(sl_proto::Schema::load(&files[0]).unwrap());
    let templates = sl_proto::Templates::load(&schema, &files[1]).unwrap();
    let colliders = Arc::new(ColliderFile::load(&files[2]).unwrap());
    let roles: Vec<HumanRoleData> =
        serde_json::from_reader(std::fs::File::open(&files[5]).unwrap()).unwrap();
    let mut session = Session::new(
        SessionConfig::default(),
        schema.clone(),
        RoleSpawnpoints::new(&roles, &sl_mapgen::Facility::default(), &mut rng),
        Waypoints::from_net_ids(vec![(1, [0.0; 3])]),
        None,
        20,
    );
    let items = sl_world::ItemDatabase::load(&files[4], &files[0]).unwrap();
    let text = std::fs::read_to_string(&files[4]).unwrap();
    session.set_inventories(Inventories::new(ItemData::parse(&text).unwrap()));
    let medkit = &items.available(0)[&item::MEDKIT];
    let asset = medkit.pickup.as_ref().and_then(|p| p.asset_id).unwrap();
    let template = templates.prefabs[&asset].clone();
    session.add_pickup_template(item::MEDKIT, template, Some(medkit.weight.kg()));
    session.set_admin_toy_templates(&templates, Some(0));
    session.set_elevators(Elevators::new(ElevatorData::load(&files[3]).unwrap()));
    let folder = std::env::temp_dir().join(format!("sl-map-elevators-{}", rand::random::<u64>()));
    session.set_map_editor(MapEditor::open(folder.clone()));
    let physics = WorldBuilder::new(&colliders).build_with_dynamics().unwrap();
    session.set_admin_toy_colliders(Some(colliders));
    let mut world = World::new();
    session.set_physics(physics, &world);
    let mut server = MirrorServer::new(ServerConfig::default());
    let factory = PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0);
    let mut players = Players::new(factory.unwrap(), "salt".into());
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    for conn in [RIDER, WATCHER] {
        server.on_connected(conn, 0.0);
        world.on_ready(&mut server, conn, 0.0);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap()
            .unwrap();
        session.on_player_added(conn);
    }
    session.set_role(
        RIDER,
        role::CLASS_D,
        &players,
        &mut world,
        &mut server,
        0.0,
        &mut rng,
    );
    Some(Game {
        session,
        players,
        doors: Doors::new(schema),
        world,
        server,
        now: 0.0,
        folder,
        stands: None,
        poses: Vec::new(),
    })
}

impl Game {
    fn run(&mut self, seconds: f64) {
        self.poses.clear();
        for _ in 0..(seconds / DT).ceil() as usize {
            self.now += DT;
            self.doors.update(&mut self.world, DT as f32);
            self.session.update_map_with_simulation(
                &mut self.world,
                &mut self.doors,
                self.now,
                DT as f32,
            );
            self.session.sync_door_physics(&self.world, &self.doors);
            if let Some(position) = self.stands {
                let mut packet = NetworkWriter::new();
                SyncData {
                    movement_state: state::WALKING,
                    position: Some(position),
                    rotation: None,
                    custom: false,
                }
                .write(&mut packet);
                assert!(self.session.on_fpc_from_client(RIDER, packet.as_bytes()));
            }
            self.session.update_with_doors(
                &self.players,
                &mut self.world,
                &mut self.server,
                &[],
                Some(&self.doors),
                self.now,
                self.now,
                DT,
            );
            let said = self.session.update_map_editor(
                &mut self.world,
                &mut self.server,
                &mut self.doors,
                self.now,
            );
            assert!(said.is_empty(), "{said:?}");
            self.server.broadcast(self.now, |_| vec![]);
            while let Some(sent) = self.server.poll_transmit() {
                for message in unbatch(&sent.data).unwrap().1 {
                    if let Ok(Some(Message::Spawn(spawn))) = Message::decode(message) {
                        self.poses.push((sent.conn, spawn.net_id, spawn.position));
                    }
                }
            }
        }
    }

    fn height(&self) -> f32 {
        self.session.editor_look(RIDER).unwrap().position[1]
    }

    fn told(&self, conn: i32, id: u32) -> usize {
        let poses = self.poses.iter();
        poses.filter(|(to, of, _)| (*to, *of) == (conn, id)).count()
    }

    fn press(&mut self, target: u32) -> bool {
        (0..16).any(|collider| {
            self.session.elevator_interact_with_collider(
                RIDER,
                target,
                Some(collider),
                Some(self.now),
                &mut self.world,
                &self.doors,
            )
        })
    }

    /// What is in front of someone in the middle of the cabin.
    fn ahead(&self, cabin: u32) -> Option<u32> {
        let physics = self.session.physics().unwrap();
        let solid = physics.layers().mask(&["Default", "Door", "Glass"]);
        let [x, y, z] = self.world.get(cabin).unwrap().position;
        physics
            .raycast([x, y + 1.2, z], [0.0, 0.0, 1.0], 3.0, Filter::solid(solid))
            .map(|hit| hit.group)
    }

    /// How wide the way through the open doors of the lower stop is, from head to foot.
    fn entrance(&self) -> f32 {
        const STEP: f32 = 0.02;
        let physics = self.session.physics().unwrap();
        let solid = Filter::solid(physics.layers().mask(&["Default", "Door", "Glass"]));
        let free = |x: f32| {
            [0.3, 1.2, 1.9].into_iter().all(|y| {
                let from = [x, BOTTOM[1] + y, 4.0];
                let hit = physics.raycast(from, [0.0, 0.0, -1.0], 3.0, solid);
                hit.is_none()
            })
        };
        let (mut widest, mut width) = (0.0f32, 0.0);
        for step in -50..=50 {
            width = if free(step as f32 * STEP) {
                width + STEP
            } else {
                0.0
            };
            widest = widest.max(width);
        }
        widest
    }

    fn open(&self, door: u32) -> bool {
        self.doors.target_states(&self.world, door)[0]
    }
}

/// As a client in the cabin says it: in the frame of the invisible waypoint, not the cabin's own.
fn in_toy_frame(game: &Game, position: [f32; 3]) -> RelativePosition {
    let mut own = game.session.waypoints.relative(position);
    let cabin = own.waypoint;
    let other = (1..255u8).find(|id| {
        let origin = RelativePosition {
            waypoint: *id,
            x: 0,
            y: 0,
            z: 0,
            out_of_range: false,
        };
        let [x, y, z] = game.session.waypoints.world(&origin);
        *id != cabin && (x, z) == (0.0, -0.2625) && y > BOTTOM[1]
    });
    own.waypoint = other.expect("the passengers' waypoint");
    let origin = game.session.waypoints.world(&RelativePosition {
        x: 0,
        y: 0,
        z: 0,
        ..own
    });
    let units = |axis: usize| ((position[axis] - origin[axis]) * 256.0) as i16;
    (own.x, own.y, own.z) = (units(0), units(1), units(2));
    own
}

#[test]
fn it_carries_its_passengers_and_their_things() {
    let Some(mut game) = game() else { return };
    let before: Vec<u32> = game.world.objects().map(|(id, _)| id).collect();
    let free = game.session.waypoints.claim_id();
    let surface = game.session.editor_point(BOTTOM);
    let editor = game.session.map_editor();
    let (map_id, _) = editor.create(Some(RIDER), "Elevator", &surface).unwrap();
    editor.modify(RIDER, &["traveltime", "2"]).unwrap();
    editor
        .modify(RIDER, &["topoffset", "0", "10", "0"])
        .unwrap();
    editor
        .transform(RIDER, TransformPart::Position, Some((BOTTOM, false)))
        .unwrap();
    game.run(0.1);

    let cabin = game
        .world
        .objects()
        .map(|(id, _)| id)
        .find(|id| game.session.elevator_handles(*id) && !game.doors.has_door(*id))
        .unwrap();
    let mut doors: Vec<u32> = game.doors.object_ids().collect();
    doors.sort_unstable();
    let [lower, upper, inner] = doors[..] else {
        panic!("{doors:?}")
    };
    assert!(game.open(lower) && game.open(inner) && !game.open(upper));

    game.run(3.0);
    let width = game.entrance();
    assert!(width > 0.85, "room to walk in: {width}");

    // A passenger and a medkit on the floor of the cabin.
    let inside = [0.5, BOTTOM[1] + 1.0, 0.0];
    assert!(
        game.session
            .teleport(RIDER, inside, &mut game.server, game.now)
    );
    let thing = game
        .session
        .plugin_spawn_pickup(
            item::MEDKIT,
            [-0.5, BOTTOM[1] + 0.5, 0.0],
            [0.0, 0.0, 0.0, 1.0],
            &mut game.world,
            &mut game.server,
            game.now,
        )
        .unwrap();
    game.run(2.0);
    let start = game.height();
    assert!(
        (start - inside[1]).abs() < 0.3,
        "stands on its floor: {start}"
    );
    let thing_at = |game: &Game| game.world.get(thing).unwrap().position[1];
    let thing_start = thing_at(&game);
    assert!((thing_start - BOTTOM[1]).abs() < 0.5, "{thing_start}");
    let look = game.session.editor_look(RIDER).unwrap().position;
    game.stands = Some(in_toy_frame(&game, look));

    assert!(game.press(cabin));
    assert!(!game.press(cabin), "it is on its way");
    game.run(1.5);
    assert!(!game.open(lower) && !game.open(inner) && !game.open(upper));
    assert!((game.height() - start).abs() < 0.1, "its doors close first");
    game.run(1.4);
    let middle = game.height() - start;
    assert_eq!(
        game.ahead(cabin),
        Some(inner),
        "nobody walks out on the way"
    );
    assert!((2.0..8.0).contains(&middle), "on its way: {middle}");
    assert!(game.told(WATCHER, cabin) > 30, "the others see it move");
    assert_eq!(
        game.told(RIDER, cabin),
        0,
        "nothing moves around a passenger"
    );
    game.run(2.5);
    assert!(game.open(upper) && game.open(inner) && !game.open(lower));
    assert_eq!(game.told(RIDER, cabin), 1, "told once it is there");
    assert_eq!(game.ahead(cabin), None, "the way out is free");
    let rise = game.height() - start;
    assert!((rise - RISE).abs() < 0.2, "carried {rise}");
    let rise = thing_at(&game) - thing_start;
    assert!((rise - RISE).abs() < 0.3, "the medkit was carried {rise}");

    // Nobody opens the door to the empty shaft.
    game.doors.set_open(&mut game.world, lower, true);
    game.run(0.1);
    assert!(!game.open(lower));

    // Its button calls it down.
    game.stands = None;
    let outside = [0.0, BOTTOM[1] + 1.0, 3.0];
    assert!(
        game.session
            .teleport(RIDER, outside, &mut game.server, game.now)
    );
    assert!(!game.press(inner), "the cabin's door is for passengers");
    assert!(game.press(lower));
    game.run(4.5);
    assert!(game.open(lower) && !game.open(upper));
    assert_eq!(game.world.get(cabin).unwrap().position, BOTTOM);

    let editor = game.session.map_editor();
    editor.delete(Some(RIDER), &map_id).unwrap();
    game.run(0.1);
    let left = game.world.objects().map(|(id, _)| id);
    let left: Vec<u32> = left.filter(|id| *id != thing).collect();
    assert_eq!(left, before);
    assert_eq!(game.doors.object_ids().count(), 0);
    assert_eq!(game.session.waypoints.claim_id(), free);
}
