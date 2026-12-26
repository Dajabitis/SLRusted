//! Lockers and workstations of the map editor through `Session`, with the real prefabs: filled
//! as the map says, opened with their permissions, moved, scaled and removed. Needs the
//! extracted data.

mod scp_fixtures;

use std::sync::Arc;

use mirror_proto::NetworkWriter;
use sl_game::doors::Doors;
use sl_game::inventory::{Inventories, ItemData, item};
use sl_game::lockers::{LockerAnimations, LockerInteraction};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::role;
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::waypoints::Waypoints;
use sl_map_editor::MapEditor;
use sl_net::world::World;
use sl_net::{MirrorServer, ServerConfig};
use sl_physics::data::ColliderFile;
use sl_physics::{Filter, Layers, PhysicsWorld};

const ME: i32 = 1;
const DT: f32 = 1.0 / 60.0;
const AT: [f32; 3] = [40.0, 50.0, 60.0];

struct Game {
    session: Session,
    players: Players,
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
    let [schema, identities, colliders, mapgen, anim, roles, items] = [
        "schema/schema.json",
        "world/identities.json",
        "world/colliders.json",
        "world/mapgen.json",
        "world/locker_anim.json",
        "world/roles.json",
        "world/items.json",
    ]
    .map(|f| root.join(f));
    let files = [
        &schema,
        &identities,
        &colliders,
        &mapgen,
        &anim,
        &roles,
        &items,
    ];
    if files.iter().any(|f| !f.exists()) {
        scp_fixtures::missing("the extracted world data is required");
        return None;
    }
    let db = sl_world::ItemDatabase::load(&items, &schema).unwrap();
    let schema = Arc::new(sl_proto::Schema::load(&schema).unwrap());
    let templates = sl_proto::Templates::load(&schema, &identities).unwrap();
    let mapgen = sl_mapgen::MapGenData::load(&mapgen).unwrap();
    let roles: Vec<HumanRoleData> =
        serde_json::from_str(&std::fs::read_to_string(roles).unwrap()).unwrap();
    let mut session = Session::new(
        SessionConfig::default(),
        schema.clone(),
        RoleSpawnpoints::new(
            &roles,
            &sl_mapgen::Facility::default(),
            &mut rand::thread_rng(),
        ),
        Waypoints::from_net_ids(vec![(1, [0.0; 3])]),
        None,
        20,
    );
    let items = std::fs::read_to_string(items).unwrap();
    session.set_inventories(Inventories::new(ItemData::parse(&items).unwrap()));
    let available = db.available(0);
    for (&kind, item) in &available {
        let asset = item.pickup.as_ref().and_then(|p| p.asset_id);
        if let Some(t) = asset.and_then(|a| templates.prefabs.get(&a)) {
            session.add_pickup_template(kind, t.clone(), Some(item.weight.kg()));
        }
    }
    session.set_admin_toy_templates(&templates, Some(0));
    session.set_map_lockers(&mapgen, LockerAnimations::load(&anim).unwrap(), &available);
    let folder = std::env::temp_dir().join(format!("sl-map-lockers-{}", rand::random::<u64>()));
    session.set_map_editor(MapEditor::open(folder.clone()));
    let colliders = Arc::new(ColliderFile::load(&colliders).unwrap());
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
    let factory = PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0);
    let mut players = Players::new(factory.unwrap(), "salt".into());
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    players
        .on_add_player(&mut world, &mut server, ME, 0.0)
        .unwrap()
        .unwrap();
    session.on_player_added(ME);
    let mut rng = rand::thread_rng();
    session.set_role(
        ME,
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
        solid,
        now: 0.0,
        folder,
    })
}

impl Game {
    fn run(&mut self, seconds: f32) {
        for _ in 0..(seconds / DT).ceil() as usize {
            self.now += f64::from(DT);
            let said = self.session.update_map_editor(
                &mut self.world,
                &mut self.server,
                &mut self.doors,
                self.now,
            );
            assert!(said.is_empty(), "{said:?}");
            self.session.lockers_mut().update(DT);
            self.session.sync_locker_physics();
        }
    }

    fn modify(&mut self, args: &[&str]) {
        let editor = self.session.map_editor();
        editor.modify(ME, args).unwrap();
    }

    /// Creates an object with these properties. Returns its map id and net id.
    fn place(&mut self, kind: &str, edits: &[&[&str]]) -> (String, u32) {
        let surface = self.session.editor_point(AT);
        let editor = self.session.map_editor();
        let (id, _) = editor.create(Some(ME), kind, &surface).unwrap();
        for edit in edits {
            self.modify(edit);
        }
        self.run(4.0 * DT);
        (id.clone(), self.net_id(&id).unwrap())
    }

    fn contents(&self, locker: u32) -> Vec<Vec<i32>> {
        let views = self.session.pickup_views(&self.world);
        let item = |id: &u32| views.iter().find(|v| v.net_id == *id).unwrap().item_type;
        let chambers = self.session.lockers().chambers(locker);
        chambers
            .iter()
            .map(|(_, _, content)| content.iter().map(item).collect())
            .collect()
    }

