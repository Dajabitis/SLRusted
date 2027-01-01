use super::live::SPAWN_BUDGET;
use super::*;
use crate::object::placed::PlacedKind;
use crate::{
    DoorSpec, LockerChamber, LockerLoot, LockerSpec, Look, Mode, Surface, TransformPart, settings,
};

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

const STARTED: Round = Round {
    started: true,
    decontaminating: false,
    warhead: false,
    detonated: false,
};
const NO_TURN: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

fn rooms() -> Vec<RoomFrame> {
    let turned = crate::math::euler(0.0, 90.0, 0.0);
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

fn open(folder: &Folder) -> MapEditor {
    let mut editor = MapEditor::open(folder.0.clone());
    let catalog = Catalog {
        items: vec!["Medkit".into(), "Lantern".into()],
        roles: vec![("ClassD".into(), [1.0, 0.5, 0.0, 1.0])],
        lockers: vec![LockerSpec {
            kind: 3,
            loot: Some(vec![LockerLoot::new("Lantern".into(), 2, 1, 1, 1)]),
            chambers: Some(vec![
                LockerChamber {
                    items: Vec::new(),
                    open: false,
                    permissions: 0,
                };
                3
            ]),
        }],
    };
    editor.set_facility(rooms(), catalog);
    editor
}

fn floor(point: Vec3, room: Option<usize>) -> Surface {
    Surface {
        point,
        normal: [0.0, 1.0, 0.0],
        distance: 5.0,
        toy: 0,
        room,
    }
}

/// Runs every pending tick, giving toys and pickups increasing ids.
fn settle(editor: &mut MapEditor, next: &mut u32) -> (Vec<Placement>, Vec<u32>) {
    let (mut placed, mut removed) = (Vec::new(), Vec::new());
    while !editor.is_settled(Round::default()) {
        let work = editor.work(Round::default(), 0.0);
        removed.extend(&work.remove_toys);
        removed.extend(&work.remove_pickups);
        placed.extend(work.placements().cloned());
        let results = work
            .placements()
            .map(|p| {
                *next += 1;
                match p.content {
                    Content::Toy(_)
                    | Content::Door(_)
                    | Content::Tesla(_)
                    | Content::Generator(_)
                    | Content::Locker(_)
                    | Content::Workstation { .. }
                    | Content::CullingParent { .. }
                    | Content::Prefab(_) => Spawned::Toy(*next),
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
         culling_zones:\n  d:\n    room: Surface_Undefined_Outside\n",
    );
    let mut editor = open(&folder);
    assert_eq!(editor.library.schematic_names(), ["Box"]);
    let reply = editor.load("test").unwrap();
    assert!(reply.contains("4 objects"), "{reply}");
    assert!(reply.contains("culling_zones x1"), "{reply}");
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
    folder.write(
        "Maps/base.yml",
        "culling_zones:\n  d:\n    items_allowed: true\n",
    );
    let mut editor = open(&folder);
    let mut next = 0;
    // 3 units along world X from a room turned by 90 degrees.
    let reply = editor
        .create(None, "Box", &floor([18.0, 100.0, 0.0], Some(0)))
        .unwrap()
        .1;
    editor
        .create(None, "primitive", &floor([5.0, 6.0, 7.0], None))
        .unwrap();
    assert!(
        editor
            .create(None, "Missing", &floor([0.0; 3], None))
            .is_err()
    );
    let (placed, _) = settle(&mut editor, &mut next);
    assert_eq!(placed.len(), 2);
    assert!((placed[0].position[0] - 20.0).abs() < 1e-3);
    let id = reply.split("ID ").nth(1).unwrap()[..8].to_owned();
    assert_eq!(editor.owner_of(1), Some(id.as_str()));

    assert!(editor.save("untitled").is_err());
    editor.save("base").unwrap();
    let saved = editor.library.read_map("base").unwrap();
    let entry = saved.get("schematics").unwrap().get(&id).unwrap();
    assert_eq!(
        entry.get("position").unwrap().text(),
        Some("(0.000, 0.000, 3.000)")
    );
    assert_eq!(entry.get("index").unwrap().text(), Some("0"));
    let kept = saved.get("culling_zones").unwrap().get("d").unwrap();
    assert_eq!(kept.get("items_allowed").unwrap().text(), Some("true"));

    let (placed, removed) = settle(&mut editor, &mut next);
    assert_eq!(
        (placed.len(), removed.len()),
        (2, 2),
        "reloaded under its name"
    );
    editor.delete(None, &id).unwrap();
    assert!(editor.delete(None, &id).is_err());
    assert_eq!(settle(&mut editor, &mut next).1.len(), 1);
}

#[test]
fn an_id_used_in_two_sections_keeps_both_objects() {
    let folder = Folder::new();
    folder.write(
        "Maps/twice.yml",
        "primitives:\n  one:\n    index: -1\nlights:\n  one:\n    index: -1\n  one_2:\n    index: -1\n\
         teleports:\n  one:\n    index: -1\n",
    );
    let mut editor = open(&folder);
    editor.load("twice").unwrap();
    let mut ids: Vec<&str> = editor.maps["twice"]
        .live
        .iter()
        .map(|live| live.id.as_str())
        .collect();
    ids.sort_unstable();
    assert_eq!(ids, ["one", "one_2", "one_3", "one_4"]);
    let data = &editor.maps["twice"].data;
    assert!(data.get("teleports").unwrap().get("one").is_some());
}

#[test]
fn unloading_drops_objects_that_have_not_spawned() {
    let folder = Folder::new();
    folder.write(
        "Maps/items.yml",
        "item_spawnpoints:\n  i:\n    item_type: Medkit\n    number_of_items: 200\n",
    );
    let mut editor = open(&folder);
    editor.load("items").unwrap();
    let work = editor.work(Round::default(), 0.0);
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
    let mut editor = open(&folder);
    editor.work(Round::default(), 0.0);
    assert_eq!(
        editor.maps.keys().collect::<Vec<_>>(),
        ["event_a", "event_b"]
    );
    editor.work(STARTED, 1.0);
    assert!(!editor.maps.contains_key("other"));
    editor.work(STARTED, 1.6);
    assert!(editor.maps.contains_key("other"));
    assert!(editor.messages.iter().any(|m| m.contains("dance")));
}

#[test]
fn names_cannot_leave_the_folder() {
    let folder = Folder::new();
    folder.write("secret.yml", "primitives: {}\n");
    let mut editor = open(&folder);
    for name in ["../secret", "", ".", "a/b", "a\\b"] {
        assert!(editor.load(name).is_err(), "{name}");
        assert!(editor.save(name).is_err(), "{name}");
        assert!(
            editor.create(None, name, &floor([0.0; 3], None)).is_err(),
            "{name}"
        );
    }
}

const ME: User = 7;

/// Looking down at a floor point from five units above.
fn look_at(point: Vec3, toy: u32) -> Look {
    Look {
        origin: add(point, [0.0, 5.0, 0.0]),
        forward: [0.0, -1.0, 0.0],
        position: [50.0, 1.0, 0.0],
        room: None,
        hit: Some(Surface {
            toy,
            ..floor(point, None)
        }),
    }
}

fn created(editor: &mut MapEditor, what: &str, point: Vec3) -> String {
    editor
        .create(Some(ME), what, &floor(point, None))
        .unwrap()
        .0
}

fn property(editor: &MapEditor, id: &str, key: &str) -> Option<String> {
    let (_, _, entry) = editor.object(id)?;
    Some(entry.get(key)?.text()?.to_owned())
}

#[test]
fn moving_keeps_the_toy_and_recoloring_replaces_it() {
    let folder = Folder::new();
    let mut editor = open(&folder);
    let mut next = 0;
    created(&mut editor, "Primitive", [1.0, 0.0, 0.0]);
    settle(&mut editor, &mut next);
    editor
        .transform(ME, TransformPart::Position, Some(([0.0, 2.0, 0.0], true)))
        .unwrap();
    let work = editor.work(Round::default(), 0.0);
    assert_eq!(work.placements().count() + work.remove_toys.len(), 0);
    assert_eq!(work.moves.len(), 1);
    assert_eq!(
        (work.moves[0].0, work.moves[0].1.position),
        (1, [1.0, 2.0, 0.0])
    );

    editor.modify(ME, &["color", "blue"]).unwrap();
    let (placed, removed) = settle(&mut editor, &mut next);
    assert_eq!((placed.len(), removed), (1, vec![1]));
}

#[test]
fn a_door_moves_as_one_object_and_respawns_when_it_changes() {
    let folder = Folder::new();
    let mut editor = open(&folder);
    let mut next = 0;
    let id = created(&mut editor, "Door", [0.0; 3]);
    let (placed, _) = settle(&mut editor, &mut next);
    assert!(matches!(placed[0].content, Content::Door(door) if door.kind == 0));
    assert_eq!(editor.owner_of(1), Some(id.as_str()));

    editor
        .transform(ME, TransformPart::Position, Some(([1.0, 0.0, 0.0], true)))
        .unwrap();
    let work = editor.work(Round::default(), 0.0);
    assert_eq!((work.moves.len(), work.remove_toys.len()), (1, 0));
    editor.finish(work, Vec::new());

    editor.modify(ME, &["doortype", "gate"]).unwrap();
    editor
        .modify(ME, &["requiredperm", "exitgates", "checkpoints"])
        .unwrap();
    assert_eq!(
        property(&editor, &id, "required_permissions").as_deref(),
        Some("Checkpoints, ExitGates")
    );
    let (placed, removed) = settle(&mut editor, &mut next);
    assert_eq!(removed, vec![1]);
    assert!(matches!(
        placed[..],
        [Placement {
            content: Content::Door(DoorSpec {
                kind: 4,
                permissions: 3,
                ..
            }),
            ..
        }]
    ));
    assert!(editor.modify(ME, &["requiredperm", "cheese"]).is_err());
}

#[test]
fn undo_and_redo_walk_the_history() {
    let folder = Folder::new();
    let mut editor = open(&folder);
    let id = created(&mut editor, "Light", [0.0; 3]);
    editor.modify(ME, &["intens", "5"]).unwrap();
    editor.delete(Some(ME), &id).unwrap();
    assert!(editor.selected(ME).is_none());

    assert!(editor.undo(ME).unwrap().contains("object restored"));
    assert_eq!(property(&editor, &id, "intensity").as_deref(), Some("5"));
    let reply = editor.undo(ME).unwrap();
    assert!(
        reply.contains("Intensity") && reply.contains('5'),
        "{reply}"
    );
    assert_eq!(
        property(&editor, &id, "intensity"),
        None,
        "back to the default"
    );
    editor.undo(ME).unwrap();
    assert!(editor.object(&id).is_none());
    assert!(editor.undo(ME).is_err());

    for _ in 0..3 {
        editor.redo(ME).unwrap();
    }
    assert!(editor.object(&id).is_none());
    assert!(editor.redo(ME).is_err());

    // Saving moves the objects to another map; their history follows.
    editor.undo(ME).unwrap();
    editor.save("kept").unwrap();
    editor.undo(ME).unwrap();
    assert_eq!(property(&editor, &id, "intensity"), None);
}

#[test]
fn bad_values_change_nothing() {
    let folder = Folder::new();
    let mut editor = open(&folder);
    let id = created(&mut editor, "Primitive", [0.0; 3]);
    let before = editor.object(&id).unwrap().2.clone();
    for args in [
        &["color", "nonsense"][..],
        &["primitivetype", "Teapot"],
        &["primitivetype"],
        &["index", "x"],
        &["nothing", "1"],
        &["id", "a b"],
        &["map", "../x"],
    ] {
        assert!(editor.modify(ME, args).is_err(), "{args:?}");
    }
    assert_eq!(*editor.object(&id).unwrap().2, before);
    editor.modify(ME, &["primitivetype", "0"]).unwrap();
    assert_eq!(
        property(&editor, &id, "primitive_type").as_deref(),
        Some("Sphere")
    );
    editor.modify(ME, &["id", "sphere-1"]).unwrap();
    assert_eq!(editor.selected(ME), Some("sphere-1"));
}

#[test]
fn quick_edit_steps_the_chosen_field_as_one_undo() {
    let folder = Folder::new();
    let mut editor = open(&folder);
    let id = created(&mut editor, "Light", [0.0; 3]);
    let look = look_at([0.0; 3], 0);
    let key = |label: &str| {
        let found = settings().into_iter().find(|s| s.label == label);
        found.unwrap().id
    };
    for _ in 0..3 {
        editor.press(ME, key("Edit: increase"), &look, 0.0);
    }
    assert_eq!(property(&editor, &id, "intensity").as_deref(), Some("4"));
    editor.press(ME, key("Undo"), &look, 0.0);
    assert_eq!(property(&editor, &id, "intensity"), None);
    // Backwards from the first field to the last.
    editor.press(ME, key("Edit: previous field"), &look, 0.0);
    editor.press(ME, key("Edit: change step"), &look, 0.0);
    editor.press(ME, key("Edit: increase"), &look, 0.0);
    assert_eq!(
        property(&editor, &id, "inner_spot_angle").as_deref(),
        Some("10")
    );
}

#[test]
fn copies_paste_on_the_grid() {
    let folder = Folder::new();
    let mut editor = open(&folder);
    created(&mut editor, "Text", [0.0; 3]);
    editor.modify(ME, &["text", "hi", "there"]).unwrap();
    let look = look_at([3.13, 0.07, -1.9], 0);
    assert!(editor.paste(ME, &look).is_err());
    editor.copy(ME, &look).unwrap();
    editor.toggle_snap(ME);
    editor.paste(ME, &look).unwrap();
    let id = editor.selected(ME).unwrap().to_owned();
    assert_eq!(property(&editor, &id, "text").as_deref(), Some("hi there"));
    // The floor's height is kept, only the directions along it snap.
    assert_eq!(
        property(&editor, &id, "position").as_deref(),
        Some("(3.250, 0.070, -2.000)")
    );
}

#[test]
fn a_grabbed_object_follows_the_aim_and_undoes_at_once() {
    let folder = Folder::new();
    let mut editor = open(&folder);
    let id = created(&mut editor, "Primitive", [0.0; 3]);
    let mut look = look_at([0.0; 3], 0);
    editor.grab(ME, &look).unwrap();
    look.forward = [1.0, 0.0, 0.0];
    editor.drag(ME, &look);
    look.origin[1] = 9.0;
    editor.drag(ME, &look);
    editor.grab(ME, &look).unwrap();
    assert_eq!(
        property(&editor, &id, "position").as_deref(),
        Some("(5.000, 9.000, 0.000)")
    );
    editor.undo(ME).unwrap();
    assert_eq!(
        property(&editor, &id, "position").as_deref(),
        Some("(0.000, 0.000, 0.000)")
    );
}

#[test]
fn the_gun_creates_selects_and_deletes() {
    let folder = Folder::new();
    folder.write("Schematics/Box/Box.json", CUBE);
    let mut editor = open(&folder);
    let mut next = 0;
    editor.add_gun(5);
    let look = look_at([0.0; 3], 0);
    let modes = |light, aim| Mode::new(light, aim);
    editor.shoot(ME, 5, modes(true, false), None, &look, 0.0);
    let hud = editor.hud(ME, Some((5, Mode::Create)), None, &look, 1.0);
    assert!(hud.toast.unwrap().contains("No schematic is selected"));
    assert!(editor.hud(ME, None, None, &look, 6.0).is_empty());

    editor.shoot(ME, 5, modes(true, false), Some("Box"), &look, 0.0);
    settle(&mut editor, &mut next);
    let hud = editor.hud(
        ME,
        Some((5, Mode::Delete)),
        Some("Box"),
        &look_at([0.0; 3], 1),
        0.0,
    );
    assert_eq!(hud.mode, Some((Mode::Delete, "BOX".to_owned())));
    assert!(
        hud.object
            .unwrap()
            .contains("SchematicName: <noparse>Box</noparse>")
    );

    // Aiming with the light on at nothing clears the selection.
    editor.shoot(ME, 5, modes(true, true), None, &look, 0.0);
    assert!(editor.selected(ME).is_none());
    editor.shoot(ME, 5, modes(true, true), None, &look_at([0.0; 3], 1), 0.0);
    let id = editor.selected(ME).unwrap().to_owned();
    editor.shoot(ME, 5, modes(false, true), None, &look_at([0.0; 3], 1), 0.0);
    assert!(
        editor.object(&id).is_some(),
        "aiming without the light is safe"
    );
    editor.shoot(ME, 5, modes(false, false), None, &look_at([0.0; 3], 1), 0.0);
    assert!(editor.object(&id).is_none());

    // Backwards from schematics is the last object type.
    editor.next_object(5, false);
    let hud = editor.hud(ME, Some((5, Mode::Create)), None, &look, 0.0);
    assert_eq!(hud.mode, Some((Mode::Create, "PREFAB".to_owned())));
}

#[test]
fn indicators_make_invisible_objects_targets() {
    let folder = Folder::new();
    folder.write(
        "Maps/m.yml",
        "player_spawnpoints:\n  s:\n    roles:\n    - ClassD\n    position: (0, 1, 0)\n",
    );
    let mut editor = open(&folder);
    let mut next = 0;
    editor.load("m").unwrap();
    assert!(settle(&mut editor, &mut next).0.is_empty());
    let look = look_at([0.1, 0.0, 0.0], 0);
    assert_eq!(editor.target(&look), None);
    editor.toggle_indicators();
    assert_eq!(settle(&mut editor, &mut next).0.len(), 2);
    assert_eq!(editor.target(&look).as_deref(), Some("s"));
    editor.toggle_indicators();
    assert_eq!(settle(&mut editor, &mut next).1.len(), 2);
    assert_eq!(editor.target(&look), None);
}

#[test]
fn teleports_and_spawnpoints_move_players() {
    let folder = Folder::new();
    folder.write(
        "Maps/m.yml",
        "player_spawnpoints:\n  s:\n    roles: [ClassD]\n    position: (4, 5, 6)\n    \
         rotation: (0, 90, 0)\nteleports:\n  a:\n    targets: [b]\n    cooldown: 5\n    \
         scale: (2, 2, 2)\n  b:\n    targets: [a]\n    position: (20, 1, 0)\n    \
         rotation: (10, 270, 0)\n",
    );
    let mut editor = open(&folder);
    editor.load("m").unwrap();
    let (position, yaw) = editor.player_spawn("ClassD").unwrap();
    assert_eq!(position, [4.0, 5.0, 6.0]);
    assert!((yaw - 90.0).abs() < 1e-3);
    assert_eq!(editor.player_spawn("Scientist"), None);

    let far = [(ME, [3.0, 0.0, 0.0])];
    let at_a = [(ME, [1.2, 0.0, 0.0])];
    let at_b = [(ME, [20.0, 1.0, 0.0])];
    assert!(editor.enter_teleports(&far, 0.0).is_empty());
    let sent = editor.enter_teleports(&at_a, 1.0);
    assert_eq!((sent.len(), sent[0].position), (1, [20.0, 1.0, 0.0]));
    assert!((sent[0].look[0] - 10.0).abs() < 1e-3 && (sent[0].look[1] - 270.0).abs() < 1e-3);
    assert!(editor.enter_teleports(&at_b, 1.1).is_empty(), "on cooldown");
    assert!(
        editor.enter_teleports(&at_b, 9.0).is_empty(),
        "never left it"
    );
    editor.enter_teleports(&far, 9.1);
    assert_eq!(editor.enter_teleports(&at_b, 9.2).len(), 1);
}

#[test]
fn diff_lists_what_a_save_would_change() {
    let folder = Folder::new();
    folder.write(
        "Maps/m.yml",
        "lights:\n  l:\n    intensity: 1\n  gone:\n    range: 1\n",
    );
    let mut editor = open(&folder);
    editor.load("m").unwrap();
    assert!(editor.diff(None).unwrap().contains("no unsaved"));
    let look = look_at([0.0; 3], 0);
    editor.select(ME, Some("l"), &look).unwrap();
    editor.modify(ME, &["intensity", "3"]).unwrap();
    editor.delete(Some(ME), "gone").unwrap();
    created(&mut editor, "Waypoint", [0.0; 3]);
    let diff = editor.diff(None).unwrap();
    for part in ["~ lights l", "Intensity", "- lights gone", "+ waypoints"] {
        assert!(diff.contains(part), "{part}: {diff}");
    }
}

#[test]
fn the_old_folder_gets_the_new_name() {
    let folder = Folder::new();
    let (old, new) = (folder.0.join("ProjectMER"), folder.0.join("MapEditor"));
    std::fs::create_dir_all(old.join("Maps")).unwrap();
    std::fs::write(old.join("Maps/mine.yml"), "{}").unwrap();
    let editor = MapEditor::open_in(&folder.0);
    assert!(editor.list().contains("mine"));
    assert!(!old.exists() && new.join("README.md").is_file());

    // With both, the new one is used and nothing is moved or overwritten.
    std::fs::create_dir_all(old.join("Maps")).unwrap();
    std::fs::write(old.join("Maps/other.yml"), "{}").unwrap();
    std::fs::write(new.join("README.md"), "changed").unwrap();
    let editor = MapEditor::open_in(&folder.0);
    assert!(editor.list().contains("mine") && !editor.list().contains("other"));
    assert!(old.join("Maps/other.yml").is_file());
    let readme = std::fs::read_to_string(new.join("README.md")).unwrap();
    assert_eq!(readme, "changed");
}

#[test]
fn mesh_names_may_end_like_an_option() {
    let folder = Folder::new();
    let schematics = folder.0.join("Schematics");
    std::fs::create_dir_all(&schematics).unwrap();
    let mesh = |name: &str| {
        let square = "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf 1 2 3 4\n";
        std::fs::write(schematics.join(name), square).unwrap();
    };
    mesh("house.obj");
    mesh("house 2.OBJ");
    let mut editor = MapEditor::open(folder.0.clone());
    let mut run = |text: &str| editor.import_mesh(&text.split(' ').collect::<Vec<_>>());
    assert!(
        run("House 2")
            .unwrap()
            .contains("schematic house 2: 2 triangles -> 1 primitives")
    );
    assert!(run("house 2").unwrap_err().contains("already exists"));
    assert!(
        run("house 2 3 solid overwrite")
            .unwrap()
            .contains("house 2:")
    );
    assert!(run("house.obj 3").unwrap().contains("schematic house:"));
    assert!(run("house big").unwrap_err().contains("\"big\""));
    assert!(run("house -1").unwrap_err().contains("\"-1\""));
    assert!(run("barn 2").unwrap_err().contains("Couldn't find"));
    assert!(run("../house").is_err());
}

#[test]
fn a_locker_is_filled_and_locked_from_commands_and_survives_a_save() {
    let folder = Folder::new();
    let mut editor = open(&folder);
    let mut next = 0;
    let at = floor([0.0; 3], None);
    editor.create(Some(ME), "Locker", &at).unwrap();
    editor.modify(ME, &["lockertype", "Misc"]).unwrap();
    let locker = |editor: &mut MapEditor, next: &mut u32| {
        let (placed, _) = settle(editor, next);
        match placed.into_iter().next().map(|p| p.content) {
            Some(Content::Locker(locker)) => locker,
            other => panic!("no locker: {other:?}"),
        }
    };
    let fresh = locker(&mut editor, &mut next);
    assert_eq!((fresh.kind, fresh.loot, fresh.chambers), (3, None, None));

    // The first change starts from what the locker holds by default.
    editor
        .modify(ME, &["loot", "add", "medkit", "4", "1", "2", "5"])
        .unwrap();
    editor
        .modify(
            ME,
            &["chambers", "2", "permissions", "Checkpoints", "ExitGates"],
        )
        .unwrap();
    editor
        .modify(ME, &["chambers", "3", "open", "true"])
        .unwrap();
    editor
        .modify(ME, &["chambers", "all", "items", "Medkit"])
        .unwrap();
    let edited = locker(&mut editor, &mut next);
    let loot = edited.loot.clone().unwrap();
    assert_eq!(loot[0].item, "Lantern");
    assert_eq!(loot[1], LockerLoot::new("Medkit".into(), 5, 4, 1, 2));
    let chambers = edited.chambers.clone().unwrap();
    let seen: Vec<_> = chambers.iter().map(|c| (c.permissions, c.open)).collect();
    assert_eq!(seen, [(0, false), (3, false), (0, true)]);
    assert!(chambers.iter().all(|c| c.items == ["Medkit"]));

    for bad in [
        &["loot", "add", "nothing"][..],
        &["loot", "add", "Medkit", "-1"],
        &["loot", "remove", "Coin"],
        &["loot"],
        &["chambers", "4", "open", "true"],
        &["chambers", "1", "permissions", "Everything"],
    ] {
        assert!(editor.modify(ME, bad).is_err(), "{bad:?}");
    }

    editor.save("m").unwrap();
    assert_eq!(locker(&mut editor, &mut next), edited);

    // Another type of locker has other compartments.
    let id = {
        let data = editor.library.read_map("m").unwrap();
        data.get("lockers").unwrap().entries()[0].0.clone()
    };
    let look = look_at([0.0; 3], 0);
    editor.select(ME, Some(&id), &look).unwrap();
    editor.modify(ME, &["lockertype", "Medkit"]).unwrap();
    let other = locker(&mut editor, &mut next);
    assert_eq!((other.kind, other.loot, other.chambers), (4, None, None));
}

#[test]
fn a_config_gets_the_options_it_lacks_and_keeps_its_own() {
    let folder = Folder::new();
    folder.write(
        "config.yml",
        "# mine\nauto_select: false\non_round_started:\n- wait:1\nuse_client_side_static_toys: true",
    );
    let editor = open(&folder);
    assert!(!editor.config.auto_select);
    assert_eq!(editor.config.on_round_started, ["wait:1"]);
    assert!(
        editor
            .messages
            .iter()
            .any(|m| m.contains("use_client_side"))
    );
    let path = folder.0.join("config.yml");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("# mine\nauto_select: false\n"));
    assert_eq!(text.matches("auto_select:").count(), 1);
    assert!(text.contains("\non_warhead_detonated: []\n"));
    open(&folder);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);

    let new = Folder::new();
    assert!(open(&new).messages.is_empty());
    assert!(new.0.join("config.yml").exists());
}

#[test]
fn events_run_their_actions_once_each() {
    let folder = Folder::new();
    folder.write("Maps/a.yml", "primitives:\n  p:\n    index: -1\n");
    folder.write(
        "config.yml",
        "on_lcz_decontamination_started:\n- \"load:a,console:/bc 5 Run, now: go\"\n- console:lost: text\n\
         on_warhead_started:\n- console:start\non_warhead_stopped:\n- cs:stop\n\
         on_warhead_detonated:\n- unload:*\n- console:boom\n",
    );
    let mut editor = open(&folder);
    assert!(editor.messages.iter().any(|m| m.contains("in quotes")));
    let mut round = STARTED;
    let mut at = |editor: &mut MapEditor, change: &dyn Fn(&mut Round)| {
        change(&mut round);
        editor.work(round, 0.0);
        editor.work(round, 0.0);
        editor.take_commands()
    };
    assert!(at(&mut editor, &|_| ()).is_empty());
    let said = at(&mut editor, &|r| r.decontaminating = true);
    assert_eq!(said, ["/bc 5 Run, now: go"]);
    assert!(editor.maps.contains_key("a"));
    assert_eq!(at(&mut editor, &|r| r.warhead = true), ["start"]);
    assert_eq!(at(&mut editor, &|r| r.warhead = false), ["stop"]);
    assert_eq!(at(&mut editor, &|r| r.warhead = true), ["start"]);
    let said = at(&mut editor, &|r| (r.warhead, r.detonated) = (false, true));
    assert_eq!(said, ["boom"]);
    assert!(editor.maps.is_empty());
}

#[test]
fn a_changed_map_file_is_loaded_again_unless_it_has_unsaved_changes() {
    let folder = Folder::new();
    folder.write("config.yml", "enable_file_system_watcher: true\n");
    let write = |x: u32, age: u64| {
        folder.write(
            "Maps/a.yml",
            &format!("primitives:\n  p:\n    position: ({x}, 0, 0)\n"),
        );
        let file = std::fs::File::options()
            .write(true)
            .open(folder.0.join("Maps/a.yml"))
            .unwrap();
        file.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(age))
            .unwrap();
    };
    let position = |editor: &MapEditor| {
        let (_, _, entry) = editor.object("p").unwrap();
        entry.get("position").unwrap().text().unwrap().to_owned()
    };
    write(1, 60);
    let mut editor = open(&folder);
    editor.load("a").unwrap();
    editor.work(STARTED, 0.0);
    write(2, 30);
    editor.work(STARTED, 0.5);
    assert_eq!(position(&editor), "(1, 0, 0)");
    editor.work(STARTED, 1.5);
    assert_eq!(position(&editor), "(2, 0, 0)");

    let look = look_at([0.0; 3], 0);
    editor.select(ME, Some("p"), &look).unwrap();
    editor.modify(ME, &["color", "blue"]).unwrap();
    write(3, 0);
    editor.work(STARTED, 3.0);
    assert_eq!(position(&editor), "(2, 0, 0)");
    assert!(editor.messages.iter().any(|m| m.contains("unsaved")));
}

#[test]
fn a_changed_schematic_is_placed_again() {
    let folder = Folder::new();
    let write = |blocks: u32| {
        let block = |id| {
            format!(
                r#"{{"Name":"B","ObjectId":{id},"ParentId":1,"BlockType":1,
                "Scale":{{"x":1,"y":1,"z":1}},"Properties":{{"PrimitiveType":3}}}}"#
            )
        };
        let blocks: Vec<_> = (2..2 + blocks).map(block).collect();
        folder.write(
            "Schematics/S/S.json",
            &format!(r#"{{"RootObjectId":1,"Blocks":[{}]}}"#, blocks.join(",")),
        );
    };
    write(1);
    let mut editor = open(&folder);
    assert!(editor.config.enable_file_system_watcher, "on by default");
    let at = floor([18.0, 100.0, 0.0], Some(0));
    editor.create(None, "S", &at).unwrap();
    let mut next = 0;
    let (placed, _) = settle(&mut editor, &mut next);
    assert_eq!(placed.len(), 1);
    let work = editor.work(STARTED, 10.0);
    assert!(work.jobs.is_empty(), "nothing changed");

    write(3);
    let work = editor.work(STARTED, 10.5);
    assert!(work.jobs.is_empty(), "not looked at yet");
    let work = editor.work(STARTED, 20.0);
    assert_eq!(work.placements().count(), 3);
    let results = (0..3).map(|i| Spawned::Toy(100 + i)).collect();
    let said = editor.finish(work, results);
    assert_eq!(said, ["S schematic has been placed again!"]);

    // A broken file is reported once and what is there stays.
    folder.write("Schematics/S/S.json", "{");
    for now in [30.0, 40.0] {
        let work = editor.work(STARTED, now);
        assert!(work.jobs.is_empty() && work.remove_toys.is_empty());
    }
    let said = |editor: &MapEditor, what: &str| {
        editor.messages.iter().filter(|m| m.contains(what)).count()
    };
    assert_eq!(said(&editor, "JSON errors"), 1);

    // Its animations are a file of their own.
    write(3);
    editor.work(STARTED, 50.0);
    let before = editor.library.read_schematic("S").unwrap();
    folder.write("Schematics/S/S-Animators.json", "{}");
    assert!(!Arc::ptr_eq(
        &before,
        &editor.library.read_schematic("S").unwrap()
    ));
}

