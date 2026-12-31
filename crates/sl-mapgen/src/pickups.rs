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
        /// PersonnelLocker ammo bundles author a stack count, not separate ammo pickups.
        ammo_amount: Option<u16>,
    },
}

/// Which locker an item is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LockerRef {
    /// A locker structure (index into the spawned structures).
    Structure(usize),
    /// A locker built into a generated room (room index, locker index within the room).
    Room { room: usize, locker: usize },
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
        if let Some(personnel) = &locker.personnel {
            if personnel.loots.is_empty() {
                continue;
            }
            // PersonnelLocker.ServerFillChambers: a fresh Random.value per chamber,
            // choosing one ordered bundle. Empty bundles and uncovered probability
            // mass produce nothing; there is no per-locker RemainingUses budget.
            for chamber in 0..locker.chambers.len() {
                let Some(bundle) = personnel_bundle(&personnel.loots, rng.range_f32(0.0, 1.0))
                else {
                    continue;
                };
                for loot in &bundle.items {
                    if loot.item == ITEM_NONE
                        || !(locker.chambers[chamber].acceptable_items.is_empty()
                            || locker.chambers[chamber]
                                .acceptable_items
                                .contains(&loot.item))
                    {
                        continue;
                    }
                    let (amount, ammo_amount) = if items
                        .get(&loot.item)
                        .is_some_and(|template| template.category == 8)
                    {
                        // ItemCategory.Ammo: one pickup with Count saved rounds.
                        // Zero means retain the authored pickup template's default.
                        let Ok(ammo) = u16::try_from(loot.count) else {
                            continue;
                        };
                        (1, (ammo != 0).then_some(ammo))
                    } else {
                        (loot.count, None)
                    };
                    spawn_in_chamber(
                        instance,
                        chamber,
                        loot.item,
                        amount,
                        ammo_amount,
                        items,
                        &mut pickups,
                    );
                }
            }
            continue;
        }
        if locker.is_micro_hid_pedestal() {
            // MicroHIDPedestal.ServerFillChambers: one Micro-HID, kept locked.
            let before = pickups.len();
            spawn_in_chamber(instance, 0, ITEM_MICRO_HID, 1, None, items, &mut pickups);
            for p in &mut pickups[before..] {
                p.locked = true;
            }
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

/// PersonnelLocker.FillChamber subtracts each chance in order and selects
/// the first whose remaining roll is <= 0. No normalization or reroll.
fn personnel_bundle(
    loots: &[crate::data::PersonnelLoot],
    mut roll: f32,
) -> Option<&crate::data::PersonnelLoot> {
    for entry in loots {
        roll -= entry.chance;
        if roll <= 0.0 {
            return Some(entry);
        }
    }
    None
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
    ammo_amount: Option<u16>,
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
                ammo_amount,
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

#[cfg(test)]
mod personnel_tests {
    use super::*;
    use crate::data::{PersonnelLoot, PersonnelLootItem};
    use sl_world::items::{ItemWeight, PickupTemplate};
    use std::collections::{BTreeMap, VecDeque};

    struct Rolls(VecDeque<f32>);
    impl UnityRandom for Rolls {
        fn range_f32(&mut self, min: f32, max: f32) -> f32 {
            assert_eq!((min, max), (0.0, 1.0));
            self.0.pop_front().expect("one roll per chamber")
        }
        fn range_i32(&mut self, _: i32, _: i32) -> i32 {
            panic!("personnel bundles do not use generic weighted item selection")
        }
    }

    fn loot(chance: f32, items: &[(i32, i32)]) -> PersonnelLoot {
        PersonnelLoot {
            chance,
            items: items
                .iter()
                .map(|&(item, count)| PersonnelLootItem { item, count })
                .collect(),
        }
    }

    #[test]
    fn personnel_ordered_roll_keeps_empty_and_uncovered_probability() {
        let loots = [loot(0.5, &[(10, 2)]), loot(0.25, &[])];
        for roll in [0.0, 0.25, 0.5] {
            assert_eq!(personnel_bundle(&loots, roll).unwrap().items[0].item, 10);
        }
        for roll in [f32::from_bits(0.5f32.to_bits() + 1), 0.75] {
            assert!(personnel_bundle(&loots, roll).unwrap().items.is_empty());
        }
        assert!(personnel_bundle(&loots, 0.9).is_none());
        assert!(personnel_bundle(&[], 0.0).is_none());
    }

    fn template(item_type: i32, category: i32) -> ItemTemplate {
        ItemTemplate {
            item_type,
            name: String::new(),
            script: String::new(),
            prefab: String::new(),
            category,
            tier_flags: 0,
            weight: ItemWeight::Known(0.75),
            pickup: Some(PickupTemplate {
                script: String::new(),
                prefab: String::new(),
                asset_id: Some(1),
                saved_ammo: (category == 8).then_some(20),
            }),
            holidays: None,
            fields: BTreeMap::new(),
        }
    }

    fn locker() -> LockerData {
        let chamber = |name| {
            serde_json::json!({
                "script":"LockerChamber", "path":name,
                "acceptable_items":[], "required_permissions":0,
                "spawn_on_first_opening":true, "has_animator":true,
                "use_multiple_spawnpoints":false, "animation_time":1.0,
                "spawnpoint":{"path":"position","local_position":[0,1,0],"local_rotation":[0,0,0,1]},
                "spawnpoints":[], "spawnpoint_overrides":[]
            })
        };
        serde_json::from_value(serde_json::json!({
            "script":"MapGeneration.Distributors.PersonnelLocker",
            "loot":[], "min_chambers_to_fill":0, "max_chambers_to_fill":0, "global_limits":[],
            "chambers":[chamber("Door"),chamber("Drawer")],
            "personnel":{"owner":1,"loots":[
                {"chance":0.5,"items":[{"item":10,"count":50},{"item":11,"count":2},{"item":-1,"count":1}]},
                {"chance":0.5,"items":[]}
            ]}
        })).unwrap()
    }

    #[test]
    fn personnel_chambers_roll_bundles_independently_and_preserve_ammo_stack() {
        let data = locker();
        let a = template(10, 8);
        let b = template(11, 2);
        let items = BTreeMap::from([(10, &a), (11, &b)]);
        let instance = LockerInstance {
            reference: LockerRef::Structure(7),
            data: &data,
            position: [1.0, 2.0, 3.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
        };
        let mut rng = Rolls(VecDeque::from([0.5, 0.75]));
        let first = fill_lockers(std::slice::from_ref(&instance), &items, &mut rng);
        assert!(rng.0.is_empty());
        assert_eq!(first.len(), 3);
        assert_eq!(
            first.iter().map(|p| p.item_type).collect::<Vec<_>>(),
            [10, 11, 11]
        );
        for p in &first {
            assert_eq!(p.position, [1.0, 3.0, 3.0]);
            assert_eq!(p.weight, Some(0.75));
            assert!(p.locked);
            assert_eq!(p.deferred, Some(Deferral::ChamberOpening));
            assert_eq!(
                p.source,
                PickupSource::Locker {
                    locker: instance.reference,
                    chamber: 0,
                    ammo_amount: (p.item_type == 10).then_some(50)
                }
            );
        }
        let mut rng = Rolls(VecDeque::from([0.5, 0.5]));
        let both = fill_lockers(&[instance], &items, &mut rng);
        assert_eq!(both.len(), 6);
        for chamber in [0, 1] {
            let entries: Vec<_> = both
                .iter()
                .filter(|p| {
                    matches!(
                p.source,PickupSource::Locker { chamber:c,.. } if c == chamber)
                })
                .collect();
            assert_eq!(entries.len(), 3);
            assert_eq!(
                entries
                    .iter()
                    .filter(|p| matches!(
                        p.source,
                        PickupSource::Locker {
                            ammo_amount: Some(50),
                            ..
                        }
                    ))
                    .count(),
                1
            );
        }
    }
}
