//! Seasonal clutter holders (`ClutterSpawner`) are destroyed on a normal (no-holiday) map, so their
//! colliders must not act as invisible barriers. Needs the extracted data; skipped otherwise.

use std::collections::HashMap;
use std::path::Path;

use sl_game::collision::build_collisions;
use sl_game::map::map_objects;
use sl_mapgen::{MapGenData, MapGenerator};
use sl_physics::data::ColliderFile;

#[test]
fn seasonal_clutter_colliders_are_absent() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let paths = [
        root.join("schema/schema.json"),
        root.join("world/identities.json"),
        root.join("world/mapgen.json"),
        root.join("world/colliders.json"),
    ];
    if paths.iter().any(|p| !p.exists()) {
        eprintln!("skipped: extracted data missing");
        return;
    }
    let schema = std::sync::Arc::new(sl_proto::Schema::load(&paths[0]).unwrap());
    let templates = sl_proto::Templates::load(&schema, &paths[1]).unwrap();
    let mapgen = MapGenData::load(&paths[2]).unwrap();
    let facility = MapGenerator::new(&mapgen).unwrap().generate(12345);
    let (objects, _) = map_objects(&facility, &templates);
    let owners: HashMap<(usize, String), u32> = objects
        .iter()
        .enumerate()
        .map(|(i, o)| ((o.instance, o.path.clone()), 100 + i as u32))
        .collect();
    let data = ColliderFile::load(&paths[3]).unwrap();

    // No collider may live under a seasonal clutter holder subtree. The holder paths are recorded
    // by the extractor's ClutterSpawner detection; here we check the known seasonal holder names
    // that appear in the room prefabs (SeasonalStaticLit/Unlit, Class D Cells Halloween/Christmas).
    let seasonal_markers = [
        "SeasonalStaticLit",
        "SeasonalStaticUnlit",
        "Class D Cells Halloween",
        "Class D Cells Christmas",
    ];
    let mut seasonal_colliders = 0;
    for (key, colliders) in &data.prefabs {
        if !key.starts_with("room:") {
            continue;
        }
        for c in colliders {
            if seasonal_markers.iter().any(|m| c.path.contains(m)) {
                seasonal_colliders += 1;
            }
        }
    }
    assert_eq!(
        seasonal_colliders, 0,
        "{seasonal_colliders} seasonal clutter colliders remain in the normal map"
    );

    // The collision world builds and the EZ_Cafeteria seasonal box is gone: a ray through where the
    // SeasonalStaticLit box used to sit must not hit it.
    let (world, missing) = build_collisions(&data, &facility, &owners, Default::default()).unwrap();
    assert!(missing.is_empty(), "{missing:?}");
    // Find an EZ_Cafeteria room instance and confirm no collider path under its seasonal holders.
    let cafeteria = facility.rooms.iter().find(|r| r.prefab == "EZ_Cafeteria");
    if let Some(room) = cafeteria {
        let key = format!("room:{}", room.room);
        let colliders = data.prefabs.get(&key).expect("EZ_Cafeteria colliders");
        assert!(
            !colliders.iter().any(|c| c.path.contains("Seasonal")),
            "EZ_Cafeteria still has seasonal colliders"
        );
    }
    eprintln!(
        "seasonal clutter colliders absent; world has {} colliders",
        world.instances().len()
    );
}
