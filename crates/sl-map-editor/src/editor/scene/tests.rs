use super::*;
use crate::files::animator;
use crate::files::schematic::Schematic;

/// A gate opened by a button, like SL-CustomObjects exports it.
const JSON: &str = r##"{"RootObjectId":1,"Blocks":[
    {"Name":"Frame","ObjectId":2,"ParentId":1,"Scale":{"x":2,"y":2,"z":2},"BlockType":0,
     "AnimatorName":"Gate"},
    {"Name":"Panel","ObjectId":3,"ParentId":2,"Scale":{"x":1,"y":1,"z":1},"BlockType":1,
     "Properties":{"PrimitiveType":3,"Color":"FFFFFFFF","PrimitiveFlags":3,"Static":true}},
    {"Name":"Button","ObjectId":4,"ParentId":1,"Scale":{"x":1,"y":1,"z":1},"BlockType":9,
     "Properties":{"Permissions":1,"ActionEvents":[
        {"Id":"OnInteracted","Actions":[
            {"Type":1,"TargetId":2,"Param":"Parameters/Switch","ParamType":9},
            {"Type":0,"Value":"bc 5 hi [p_id]","ActionDelay":1},
            {"Type":3,"TargetId":3,"BlockType":1,"Param":"Color","Value":"FF0000FF"},
            {"Type":4,"TargetId":2}]},
        {"Id":"OnAccessDenied","Actions":[{"Type":0,"Value":"no"}]}]}},
    {"Name":"Zone","ObjectId":5,"ParentId":1,"Position":{"x":10,"y":0,"z":0},
     "Scale":{"x":2,"y":2,"z":2},"BlockType":39,
     "Properties":{"PrimitiveType":3,"TargetType":1,"ActionEvents":[
        {"Id":"OnTriggerEnter","Actions":[{"Type":0,"Value":"in"}]},
        {"Id":"OnTriggerStay","Actions":[{"Type":0,"Value":"stay"}]},
        {"Id":"OnTriggerExit","Actions":[{"Type":0,"Value":"out"}]}]}}]}"##;

const ANIMATORS: &str = r#"{"Gate":{"Parameters":[{"Name":"Switch","Type":9}],
    "DefaultState":"Closed",
    "States":[
        {"Name":"Closed","Speed":1,"Transitions":[{"Destination":"Opening",
            "Conditions":[{"Parameter":"Switch","Mode":1}]}]},
        {"Name":"Opening","Clip":"Open","Speed":1,"Transitions":[]}],
    "Clips":[{"Name":"Open","Length":1,"Curves":[{"Path":"Panel","Target":"Transform",
        "Property":"m_LocalPosition.y","Keys":[
            {"Time":0,"Value":0,"OutTangent":3},{"Time":1,"Value":3,"InTangent":3}]}]}]}}"#;

const KEYCARD: u16 = 1;
const USER: User = 7;

fn scene() -> (Scene, Vec<Placement>) {
    let mut schematic = Schematic::parse(JSON).unwrap();
    schematic.animators = animator::parse(ANIMATORS).unwrap();
    assert!(schematic.is_lively(false));
    let root = Transform::new([0.0, 100.0, 0.0], [0.0, 0.0, 0.0, 1.0], [1.0; 3]);
    let mut scene = Scene::new(root);
    let mut skipped = Default::default();
    schematic.place(root, 0, |visit| scene.add(&visit, true, true), &mut skipped);
    assert!(skipped.is_empty(), "{skipped:?}");
    scene.start();
    let placements = scene.placements(0);
    (scene, placements)
}

fn place_of(placements: &[Placement], pick: fn(&PlacedKind) -> bool) -> usize {
    let is = |p: &Placement| matches!(&p.content, Content::Toy(kind) if pick(kind));
    placements.iter().position(is).unwrap()
}

fn commands(scene: &mut Scene) -> Vec<String> {
    scene.commands.drain(..).map(|(text, _)| text).collect()
}

