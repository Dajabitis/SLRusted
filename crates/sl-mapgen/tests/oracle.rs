//! Differential test against maps dumped by the official server (`tools/oracle-plugin`).
//!
//! Needs locally generated data, so it is skipped when either input is missing:
//!   data/world/mapgen.json   (tools/asset-extract)
//!   data/oracle/map_*.json   (SLOracle plugin on the official dedicated server)

use std::path::{Path, PathBuf};

use serde::Deserialize;
use sl_mapgen::connectors::spawn_connectors;
use sl_mapgen::generator::RoomIdentifier;
use sl_mapgen::{Facility, MapGenData, MapGenerator, SpawnedRoom};

#[derive(Deserialize)]
struct OracleMap {
    seed: i32,
    rooms: Vec<OracleRoom>,
    identities: Vec<OracleIdentity>,
}

#[derive(Deserialize)]
struct OracleIdentity {
    scene_id: String,
    asset_id: u32,
    object: String,
    position: [f32; 3],
    rotation: [f32; 4],
}

#[derive(Deserialize)]
struct OracleRoom {
    object: String,
    position: [f32; 3],
    rotation: [f32; 4],
}

/// Rotations go through Quaternion.Euler on both sides, but not with bit-identical trig.
const ROTATION_TOLERANCE: f32 = 1e-5;
/// Unity composes transforms with f32 matrices; ours goes through a different chain.
const POSITION_TOLERANCE: f32 = 1e-2;
/// Room sub-identities get small sequential asset ids; prefab asset ids are hashes far above this.
const ROOM_ASSET_ID_LIMIT: u32 = 1_000_000;

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn oracle_maps() -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(data_dir().join("oracle")) else {
        return Vec::new();
    };
    let mut maps: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("map_") && n.ends_with(".json"))
        })
        .collect();
    maps.sort();
    maps
}

fn same_rotation(a: [f32; 4], b: [f32; 4]) -> bool {
    // q and -q describe the same rotation.
    let close = |sign: f32| {
        a.iter()
            .zip(b)
            .all(|(x, y)| (x - sign * y).abs() <= ROTATION_TOLERANCE)
    };
    close(1.0) || close(-1.0)
}

fn describe(r: &RoomIdentifier) -> String {
    format!("{} at {:?} rot {:?}", r.object, r.position, r.rotation)
}

#[test]
fn layouts_match_official_server() {
    let mapgen_path = data_dir().join("world/mapgen.json");
    let maps = oracle_maps();
    if !mapgen_path.exists() || maps.is_empty() {
        eprintln!("skipped: need data/world/mapgen.json and data/oracle/map_*.json");
        return;
    }
    let data = MapGenData::load(&mapgen_path).expect("mapgen.json");
    let generator = MapGenerator::new(&data).expect("atlases");

    let mut failures = Vec::new();
    let mut control_mismatches = 0;
    let mut identities_checked = 0;
    let mut connectors_exact = 0;
    let mut connector_control_mismatches = 0;
    let mut connectors_unseeded = 0;
    let mut max_position_error: f32 = 0.0;
    for path in &maps {
        let oracle: OracleMap =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        // Negative control: a neighbouring seed must not reproduce this layout.
        if !compare(
            &generator
                .generate(oracle.seed.wrapping_add(1))
                .room_identifiers(&data),
            &oracle,
        )
        .is_empty()
        {
            control_mismatches += 1;
        }
        let facility = generator.generate(oracle.seed);
        let mut problems = facility.warnings.clone();
        let identifiers = facility.room_identifiers(&data);
        problems.extend(compare(&identifiers, &oracle));
        let (checked, error, identity_problems) = compare_identities(&facility.rooms, &oracle);
        identities_checked += checked;
        let (stats, connector_problems) = compare_connectors(&facility, &data, &oracle);
        // Negative control: same rooms, connectors drawn with another seed, must not match.
        let mut reseeded = facility.clone();
        reseeded.connectors = spawn_connectors(&data, &facility.rooms, oracle.seed.wrapping_add(1));
        if !compare_connectors(&reseeded, &data, &oracle).1.is_empty() {
            connector_control_mismatches += 1;
        }
        connectors_exact += stats.0;
        connectors_unseeded += stats.1;
        problems.extend(connector_problems);
        max_position_error = max_position_error.max(error);
        problems.extend(identity_problems);
        if !problems.is_empty() {
            problems.truncate(6);
            failures.push(format!(
                "seed {} ({} generated / {} expected):\n    {}",
                oracle.seed,
                identifiers.len(),
                oracle.rooms.len(),
                problems.join("\n    ")
            ));
        }
    }

    assert_eq!(
        control_mismatches,
        maps.len(),
        "the comparison is not sensitive to the seed"
    );
    assert_eq!(
        connector_control_mismatches,
        maps.len(),
        "the connector comparison is not sensitive to the connector seed"
    );
    assert!(
        failures.is_empty(),
        "{} of {} seeds differ:\n{}",
        failures.len(),
        maps.len(),
        failures.join("\n")
    );
    eprintln!(
        "{} seeds match the official server ({identities_checked} room identities checked, max position error {max_position_error:e})",
        maps.len()
    );
    eprintln!(
        "connectors: {connectors_exact} matched exactly, {connectors_unseeded} unseeded fallbacks matched a candidate"
    );
}

