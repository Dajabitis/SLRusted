//! Port of `RoomConnectorSpawnpointBase.SetupAllRoomConnectors` (server side): merging of
//! overlapping spawnpoints and `RoomConnectorSpawner.ServerSpawnAllConnectors`.
//!
//! The original keeps the spawnpoints in a `HashSet`. Its enumeration order is the order of its
//! internal slots (insertion order, with freed slots reused last-freed-first), not hash order, so
//! it is reproduced exactly by [`SlotSet`].
//!
//! One step is not reproducible: `AdvancedRoomConnectorSpawnpoint.SpawnFallback` picks with
//! `UnityEngine.Random`, which is not seeded from the map seed. Those connectors are reported
//! with all their candidates.

use crate::DotNetRandom;
use crate::data::{ConnectorTemplate, MapGenData, SpawnpointData, SpawnpointKind};
use crate::generator::SpawnedRoom;
use crate::math::{add, qmul, rotate, sub};

/// `RoomConnectorSpawnpointBase.MinSqrDistanceBetweenConnectors`.
const MERGE_SQR_DISTANCE: f32 = 1.0;
/// Values of `SpawnableRoomConnectorType`, in declaration order (`EnumUtils.Values`).
const CONNECTOR_TYPES: [u8; 14] = [0, 1, 2, 3, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

/// A room connector spawned by the server.
#[derive(Clone, Debug, PartialEq)]
pub struct SpawnedConnector {
    /// `SpawnableRoomConnectorType` of the spawned template.
    pub connector_type: u8,
    pub prefab: String,
    pub asset_id: Option<u32>,
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    /// `DesiredNametag`, applied when the template is a door.
    pub nametag: Option<String>,
    /// Path of the spawnpoint that produced it (after merging, the surviving one).
    pub spawnpoint: String,
    /// Set when the type was picked with `UnityEngine.Random`: the possible types.
    /// `connector_type` is then the first candidate.
    pub unseeded_candidates: Option<Vec<u8>>,
    /// The template carries a `RoomCullingConnection`.
    pub has_culling_connection: bool,
    /// The template carries a `DoorVariant`: its `IRoomConnector` registers
    /// rooms through `TryGetRoom` probes, not grid cells.
    pub is_door: bool,
}

/// A live spawnpoint instance (`RoomConnectorSpawnpointBase` after `Awake`).
#[derive(Clone, Debug)]
struct Spawnpoint {
    data: SpawnpointData,
    position: [f32; 3],
    rotation: [f32; 4],
    nametag: String,
}

impl Spawnpoint {
    /// `GetSpawnChanceWeight`.
    fn weight(&self, connector_type: u8) -> f32 {
        match self.data.kind {
            SpawnpointKind::Simple => {
                if self.data.types.contains(&connector_type) {
                    1.0
                } else {
                    0.0
                }
            }
            SpawnpointKind::Advanced => {
                let mut any_valid = false;
                for pair in &self.data.connectors {
                    if pair.chance > 0.0 && !pair.types.is_empty() {
                        any_valid = true;
                        if pair.types.contains(&connector_type) {
                            return pair.chance;
                        }
                    }
                }
                if any_valid {
                    0.0
                } else if connector_type != self.data.fallback_type {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }

    /// `MergeWith`: keep only the types the retired spawnpoint could also host.
    fn merge_with(&mut self, retired: &Spawnpoint) {
        match self.data.kind {
            SpawnpointKind::Simple => {
                let mut types = std::mem::take(&mut self.data.types);
                for i in (0..types.len()).rev() {
                    if retired.weight(types[i]) <= 0.0 {
                        types.remove(i);
                    }
                }
                if types.is_empty() {
                    types.push(self.data.fallback_type);
                }
                self.data.types = types;
            }
            SpawnpointKind::Advanced => {
                let mut connectors = std::mem::take(&mut self.data.connectors);
                for pair in &mut connectors {
                    for i in (0..pair.types.len()).rev() {
                        if retired.weight(pair.types[i]) <= 0.0 {
                            pair.types.remove(i);
                        }
                    }
                }
                self.data.connectors = connectors;
            }
        }
    }
}

/// Spawns every room connector for the generated rooms, as the server does after generation.
pub fn spawn_connectors(
    data: &MapGenData,
    rooms: &[SpawnedRoom],
    seed: i32,
) -> Vec<SpawnedConnector> {
    // Awake order: rooms in instantiation order, spawnpoints in hierarchy order.
    let awake = rooms.iter().flat_map(|room| {
        data.room(&room.room)
            .connector_spawnpoints
            .iter()
            .filter(|sp| sp.active)
            .map(|sp| Spawnpoint {
                data: sp.clone(),
                position: add(room.position, rotate(room.rotation, sp.local_position)),
                rotation: qmul(room.rotation, sp.local_rotation),
                nametag: sp.desired_nametag.clone(),
            })
    });
    let mut ready = resolve_conflicts(awake);

    let mut spawned = Vec::new();
    let mut rng = DotNetRandom::new(seed);
    let queue = spawn_queue(&data.connectors, &ready, &mut rng);
    let priorities = priorities(&ready);
    for connector_type in queue {
        let picked = priorities
            .iter()
            .find_map(|&p| random_spawnpoint_for_priority(&ready, connector_type, p, &mut rng));
        if let Some(index) = picked {
            let sp = ready.remove(index);
            spawned.extend(spawn(&data.connectors, &sp, connector_type, None));
        }
    }

    for sp in ready.values() {
        // SpawnFallback.
        let candidates: Vec<u8> = match sp.data.kind {
            SpawnpointKind::Advanced => sp
                .data
                .connectors
                .iter()
                .flat_map(|p| p.types.iter().copied())
                .collect(),
            SpawnpointKind::Simple => Vec::new(),
        };
        if candidates.is_empty() {
            spawned.extend(spawn(&data.connectors, sp, sp.data.fallback_type, None));
        } else if candidates.iter().all(|&t| t == candidates[0]) {
            // A random pick among identical entries is still deterministic.
            spawned.extend(spawn(&data.connectors, sp, candidates[0], None));
        } else {
            spawned.extend(spawn(&data.connectors, sp, candidates[0], Some(candidates)));
        }
    }
    spawned
}

/// `ResolveConnectorConflicts`: spawnpoints closer than 1 m are merged into the one with the
/// higher `ConnectorPriority` (ties keep the earlier one), moved to their midpoint.
fn resolve_conflicts(awake: impl Iterator<Item = Spawnpoint>) -> SlotSet<Spawnpoint> {
    let mut set: SlotSet<Spawnpoint> = SlotSet::default();
    for mut sp in awake {
        let mut keep = true;
        let mut replaced = None;
        let mut merged_into = None;
        for (index, item) in set.iter() {
            let d = sub(item.position, sp.position);
            if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] > MERGE_SQR_DISTANCE {
                continue;
            }
            if sp.data.connector_priority > item.data.connector_priority {
                merge(&mut sp, item);
                replaced = Some(index);
            } else {
                merged_into = Some(index);
                keep = false;
            }
            break;
        }
        if let Some(index) = merged_into {
            let higher = set.get_mut(index);
            merge(higher, &sp);
        }
        if keep {
            set.add(sp);
        }
        if let Some(index) = replaced {
            set.remove(index);
        }
    }
    set
}

/// `MergeRoomConnectors(higher, lower)`.
fn merge(higher: &mut Spawnpoint, lower: &Spawnpoint) {
    let sum = add(higher.position, lower.position);
    higher.position = [sum[0] / 2.0, sum[1] / 2.0, sum[2] / 2.0];
    higher.merge_with(lower);
    if !lower.nametag.is_empty() {
        higher.nametag = lower.nametag.clone();
    }
}

/// `GenerateSpawnQueue`: required instances in registration order, then the optional ones shuffled.
fn spawn_queue(
    templates: &[ConnectorTemplate],
    ready: &SlotSet<Spawnpoint>,
    rng: &mut DotNetRandom,
) -> Vec<u8> {
    let compatible = |t: u8| ready.values().filter(|sp| sp.weight(t) > 0.0).count() as i32;
    debug_assert!(
        templates
            .iter()
            .all(|t| CONNECTOR_TYPES.contains(&t.connector_type))
    );

    let mut queue = Vec::new();
    for t in templates {
        let total = compatible(t.connector_type);
        queue.extend(std::iter::repeat_n(
            t.connector_type,
            required(t, total) as usize,
        ));
    }
    let mut optional = Vec::new();
    for t in templates {
        let total = compatible(t.connector_type);
        optional.extend(std::iter::repeat_n(
            t.connector_type,
            optional_count(t, total) as usize,
        ));
    }
    // CollectionExtensions.ShuffleList.
    let mut n = optional.len() as i32;
    while n > 1 {
        n -= 1;
        let k = rng.next_max(n + 1);
        optional.swap(k as usize, n as usize);
    }
    queue.extend(optional);
    queue
}

/// `Mathf.RoundToInt`: `Math.Round` on the float, ties to even.
fn round_to_int(value: f32) -> i32 {
    (value as f64).round_ties_even() as i32
}

/// `RoomConnectorSpawnData.GetRequired`.
fn required(t: &ConnectorTemplate, total: i32) -> i32 {
    t.min_instances
        .max(round_to_int(total as f32 * t.min_percent))
}

/// `RoomConnectorSpawnData.GetOptional`.
fn optional_count(t: &ConnectorTemplate, total: i32) -> i32 {
    let max = t
        .max_instances
        .min(round_to_int(total as f32 * t.max_percent));
    (max - required(t, total)).max(0)
}

/// `GetAllPriorities`: distinct spawn priorities, highest first.
fn priorities(ready: &SlotSet<Spawnpoint>) -> Vec<i32> {
    let mut list: Vec<i32> = Vec::new();
    for sp in ready.values() {
        let p = sp.data.spawn_priority;
        if list.contains(&p) {
            continue;
        }
        match list.iter().position(|&existing| p > existing) {
            Some(i) => list.insert(i, p),
            None => list.push(p),
        }
    }
    list
}

/// `TryGetRandomSpawnpointForPriority`: weighted pick (in double) among compatible spawnpoints.
fn random_spawnpoint_for_priority(
    ready: &SlotSet<Spawnpoint>,
    connector_type: u8,
    priority: i32,
    rng: &mut DotNetRandom,
) -> Option<usize> {
    let compatible: Vec<(usize, f32)> = ready
        .iter()
        .filter(|(_, sp)| sp.data.spawn_priority == priority)
        .map(|(i, sp)| (i, sp.weight(connector_type)))
        .filter(|&(_, w)| w > 0.0)
        .collect();
    if compatible.is_empty() {
        return None;
    }
    let total: f64 = compatible.iter().fold(0.0, |acc, &(_, w)| acc + w as f64);
    let roll = rng.next_double() * total;
    let mut cumulative = 0.0f64;
    for (index, weight) in compatible {
        cumulative += weight as f64;
        if roll <= cumulative {
            return Some(index);
        }
    }
    None
}

/// `RoomConnectorSpawnpointBase.Spawn`: instantiates the template registered for the type.
fn spawn(
    templates: &[ConnectorTemplate],
    sp: &Spawnpoint,
    connector_type: u8,
    unseeded: Option<Vec<u8>>,
) -> Option<SpawnedConnector> {
    let template = templates
        .iter()
        .find(|t| t.connector_type == connector_type)?;
    Some(SpawnedConnector {
        connector_type,
        prefab: template.prefab.clone(),
        asset_id: template.asset_id,
        position: sp.position,
        rotation: sp.rotation,
        nametag: (!sp.nametag.is_empty()).then(|| sp.nametag.clone()),
        spawnpoint: sp.data.path.clone(),
        unseeded_candidates: unseeded,
        has_culling_connection: template.has_culling_connection,
        is_door: template.is_door,
    })
}

/// The enumeration-order behaviour of .NET's `HashSet<T>` (as shipped with the game): items live
/// in slots enumerated by index; removal frees a slot, and the next addition reuses the most
/// recently freed one. When the set becomes empty, slot numbering restarts.
#[derive(Debug)]
pub(crate) struct SlotSet<T> {
    slots: Vec<Option<T>>,
    free: Vec<usize>,
    count: usize,
}

impl<T> Default for SlotSet<T> {
    fn default() -> Self {
        Self {
            slots: Vec::new(),
            free: Vec::new(),
            count: 0,
        }
    }
}

impl<T> SlotSet<T> {
    pub(crate) fn add(&mut self, value: T) -> usize {
        self.count += 1;
        match self.free.pop() {
            Some(index) => {
                self.slots[index] = Some(value);
                index
            }
            None => {
                self.slots.push(Some(value));
                self.slots.len() - 1
            }
        }
    }

    pub(crate) fn remove(&mut self, index: usize) -> T {
        let value = self.slots[index].take().expect("slot is occupied");
        self.count -= 1;
        if self.count == 0 {
            self.slots.clear();
            self.free.clear();
        } else {
            self.free.push(index);
        }
        value
    }

    pub(crate) fn get_mut(&mut self, index: usize) -> &mut T {
        self.slots[index].as_mut().expect("slot is occupied")
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (usize, &T)> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.as_ref().map(|v| (i, v)))
    }

    pub(crate) fn values(&self) -> impl Iterator<Item = &T> {
        self.iter().map(|(_, v)| v)
    }
}

#[cfg(test)]
mod tests {
    use super::SlotSet;

    #[test]
    fn slot_set_reuses_last_freed_slot() {
        let mut set = SlotSet::default();
        for v in ['a', 'b', 'c', 'd'] {
            set.add(v);
        }
        set.remove(1);
        set.remove(2);
        set.add('e'); // takes slot 2 (freed last)
        set.add('f'); // takes slot 1
        set.add('g');
        assert_eq!(set.values().copied().collect::<String>(), "afedg");
    }

    #[test]
    fn slot_set_restarts_when_emptied() {
        let mut set = SlotSet::default();
        set.add(1);
        set.add(2);
        set.remove(0);
        set.remove(1);
        set.add(3);
        set.add(4);
        assert_eq!(
            set.iter().map(|(i, v)| (i, *v)).collect::<Vec<_>>(),
            vec![(0, 3), (1, 4)]
        );
    }
}
