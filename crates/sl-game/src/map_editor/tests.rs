use super::*;

/// A fresh folder, removed when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let path =
            std::env::temp_dir().join(format!("slrusted-map-editor-{}", rand::random::<u64>()));
        Self(path)
    }

    fn write(&self, file: &str, text: &str) {
        let path = self.0.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const NO_TURN: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

fn rooms() -> Vec<RoomFrame> {
    let turned = crate::geometry::euler(0.0, 90.0, 0.0);
    let lcz = "LightContainment";
    vec![
        RoomFrame::new(
            lcz,
            "Curve",
            "Unnamed",
            "LCZ_Curve",
            [15.0, 100.0, 0.0],
            turned,
        ),
        RoomFrame::new(
            lcz,
            "Curve",
            "Unnamed",
            "LCZ_Curve",
            [30.0, 100.0, 0.0],
            NO_TURN,
        ),
        RoomFrame::new(
            "Entrance", "Endroom", "Unnamed", "EZ_Chef", [0.0; 3], NO_TURN,
        ),
        RoomFrame::new(
            "Surface",
            "Undefined",
            "SzExterior",
            "Outside",
            [0.0, 300.0, 0.0],
            NO_TURN,
        ),
    ]
}

/// Runs every pending tick, giving toys and pickups increasing ids.
fn settle(editor: &mut MapEditor, next: &mut u32) -> (Vec<Placement>, Vec<u32>) {
    let (mut placed, mut removed) = (Vec::new(), Vec::new());
    while !editor.is_idle(false) {
        let work = editor.work(&rooms(), false, 0.0);
        removed.extend(&work.remove_toys);
        removed.extend(&work.remove_pickups);
        placed.extend(work.placements().cloned());
        let results = work
            .placements()
            .map(|p| {
                *next += 1;
                match p.content {
                    Content::Toy(_) => Spawned::Toy(*next),
                    Content::Pickup { .. } => Spawned::Pickup(*next),
                }
            })
            .collect();
        editor.finish(work, results);
    }
    (placed, removed)
}

const CUBE: &str = r#"{"RootObjectId":1,"Blocks":[{"ObjectId":2,"ParentId":1,
    "Position":{"x":0,"y":0,"z":2},"Scale":{"x":1,"y":1,"z":1},"BlockType":1,
    "Properties":{"PrimitiveType":3,"Color":"FFFFFFFF"}}]}"#;

#[test]
fn a_map_spawns_in_every_matching_room_and_unloads() {
    let folder = Folder::new();
    folder.write("Schematics/Deep/Box/Box.json", CUBE);
    folder.write("Schematics/Deep/Box/Box-Rigidbodies.json", "[]");
    folder.write(
        "Maps/test.yml",
        "schematics:\n  s:\n    schematic_name: Box\n    room: LightContainment_Curve_Unnamed\n\
         primitives:\n  p:\n    room: Entrance_Endroom_EzChef\n    index: 0\n\
         \x20 surface:\n    position: (1, 2, 3)\n    room: Surface_Undefined_Outside\n\
         \x20 gone:\n    room: Entrance_Curve_Unnamed\n\
         doors:\n  d:\n    room: Surface_Undefined_Outside\n",
    );
    let mut editor = MapEditor::open(folder.0.clone());
    assert_eq!(editor.library.schematic_names(), ["Box"]);
    let reply = editor.load("test", &rooms()).unwrap();
    assert!(reply.contains("4 objects"), "{reply}");
    assert!(reply.contains("doors x1"), "{reply}");
    assert!(reply.contains("1 objects have no matching room"), "{reply}");

    let mut next = 0;
    let (placed, _) = settle(&mut editor, &mut next);
    let near = |p: Vec3| {
        placed
            .iter()
            .any(|q| q.position.iter().zip(p).all(|(a, b)| (a - b).abs() < 1e-3))
    };
    // Two units along the turned room's local Z is +X.
    assert!(near([17.0, 100.0, 0.0]) && near([30.0, 100.0, 2.0]));
    // Surface objects ignore the room's own position.
    assert!(near([1.0, 2.0, 3.0]) && near([0.0; 3]));

    assert!(editor.unload("test"));
    assert!(!editor.unload("test"));
    let (placed, mut removed) = settle(&mut editor, &mut next);
    removed.sort_unstable();
    assert!(placed.is_empty());
    assert_eq!(removed, [1, 2, 3, 4]);
}

