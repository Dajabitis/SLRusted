//! Port of the server-side item placement: `ItemDistributor` (items on the floor, with
//! `DistributorScenario`s) and `Locker.ServerFillChambers` (locker, pedestal and experimental
//! weapon locker contents).
//!
//! Like the structure distributor this runs on `UnityEngine.Random` in the game, so only the
//! rules are reproduced; any [`UnityRandom`] drives it.

use std::collections::HashMap;

use sl_world::ItemTemplate;

use crate::data::{
    ItemScenarioData, ItemSpawnpointData, ItemSpawnpointKind, LocalTransform, LockerData,
    MapGenData,
};
use crate::generator::Facility;
use crate::math::{add, qmul, rotate};
use crate::structures::{SpawnedStructure, UnityRandom, named_doors};

/// `ItemType.None`.
const ITEM_NONE: i32 = -1;
/// `ItemType.MicroHID`.
const ITEM_MICRO_HID: i32 = 16;
/// `ItemCategory.Ammo`.
const CATEGORY_AMMO: i32 = 8;

/// Item templates as `InventoryItemLoader.AvailableItems`.
pub type AvailableItems<'a> = std::collections::BTreeMap<i32, &'a ItemTemplate>;

/// An item pickup created by the distributors.
#[derive(Clone, Debug, PartialEq)]
pub struct SpawnedPickup {
    pub item_type: i32,
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    /// `PickupSyncInfo.WeightKg`; `None` for firearms until attachments are modelled.
    pub weight: Option<f32>,
    /// Locker contents are spawned locked.
    pub locked: bool,
    pub source: PickupSource,
    /// Why the pickup is not network-spawned yet, if it is not.
    pub deferred: Option<Deferral>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PickupSource {
    /// An item spawnpoint in a room (its hierarchy path).
    Spawnpoint(String),
    /// A chamber of a locker.
    Locker {
        locker: LockerRef,
        chamber: usize,
        /// `AmmoPickup.SavedAmmo`, when it is not the prefab's own.
        ammo: Option<u16>,
    },
}

/// Which locker an item is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LockerRef {
    /// A locker structure (index into the spawned structures).
    Structure(usize),
    /// A locker built into a generated room (room index, locker index within the room).
    Room { room: usize, locker: usize },
    /// A locker the map editor placed, by its net id.
    Placed(u32),
}

/// A locker present in the round, with its world transform.
#[derive(Clone, Debug)]
pub struct LockerInstance<'a> {
    pub reference: LockerRef,
    pub data: &'a LockerData,
    pub position: [f32; 3],
    pub rotation: [f32; 4],
}

/// Every locker of the round: active lockers built into rooms, then locker structures.
pub fn locker_instances<'a>(
    data: &'a MapGenData,
    facility: &Facility,
    structures: &[SpawnedStructure],
) -> Vec<LockerInstance<'a>> {
    let mut out = Vec::new();
    for (room_index, room) in facility.rooms.iter().enumerate() {
        for (i, l) in data.room(&room.room).lockers.iter().enumerate() {
            if l.active {
                out.push(LockerInstance {
                    reference: LockerRef::Room {
                        room: room_index,
                        locker: i,
                    },
                    data: &l.locker,
                    position: add(room.position, rotate(room.rotation, l.local_position)),
                    rotation: qmul(room.rotation, l.local_rotation),
                });
            }
        }
    }
    for (index, structure) in structures.iter().enumerate() {
        if let Some(locker) = &data.structures.templates[structure.template].locker {
            out.push(LockerInstance {
                reference: LockerRef::Structure(index),
                data: locker,
                position: structure.position,
                rotation: structure.rotation,
            });
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Deferral {
    /// Spawned when this named door opens (`ItemSpawnpointBase.TriggerDoorName`).
    Door(String),
    /// Spawned when the chamber is first opened (`SpawnOnFirstChamberOpening`).
    ChamberOpening,
}

/// An item spawnpoint placed in the world by a generated room.
struct WorldItemSpawnpoint<'a> {
    data: &'a ItemSpawnpointData,
    room_position: [f32; 3],
    room_rotation: [f32; 4],
    /// `IScenarioProcessor._isSelected`.
    selected: bool,
}

impl WorldItemSpawnpoint<'_> {
    fn world(&self, t: &LocalTransform) -> ([f32; 3], [f32; 4]) {
        (
            add(
                self.room_position,
                rotate(self.room_rotation, t.local_position),
            ),
            qmul(self.room_rotation, t.local_rotation),
        )
    }
}

