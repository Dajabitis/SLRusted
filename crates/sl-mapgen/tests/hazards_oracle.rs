//! Hazards against the official server.
//!
//! `data/oracle-hazards/` was dumped with `sinkhole_spawn_chance: 100`, so every hazard
//! spawnpoint spawns and the output is exact. `data/oracle/` was dumped with the default config
//! (`0`), where no hazard may appear. Skipped when the local data is missing.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use sl_mapgen::{DotNetRandom, MapGenData, MapGenerator, UnityRandom, distribute_hazards};

const POSITION_TOLERANCE: f32 = 1e-3;
const ROTATION_TOLERANCE: f32 = 1e-5;

#[derive(Deserialize)]
struct OracleMap {
    seed: i32,
    identities: Vec<OracleIdentity>,
}

#[derive(Deserialize)]
struct OracleIdentity {
    asset_id: u32,
    position: [f32; 3],
    rotation: [f32; 4],
    scale: Option<[f32; 3]>,
}

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn maps_in(dir: &str) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(data_dir().join(dir)) else {
        return Vec::new();
    };
    let mut maps: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("map_"))
        })
        .collect();
    maps.sort();
    maps
}

fn same_rotation(a: [f32; 4], b: [f32; 4]) -> bool {
    let close = |sign: f32| {
        a.iter()
            .zip(b)
            .all(|(x, y)| (x - sign * y).abs() <= ROTATION_TOLERANCE)
    };
    close(1.0) || close(-1.0)
}

fn hazard_asset_ids(data: &MapGenData) -> Vec<u32> {
    data.rooms
        .values()
        .flat_map(|r| r.hazard_spawnpoints.iter().filter_map(|h| h.asset_id))
        .collect()
}

#[test]
fn hazards_match_official_server_when_always_spawning() {
    let mapgen = data_dir().join("world/mapgen.json");
    let maps = maps_in("oracle-hazards");
    if !mapgen.exists() || maps.is_empty() {
        eprintln!("skipped: need data/world/mapgen.json and data/oracle-hazards/map_*.json");
        return;
    }
    let data = MapGenData::load(&mapgen).unwrap();
    let generator = MapGenerator::new(&data).unwrap();
    let ids = hazard_asset_ids(&data);

    let (mut problems, mut matched) = (Vec::new(), 0);
    for path in &maps {
        let oracle: OracleMap =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let facility = generator.generate(oracle.seed);
        let mut rng = DotNetRandom::new(oracle.seed);
        let ours = distribute_hazards(&data, &facility, |_| 100.0, &mut rng);
        let mut expected: Vec<&OracleIdentity> = oracle
            .identities
            .iter()
            .filter(|i| ids.contains(&i.asset_id))
            .collect();
        for h in &ours {
            let found = expected.iter().position(|o| {
                Some(o.asset_id) == h.asset_id
                    && o.position
                        .iter()
                        .zip(h.position)
                        .all(|(a, b)| (a - b).abs() <= POSITION_TOLERANCE)
                    && same_rotation(o.rotation, h.rotation)
                    && o.scale
                        .is_none_or(|s| s.iter().zip(h.scale).all(|(a, b)| (a - b).abs() <= 1e-6))
            });
            match found {
                Some(i) => {
                    expected.swap_remove(i);
                    matched += 1;
                }
                None => problems.push(format!(
                    "seed {}: {} at {:?} not spawned by the server",
                    oracle.seed, h.prefab, h.position
                )),
            }
        }
        problems.extend(expected.iter().map(|o| {
            format!(
                "seed {}: server spawned a hazard at {:?} that we did not",
                oracle.seed, o.position
            )
        }));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(
        matched > 0,
        "the reference maps contain no hazards to compare"
    );
    eprintln!(
        "{matched} hazards over {} maps match the official server",
        maps.len()
    );
}

#[test]
fn no_hazards_with_default_config() {
    let mapgen = data_dir().join("world/mapgen.json");
    let maps = maps_in("oracle");
    if !mapgen.exists() || maps.is_empty() {
        eprintln!("skipped: need data/world/mapgen.json and data/oracle/map_*.json");
        return;
    }
    let data = MapGenData::load(&mapgen).unwrap();
    let generator = MapGenerator::new(&data).unwrap();
    let ids = hazard_asset_ids(&data);
    for path in &maps {
        let oracle: OracleMap =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert!(
            !oracle.identities.iter().any(|i| ids.contains(&i.asset_id)),
            "seed {}: the server spawned a hazard",
            oracle.seed
        );
        let facility = generator.generate(oracle.seed);
        let ours = distribute_hazards(
            &data,
            &facility,
            |_| 0.0,
            &mut DotNetRandom::new(oracle.seed),
        );
        assert!(
            ours.is_empty(),
            "seed {}: we spawned hazards with chance 0",
            oracle.seed
        );
    }
}

/// `chance > Random.Range(0, 100)`: with chance 50 the rolls 0..=49 spawn and 50..=99 do not;
/// a fractional 50.5 also spawns on 50.
#[test]
fn spawn_chance_threshold() {
    /// A "random" source that always rolls the same integer.
    struct Roll(i32);
    impl UnityRandom for Roll {
        fn range_f32(&mut self, min: f32, _max: f32) -> f32 {
            min
        }
        fn range_i32(&mut self, _min: i32, _max: i32) -> i32 {
            self.0
        }
    }
    let mapgen = data_dir().join("world/mapgen.json");
    let Some(path) = maps_in("oracle-hazards")
        .into_iter()
        .next()
        .filter(|_| mapgen.exists())
    else {
        eprintln!("skipped: need data/world/mapgen.json and data/oracle-hazards/map_*.json");
        return;
    };
    let data = MapGenData::load(&mapgen).unwrap();
    let oracle: OracleMap = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let facility = MapGenerator::new(&data).unwrap().generate(oracle.seed);
    let all = distribute_hazards(&data, &facility, |_| 100.0, &mut Roll(99)).len();
    assert!(all > 0, "the reference map has no hazard spawnpoints");
    let count = |chance: f32, roll: i32| {
        distribute_hazards(&data, &facility, |_| chance, &mut Roll(roll)).len()
    };
    assert_eq!(count(50.0, 49), all);
    assert_eq!(count(50.0, 50), 0);
    assert_eq!(count(50.5, 50), all);
    assert_eq!(count(0.0, 0), 0);
}