#[test]
fn a_model_imported_again_is_placed_again_at_once() {
    let folder = Folder::new();
    folder.write("config.yml", "enable_file_system_watcher: false\n");
    let mesh = "v 0 0 0\nv 4 0 0\nv 4 2 0\nv 0 2 0\nf 1 2 3 4\n";
    folder.write("Schematics/wall.obj", mesh);
    let mut editor = open(&folder);
    let mut next = 0;
    editor.import_mesh(&["wall"]).unwrap();
    let at = floor([18.0, 100.0, 0.0], Some(0));
    editor.create(None, "wall", &at).unwrap();
    let width = |placed: &[Placement]| placed[0].scale[0].max(placed[0].scale[1]);
    let (placed, _) = settle(&mut editor, &mut next);
    assert!((width(&placed) - 4.0).abs() < 0.01, "{placed:?}");

    assert!(editor.import_mesh(&["wall", "0.2"]).is_err());
    assert!(editor.is_settled(Round::default()), "refused");
    editor.import_mesh(&["wall", "0.2", "overwrite"]).unwrap();
    let work = editor.work(Round::default(), 0.0);
    let [(_, pose)] = work.moves[..] else {
        panic!("{work:?}");
    };
    assert!((pose.scale[0].max(pose.scale[1]) - 0.8).abs() < 0.01);
}