#[test]
fn a_button_opens_an_animated_gate_and_runs_its_actions_in_turn() {
    let (mut scene, placements) = scene();
    let panel = place_of(&placements, |k| matches!(k, PlacedKind::Primitive { .. }));
    let button = place_of(&placements, |k| {
        matches!(k, PlacedKind::Interactable { .. })
    });
    // Clients would never see a static toy move.
    assert!(!placements[panel].is_static);
    assert!(scene.tick(&[], &[], 0.0).is_empty());

    scene.use_button(button, "OnInteraction", USER, 0, 0.0);
    scene.tick(&[], &[], 0.1);
    assert_eq!(commands(&mut scene), ["no"]);
    assert!(!scene.allows(button, 0) && scene.allows(button, KEYCARD));

    scene.use_button(button, "OnInteraction", USER, KEYCARD, 0.1);
    scene.tick(&[], &[], 0.2);
    let changed = scene.tick(&[], &[], 0.45);
    let [(part, moved)] = &changed[..] else {
        panic!("{changed:?}");
    };
    assert_eq!(*part, panel);
    // A quarter of the way up the 3 m, under a parent twice as large.
    assert!((moved.position[1] - 101.5).abs() < 1e-3, "{moved:?}");
    assert!(commands(&mut scene).is_empty(), "the delay has not passed");

    let mut now = 0.45;
    while scene.commands.is_empty() {
        now += 0.1;
        scene.tick(&[], &[], now);
    }
    assert!((1.4..1.7).contains(&now), "{now}");
    let ran = scene.commands.drain(..).next();
    assert_eq!(ran, Some(("bc 5 hi [p_id]".to_owned(), Some(USER))));
    let changed = scene.tick(&[], &[], now + 0.1);
    let red = |p: &Placement| {
        matches!(p.content, Content::Toy(PlacedKind::Primitive { color, .. })
            if color == [1.0, 0.0, 0.0, 1.0])
    };
    assert!(red(&changed[0].1) && (changed[0].1.position[1] - 106.0).abs() < 1e-3);
    scene.tick(&[], &[], now + 0.2);
    assert_eq!(scene.removed, [panel]);
    assert_eq!(scene.placements(0).len(), 1);
    assert_eq!(scene.messages, [""; 0]);
}

#[test]
fn a_trigger_follows_a_player_in_and_out() {
    let (mut scene, _) = scene();
    let at = |x: f32| [(USER, [x, 100.0, 0.0])];
    for (x, expected) in [
        (0.0, ""),
        (10.0, "in"),
        (10.5, "stay"),
        (20.0, "out"),
        (20.0, ""),
    ] {
        scene.tick(&at(x), &[], 0.0);
        let before = commands(&mut scene);
        // What a trigger starts runs on the next tick.
        scene.run_actions(0.0);
        assert!(before.is_empty(), "{before:?}");
        assert_eq!(commands(&mut scene).join(" "), expected, "at {x}");
    }
    // Round shapes: the corner of the box is outside the sphere.
    let zone = Transform::new([0.0; 3], [0.0, 0.0, 0.0, 1.0], [1.0; 3]);
    let corner = [1.1, 0.0, 1.1];
    assert!(reaches(3, &zone, [2.0; 3], corner));
    assert!(!reaches(0, &zone, [2.0; 3], corner));
    assert!(reaches(0, &zone, [2.0; 3], [1.2, 0.0, 0.0]));
    assert!(reaches(1, &zone, [1.0, 3.0, 1.0], [0.0, 3.9, 0.0]));
    assert!(!reaches(1, &zone, [1.0, 3.0, 1.0], [0.0, 4.1, 0.0]));
}