    fn open(&mut self, locker: u32, chamber: u8) -> LockerInteraction {
        let at = self.session.lockers().chamber_point(locker, chamber);
        let (at, now) = (at.unwrap(), self.now);
        self.session.teleport(ME, at, &mut self.server, now);
        self.session
            .locker_interact(ME, locker, chamber, &mut self.world, &mut self.server, now)
    }

    fn net_id(&mut self, id: &str) -> Option<u32> {
        let editor = self.session.map_editor();
        (1..5000).find(|net| editor.owner_of(*net) == Some(id))
    }

    fn hold(&mut self, card: i32) {
        let inventories = self.session.inventories_mut().unwrap();
        let serial = inventories
            .give(
                ME,
                card,
                1,
                &self.players,
                &mut self.world,
                &mut self.server,
                self.now,
            )
            .unwrap();
        let mut select = NetworkWriter::new();
        select.write_u16(serial);
        inventories.select(ME, select.as_bytes(), &self.players, &mut self.world);
    }

    /// What is hit along the level ray through a point.
    fn hit(&self, from: [f32; 3], toward: [f32; 3]) -> Option<u32> {
        let physics = self.session.physics().unwrap();
        physics
            .raycast(from, toward, 3.0, Filter::solid(self.solid))
            .map(|hit| hit.group)
    }
}

fn is_open(result: &LockerInteraction) -> bool {
    matches!(result, LockerInteraction::Toggled { open: true, .. })
}

#[test]
fn a_pedestal_keeps_the_games_contents_and_permissions() {
    let Some(mut game) = game() else { return };
    let (id, pedestal) = game.place("Locker", &[]);
    assert_eq!(game.contents(pedestal), [[item::SCP500]]);
    let pickup = game.session.lockers().chambers(pedestal)[0].2[0];
    assert_eq!(game.open(pedestal, 0), LockerInteraction::Denied);
    game.hold(item::KEYCARD_O5);
    let group = game.session.lockers().panel_group(pedestal, 0).unwrap();
    let panel = |game: &Game| {
        let physics = game.session.physics().unwrap();
        let poses = physics.group_panel_poses(group).into_iter();
        poses.map(|(_, at, turn, _)| (at, turn)).collect::<Vec<_>>()
    };
    let closed = panel(&game);
    assert!(!closed.is_empty(), "the door has colliders of its own");
    assert!(is_open(&game.open(pedestal, 0)));
    game.run(3.0);
    assert_eq!(
        game.session.lockers().opened(&game.world, pedestal),
        Some(1)
    );
    assert_ne!(panel(&game), closed, "the door moves");

    game.session.map_editor().delete(Some(ME), &id).unwrap();
    game.run(4.0 * DT);
    assert!(!game.session.lockers().handles(pedestal));
    assert!(game.world.get(pedestal).is_none() && game.world.get(pickup).is_none());
    assert!(panel(&game).is_empty());
    assert_eq!(
        game.hit([AT[0], AT[1] + 0.5, AT[2] - 2.0], [0.0, 0.0, 1.0]),
        None
    );
}

#[test]
fn a_map_chooses_what_is_inside_and_who_opens_it() {
    let Some(mut game) = game() else { return };
    let (_, rack) = game.place(
        "Locker",
        &[
            &["lockertype", "RifleRack"],
            &["loot", "clear"],
            &["loot", "add", "Medkit", "0", "2", "2", "100"],
            &["chambers", "all", "items", "any"],
            &["chambers", "1", "permissions", "None"],
        ],
    );
    let contents = game.contents(rack);
    assert_eq!(contents.len(), 7);
    assert!(
        contents.iter().all(|c| *c == [item::MEDKIT; 2]),
        "{contents:?}"
    );
    assert!(
        is_open(&game.open(rack, 0)),
        "no keycard is needed any more"
    );

    let (_, open) = game.place("Locker", &[&["chambers", "1", "open", "true"]]);
    assert_eq!(game.session.lockers().opened(&game.world, open), Some(1));
    let pickup = game.session.lockers().chambers(open)[0].2[0];
    let views = game.session.pickup_views(&game.world);
    assert!(views.iter().any(|v| v.net_id == pickup && !v.locked));
}

#[test]
fn a_moved_and_scaled_locker_is_filled_again_at_its_new_place() {
    let Some(mut game) = game() else { return };
    let (id, pedestal) = game.place("Locker", &[]);
    let inside = |game: &mut Game| {
        let locker = game.net_id(&id)?;
        let pickup = game.session.lockers().chambers(locker)[0].2.clone();
        let views = game.session.pickup_views(&game.world);
        let view = views.iter().find(|v| Some(&v.net_id) == pickup.first());
        view.map(|v| (v.net_id, v.position))
    };
    let (first, before) = inside(&mut game).unwrap();
    let editor = game.session.map_editor();
    let place = sl_map_editor::TransformPart::Position;
    let size = sl_map_editor::TransformPart::Scale;
    editor
        .transform(ME, place, Some(([10.0, 0.0, 0.0], true)))
        .unwrap();
    editor.transform(ME, size, Some(([2.0; 3], false))).unwrap();
    game.run(0.3);
    assert!(inside(&mut game).is_none(), "it stays empty while it moves");
    assert!(game.world.get(first).is_none());
    game.run(1.0);
    let moved = game.net_id(&id).unwrap();
    assert_ne!(moved, pedestal);
    assert!(!game.session.lockers().handles(pedestal));
    let (_, after) = inside(&mut game).unwrap();
    for axis in 0..3 {
        let start = AT[axis] + if axis == 0 { 10.0 } else { 0.0 };
        let expected = start + 2.0 * (before[axis] - AT[axis]);
        assert!(
            (after[axis] - expected).abs() < 1e-2,
            "{before:?} -> {after:?}"
        );
    }
    game.hold(item::KEYCARD_O5);
    assert!(is_open(&game.open(moved, 0)));
}