#[test]
fn created_objects_save_merge_and_keep_unknown_sections() {
    let folder = Folder::new();
    folder.write("Schematics/Box/Box.json", CUBE);
    folder.write("Maps/base.yml", "doors:\n  d:\n    door_type: Hcz\n");
    let mut editor = MapEditor::open(folder.0.clone());
    let mut next = 0;
    // 3 units along world X from a room turned by 90 degrees.
    let reply = editor
        .create("Box", [18.0, 100.0, 0.0], Some(0), &rooms())
        .unwrap();
    editor
        .create("primitive", [5.0, 6.0, 7.0], None, &rooms())
        .unwrap();
    assert!(editor.create("Missing", [0.0; 3], None, &rooms()).is_err());
    let (placed, _) = settle(&mut editor, &mut next);
    assert_eq!(placed.len(), 2);
    assert!((placed[0].position[0] - 20.0).abs() < 1e-3);
    let id = reply.split("ID ").nth(1).unwrap()[..8].to_owned();
    assert_eq!(editor.owner_of(1), Some(id.as_str()));

    assert!(editor.save("untitled", &rooms()).is_err());
    editor.save("base", &rooms()).unwrap();
    let saved = Library {
        root: folder.0.clone(),
    }
    .read_map("base")
    .unwrap();
    let entry = saved.get("schematics").unwrap().get(&id).unwrap();
    assert_eq!(
        entry.get("position").unwrap().text(),
        Some("(0.000, 0.000, 3.000)")
    );
    assert_eq!(entry.get("index").unwrap().text(), Some("0"));
    let door = saved.get("doors").unwrap().get("d").unwrap();
    assert_eq!(door.get("door_type").unwrap().text(), Some("Hcz"));

    let (placed, removed) = settle(&mut editor, &mut next);
    assert_eq!(
        (placed.len(), removed.len()),
        (2, 2),
        "reloaded under its name"
    );
    editor.delete(&id).unwrap();
    assert!(editor.delete(&id).is_err());
    assert_eq!(settle(&mut editor, &mut next).1.len(), 1);
}

#[test]
fn unloading_drops_objects_that_have_not_spawned() {
    let folder = Folder::new();
    folder.write(
        "Maps/items.yml",
        "item_spawnpoints:\n  i:\n    item_type: Medkit\n    number_of_items: 200\n",
    );
    let mut editor = MapEditor::open(folder.0.clone());
    editor.load("items", &rooms()).unwrap();
    let work = editor.work(&rooms(), false, 0.0);
    assert_eq!(work.placements().count(), SPAWN_BUDGET);
    editor.unload("items");
    // The batch in flight when the map went away is removed as soon as it lands.
    let results = (0..SPAWN_BUDGET as u32).map(Spawned::Pickup).collect();
    editor.finish(work, results);
    let (placed, removed) = settle(&mut editor, &mut 1000);
    assert_eq!((placed.len(), removed.len()), (0, SPAWN_BUDGET));
}

#[test]
fn configured_actions_load_maps() {
    let folder = Folder::new();
    for name in ["event_a", "event_b", "other"] {
        folder.write(
            &format!("Maps/{name}.yml"),
            "primitives:\n  p:\n    index: -1\n",
        );
    }
    folder.write(
        "config.yml",
        "on_waiting_for_players:\n- load:event_*,other\n- unload:other\n\
         on_round_started:\n- wait:500\n- load:other||other\n- dance:1\n",
    );
    let mut editor = MapEditor::open(folder.0.clone());
    editor.work(&rooms(), false, 0.0);
    assert_eq!(
        editor.maps.keys().collect::<Vec<_>>(),
        ["event_a", "event_b"]
    );
    editor.work(&rooms(), true, 1.0);
    assert!(!editor.maps.contains_key("other"));
    editor.work(&rooms(), true, 1.6);
    assert!(editor.maps.contains_key("other"));
    assert!(editor.messages.iter().any(|m| m.contains("dance")));
}

#[test]
fn names_cannot_leave_the_folder() {
    let folder = Folder::new();
    folder.write("secret.yml", "primitives: {}\n");
    let mut editor = MapEditor::open(folder.0.clone());
    for name in ["../secret", "", ".", "a/b", "a\\b"] {
        assert!(editor.load(name, &rooms()).is_err(), "{name}");
        assert!(editor.save(name, &rooms()).is_err(), "{name}");
        assert!(
            editor.create(name, [0.0; 3], None, &rooms()).is_err(),
            "{name}"
        );
    }
}
