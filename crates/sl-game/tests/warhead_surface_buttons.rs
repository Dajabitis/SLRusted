//! `AlphaWarheadOutsitePanel.Start` moves the panel, but not its start button and card reader.
//! Needs the extracted data. The expected places are those of the buttons' own colliders.

mod scp_fixtures;

use std::path::PathBuf;

use sl_game::geometry::{add, rotate, sqr_distance};
use sl_game::map::{apply_spawn_state, map_objects};
use sl_game::warhead::ACTIVATION_PANEL;
use sl_mapgen::{MapGenData, MapGenerator};
use sl_proto::{Schema, Templates};

#[test]
fn surface_buttons_stay_where_their_colliders_are() {
    let root = std::env::var_os("SLRUSTED_TEST_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"));
    let files = [
        "schema/schema.json",
        "world/identities.json",
        "world/mapgen.json",
        "world/colliders.json",
    ]
    .map(|f| root.join(f));
    if files.iter().any(|f| !f.exists()) {
        scp_fixtures::missing("extracted schema, identities, mapgen and colliders are required");
        return;
    }
    let schema = Schema::load(&files[0]).unwrap();
    let templates = Templates::load(&schema, &files[1]).unwrap();
    let facility = MapGenerator::new(&MapGenData::load(&files[2]).unwrap())
        .unwrap()
        .generate(12345);
    let colliders: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&files[3]).unwrap()).unwrap();

    let (mut objects, _) = map_objects(&facility, &templates);
    apply_spawn_state(&schema, &mut objects, &mut 0).unwrap();
    let panel = objects
        .iter()
        .find(|o| o.template.behaviour_index(ACTIVATION_PANEL).is_some())
        .expect("the surface has the warhead's panel");
    let room = &facility.rooms[panel.instance];
    let in_room = colliders["prefabs"]
        .as_object()
        .unwrap()
        .values()
        .flat_map(|list| list.as_array().unwrap());
    let in_room: Vec<_> = in_room
        .filter_map(|c| {
            let path = c["path"].as_str()?;
            path.starts_with(&room.prefab).then_some((path, c))
        })
        .collect();

    let buttons = &panel.template.colliders;
    assert_eq!(buttons.len(), 2, "the start button and the card reader");
    for button in buttons {
        let (_, collider) = in_room
            .iter()
            .find(|(path, _)| path.ends_with(&button.path))
            .unwrap_or_else(|| panic!("collider of {}", button.path));
        let local = [3, 7, 11].map(|i| collider["matrix"][i].as_f64().unwrap() as f32);
        let expected = add(room.position, rotate(room.rotation, local));
        let point = add(
            panel.world_position,
            rotate(panel.world_rotation, button.point),
        );
        // `VerificationOffset` may lie a little beside the collider.
        assert!(
            sqr_distance(point, expected) < 0.3 * 0.3,
            "{} is at {point:?}, its collider at {expected:?}",
            button.path
        );
    }
}
