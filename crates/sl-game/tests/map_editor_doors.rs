//! Doors of the map editor through `Session`, with the real door prefabs: they block, open,
//! ask for permissions, move and disappear. Needs the extracted data.

mod scp_fixtures;

use std::sync::Arc;

use mirror_proto::{NetworkWriter, message_id, unbatch, unpack};
use sl_game::doors::{Doors, Interaction, Interactor};
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::RoleSpawnpoints;
use sl_game::waypoints::Waypoints;
use sl_map_editor::MapEditor;
use sl_net::world::{NetObject, World};
use sl_net::{MirrorServer, ServerConfig};
use sl_physics::data::ColliderFile;
use sl_physics::{Filter, Layers, PhysicsWorld};

/// Edits from the console select nothing, so the tests edit as this player.
const ME: i32 = 1;
const DT: f32 = 1.0 / 60.0;

struct Game {
    session: Session,
    doors: Doors,
    world: World,
    server: MirrorServer,
    solid: u32,
    now: f64,
    folder: std::path::PathBuf,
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
    ]
    .map(|f| root.join(f));
    if files.iter().any(|f| !f.exists()) {
        scp_fixtures::missing("extracted schema, identities and colliders are required");
        return None;
    }
    let colliders = Arc::new(ColliderFile::load(&files[2]).unwrap());
    if !colliders.prefabs.keys().any(|key| key.starts_with("door:")) {
        scp_fixtures::missing("a colliders.json with door prefabs is required");
        return None;
    }
    let schema = Arc::new(sl_proto::Schema::load(&files[0]).unwrap());
    let templates = sl_proto::Templates::load(&schema, &files[1]).unwrap();
    let mut session = Session::new(
        SessionConfig::default(),
        schema.clone(),
        RoleSpawnpoints::new(
            &[],
            &sl_mapgen::Facility::default(),
            &mut rand::thread_rng(),
        ),
        Waypoints::from_net_ids(vec![(1, [0.0; 3])]),
        None,
        20,
    );
    session.set_admin_toy_templates(&templates, Some(0));
    let folder = std::env::temp_dir().join(format!("sl-map-doors-{}", rand::random::<u64>()));
    session.set_map_editor(MapEditor::open(folder.clone()));
    let layers = Layers {
        names: colliders.layers.clone(),
        collision_matrix: colliders.collision_matrix.clone(),
    };
    let solid = layers.mask(&["Default", "Door", "Glass"]);
    session.set_admin_toy_colliders(Some(colliders));
    let mut world = World::new();
    session.set_physics(PhysicsWorld::new(layers, Vec::new(), Vec::new()), &world);
    let mut server = MirrorServer::new(ServerConfig::default());
    server.on_connected(ME, 0.0);
    world.add_player(&mut server, ME, NetObject::new(0, 1, vec![]), 0.0);
    Some(Game {
        session,
        doors: Doors::new(schema),
        world,
        server,
        solid,
        now: 0.0,
        folder,
    })
}

impl Game {
    /// Server ticks. Returns the ids of the messages the player got.
    fn run(&mut self, seconds: f32) -> Vec<u16> {
        let mut out = Vec::new();
        for _ in 0..(seconds / DT).ceil() as usize {
            self.now += f64::from(DT);
            self.doors.update(&mut self.world, DT);
            let said = self.session.update_map_editor(
                &mut self.world,
                &mut self.server,
                &mut self.doors,
                self.now,
            );
            assert!(said.is_empty(), "{said:?}");
            self.session.sync_door_physics(&self.world, &self.doors);
            self.server.broadcast(self.now, |_| vec![]);
            while let Some(t) = self.server.poll_transmit() {
                for message in unbatch(&t.data).unwrap().1 {
                    out.push(unpack(message).unwrap().0);
                }
            }
        }
        out
    }

    /// A door of a type at a place, selected. Returns its map id and net id.
    fn door(&mut self, kind: &str, at: [f32; 3]) -> (String, u32) {
        let surface = self.session.editor_point(at);
        let editor = self.session.map_editor();
        let (id, _) = editor.create(Some(ME), "Door", &surface).unwrap();
        editor.modify(ME, &["doortype", kind]).unwrap();
        self.run(2.0 * DT);
        (id, self.net_id())
    }

    /// The newest door.
    fn net_id(&self) -> u32 {
        self.doors.object_ids().max().unwrap()
    }

    /// What a level ray along the door's forward axis meets at some height.
    fn blocked(&self, [x, y, z]: [f32; 3], height: f32) -> Option<u32> {
        self.session
            .physics()
            .unwrap()
            .raycast(
                [x + 0.3, y + height, z - 4.0],
                [0.0, 0.0, 1.0],
                8.0,
                Filter::solid(self.solid),
            )
            .map(|hit| hit.group)
    }

    /// Uses the door's buttons one after the other until one reacts.
    fn interact(&mut self, net_id: u32, position: [f32; 3], permissions: u16) -> Interaction {
        for collider in 0..8u8 {
            let mut payload = NetworkWriter::default();
            payload.write_u32(net_id);
            payload.write_u8(collider);
            let player = Interactor {
                position,
                alive: true,
                permissions,
                bypass: false,
            };
            let done = self.doors.interact(
                &mut self.world,
                &mut self.server,
                payload.as_bytes(),
                player,
                self.now,
            );
            if done != Interaction::Ignored {
                return done;
            }
        }
        Interaction::Ignored
    }
}