/// `ItemDistributor.PlaceSpawnables`.
pub fn distribute_items(
    data: &MapGenData,
    facility: &Facility,
    items: &AvailableItems,
    rng: &mut impl UnityRandom,
) -> Vec<SpawnedPickup> {
    let doors = named_doors(data, facility);
    let mut spawnpoints: Vec<WorldItemSpawnpoint> = facility
        .rooms
        .iter()
        .flat_map(|room| {
            data.room(&room.room)
                .item_spawnpoints
                .iter()
                .filter(|sp| sp.active)
                .map(|sp| WorldItemSpawnpoint {
                    data: sp,
                    room_position: room.position,
                    room_rotation: room.rotation,
                    selected: false,
                })
        })
        .collect();

    // DistributorScenario.SelectProcessors, for every scenario with registered spawnpoints.
    for (key, scenario) in &data.item_scenarios {
        let processors: Vec<usize> = spawnpoints
            .iter()
            .enumerate()
            .filter(|(_, sp)| sp.data.scenario.as_deref() == Some(key.as_str()))
            .map(|(i, _)| i)
            .collect();
        for i in select_processors(scenario, processors, rng) {
            spawnpoints[i].selected = true;
        }
    }

    let mut pickups = Vec::new();
    for sp in &spawnpoints {
        if sp.data.spawn_empty_chance >= rng.range_i32(1, 101) {
            continue;
        }
        let scenario_blocks = sp.data.scenario.is_some() && !sp.selected;
        let deferred = (!sp.data.trigger_door_name.is_empty()
            && doors.contains(&sp.data.trigger_door_name))
        .then(|| Deferral::Door(sp.data.trigger_door_name.clone()));
        let source = PickupSource::Spawnpoint(sp.data.path.clone());
        let mut create = |item: i32, at: &LocalTransform| {
            let (position, rotation) = sp.world(at);
            if let Some(weight) = pickup_weight(items, item) {
                pickups.push(SpawnedPickup {
                    item_type: item,
                    position,
                    rotation,
                    weight,
                    locked: false,
                    source: source.clone(),
                    deferred: deferred.clone(),
                });
            }
        };
        match &sp.data.kind {
            ItemSpawnpointKind::Group { groups } => {
                let weights: Vec<f32> = groups.iter().map(|g| g.chance).collect();
                if let Some(g) = weighted_pick(&weights, rng) {
                    for item in &groups[g].items {
                        create(item.item, &item.position);
                    }
                }
            }
            ItemSpawnpointKind::Random { presets } => {
                // The preset is drawn even when a scenario then blocks the spawnpoint.
                let weights: Vec<f32> = presets.iter().map(|p| p.chance).collect();
                let picked = weighted_pick(&weights, rng);
                if let (Some(p), false) = (picked, scenario_blocks) {
                    let preset = &presets[p];
                    if let Some(at) = random_item(&preset.positions, rng) {
                        create(preset.item, at);
                    }
                }
            }
            ItemSpawnpointKind::Predefined { item, positions } => {
                if !scenario_blocks && let Some(at) = random_item(positions, rng) {
                    // Blacklisted attachments of scenario firearms are not modelled yet.
                    create(*item, at);
                }
            }
        }
    }
    pickups
}

/// `DistributorScenario.SelectProcessors`: picks a random number of its spawnpoints.
fn select_processors(
    scenario: &ItemScenarioData,
    mut processors: Vec<usize>,
    rng: &mut impl UnityRandom,
) -> Vec<usize> {
    if processors.is_empty() {
        return Vec::new();
    }
    let count = processors.len() as f32;
    let max_inclusive = if count <= scenario.max_selections {
        count
    } else {
        scenario.max_selections
    };
    let amount = round_to_int(rng.range_f32(scenario.min_selections, max_inclusive));
    let mut selected = Vec::new();
    for _ in 0..amount {
        if processors.is_empty() {
            break;
        }
        let i = rng.range_i32(0, processors.len() as i32) as usize;
        selected.push(processors.remove(i));
    }
    selected
}

