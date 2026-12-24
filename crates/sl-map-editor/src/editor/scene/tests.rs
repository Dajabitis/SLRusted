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
    schematic.place(root, |visit| scene.add(&visit, true, true), &mut skipped);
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
    assert!(scene.tick(&[], 0.0).is_empty());

    scene.use_button(button, "OnInteraction", USER, 0, 0.0);
    scene.tick(&[], 0.1);
    assert_eq!(commands(&mut scene), ["no"]);
    assert!(!scene.allows(button, 0) && scene.allows(button, KEYCARD));

    scene.use_button(button, "OnInteraction", USER, KEYCARD, 0.1);
    scene.tick(&[], 0.2);
    let changed = scene.tick(&[], 0.45);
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
        scene.tick(&[], now);
    }
    assert!((1.4..1.7).contains(&now), "{now}");
    let ran = scene.commands.drain(..).next();
    assert_eq!(ran, Some(("bc 5 hi [p_id]".to_owned(), Some(USER))));
    let changed = scene.tick(&[], now + 0.1);
    let red = |p: &Placement| {
        matches!(p.content, Content::Toy(PlacedKind::Primitive { color, .. })
            if color == [1.0, 0.0, 0.0, 1.0])
    };
    assert!(red(&changed[0].1) && (changed[0].1.position[1] - 106.0).abs() < 1e-3);
    scene.tick(&[], now + 0.2);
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
        scene.tick(&at(x), 0.0);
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