#[test]
fn global_coordinates_ignore_the_room() {
    let folder = Folder::new();
    folder.write("config.yml", "use_always_global_coordinates: true\n");
    let mut editor = open(&folder);
    let at = floor([18.0, 100.0, 0.0], Some(0));
    let (id, _) = editor.create(None, "Light", &at).unwrap();
    let (_, _, entry) = editor.object(&id).unwrap();
    let room = entry.get("room").unwrap().text();
    assert_eq!(room, Some("Surface_Undefined_Outside"));
    let position = entry.get("position").unwrap().text().unwrap();
    assert!(position.starts_with("(18.000, 100"), "{position}");
}

#[test]
fn backward_compatibility_separates_blocks_where_they_were() {
    let folder = Folder::new();
    folder.write("config.yml", "backward_compatibility: true\n");
    let block = |id: u32, kind: u32, x: u32| {
        format!(
            r#"{{"Name":"Thing","ObjectId":{id},"ParentId":1,"BlockType":{kind},
            "Position":{{"x":{x},"y":0,"z":0}},"Rotation":{{"x":0,"y":30,"z":0}},
            "Scale":{{"x":1,"y":1,"z":1}},"Properties":{{"DoorType":1,"LockerType":3}}}}"#
        )
    };
    folder.write(
        "Schematics/S/S.json",
        &format!(
            r#"{{"RootObjectId":1,"Blocks":[{},{},{}]}}"#,
            block(2, 30, 1),
            block(3, 7, 2),
            block(4, 1, 3).replace("DoorType\":1", "PrimitiveType\":3"),
        ),
    );
    let mut editor = open(&folder);
    let mut next = 0;
    let at = floor([18.0, 100.0, 0.0], Some(0));
    editor.create(None, "S", &at).unwrap();
    let (mut before, _) = settle(&mut editor, &mut next);
    assert_eq!(before.len(), 3);
    editor.save("m").unwrap();
    let saved = editor.library.read_map("m").unwrap();
    assert!(saved.get("doors").unwrap().get("Thing").is_some());
    assert!(saved.get("lockers").unwrap().get("Thing_2").is_some());
    let (mut after, _) = settle(&mut editor, &mut next);
    let order = |p: &Placement| (p.position[0] * 100.0 + p.position[2] * 1000.0) as i32;
    before.sort_by_key(order);
    after.sort_by_key(order);
    assert_eq!(after.len(), 3, "each block is there once");
    for (a, b) in before.iter().zip(&after) {
        assert_eq!(a.content, b.content);
        assert!((0..3).all(|i| (a.position[i] - b.position[i]).abs() < 2e-3));
        let same: f32 = a.rotation.iter().zip(b.rotation).map(|(a, b)| a * b).sum();
        assert!(same.abs() > 0.9999, "{:?} {:?}", a.rotation, b.rotation);
    }
}