/// `Locker.ServerFillChambers` (and its overrides) for every locker of the round.
pub fn fill_lockers(
    lockers: &[LockerInstance],
    items: &AvailableItems,
    rng: &mut impl UnityRandom,
) -> Vec<SpawnedPickup> {
    // ExperimentalWeaponLocker.GloballySpawned, reset every round.
    let mut globally_spawned: HashMap<i32, i32> = HashMap::new();
    let mut pickups = Vec::new();
    for instance in lockers {
        let locker = instance.data;
        if locker.is_micro_hid_pedestal() {
            // MicroHIDPedestal.ServerFillChambers: one Micro-HID, kept locked.
            let before = pickups.len();
            spawn_in_chamber(instance, 0, ITEM_MICRO_HID, 1, None, items, &mut pickups);
            for p in &mut pickups[before..] {
                p.locked = true;
            }
            continue;
        }
        if locker.is_personnel() {
            fill_personnel(instance, items, rng, &mut pickups);
            continue;
        }
        // Each instance has its own copy of the loot table (RemainingUses counts down).
        let mut remaining: Vec<i32> = locker.loot.iter().map(|l| l.remaining_uses).collect();
        let mut chambers: Vec<usize> = (0..locker.chambers.len()).collect();
        if locker.min_chambers_to_fill != 0
            && locker.max_chambers_to_fill >= locker.min_chambers_to_fill
        {
            let to_remove = locker.chambers.len() as i32
                - rng.range_i32(locker.min_chambers_to_fill, locker.max_chambers_to_fill + 1);
            for _ in 0..to_remove {
                let i = rng.range_i32(0, chambers.len() as i32) as usize;
                chambers.remove(i);
            }
        }
        for chamber in chambers {
            let pick = if locker.is_experimental() {
                fill_experimental(locker, &mut globally_spawned, rng)
            } else {
                fill_regular(locker, chamber, &mut remaining, rng)
            };
            if let Some((item, amount)) = pick {
                spawn_in_chamber(instance, chamber, item, amount, None, items, &mut pickups);
            }
        }
    }
    pickups
}

/// `PersonnelLocker.ServerFillChambers`: each chamber gets one set of items, or nothing.
fn fill_personnel(
    instance: &LockerInstance,
    items: &AvailableItems,
    rng: &mut impl UnityRandom,
    out: &mut Vec<SpawnedPickup>,
) {
    let locker = instance.data;
    for (index, chamber) in locker.chambers.iter().enumerate() {
        let mut roll = rng.range_f32(0.0, 1.0);
        let picked = locker.personnel_loot.iter().find(|loot| {
            roll -= loot.chance;
            roll <= 0.0
        });
        for loot in picked.iter().flat_map(|set| &set.items) {
            let accepted = &chamber.acceptable_items;
            if !accepted.is_empty() && !accepted.contains(&loot.item) {
                continue;
            }
            let is_ammo = items
                .get(&loot.item)
                .is_some_and(|item| item.category == CATEGORY_AMMO);
            let (amount, ammo) = if is_ammo {
                (1, u16::try_from(loot.count).ok())
            } else {
                (loot.count, None)
            };
            spawn_in_chamber(instance, index, loot.item, amount, ammo, items, out);
        }
    }
}

/// `Locker.FillChamber`: a loot entry weighted by `ProbabilityPoints + 1`, and an amount.
fn fill_regular(
    locker: &LockerData,
    chamber: usize,
    remaining: &mut [i32],
    rng: &mut impl UnityRandom,
) -> Option<(i32, i32)> {
    let acceptable = &locker.chambers[chamber].acceptable_items;
    let mut tickets = Vec::new();
    for (i, loot) in locker.loot.iter().enumerate() {
        if remaining[i] > 0 && (acceptable.is_empty() || acceptable.contains(&loot.item)) {
            tickets.extend(std::iter::repeat_n(
                i,
                (loot.probability_points + 1).max(0) as usize,
            ));
        }
    }
    if tickets.is_empty() {
        return None;
    }
    let i = tickets[rng.range_i32(0, tickets.len() as i32) as usize];
    let loot = &locker.loot[i];
    let amount = rng.range_i32(loot.min_per_chamber, loot.max_per_chamber + 1);
    remaining[i] -= 1;
    Some((loot.item, amount))
}