/// Differences between generated rooms and the oracle's, matched by prefab, exact position and rotation.
fn compare(rooms: &[RoomIdentifier], oracle: &OracleMap) -> Vec<String> {
    let mut problems = Vec::new();
    let mut expected: Vec<&OracleRoom> = oracle.rooms.iter().collect();
    for room in rooms {
        let found = expected.iter().position(|o| {
            o.object == room.object
                && (o.position == room.position
                    || (room.nested
                        && o.position
                            .iter()
                            .zip(room.position)
                            .all(|(a, b)| (a - b).abs() <= POSITION_TOLERANCE)))
                && same_rotation(o.rotation, room.rotation)
        });
        match found {
            Some(i) => {
                expected.swap_remove(i);
            }
            None => problems.push(format!("unexpected {}", describe(room))),
        }
    }
    for o in expected {
        problems.push(format!(
            "missing {} at {:?} rot {:?}",
            o.object, o.position, o.rotation
        ));
    }
    problems
}

/// Networked objects inside rooms: asset id, object name and world position must match.
fn compare_identities(rooms: &[SpawnedRoom], oracle: &OracleMap) -> (usize, f32, Vec<String>) {
    let mut problems = Vec::new();
    let mut expected: Vec<&OracleIdentity> = oracle
        .identities
        .iter()
        .filter(|i| i.scene_id.chars().all(|c| c == '0') && i.asset_id < ROOM_ASSET_ID_LIMIT)
        .collect();
    let mut checked = 0;
    let mut max_error: f32 = 0.0;
    for room in rooms {
        for identity in &room.identities {
            let Some(index) = expected
                .iter()
                .position(|o| o.asset_id == identity.asset_id)
            else {
                problems.push(format!(
                    "asset id {} ({}) not spawned by the server",
                    identity.asset_id, identity.path
                ));
                continue;
            };
            let o = expected.swap_remove(index);
            let distance = o
                .position
                .iter()
                .zip(identity.position)
                .map(|(a, b)| (a - b).abs())
                .fold(0.0, f32::max);
            max_error = max_error.max(distance);
            if o.object != identity.object || distance > POSITION_TOLERANCE {
                problems.push(format!(
                    "asset id {}: expected {} at {:?}, generated {} at {:?}",
                    o.asset_id, o.object, o.position, identity.path, identity.position
                ));
            }
            checked += 1;
        }
    }
    for o in expected {
        problems.push(format!(
            "server spawned asset id {} ({}) that we did not",
            o.asset_id, o.object
        ));
    }
    (checked, max_error, problems)
}

/// Room connectors: every connector the server spawned must be produced at the same place with
/// the same template. Fallbacks picked with UnityEngine.Random only need to match a candidate.
fn compare_connectors(
    facility: &Facility,
    data: &MapGenData,
    oracle: &OracleMap,
) -> ((usize, usize), Vec<String>) {
    let template_id = |t: u8| {
        data.connectors
            .iter()
            .find(|c| c.connector_type == t)
            .and_then(|c| c.asset_id)
    };
    let template_ids: Vec<u32> = data.connectors.iter().filter_map(|c| c.asset_id).collect();
    let mut expected: Vec<&OracleIdentity> = oracle
        .identities
        .iter()
        .filter(|i| i.scene_id.chars().all(|c| c == '0') && template_ids.contains(&i.asset_id))
        .collect();
    let close = |a: [f32; 3], b: [f32; 3]| {
        a.iter()
            .zip(b)
            .all(|(x, y)| (x - y).abs() <= POSITION_TOLERANCE)
    };

    let mut problems = Vec::new();
    let (mut exact, mut unseeded) = (0, 0);
    for c in &facility.connectors {
        let allowed: Vec<u32> = match &c.unseeded_candidates {
            Some(types) => types.iter().filter_map(|&t| template_id(t)).collect(),
            None => c.asset_id.into_iter().collect(),
        };
        let found = expected.iter().position(|o| {
            allowed.contains(&o.asset_id)
                && close(o.position, c.position)
                && same_rotation(o.rotation, c.rotation)
        });
        match found {
            Some(i) => {
                expected.swap_remove(i);
                if c.unseeded_candidates.is_some() {
                    unseeded += 1;
                } else {
                    exact += 1;
                }
            }
            None => problems.push(format!(
                "connector {} (type {}{}) at {:?} from {} not spawned by the server",
                c.prefab,
                c.connector_type,
                if c.unseeded_candidates.is_some() {
                    ", unseeded"
                } else {
                    ""
                },
                c.position,
                c.spawnpoint
            )),
        }
    }
    for o in expected {
        problems.push(format!(
            "server spawned connector {} at {:?} that we did not",
            o.object, o.position
        ));
    }
    ((exact, unseeded), problems)
}