/// Two connected zones, the second with a door that never hides, and a culling parent.
const CULLED: &str = r##"{"RootObjectId":1,"Blocks":[
    {"Name":"Near","ObjectId":2,"ParentId":1,"Scale":{"x":1,"y":1,"z":1},"BlockType":41,
     "Properties":{"ColliderShape":1,"ColliderSize":{"x":5,"y":5,"z":5},"ObjectPerSpawn":1,
        "ConnectedZones":[3]}},
    {"Name":"Far","ObjectId":3,"ParentId":1,"Position":{"x":100,"y":0,"z":0},
     "Scale":{"x":1,"y":1,"z":1},"BlockType":41,"Properties":{"ColliderShape":0,
        "ColliderSize":{"x":4,"y":4,"z":4}}},
    {"Name":"A","ObjectId":4,"ParentId":2,"Scale":{"x":1,"y":1,"z":1},"BlockType":1,
     "Properties":{"PrimitiveType":3,"Color":"FFFFFFFF","PrimitiveFlags":3}},
    {"Name":"B","ObjectId":5,"ParentId":4,"Scale":{"x":1,"y":1,"z":1},"BlockType":1,
     "Properties":{"PrimitiveType":3,"Color":"FFFFFFFF","PrimitiveFlags":3}},
    {"Name":"C","ObjectId":6,"ParentId":3,"Scale":{"x":1,"y":1,"z":1},"BlockType":1,
     "Properties":{"PrimitiveType":3,"Color":"FFFFFFFF","PrimitiveFlags":3}},
    {"Name":"Door","ObjectId":7,"ParentId":3,"Scale":{"x":1,"y":1,"z":1},"BlockType":30},
    {"Name":"Box","ObjectId":8,"ParentId":1,"Rotation":{"x":0,"y":90,"z":0},
     "Scale":{"x":2,"y":2,"z":2},"BlockType":36,
     "Properties":{"BoundsSize":{"x":10,"y":4,"z":6}}},
    {"Name":"Inner","ObjectId":9,"ParentId":8,"Scale":{"x":1,"y":1,"z":1},"BlockType":1,
     "Properties":{"PrimitiveType":3,"Color":"FFFFFFFF","PrimitiveFlags":3}}]}"##;

#[test]
fn zones_show_their_blocks_to_those_who_are_near() {
    let schematic = Schematic::parse(CULLED).unwrap();
    assert!(schematic.is_lively(false));
    let root = Transform::new([0.0; 3], [0.0, 0.0, 0.0, 1.0], [1.0; 3]);
    let mut scene = Scene::new(root);
    schematic.place(
        root,
        0,
        |v| scene.add(&v, true, true),
        &mut Default::default(),
    );
    scene.start();
    let placements = scene.placements(0);
    let part = |id: i64| scene.nodes[scene.by_id[&id]].part.unwrap();
    let (a, b, c) = (part(4), part(5), part(6));
    let hidden: Vec<_> = (0..placements.len())
        .filter(|i| placements[*i].hidden)
        .collect();
    let mut expected = vec![a, b, c];
    expected.sort_unstable();
    assert_eq!(hidden, expected);

    let parent = &placements[part(8)];
    let Content::CullingParent { size } = parent.content else {
        panic!("{parent:?}")
    };
    // Turned with the block, but not scaled by it.
    for (got, wanted) in size.into_iter().zip([6.0, 4.0, 10.0]) {
        assert!((got - wanted).abs() < 1e-3, "{size:?}");
    }
    assert_eq!(placements[part(9)].parent, Some(part(8)));

    let mut at = |view: View, now: f64| {
        scene.tick(&[], &[(USER, view)], now);
        let mut sights = std::mem::take(&mut scene.sights);
        sights.sort_unstable();
        sights
    };
    let sorted = |mut v: Vec<(usize, User, bool)>| {
        v.sort_unstable();
        v
    };
    let away = View::From([50.0, 0.0, 0.0]);
    assert!(at(away, 0.0).is_empty());
    // One block a tick, and the connected zone at once.
    let near = View::From([4.0, 0.0, 0.0]);
    assert_eq!(
        at(near, 1.0),
        sorted(vec![(a, USER, true), (c, USER, true)])
    );
    assert_eq!(at(near, 2.0), [(b, USER, true)]);
    assert!(at(near, 3.0).is_empty());
    // Coming back in time keeps them.
    assert!(at(away, 4.0).is_empty());
    assert!(at(near, 50.0).is_empty());
    assert!(at(View::Nowhere, 60.0).is_empty());
    assert!(at(away, 119.0).is_empty());
    let gone = vec![(a, USER, false), (b, USER, false), (c, USER, false)];
    assert_eq!(at(away, 120.0), sorted(gone));
    // The far zone brings only its own.
    assert_eq!(at(View::From([101.0, 0.0, 0.0]), 121.0), [(c, USER, true)]);
    assert_eq!(scene.viewers_of(c), [USER]);
    assert!(scene.viewers_of(a).is_empty());
}

