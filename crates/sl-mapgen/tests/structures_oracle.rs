//! Structure distribution against maps dumped by the official server.
//!
//! The game places structures with the unseeded `UnityEngine.Random`, so there is no exact
//! reference. Instead the same placement rules are checked on the official server's output and
//! on ours (for the same layouts), and the amounts are compared statistically.
//! Skipped when data/world/mapgen.json or data/oracle/map_*.json are missing.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use sl_mapgen::structures::{amount_bounds, named_doors, structure_spawnpoints};
use sl_mapgen::{DotNetRandom, MapGenData, MapGenerator, distribute_structures};

const POSITION_TOLERANCE: f32 = 1e-2;
/// Draws of our distributor per map.
const RUNS_PER_MAP: i32 = 40;

#[derive(Deserialize)]
struct OracleMap {
    seed: i32,
    doors: Vec<OracleDoor>,
    identities: Vec<OracleIdentity>,
}

#[derive(Deserialize)]
struct OracleDoor {
    name: Option<String>,
}

#[derive(Deserialize)]
struct OracleIdentity {
    asset_id: u32,
    position: [f32; 3],
}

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

/// A structure as observed: which template and where.
struct Placed {
    template: usize,
    position: [f32; 3],
}

/// Checks the placement rules; returns problems.
fn validate(
    placed: &[Placed],
    data: &MapGenData,
    max_amounts: &[i32],
    spawnpoints: &[sl_mapgen::structures::WorldStructureSpawnpoint],
    doors: &HashSet<String>,
) -> Vec<String> {
    let templates = &data.structures.templates;
    let mut problems = Vec::new();
    let mut used = HashSet::new();
    let mut counts = vec![0; templates.len()];
    for p in placed {
        let t = &templates[p.template];
        counts[p.template] += 1;
        let at = spawnpoints.iter().enumerate().find(|(_, sp)| {
            sp.position
                .iter()
                .zip(p.position)
                .all(|(a, b)| (a - b).abs() <= POSITION_TOLERANCE)
        });
        let Some((index, sp)) = at else {
            problems.push(format!(
                "{} at {:?} is not on a structure spawnpoint",
                t.prefab, p.position
            ));
            continue;
        };
        if !sp.data.compatible.contains(&t.structure_type) {
            problems.push(format!(
                "{} on incompatible spawnpoint {}",
                t.prefab, sp.data.path
            ));
        }
        if !used.insert(index) {
            problems.push(format!("two structures on spawnpoint {}", sp.data.path));
        }
        if doors.contains(&sp.data.trigger_door_name) {
            problems.push(format!(
                "{} spawned behind closed door {}",
                t.prefab, sp.data.trigger_door_name
            ));
        }
    }
    for (i, t) in templates.iter().enumerate() {
        let max = max_amounts[i];
        if counts[i] > max {
            problems.push(format!(
                "{} spawned {} times, max {max}",
                t.prefab, counts[i]
            ));
        }
    }
    problems
}

#[test]
fn structures_follow_distribution_rules() {
    let mapgen_path = data_dir().join("world/mapgen.json");
    let maps = oracle_maps();
    if !mapgen_path.exists() || maps.is_empty() {
        eprintln!("skipped: need data/world/mapgen.json and data/oracle/map_*.json");
        return;
    }
    let data = MapGenData::load(&mapgen_path).expect("mapgen.json");
    let generator = MapGenerator::new(&data).expect("atlases");
    let templates = &data.structures.templates;
    let max_amounts: Vec<i32> = templates
        .iter()
        .map(|t| amount_bounds(t).unwrap().1)
        .collect();
    let template_by_asset = |id: u32| templates.iter().position(|t| t.asset_id == Some(id));

    let mut failures = Vec::new();
    let mut totals: BTreeMap<usize, (f64, f64)> = BTreeMap::new();
    let mut within_map_variance = vec![0.0f64; templates.len()];
    for path in &maps {
        let oracle: OracleMap =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let facility = generator.generate(oracle.seed);
        let spawnpoints = structure_spawnpoints(&data, &facility);
        let doors = named_doors(&data, &facility);

        let oracle_doors: HashSet<String> =
            oracle.doors.iter().filter_map(|d| d.name.clone()).collect();
        if oracle_doors != doors {
            let missing: Vec<_> = oracle_doors.difference(&doors).collect();
            let extra: Vec<_> = doors.difference(&oracle_doors).collect();
            failures.push(format!(
                "seed {}: named doors differ, missing {missing:?}, extra {extra:?}",
                oracle.seed
            ));
        }

        let theirs: Vec<Placed> = oracle
            .identities
            .iter()
            .filter_map(|i| {
                template_by_asset(i.asset_id).map(|template| Placed {
                    template,
                    position: i.position,
                })
            })
            .collect();
        for problem in validate(&theirs, &data, &max_amounts, &spawnpoints, &doors) {
            failures.push(format!("seed {} (official): {problem}", oracle.seed));
        }

        for p in &theirs {
            totals.entry(p.template).or_default().0 += 1.0;
        }
        // Our side is averaged over several draws per map to keep the comparison stable; the
        // spread between draws on the same map estimates the noise of the official single draw.
        let mut draws = vec![Vec::with_capacity(RUNS_PER_MAP as usize); templates.len()];
        for run in 0..RUNS_PER_MAP {
            let mut rng = DotNetRandom::new(oracle.seed.wrapping_add(run));
            let spawned = distribute_structures(&data, &facility, &mut rng).expect("distribution");
            let ours: Vec<Placed> = spawned
                .iter()
                .filter(|s| s.deferred_until_door.is_none())
                .map(|s| Placed {
                    template: s.template,
                    position: s.position,
                })
                .collect();
            for problem in validate(&ours, &data, &max_amounts, &spawnpoints, &doors) {
                failures.push(format!("seed {} run {run} (ours): {problem}", oracle.seed));
            }
            let mut counts = vec![0.0; templates.len()];
            for p in &ours {
                totals.entry(p.template).or_default().1 += 1.0 / RUNS_PER_MAP as f64;
                counts[p.template] += 1.0;
            }
            for (t, c) in counts.into_iter().enumerate() {
                draws[t].push(c);
            }
        }
        for (t, d) in draws.iter().enumerate() {
            let mean = d.iter().sum::<f64>() / d.len() as f64;
            within_map_variance[t] +=
                d.iter().map(|c| (c - mean).powi(2)).sum::<f64>() / (d.len() - 1) as f64;
        }
    }

    // The official mean over the maps is one draw per map, so its standard error is
    // sqrt(mean within-map variance / maps). Flag differences beyond five standard errors
    // (with a small floor for templates that barely vary).
    let mut drift = Vec::new();
    for (template, (theirs, ours)) in &totals {
        let n = maps.len() as f64;
        let standard_error = (within_map_variance[*template] / n / n).sqrt();
        let tolerance = (5.0 * standard_error).max(0.05);
        if (theirs / n - ours / n).abs() > tolerance {
            drift.push(format!(
                "{}: {:.2}/map official vs {:.2}/map ours (tolerance {tolerance:.2})",
                templates[*template].prefab,
                theirs / n,
                ours / n
            ));
        }
    }
    failures.extend(drift);

    eprintln!(
        "{:<40} {:>8} {:>8}   (immediately spawned, over {} maps)",
        "structure",
        "official",
        "ours",
        maps.len()
    );
    for (template, (theirs, ours)) in &totals {
        eprintln!(
            "{:<40} {:>8.0} {:>8.1}",
            templates[*template].prefab, theirs, ours
        );
    }
    assert!(
        failures.is_empty(),
        "{} problems:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
