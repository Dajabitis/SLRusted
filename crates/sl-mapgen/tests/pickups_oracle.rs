//! Item distribution and locker contents against the official server
//! (`data/oracle-items/map_*.json`, dumped by the oracle plugin with pickup capture).
//!
//! The game places items with the unseeded `UnityEngine.Random`, so the official output and ours
//! are both checked against the placement rules, and per-item averages are compared.
//! Skipped when the local data is missing.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use sl_mapgen::data::{ChamberData, ItemSpawnpointKind, LocalTransform, LockerData, MapGenData};
use sl_mapgen::pickups::{Deferral, LockerRef, PickupSource, locker_instances};
use sl_mapgen::structures::named_doors;
use sl_mapgen::{
    DotNetRandom, Facility, MapGenerator, distribute_items, distribute_structures, fill_lockers,
};
use sl_world::{ItemDatabase, ItemWeight};

const POSITION_TOLERANCE: f32 = 1e-2;
const RUNS_PER_MAP: i32 = 20;
/// `ItemType.MicroHID`.
const ITEM_MICRO_HID: i32 = 16;

#[derive(Deserialize)]
struct OracleMap {
    seed: i32,
    distributed_pickups: Vec<OracleDistributed>,
    pickups: Vec<OraclePickup>,
}

#[derive(Deserialize)]
struct OracleDistributed {
    item_type: i32,
    weight: f32,
    spawned: bool,
    position: [f32; 3],
}

#[derive(Deserialize)]
struct OraclePickup {
    item_type: i32,
    weight: f32,
    locked: bool,
    position: [f32; 3],
    locker: Option<OracleLocker>,
}

#[derive(Deserialize)]
struct OracleLocker {
    object: String,
    /// Index in `Locker.Chambers` of the chamber the pickup is parented under (-1 if none).
    chamber: i32,
    position: [f32; 3],
    rotation: [f32; 4],
}

/// A floor pickup as observed (official or ours).
struct Floor {
    item: i32,
    position: [f32; 3],
    weight: Option<f32>,
    deferred: bool,
}

/// A locker pickup as observed: which locker instance, its data, and where.
struct InLocker<'a> {
    item: i32,
    position: [f32; 3],
    weight: Option<f32>,
    locked: bool,
    locker_id: u32,
    locker: &'a LockerData,
    locker_name: String,
    /// The chamber, when known (the oracle records the parent chamber; ours is exact).
    chamber: Option<usize>,
    locker_position: [f32; 3],
    locker_rotation: [f32; 4],
}

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn close(a: [f32; 3], b: [f32; 3]) -> bool {
    a.iter()
        .zip(b)
        .all(|(x, y)| (x - y).abs() <= POSITION_TOLERANCE)
}

fn rotate(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let u = [q[0], q[1], q[2]];
    let cross = |a: [f32; 3], b: [f32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let t = cross(u, v).map(|c| 2.0 * c);
    let ut = cross(u, t);
    [
        v[0] + q[3] * t[0] + ut[0],
        v[1] + q[3] * t[1] + ut[1],
        v[2] + q[3] * t[2] + ut[2],
    ]
}

fn world(position: [f32; 3], rotation: [f32; 4], local: &LocalTransform) -> [f32; 3] {
    let r = rotate(rotation, local.local_position);
    [position[0] + r[0], position[1] + r[1], position[2] + r[2]]
}

/// Every place an item spawnpoint can put an item: (spawnpoint, group, item, world position).
fn floor_candidates(
    data: &MapGenData,
    facility: &Facility,
) -> Vec<(usize, Option<usize>, i32, [f32; 3])> {
    let mut out = Vec::new();
    let mut index = 0;
    for room in &facility.rooms {
        for sp in data
            .room(&room.room)
            .item_spawnpoints
            .iter()
            .filter(|sp| sp.active)
        {
            let at = |t: &LocalTransform| world(room.position, room.rotation, t);
            match &sp.kind {
                ItemSpawnpointKind::Random { presets } => {
                    for p in presets {
                        out.extend(p.positions.iter().map(|t| (index, None, p.item, at(t))));
                    }
                }
                ItemSpawnpointKind::Group { groups } => {
                    for (g, group) in groups.iter().enumerate() {
                        out.extend(
                            group
                                .items
                                .iter()
                                .map(|i| (index, Some(g), i.item, at(&i.position))),
                        );
                    }
                }
                ItemSpawnpointKind::Predefined { item, positions } => {
                    out.extend(positions.iter().map(|t| (index, None, *item, at(t))));
                }
            }
            index += 1;
        }
    }
    out
}

/// Floor spawnpoints in the same order as `floor_candidates` indices: (trigger door, is group, group sizes).
fn floor_spawnpoints(data: &MapGenData, facility: &Facility) -> Vec<(String, bool, Vec<usize>)> {
    facility
        .rooms
        .iter()
        .flat_map(|room| {
            data.room(&room.room)
                .item_spawnpoints
                .iter()
                .filter(|sp| sp.active)
        })
        .map(|sp| match &sp.kind {
            ItemSpawnpointKind::Group { groups } => (
                sp.trigger_door_name.clone(),
                true,
                groups.iter().map(|g| g.items.len()).collect(),
            ),
            _ => (sp.trigger_door_name.clone(), false, Vec::new()),
        })
        .collect()
}

struct Context<'a> {
    data: &'a MapGenData,
    weights: HashMap<i32, Option<f32>>,
}