#[test]
fn only_a_sheared_primitive_keeps_its_parents() {
    let json = r##"{"RootObjectId":1,"Blocks":[
        {"Name":"Stretch","ObjectId":2,"ParentId":1,"Position":{"x":1,"y":0,"z":0},
         "Scale":{"x":3,"y":1,"z":1},"BlockType":0},
        {"Name":"Turned","ObjectId":3,"ParentId":2,"Rotation":{"x":0,"y":0,"z":30},
         "Scale":{"x":1,"y":2,"z":1},"BlockType":1,
         "Properties":{"PrimitiveType":5,"Color":"FFFFFFFF","PrimitiveFlags":3}},
        {"Name":"Below","ObjectId":4,"ParentId":3,"Position":{"x":0,"y":1,"z":0},
         "Rotation":{"x":0,"y":0,"z":20},"Scale":{"x":1,"y":1,"z":1},"BlockType":1,
         "Properties":{"PrimitiveType":5,"Color":"FFFFFFFF","PrimitiveFlags":3}},
        {"Name":"Straight","ObjectId":5,"ParentId":2,"Scale":{"x":1,"y":2,"z":1},"BlockType":1,
         "Properties":{"PrimitiveType":5,"Color":"FFFFFFFF","PrimitiveFlags":3}}]}"##;
    let schematic = Schematic::parse(json).unwrap();
    let root = |y| Transform::new([0.0, y, 0.0], [0.0, 0.0, 0.0, 1.0], [1.0; 3]);
    assert!(schematic.is_sheared(root(0.0)) && !schematic.is_lively(true));
    let mut scene = Scene::new(root(0.0));
    let visit = |visit: Visit| scene.add(&visit, true, true);
    schematic.place(root(0.0), 0, visit, &mut Default::default());
    scene.start();
    let placements = scene.placements(4);
    // The invisible one comes first, and only the straight one is by itself.
    let flags = |p: &Placement| match p.content {
        Content::Toy(PlacedKind::Primitive { flags, .. }) => flags,
        _ => panic!("not a primitive"),
    };
    assert_eq!(
        placements.iter().map(flags).collect::<Vec<_>>(),
        [0, 3, 3, 3]
    );
    let parents: Vec<_> = placements.iter().map(|p| p.parent).collect();
    let straight = placements.iter().position(|p| p.scale == [3.0, 2.0, 1.0]);
    assert_eq!(parents[0], None);
    assert_eq!(parents[straight.unwrap()], None);
    assert_eq!(parents.iter().filter(|p| **p == Some(4)).count(), 1);
    assert_eq!(parents.iter().flatten().count(), 2);
    assert!(
        placements
            .iter()
            .all(|p| p.local.is_some() == p.parent.is_some())
    );

    // Moved with everything else, they stay where they are under their parents.
    scene.place(root(5.0));
    let moved = scene.placements(4);
    for (before, after) in placements.iter().zip(&moved) {
        assert_eq!(before.local, after.local);
        assert!((after.position[1] - before.position[1] - 5.0).abs() < 1e-5);
    }
}
