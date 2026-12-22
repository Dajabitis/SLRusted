//! The spawn message of an object nested in a room carries its local pose under its parent.
//! 14.2.9's `StaticBaker` reparented doors and glass to a world-space root; in 15.0
//! `StaticBaker.OnGenerationStage` no longer extracts anything, so the original server sends
//! the prefab's own local position, rotation and scale (Class-D cell doors, elevator doors and
//! breakable glass were placed far outside their rooms before).

mod scp_fixtures;

use std::path::PathBuf;
use std::sync::Arc;

use sl_game::map::map_objects;
use sl_mapgen::{MapGenData, MapGenerator};
use sl_proto::{Schema, Templates};

fn data_dir() -> PathBuf {
    std::env::var_os("SLRUSTED_TEST_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"))
}

fn close(a: &[f32], b: &[f32]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-3)
}

/// The prefab-local pose of a nested identity, read straight from the extracted JSON.
fn raw_local_pose(identities: &serde_json::Value, root: &str, path: &str) -> ([f32; 3], [f32; 3]) {
    let nested = identities["nested"].as_array().expect("nested identities");
    let entry = nested
        .iter()
        .find(|n| n["root"] == root && n["path"] == path)
        .unwrap_or_else(|| panic!("nested identity {root}/{path}"));
    let vec3 = |key: &str| -> [f32; 3] {
        let v = entry[key].as_array().expect(key);
        std::array::from_fn(|i| v[i].as_f64().expect("number") as f32)
    };
    (vec3("local_position"), vec3("local_scale"))
}

#[test]
fn nested_room_objects_spawn_with_their_local_pose() {
    let root = data_dir();
    let files = [
        "schema/schema.json",
        "world/identities.json",
        "world/mapgen.json",
    ]
    .map(|f| root.join(f));
    if files.iter().any(|f| !f.exists()) {
        scp_fixtures::missing("extracted schema, identities and mapgen are required");
        return;
    }
    let schema = Arc::new(Schema::load(&files[0]).unwrap());
    let templates = Templates::load(&schema, &files[1]).unwrap();
    let identities: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&files[1]).unwrap()).unwrap();
    let facility = MapGenerator::new(&MapGenData::load(&files[2]).unwrap())
        .unwrap()
        .generate(12345);
    let (objects, _) = map_objects(&facility, &templates);

    // A Class-D cell door and the room's breakable glass (when it has any): both sit in the
    // room prefab, far from the world origin once the room is placed.
    let cell = "LCZ_ClassDSpawn/NewDoors/Prison BreakableDoor (14)";
    let (local_position, local_scale) = raw_local_pose(&identities, "LCZ_ClassDSpawn", cell);
    let door = objects
        .iter()
        .find(|o| o.path == cell)
        .expect("the Class-D cell door is spawned");
    assert!(
        close(&door.object.position, &local_position),
        "cell door spawns at {:?}, its local position is {local_position:?}",
        door.object.position
    );
    assert!(close(&door.object.scale, &local_scale));
    assert!(
        door.world_position
            .iter()
            .zip(&door.object.position)
            .any(|(world, local)| (world - local).abs() > 10.0),
        "the room is placed away from its prefab origin, so world and local poses differ"
    );

    // Every nested object of every room: the spawn pose is the template's local pose.
    let nested: Vec<_> = objects.iter().filter(|o| o.source_key.is_some()).collect();
    assert!(nested.len() > 300, "{} nested objects", nested.len());
    for o in nested {
        let (position, scale) = {
            let key = o.source_key.as_deref().expect("room identity");
            let entry = identities["nested"]
                .as_array()
                .unwrap()
                .iter()
                .find(|n| n["path"] == o.path.as_str() && n["source_key"] == key)
                .unwrap_or_else(|| panic!("nested identity {} ({key})", o.path));
            let v = |k: &str| -> [f32; 3] {
                let a = entry[k].as_array().unwrap();
                std::array::from_fn(|i| a[i].as_f64().unwrap() as f32)
            };
            (v("local_position"), v("local_scale"))
        };
        assert!(
            close(&o.object.position, &position) && close(&o.object.scale, &scale),
            "{} spawns at {:?} scale {:?}; local pose is {position:?} scale {scale:?}",
            o.path,
            o.object.position,
            o.object.scale
        );
    }
}