/// `ExperimentalWeaponLocker.FillChamber`: one item, uniformly among those under their global limit.
fn fill_experimental(
    locker: &LockerData,
    globally_spawned: &mut HashMap<i32, i32>,
    rng: &mut impl UnityRandom,
) -> Option<(i32, i32)> {
    let under_limit = |item: i32, spawned: &HashMap<i32, i32>| {
        locker
            .global_limits
            .iter()
            .find(|l| l.item == item)
            .is_none_or(|l| spawned.get(&item).copied().unwrap_or(0) < l.limit)
    };
    let candidates: Vec<i32> = locker
        .loot
        .iter()
        .map(|l| l.item)
        .filter(|&i| under_limit(i, globally_spawned))
        .collect();
    if candidates.is_empty() {
        return None;
    }
    let item = candidates[rng.range_i32(0, candidates.len() as i32) as usize];
    *globally_spawned.entry(item).or_insert(0) += 1;
    Some((item, 1))
}

/// `LockerChamber.SpawnItem` with `GetSpawnpoint` (incl. `PrecisionLockerChamber` overrides).
fn spawn_in_chamber(
    instance: &LockerInstance,
    chamber_index: usize,
    item: i32,
    amount: i32,
    ammo: Option<u16>,
    items: &AvailableItems,
    out: &mut Vec<SpawnedPickup>,
) {
    let locker = instance.data;
    if item == ITEM_NONE {
        return;
    }
    let Some(weight) = pickup_weight(items, item) else {
        return;
    };
    let Some(chamber) = locker.chambers.get(chamber_index) else {
        return;
    };
    for i in 0..amount {
        let at = chamber
            .spawnpoint_overrides
            .iter()
            .find(|o| o.items.contains(&item))
            .map(|o| &o.spawnpoint)
            .or_else(|| {
                if chamber.use_multiple_spawnpoints && !chamber.spawnpoints.is_empty() {
                    Some(&chamber.spawnpoints[i as usize % chamber.spawnpoints.len()])
                } else {
                    chamber.spawnpoint.as_ref()
                }
            });
        let Some(at) = at else {
            continue;
        };
        out.push(SpawnedPickup {
            item_type: item,
            position: add(
                instance.position,
                rotate(instance.rotation, at.local_position),
            ),
            rotation: qmul(instance.rotation, at.local_rotation),
            weight,
            // A chamber without a door animator is opened at once (OnFirstTimeOpen): content
            // unlocked, nothing held back.
            locked: chamber.has_animator,
            source: PickupSource::Locker {
                locker: instance.reference,
                chamber: chamber_index,
                ammo,
            },
            deferred: (chamber.spawn_on_first_opening && chamber.has_animator)
                .then_some(Deferral::ChamberOpening),
        });
    }
}

/// Weight a pickup of this item gets (`PickupSyncInfo(id, template.Weight)`), or `None` when
/// the item cannot be spawned (not available, or without a pickup model).
fn pickup_weight(items: &AvailableItems, item: i32) -> Option<Option<f32>> {
    let template = items.get(&item)?;
    template.pickup.as_ref()?;
    Some(Some(template.weight.kg()))
}

/// `GetRandomItemPreset`: `num = Random.Range(0, total)`, first entry whose running sum reaches it.
fn weighted_pick(weights: &[f32], rng: &mut impl UnityRandom) -> Option<usize> {
    if weights.is_empty() {
        return None;
    }
    let total: f32 = weights.iter().sum();
    let roll = rng.range_f32(0.0, total);
    let mut cumulative = 0.0f32;
    for (i, w) in weights.iter().enumerate() {
        cumulative += w;
        if roll <= cumulative {
            return Some(i);
        }
    }
    None
}

/// `RandomElement.RandomItem`.
fn random_item<'t, T>(list: &'t [T], rng: &mut impl UnityRandom) -> Option<&'t T> {
    if list.is_empty() {
        return None;
    }
    Some(&list[rng.range_i32(0, list.len() as i32) as usize])
}

/// `Mathf.RoundToInt`: ties to even.
fn round_to_int(value: f32) -> i32 {
    (value as f64).round_ties_even() as i32
}