impl Context<'_> {
    fn check_weight(&self, item: i32, weight: Option<f32>, problems: &mut Vec<String>) {
        match (self.weights.get(&item), weight) {
            (Some(Some(expected)), Some(w)) if *expected != w => {
                problems.push(format!("item {item}: weight {w}, template {expected}"))
            }
            (None, _) => problems.push(format!("item {item} is not an available item")),
            _ => {}
        }
    }

    fn validate_floor(&self, facility: &Facility, floor: &[Floor]) -> Vec<String> {
        let mut problems = Vec::new();
        let candidates = floor_candidates(self.data, facility);
        let spawnpoints = floor_spawnpoints(self.data, facility);
        let doors = named_doors(self.data, facility);
        // spawnpoint -> (group, count)
        let mut used: HashMap<usize, (Option<usize>, usize)> = HashMap::new();
        let limit = |sp: usize, group: Option<usize>| {
            let (_, is_group, sizes) = &spawnpoints[sp];
            if *is_group {
                group.map_or(0, |g| sizes[g])
            } else {
                1
            }
        };
        for p in floor {
            self.check_weight(p.item, p.weight, &mut problems);
            let matching: Vec<(usize, Option<usize>)> = candidates
                .iter()
                .filter(|(_, _, item, pos)| *item == p.item && close(*pos, p.position))
                .map(|&(sp, group, _, _)| (sp, group))
                .collect();
            // Several spawnpoints can share a position: take one that can still hold the item.
            let fits = |&(sp, group): &(usize, Option<usize>)| match used.get(&sp) {
                None => true,
                Some(&(g, n)) => g == group && n < limit(sp, group),
            };
            let Some(&(sp, group)) = matching.iter().find(|c| fits(c)).or(matching.first()) else {
                problems.push(format!(
                    "item {} at {:?} is on no matching item spawnpoint",
                    p.item, p.position
                ));
                continue;
            };
            let (door, _, _) = &spawnpoints[sp];
            let should_defer = !door.is_empty() && doors.contains(door);
            if p.deferred != should_defer {
                problems.push(format!(
                    "item {} deferred={} but trigger door {door:?}",
                    p.item, p.deferred
                ));
            }
            let entry = used.entry(sp).or_insert((group, 0));
            entry.1 += 1;
            if entry.0 != group {
                problems.push(format!("spawnpoint #{sp} produced items of two groups"));
            }
            let max = limit(sp, group);
            if entry.1 > max {
                problems.push(format!(
                    "spawnpoint #{sp} produced {} items, limit {max}",
                    entry.1
                ));
            }
        }
        problems
    }

    fn validate_lockers(&self, pickups: &[InLocker]) -> Vec<String> {
        let mut problems = Vec::new();
        // (locker, chamber) -> (item, count); experimental item totals
        let mut chambers: HashMap<(u32, usize), (i32, i32)> = HashMap::new();
        let mut experimental: HashMap<i32, i32> = HashMap::new();
        let mut lockers: HashMap<u32, (&LockerData, &str)> = HashMap::new();
        for p in pickups {
            self.check_weight(p.item, p.weight, &mut problems);
            let (locker, name) = (p.locker, p.locker_name.as_str());
            lockers.insert(p.locker_id, (locker, name));
            let at_spawnpoint = |c: &ChamberData| {
                let points = c
                    .spawnpoint_overrides
                    .iter()
                    .filter(|o| o.items.contains(&p.item))
                    .map(|o| &o.spawnpoint)
                    .chain(c.spawnpoint.iter())
                    .chain(c.spawnpoints.iter());
                points
                    .into_iter()
                    .any(|t| close(world(p.locker_position, p.locker_rotation, t), p.position))
            };
            let chamber = p
                .chamber
                .or_else(|| locker.chambers.iter().position(at_spawnpoint));
            let Some(chamber) = chamber else {
                problems.push(format!(
                    "item {} at {:?} is in no chamber of {name}",
                    p.item, p.position
                ));
                continue;
            };
            let data = &locker.chambers[chamber];
            let expect_locked = data.has_animator || locker.is_micro_hid_pedestal();
            if p.locked != expect_locked {
                problems.push(format!(
                    "item {} in chamber {chamber} of {name}: locked={}, expected {expect_locked}",
                    p.item, p.locked
                ));
            }
            // Locked items are kinematic until the distributor unfreezes them; unlocked ones move.
            if p.locked && !at_spawnpoint(data) {
                problems.push(format!(
                    "item {} at {:?} is not at a spawnpoint of chamber {chamber} of {name}",
                    p.item, p.position
                ));
            }
            let in_loot = if locker.is_micro_hid_pedestal() {
                p.item == ITEM_MICRO_HID
            } else {
                locker.loot.iter().any(|l| l.item == p.item)
            };
            if !in_loot {
                problems.push(format!("item {} is not in the loot of {name}", p.item));
            }
            if !data.acceptable_items.is_empty() && !data.acceptable_items.contains(&p.item) {
                problems.push(format!(
                    "item {} not acceptable in chamber {chamber} of {name}",
                    p.item
                ));
            }
            let entry = chambers
                .entry((p.locker_id, chamber))
                .or_insert((p.item, 0));
            if entry.0 != p.item {
                problems.push(format!("chamber {chamber} of {name} holds two item types"));
            }
            entry.1 += 1;
            if locker.is_experimental() {
                *experimental.entry(p.item).or_insert(0) += 1;
            }
        }
        let mut uses: HashMap<(u32, i32), i32> = HashMap::new();
        for (&(locker_id, chamber), &(item, count)) in &chambers {
            let (locker, name) = lockers[&locker_id];
            *uses.entry((locker_id, item)).or_insert(0) += 1;
            if locker.is_experimental() || locker.is_micro_hid_pedestal() {
                if count != 1 {
                    problems.push(format!("{name} chamber {chamber} holds {count} items"));
                }
                continue;
            }
            let Some(loot) = locker.loot.iter().find(|l| l.item == item) else {
                continue;
            };
            if count < loot.min_per_chamber || count > loot.max_per_chamber {
                problems.push(format!(
                    "{name} chamber {chamber}: {count}x item {item}, allowed {}..={}",
                    loot.min_per_chamber, loot.max_per_chamber
                ));
            }
        }
        for (&(locker_id, item), &n) in &uses {
            let (locker, name) = lockers[&locker_id];
            if locker.is_experimental() || locker.is_micro_hid_pedestal() {
                continue;
            }
            let allowed: i32 = locker
                .loot
                .iter()
                .filter(|l| l.item == item)
                .map(|l| l.remaining_uses)
                .sum();
            if n > allowed {
                problems.push(format!(
                    "{name}: item {item} in {n} chambers, uses {allowed}"
                ));
            }
        }
        let limits = lockers
            .values()
            .filter(|(l, _)| l.is_experimental())
            .flat_map(|(l, _)| l.global_limits.iter());
        for limit in limits.collect::<Vec<_>>().into_iter().take(16) {
            let n = experimental.get(&limit.item).copied().unwrap_or(0);
            if n > limit.limit {
                problems.push(format!(
                    "experimental: item {} spawned {n} times, global limit {}",
                    limit.item, limit.limit
                ));
            }
        }
        problems
    }
}