#[test]
fn every_type_of_locker_can_be_placed() {
    let Some(mut game) = game() else { return };
    game.hold(item::KEYCARD_O5);
    for (name, kind) in sl_map_editor::LOCKER_TYPES {
        let (id, locker) = game.place("Locker", &[&["lockertype", name]]);
        // Some hold their items back until they are opened.
        for chamber in 0..game.contents(locker).len() as u8 {
            if game
                .session
                .lockers()
                .panel_group(locker, chamber)
                .is_some()
            {
                assert!(is_open(&game.open(locker, chamber)), "{name} {chamber}");
            }
        }
        let contents = game.contents(locker);
        assert!(
            contents.iter().any(|c| !c.is_empty()),
            "{name} ({kind}) is empty"
        );
        let moving = (0..contents.len() as u8)
            .filter_map(|chamber| game.session.lockers().panel_group(locker, chamber))
            .count();
        assert!(moving > 0, "{name} has no moving door");
        game.session.map_editor().delete(Some(ME), &id).unwrap();
        game.run(4.0 * DT);
        assert!(!game.session.lockers().handles(locker));
    }
    assert!(game.session.pickup_views(&game.world).is_empty());
}

#[test]
fn staff_lockers_open_and_hold_their_owners_things() {
    let Some(mut game) = game() else { return };
    // `ItemType`s of each prefab's `PersonnelLocker.Loots`.
    let all = [
        ("Engineer", vec![item::FLASHLIGHT]),
        (
            "FacilityGuard",
            vec![
                item::AMMO_9,
                item::AMMO_556,
                item::RADIO,
                item::KEYCARD_GUARD,
            ],
        ),
        ("OfficeWorker", vec![item::ADRENALINE, item::PAINKILLERS]),
        ("Scientist", vec![item::KEYCARD_SCIENTIST, item::MEDKIT]),
        ("Vacant", vec![item::COIN]),
    ];
    for (owner, items) in all {
        let kind = format!("PersonnelLocker{owner}");
        let (id, locker) = game.place("Prefab", &[&["prefabtype", &kind]]);
        assert_eq!(
            game.contents(locker),
            [[0; 0], [0; 0]],
            "{owner}: held back"
        );
        // The door and the drawer, by anyone.
        for chamber in 0..2 {
            assert!(is_open(&game.open(locker, chamber)), "{owner} {chamber}");
        }
        game.run(1.5);
        assert_eq!(
            game.session.lockers().opened(&game.world, locker),
            Some(0b11)
        );
        let contents = game.contents(locker);
        assert!(
            contents.iter().flatten().all(|i| items.contains(i)),
            "{owner}: {contents:?}"
        );
        if owner == "FacilityGuard" {
            assert!(contents.iter().all(|c| !c.is_empty()), "always stocked");
            let views = game.session.pickup_views(&game.world);
            let ammo = |v: &&sl_game::pickups::PickupView| {
                [item::AMMO_9, item::AMMO_556].contains(&v.item_type)
            };
            for pickup in views.iter().filter(ammo) {
                let rounds = pickup.saved_ammo.unwrap();
                assert!([20, 40, 50, 60, 80, 90].contains(&rounds), "{rounds}");
            }
            assert!(views.iter().any(|v| ammo(&v)));
        }
        assert!(matches!(
            game.open(locker, 0),
            LockerInteraction::Toggled { open: false, .. }
        ));
        game.session.map_editor().delete(Some(ME), &id).unwrap();
        game.run(4.0 * DT);
        assert!(!game.session.lockers().handles(locker));
    }
    assert!(game.session.pickup_views(&game.world).is_empty());
}

#[test]
fn a_workstation_starts_only_when_it_is_interactable() {
    let Some(mut game) = game() else { return };
    let (id, station) = game.place("Workstation", &[]);
    assert!(game.session.workstation_handles(station));
    game.modify(&["isinteractable", "false"]);
    game.run(4.0 * DT);
    let decoration = game.net_id(&id).unwrap();
    assert!(!game.session.workstation_handles(decoration));
    assert!(!game.session.workstation_handles(station));
    let object = game.world.get(decoration).unwrap();
    let mut states = object.components.iter().map(|c| &c.state().sync_vars);
    assert!(states.any(|vars| vars.len() == 1 && vars.get(0) == [4]));
}
