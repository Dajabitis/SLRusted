//! The map editor's ToolGun through `Session`: the client's trigger, reload, drop and keys
//! edit the map, the gun itself never fires, and the HUD follows. Needs the extracted data.

mod scp_fixtures;

use std::collections::HashMap;
use std::sync::Arc;

use mirror_proto::{NetworkWriter, message_id, unbatch, unpack};
use sl_game::doors::Doors;
use sl_game::firearms::{AUTOSYNC_MESSAGE, read_autosync, write_autosync};
use sl_game::fpc::{SyncData, write_player_id};
use sl_game::inventory::{Inventories, ItemData, item};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::role;
use sl_game::session::{EditorRights, Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::sss::ENTRIES_PACK;
use sl_game::waypoints::{RelativePosition, Waypoints};
use sl_map_editor::{MapEditor, settings};
use sl_net::world::World;
use sl_net::{MirrorServer, ServerConfig};

const ME: i32 = 1;

struct Game {
    session: Session,
    players: Players,
    world: World,
    server: MirrorServer,
    doors: Doors,
    now: f64,
    folder: std::path::PathBuf,
}

impl Drop for Game {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// A wall three metres ahead of the origin.
fn wall() -> sl_physics::PhysicsWorld {
    let mut names = vec![String::new(); 32];
    names[0] = "Default".into();
    let layers = sl_physics::Layers {
        names,
        collision_matrix: vec![u32::MAX; 32],
    };
    let wall = sl_physics::math::Affine([
        [40.0, 0.0, 0.0, 0.0],
        [0.0, 40.0, 0.0, 0.0],
        [0.0, 0.0, 0.2, 3.0],
    ]);
    let shapes = vec![(sl_physics::Shape::Box, wall, 0, false, 0, 0)];
    sl_physics::PhysicsWorld::new(layers, Vec::new(), shapes)
}

fn game() -> Option<Game> {
    let root = scp_fixtures::root();
    let paths = [
        "schema/schema.json",
        "world/identities.json",
        "world/roles.json",
        "world/items.json",
    ]
    .map(|f| root.join(f));
    if paths.iter().any(|p| !p.exists()) {
        scp_fixtures::missing("extracted schema, identities, roles and items are required");
        return None;
    }
    let schema = Arc::new(sl_proto::Schema::load(&paths[0]).unwrap());
    let templates = sl_proto::Templates::load(&schema, &paths[1]).unwrap();
    let roles: Vec<HumanRoleData> =
        serde_json::from_str(&std::fs::read_to_string(&paths[2]).unwrap()).unwrap();
    let items = ItemData::parse(&std::fs::read_to_string(&paths[3]).unwrap()).unwrap();
    let mut rng = rand::thread_rng();
    let factory =
        PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap();
    let mut session = Session::new(
        SessionConfig::default(),
        schema.clone(),
        RoleSpawnpoints::new(&roles, &sl_mapgen::Facility::default(), &mut rng),
        Waypoints::from_net_ids(vec![(100, [0.0; 3])]),
        None,
        20,
    );
    let doors = Doors::new(schema);
    session.set_inventories(Inventories::new(items));
    session.set_admin_toy_templates(&templates, Some(0));
    let folder = std::env::temp_dir().join(format!("sl-tool-gun-{}", std::process::id()));
    session.set_map_editor(MapEditor::open(folder.clone()));
    let mut players = Players::new(factory, "salt".into());
    let mut world = World::new();
    let mut server = MirrorServer::new(ServerConfig::default());
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    session.set_physics(wall(), &world);
    server.on_connected(ME, 0.0);
    players
        .on_add_player(&mut world, &mut server, ME, 0.0)
        .unwrap();
    session.on_player_added(ME);
    session.set_role(
        ME,
        role::CLASS_D,
        &players,
        &mut world,
        &mut server,
        0.0,
        &mut rng,
    );
    session.set_map_editor_rights(rights(true, true));
    Some(Game {
        session,
        players,
        world,
        server,
        doors,
        now: 0.0,
        folder,
    })
}

fn rights(tool_gun: bool, any: bool) -> HashMap<i32, EditorRights> {
    HashMap::from([(ME, EditorRights { tool_gun, any })])
}

impl Game {
    /// Half a second of server ticks. Returns the messages the player got.
    fn run(&mut self) -> Vec<(u16, Vec<u8>)> {
        let mut out = Vec::new();
        for _ in 0..30 {
            self.now += 1.0 / 60.0;
            // Standing at the origin, looking level along +Z.
            let data = SyncData {
                movement_state: 1,
                position: Some(RelativePosition {
                    waypoint: 32,
                    x: 0,
                    y: 0,
                    z: 0,
                    out_of_range: false,
                }),
                rotation: Some((0, 32768)),
                custom: false,
            };
            let mut w = NetworkWriter::new();
            data.write(&mut w);
            self.session.on_fpc_from_client(ME, w.as_bytes());
            let ready = [(ME, "ID_Offline_1".to_owned())];
            let (session, world, server) = (&mut self.session, &mut self.world, &mut self.server);
            session.update(&self.players, world, server, &ready, self.now);
            let said = session.update_map_editor(world, server, &mut self.doors, self.now);
            assert!(said.is_empty(), "{said:?}");
            server.broadcast(self.now, |_| vec![]);
            while let Some(t) = server.poll_transmit() {
                for message in unbatch(&t.data).unwrap().1 {
                    let (id, body) = unpack(message).unwrap();
                    out.push((id, body.to_vec()));
                }
            }
        }
        out
    }

    fn toggle(&mut self) -> String {
        self.session
            .toggle_tool_gun(
                ME,
                &self.players,
                &mut self.world,
                &mut self.server,
                self.now,
            )
            .unwrap()
    }

    fn send(&mut self, serial: u16, command: &[u8]) {
        let mut w = NetworkWriter::new();
        write_autosync(&mut w, serial, item::GUN_COM18, command);
        assert!(self.session.on_autosync(ME, w.as_bytes(), self.now));
    }

    fn key(&mut self, label: &str) {
        let id = settings().iter().find(|s| s.label == label).unwrap().id;
        let mut w = NetworkWriter::new();
        w.write_u8(1).write_i32(id).write_i32(1).write_u8(1);
        assert!(self.session.sss_on_response(
            ME,
            w.as_bytes(),
            &HashMap::new(),
            &HashMap::new(),
            &self.players,
            &mut self.world,
            &mut self.server,
            self.now,
        ));
    }

    fn toys(&self) -> usize {
        self.session.admin_toy_ids().len()
    }
}

/// `AutomaticActionModule`'s shot request.
fn shot(action: u8) -> Vec<u8> {
    let mut command = NetworkWriter::new();
    command.write_u8(action).write_u8(0).write_u8(0).write_u8(0);
    RelativePosition::NONE.write(&mut command);
    for component in [0.0f32, 0.0, 0.0, 1.0] {
        command.write_f32(component);
    }
    write_player_id(&mut command, 0);
    RelativePosition::NONE.write(&mut command);
    command.into_bytes()
}

fn contains(message: &[u8], text: &str) -> bool {
    message.windows(text.len()).any(|w| w == text.as_bytes())
}

#[test]
fn the_tool_gun_edits_the_map_and_never_fires() {
    let Some(mut game) = game() else { return };
    game.run();
    assert!(game.toggle().starts_with("You now have the Tool Gun!"));
    let inv = game.session.inventories_mut().unwrap();
    let serial = inv.items(ME).last().unwrap().0;
    inv.select(ME, &serial.to_le_bytes(), &game.players, &mut game.world)
        .unwrap();
    let gun = inv.firearms.get(serial).unwrap();
    assert_eq!(gun.magazine_ammo(), 0);
    let template = inv.firearms.templates.get(item::GUN_COM18).unwrap();
    let (action, reloader) = (template.action_sync_id(), template.reloader_sync_id());

    // Its keys and schematic list arrive in the settings tab, the HUD on screen.
    let messages = game.run();
    let pack = message_id(ENTRIES_PACK);
    assert!(
        messages
            .iter()
            .any(|(id, m)| *id == pack && contains(m, "Schematic Name") && contains(m, "Undo"))
    );
    let construct = messages
        .iter()
        .find(|(_, m)| contains(m, "CREATE") && contains(m, "CONTROLS"))
        .expect("the HUD's canvas");
    let canvas = &construct.1[..];
    assert!(contains(canvas, "SELECT") && contains(canvas, "DELETE"));
    // Vertical percentages on the HUD need a canvas as tall as the screen.
    let canvas = (-8..8)
        .find(|&id| game.session.display_canvas_element_mut(id, id).is_some())
        .expect("the canvas");
    let root = game.session.display_canvas_element_mut(canvas, canvas);
    let height = root.unwrap().size.height.value;
    assert_eq!((height.value, height.unit), (100.0, 1));

    // Reload goes back from schematics to the last object; drop goes forward again.
    game.send(serial, &[reloader, 0]);
    game.run();
    let drop = [&serial.to_le_bytes()[..], &[0]].concat();
    for _ in 0..2 {
        assert!(game.session.on_drop(
            ME,
            &drop,
            &game.players,
            &mut game.world,
            &mut game.server,
            game.now
        ));
    }
    let inv = game.session.inventories().unwrap();
    assert!(
        inv.items(ME).iter().any(|(s, _)| *s == serial),
        "still held"
    );

    // Now a primitive: the trigger puts one on the wall.
    let light = inv.firearms.is_emitting_light(serial);
    assert!(light, "the flashlight starts on");
    let before = game.toys();
    game.send(serial, &shot(action));
    let messages = game.run();
    assert_eq!(game.toys(), before + 1);
    let toy = *game.session.admin_toy_ids().last().unwrap();
    let position = game
        .session
        .admin_toy_world_pose(toy, &game.world)
        .unwrap()
        .0;
    assert!((position[2] - 2.9).abs() < 0.01, "{position:?}");

    // The gun did not fire or click, and is still cocked for the next pull.
    let clicks = messages.iter().filter(|(id, m)| {
        *id == message_id(AUTOSYNC_MESSAGE)
            && read_autosync(m).is_ok_and(|(_, _, data)| data.first() == Some(&action))
    });
    assert_eq!(clicks.count(), 0);
    game.send(serial, &shot(action));
    game.run();
    assert_eq!(game.toys(), before + 2);

    game.key("Undo");
    game.run();
    assert_eq!(game.toys(), before + 1);
    game.key("Redo");
    game.run();
    assert_eq!(game.toys(), before + 2);

    // Without the permission the same trigger does nothing, not even with the others.
    for rights in [HashMap::new(), rights(false, true)] {
        game.session.set_map_editor_rights(rights);
        game.send(serial, &shot(action));
        game.run();
        assert_eq!(game.toys(), before + 2);
    }
    game.session.set_map_editor_rights(rights(true, true));

    assert_eq!(game.toggle(), "You no longer have a Tool Gun!");
    let messages = game.run();
    let after = messages.iter().find(|(id, _)| *id == pack).unwrap();
    assert!(!contains(&after.1, "Schematic Name"));
}