#[test]
fn items_follow_distribution_rules() {
    let dir = data_dir();
    let maps: Vec<PathBuf> = std::fs::read_dir(dir.join("oracle-items"))
        .map(|entries| {
            let mut v: Vec<PathBuf> = entries
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with("map_"))
                })
                .collect();
            v.sort();
            v
        })
        .unwrap_or_default();
    let needed = [
        dir.join("world/mapgen.json"),
        dir.join("world/items.json"),
        dir.join("schema/schema.json"),
    ];
    if maps.is_empty() || needed.iter().any(|p| !p.exists()) {
        eprintln!("skipped: need data/world, data/schema and data/oracle-items/map_*.json");
        return;
    }
    let data = MapGenData::load(&needed[0]).expect("mapgen.json");
    let db = ItemDatabase::load(&needed[1], &needed[2]).expect("item database");
    let items = db.available(0);
    let ctx = Context {
        data: &data,
        weights: items
            .iter()
            .map(|(&t, tpl)| {
                (
                    t,
                    match tpl.weight {
                        ItemWeight::Known(w) => Some(w),
                        ItemWeight::Firearm => None,
                    },
                )
            })
            .collect(),
    };
    let generator = MapGenerator::new(&data).expect("atlases");
    let template_by_prefab: HashMap<String, usize> = data
        .structures
        .templates
        .iter()
        .enumerate()
        .map(|(i, t)| (format!("{}(Clone)", t.prefab), i))
        .collect();
    let mut unmatched_lockers = 0;

    let mut failures = Vec::new();
    // item -> (official total, our mean total, sum of our within-map variances), floor and lockers
    let mut stats: BTreeMap<(&str, i32), (f64, f64, f64)> = BTreeMap::new();
    for path in &maps {
        let oracle: OracleMap =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let facility = generator.generate(oracle.seed);
        let room_lockers = locker_instances(&data, &facility, &[]);
        // Lockers behind closed doors are not network-spawned yet (net id 0): identify lockers by
        // name and position instead.
        let mut locker_ids: Vec<(String, [f32; 3])> = Vec::new();

        let theirs_floor: Vec<Floor> = oracle
            .distributed_pickups
            .iter()
            .map(|p| Floor {
                item: p.item_type,
                position: p.position,
                weight: Some(p.weight),
                deferred: !p.spawned,
            })
            .map(|mut f| {
                if ctx.weights.get(&f.item) == Some(&None) {
                    f.weight = None; // firearm weights are not modelled
                }
                f
            })
            .collect();
        let theirs_lockers: Vec<InLocker> = oracle
            .pickups
            .iter()
            .filter_map(|p| {
                let l = p.locker.as_ref()?;
                // Spawned structures are "(Clone)"s; lockers built into rooms are found by position.
                let locker = match template_by_prefab.get(&l.object) {
                    Some(&t) => data.structures.templates[t].locker.as_ref(),
                    None => room_lockers
                        .iter()
                        .find(|r| close(r.position, l.position))
                        .map(|r| r.data),
                };
                let Some(locker) = locker else {
                    unmatched_lockers += 1;
                    return None;
                };
                Some(InLocker {
                    item: p.item_type,
                    position: p.position,
                    weight: if ctx.weights.get(&p.item_type) == Some(&None) {
                        None
                    } else {
                        Some(p.weight)
                    },
                    locked: p.locked,
                    locker_id: {
                        let key = (l.object.clone(), l.position);
                        match locker_ids
                            .iter()
                            .position(|k| k.0 == key.0 && close(k.1, key.1))
                        {
                            Some(i) => i as u32,
                            None => {
                                locker_ids.push(key);
                                (locker_ids.len() - 1) as u32
                            }
                        }
                    },
                    locker,
                    locker_name: l.object.clone(),
                    chamber: usize::try_from(l.chamber).ok(),
                    locker_position: l.position,
                    locker_rotation: l.rotation,
                })
            })
            .collect();
        for problem in ctx.validate_floor(&facility, &theirs_floor) {
            failures.push(format!("seed {} (official floor): {problem}", oracle.seed));
        }
        for problem in ctx.validate_lockers(&theirs_lockers) {
            failures.push(format!(
                "seed {} (official lockers): {problem}",
                oracle.seed
            ));
        }

        let mut ours_counts: HashMap<(&str, i32), Vec<f64>> = HashMap::new();
        for run in 0..RUNS_PER_MAP {
            let mut rng = DotNetRandom::new(oracle.seed.wrapping_add(run));
            let structures = distribute_structures(&data, &facility, &mut rng).expect("structures");
            let floor = distribute_items(&data, &facility, &items, &mut rng);
            let instances = locker_instances(&data, &facility, &structures);
            let lockers = fill_lockers(&instances, &items, &mut rng);

            let ours_floor: Vec<Floor> = floor
                .iter()
                .map(|p| Floor {
                    item: p.item_type,
                    position: p.position,
                    weight: p.weight,
                    deferred: matches!(p.deferred, Some(Deferral::Door(_))),
                })
                .collect();
            let ours_lockers: Vec<InLocker> = lockers
                .iter()
                .map(|p| {
                    let PickupSource::Locker { locker, chamber } = p.source else {
                        unreachable!()
                    };
                    let (id, instance) = instances
                        .iter()
                        .enumerate()
                        .find(|(_, i)| i.reference == locker)
                        .unwrap();
                    let name = match locker {
                        LockerRef::Structure(s) => data.structures.templates
                            [structures[s].template]
                            .prefab
                            .clone(),
                        LockerRef::Room { .. } => "room locker".to_owned(),
                    };
                    InLocker {
                        item: p.item_type,
                        position: p.position,
                        weight: p.weight,
                        locked: p.locked,
                        locker_id: id as u32,
                        locker: instance.data,
                        locker_name: name,
                        chamber: Some(chamber),
                        locker_position: instance.position,
                        locker_rotation: instance.rotation,
                    }
                })
                .collect();
            for problem in ctx.validate_floor(&facility, &ours_floor) {
                failures.push(format!(
                    "seed {} run {run} (ours floor): {problem}",
                    oracle.seed
                ));
            }
            for problem in ctx.validate_lockers(&ours_lockers) {
                failures.push(format!(
                    "seed {} run {run} (ours lockers): {problem}",
                    oracle.seed
                ));
            }

            let mut counts: HashMap<(&str, i32), f64> = HashMap::new();
            for p in &ours_floor {
                *counts.entry(("floor", p.item)).or_default() += 1.0;
            }
            for p in &ours_lockers {
                *counts.entry(("locker", p.item)).or_default() += 1.0;
            }
            let keys: HashSet<(&str, i32)> = counts
                .keys()
                .copied()
                .chain(ours_counts.keys().copied())
                .collect();
            for key in keys {
                let runs_so_far = run as usize;
                let v = ours_counts
                    .entry(key)
                    .or_insert_with(|| vec![0.0; runs_so_far]);
                v.push(counts.get(&key).copied().unwrap_or(0.0));
            }
        }
        for p in &theirs_floor {
            stats.entry(("floor", p.item)).or_default().0 += 1.0;
        }
        for p in &theirs_lockers {
            stats.entry(("locker", p.item)).or_default().0 += 1.0;
        }
        for (key, mut draws) in ours_counts {
            draws.resize(RUNS_PER_MAP as usize, 0.0);
            let mean = draws.iter().sum::<f64>() / draws.len() as f64;
            let var =
                draws.iter().map(|c| (c - mean).powi(2)).sum::<f64>() / (draws.len() - 1) as f64;
            let entry = stats.entry(key).or_default();
            entry.1 += mean;
            entry.2 += var;
        }
    }

    let n = maps.len() as f64;
    let names: HashMap<i32, &str> = items
        .iter()
        .map(|(&t, tpl)| (t, tpl.name.as_str()))
        .collect();
    eprintln!(
        "{:<8} {:<26} {:>9} {:>9}   (per map, over {} maps)",
        "where",
        "item",
        "official",
        "ours",
        maps.len()
    );
    for (&(place, item), &(theirs, ours, var)) in &stats {
        let tolerance = (5.0 * (var / n / n).sqrt()).max(0.1);
        let (t, o) = (theirs / n, ours / n);
        let flag = if (t - o).abs() > tolerance {
            "  <-- differs"
        } else {
            ""
        };
        eprintln!(
            "{place:<8} {:<26} {t:>9.2} {o:>9.2}{flag}",
            names.get(&item).copied().unwrap_or("?")
        );
        if !flag.is_empty() {
            failures.push(format!(
                "{place} {}: {t:.2}/map official vs {o:.2}/map ours (tolerance {tolerance:.2})",
                names.get(&item).copied().unwrap_or("?")
            ));
        }
    }
    if unmatched_lockers > 0 {
        failures.push(format!(
            "{unmatched_lockers} official locker pickups belong to no known locker"
        ));
    }
    failures.truncate(40);
    assert!(
        failures.is_empty(),
        "problems (first 40):\n{}",
        failures.join("\n")
    );
}
