//! `WallableSmallNodeRoomConnector.ServerDetectWalls` against the official server: the HCZ
//! BreakableDoor wall panels (`_syncBitmask`) must match the oracle for the same seed. Needs the
//! extracted data and an oracle dump (`data/oracle-12345/`); skipped otherwise.

use std::collections::HashMap;
use std::path::Path;

use sl_game::collision::{build_collisions, detect_connector_walls};
use sl_game::map::map_objects;
use sl_mapgen::{MapGenData, MapGenerator};
use sl_physics::data::ColliderFile;

#[test]
fn hcz_door_wall_panels_match_the_official_server() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let paths = [
        root.join("schema/schema.json"),
        root.join("world/identities.json"),
        root.join("world/mapgen.json"),
        root.join("world/colliders.json"),
    ];
    let oracle_dir = root.join("oracle-12345");
    let map_path = oracle_dir.join("map_12345.json");
    let spawns_path = oracle_dir.join("spawns.json");
    if paths.iter().any(|p| !p.exists()) || !map_path.exists() || !spawns_path.exists() {
        eprintln!("skipped: extracted data or oracle-12345 dump missing");
        return;
    }
    let schema = std::sync::Arc::new(sl_proto::Schema::load(&paths[0]).unwrap());
    let templates = sl_proto::Templates::load(&schema, &paths[1]).unwrap();
    let facility = MapGenerator::new(&MapGenData::load(&paths[2]).unwrap())
        .unwrap()
        .generate(12345);
    let (objects, _) = map_objects(&facility, &templates);
    let owners: HashMap<(usize, String), u32> = objects
        .iter()
        .enumerate()
        .map(|(i, o)| ((o.instance, o.path.clone()), 100 + i as u32))
        .collect();
    let data = ColliderFile::load(&paths[3]).unwrap();
    let (mut world, _) = build_collisions(&data, &facility, &owners, Default::default()).unwrap();
    let detected = detect_connector_walls(&data, &facility, &owners, &mut world);

    // The oracle's wallable HCZ doors: (world position, bitmask).
    let map: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&map_path).unwrap()).unwrap();
    let spawns: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&spawns_path).unwrap()).unwrap();
    let bitmask_of: HashMap<u64, u8> = spawns["spawned"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|o| {
            let net_id = o["net_id"].as_u64()?;
            let behaviour = o["behaviours"].as_array()?.iter().find(|b| {
                b["script"]
                    .as_str()
                    .is_some_and(|s| s.contains("WallableSmallNodeRoomConnector"))
            })?;
            let initial = behaviour["initial"].as_str()?;
            let bytes = hex_to_bytes(initial);
            // serialize_component: length byte, then the _syncBitmask value.
            Some((net_id, *bytes.get(1)?))
        })
        .collect();
    let mut expected: Vec<([f32; 3], u8)> = Vec::new();
    for identity in map["identities"].as_array().unwrap() {
        // HCZ BreakableDoor connector prefab asset id.
        if identity["asset_id"].as_u64() != Some(2295511789) {
            continue;
        }
        let Some(&bitmask) = bitmask_of.get(&identity["net_id"].as_u64().unwrap()) else {
            continue;
        };
        let p: Vec<f32> = identity["position"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap() as f32)
            .collect();
        expected.push(([p[0], p[1], p[2]], bitmask));
    }
    assert!(!expected.is_empty(), "oracle has no wallable HCZ doors");

    // Match each detected door to the oracle door at the same position.
    let connector_positions: HashMap<u32, [f32; 3]> = facility
        .connectors
        .iter()
        .enumerate()
        .filter_map(|(index, c)| {
            let instance = facility.rooms.len() + index;
            let net_id = owners.get(&(instance, c.prefab.clone())).copied()?;
            Some((net_id, c.position))
        })
        .collect();
    let mut problems = Vec::new();
    let mut matched = 0;
    for (net_id, bitmask) in &detected {
        let Some(&position) = connector_positions.get(net_id) else {
            continue;
        };
        let found = expected
            .iter()
            .find(|(p, _)| (0..3).all(|k| (p[k] - position[k]).abs() < 0.05));
        match found {
            Some((_, want)) => {
                matched += 1;
                if want != bitmask {
                    problems.push(format!(
                        "door at {position:?}: bitmask {bitmask}, official {want}"
                    ));
                }
            }
            None => problems.push(format!("door at {position:?} not in the oracle")),
        }
    }
    assert_eq!(
        matched,
        expected.len(),
        "matched {matched} of {} oracle wallable doors",
        expected.len()
    );
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    eprintln!("{} wallable HCZ doors match the official bitmask", matched);
}

fn hex_to_bytes(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .filter_map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}