#[test]
fn a_player_blocker_reads_its_roles_from_maps_and_schematics() {
    let folder = Folder::new();
    folder.write(
        "Schematics/S/S.json",
        r#"{"RootObjectId":1,"Blocks":[{"Name":"W","ObjectId":2,"ParentId":1,"BlockType":35,
        "Position":{"x":0,"y":0,"z":0},"Scale":{"x":2,"y":3,"z":1},
        "Properties":{"PrimitiveType":3,"BulletsAllowed":false,"Roles":[1,"Scp173"]}}]}"#,
    );
    let mut editor = open(&folder);
    let mut next = 0;
    let at = floor([18.0, 100.0, 0.0], Some(0));
    editor.create(None, "S", &at).unwrap();
    let blocker = |items_allowed, bullets_allowed, roles: &[&str]| {
        Content::Toy(PlacedKind::Blocker {
            shape: 3,
            items_allowed,
            bullets_allowed,
            roles: roles.iter().map(|r| (*r).to_owned()).collect(),
        })
    };
    let (placed, _) = settle(&mut editor, &mut next);
    assert_eq!(placed[0].content, blocker(true, false, &["1", "Scp173"]));
    let size = placed[0].scale;
    assert!((0..3).all(|i| (size[i] - [2.0, 3.0, 1.0][i]).abs() < 1e-3));

    let (id, _) = editor.create(Some(ME), "PlayerBlocker", &at).unwrap();
    editor.modify(ME, &["roles", "add", "classd"]).unwrap();
    editor.modify(ME, &["itemsallowed", "false"]).unwrap();
    let (placed, _) = settle(&mut editor, &mut next);
    let last = |wanted: &Content| placed.iter().any(|p| p.content == *wanted);
    assert!(last(&blocker(false, true, &["ClassD"])), "{placed:?}");
    let red = |p: &Placement| matches!(p.content, Content::Toy(PlacedKind::Primitive { color, .. }) if color == [1.0, 0.0, 0.0, 0.5]);
    assert!(placed.iter().any(red), "an indicator shows where it is");
    editor.save("m").unwrap();
    let saved = editor.library.read_map("m").unwrap();
    assert!(saved.get("player_blockers").unwrap().get(&id).is_some());
}