#[test]
fn every_door_type_blocks_opens_and_disappears() {
    let Some(mut game) = game() else { return };
    let kinds = [
        "Lcz",
        "Hcz",
        "Ez",
        "Bulkdoor",
        "Gate",
        "SzExteriorDouble",
        "SzExteriorSingle",
        "SzInteriorSingle",
        "GarageWhite",
        "GarageWhiteTall",
        "GarageYellow",
        "Prison",
    ];
    for (i, kind) in kinds.into_iter().enumerate() {
        for permissions in ["None", "Checkpoints"] {
            let at = [i as f32 * 30.0, 5.0, 0.0];
            let (id, _) = game.door(kind, at);
            game.session
                .map_editor()
                .modify(ME, &["requiredperm", permissions])
                .unwrap();
            game.run(0.1);
            let net_id = game.net_id();
            assert_eq!(game.doors.object_ids().count(), 1, "{kind}");
            assert_eq!(game.blocked(at, 1.2), Some(net_id), "{kind} is closed");
            game.doors.set_open(&mut game.world, net_id, true);
            game.run(7.0); // The bulk door closes in 6.17 s.
            assert_ne!(game.blocked(at, 1.2), Some(net_id), "{kind} is open");
            game.doors.set_open(&mut game.world, net_id, false);
            game.run(7.0); // The bulk door closes in 6.17 s.
            assert_eq!(game.blocked(at, 1.2), Some(net_id), "{kind} closed again");

            game.session.map_editor().delete(Some(ME), &id).unwrap();
            game.run(0.1);
            assert_eq!(game.blocked(at, 1.2), None, "{kind} is gone");
            assert!(game.world.get(net_id).is_none());
            assert_eq!(game.doors.object_ids().count(), 0);
        }
    }
}

#[test]
fn a_door_follows_its_settings_and_its_place() {
    let Some(mut game) = game() else { return };
    let (id, _) = game.door("Lcz", [0.0; 3]);
    for (key, value) in [("requiredperm", "Checkpoints"), ("isopen", "true")] {
        game.session.map_editor().modify(ME, &[key, value]).unwrap();
    }
    game.run(3.0);
    let door = game.net_id();
    assert_eq!(game.blocked([0.0; 3], 1.2), None, "made open");
    let near = [0.0, 1.0, 1.0];
    assert_eq!(game.interact(door, near, 0), Interaction::Denied(door));
    assert_eq!(game.interact(door, near, 1), Interaction::Closed(door));
    game.run(3.0);
    assert_eq!(game.blocked([0.0; 3], 1.2), Some(door));

    // Moved: the same object, built anew by the client, solid only at its new place.
    game.session
        .map_editor()
        .transform(
            ME,
            sl_map_editor::TransformPart::Position,
            Some(([20.0, 0.0, 0.0], true)),
        )
        .unwrap();
    let got = game.run(0.2);
    for name in ["ObjectDestroyMessage", "SpawnMessage"] {
        let message = message_id(&format!("Mirror.{name}"));
        assert_eq!(got.iter().filter(|m| **m == message).count(), 1, "{name}");
    }
    assert_eq!(game.net_id(), door);
    assert_eq!(game.blocked([0.0; 3], 1.2), None);
    assert_eq!(game.blocked([20.0, 0.0, 0.0], 1.2), Some(door));
    assert_eq!(
        game.interact(door, near, 1),
        Interaction::Ignored,
        "too far"
    );
    let near = [20.0, 1.0, 1.0];
    assert_eq!(game.interact(door, near, 1), Interaction::Opened(door));

    // Twice the size.
    game.run(3.0);
    game.doors.set_open(&mut game.world, door, false);
    game.session
        .map_editor()
        .transform(
            ME,
            sl_map_editor::TransformPart::Scale,
            Some(([2.0; 3], false)),
        )
        .unwrap();
    game.run(3.0);
    assert_eq!(game.blocked([20.0, 0.0, 0.0], 4.0), Some(door));

    game.session
        .map_editor()
        .modify(ME, &["islocked", "true"])
        .unwrap();
    game.run(0.1);
    let door = game.net_id();
    assert_eq!(game.interact(door, near, 1), Interaction::Locked(door));
    assert_eq!(game.session.map_editor().owner_of(door), Some(id.as_str()));
}

#[test]
fn door_anchors_are_numbered_like_the_clients_number_them() {
    let Some(mut game) = game() else { return };
    let places = [100.0, 200.0, 300.0].map(|x| [x, 0.0, 0.0]);
    let ids = places.map(|at| game.door("Hcz", at).0);
    let anchors = |game: &Game| places.map(|at| game.session.waypoints.relative(at).waypoint);
    // The facility of this test has one: 32.
    assert_eq!(anchors(&game), [33, 34, 35]);
    game.session.map_editor().delete(Some(ME), &ids[0]).unwrap();
    let got = game.run(0.1);
    let spawn = message_id("Mirror.SpawnMessage");
    assert_eq!(
        got.iter().filter(|m| **m == spawn).count(),
        1,
        "the last door is built anew, which makes clients count again"
    );
    assert_eq!(anchors(&game)[1..], [33, 34]);
}
