//! Port of `StructureDistributor` (server side): lockers, pedestals, generators, workstations.
//!
//! Unlike the facility layout this is not reproducible from the map seed: the game draws with
//! `UnityEngine.Random`, which is never seeded from it, and the client only receives the
//! spawned objects. The port keeps the distribution rules and takes any [`UnityRandom`].

use std::collections::HashSet;

use crate::connectors::SlotSet;
use crate::curve::AnimationCurve;
use crate::data::{MapGenData, StructureSpawnpointData, StructureTemplate};
use crate::generator::Facility;
use crate::math::{add, qmul, rotate};

/// The subset of `UnityEngine.Random` the distributors use.
pub trait UnityRandom {
    /// `Random.Range(float min, float max)`.
    fn range_f32(&mut self, min: f32, max: f32) -> f32;
    /// `Random.Range(int min, int max)`, max exclusive (returns `min` when `max <= min`).
    fn range_i32(&mut self, min: i32, max: i32) -> i32;
}

impl UnityRandom for crate::DotNetRandom {
    fn range_f32(&mut self, min: f32, max: f32) -> f32 {
        min + (max - min) * self.next_double() as f32
    }

    fn range_i32(&mut self, min: i32, max: i32) -> i32 {
        if max <= min {
            min
        } else {
            self.next_range(min, max)
        }
    }
}

/// A structure placed by the distributor.
#[derive(Clone, Debug, PartialEq)]
pub struct SpawnedStructure {
    /// Index into `StructureSettings::templates`.
    pub template: usize,
    pub prefab: String,
    pub asset_id: Option<u32>,
    pub structure_type: i32,
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub spawnpoint: String,
    /// The structure is network-spawned only once this named door opens (or is destroyed).
    pub deferred_until_door: Option<String>,
}

/// A structure spawnpoint placed in the world by a generated room.
#[derive(Clone, Debug)]
pub struct WorldStructureSpawnpoint<'a> {
    pub data: &'a StructureSpawnpointData,
    pub position: [f32; 3],
    pub rotation: [f32; 4],
}

/// Active structure spawnpoints of the facility, in wake-up order.
pub fn structure_spawnpoints<'a>(
    data: &'a MapGenData,
    facility: &Facility,
) -> Vec<WorldStructureSpawnpoint<'a>> {
    facility
        .rooms
        .iter()
        .flat_map(|room| {
            data.room(&room.room)
                .structure_spawnpoints
                .iter()
                .filter(|sp| sp.active)
                .map(move |sp| WorldStructureSpawnpoint {
                    data: sp,
                    position: add(room.position, rotate(room.rotation, sp.local_position)),
                    rotation: qmul(room.rotation, sp.local_rotation),
                })
        })
        .collect()
}

/// `DoorNametagExtension.NamedDoors`: doors named inside rooms and connector doors that
/// received a spawnpoint's nametag.
pub fn named_doors(data: &MapGenData, facility: &Facility) -> HashSet<String> {
    let in_rooms = facility
        .rooms
        .iter()
        .flat_map(|room| data.room(&room.room).door_nametags.iter())
        .filter(|n| n.active && !n.nametag.is_empty())
        .map(|n| n.nametag.clone());
    let on_connectors = facility.connectors.iter().filter_map(|c| {
        let is_door = data
            .connectors
            .iter()
            .any(|t| t.connector_type == c.connector_type && t.is_door);
        if is_door { c.nametag.clone() } else { None }
    });
    in_rooms.chain(on_connectors).collect()
}

/// Smallest and largest amount a template can draw: the floored curve over [0, 1]. The curve
/// is not monotonic, so this samples it rather than reading `MaxAmount` (its value at 1).
pub fn amount_bounds(template: &StructureTemplate) -> Result<(i32, i32), String> {
    const SAMPLES: u32 = 100_000;
    let curve = AnimationCurve::new(&template.curve)?;
    let (mut min, mut max) = (i32::MAX, i32::MIN);
    for i in 0..=SAMPLES {
        let amount = curve.evaluate(i as f32 / SAMPLES as f32).floor() as i32;
        min = min.min(amount);
        max = max.max(amount);
    }
    Ok((min, max))
}

/// `StructureDistributor.PlaceSpawnables`.
pub fn distribute_structures(
    data: &MapGenData,
    facility: &Facility,
    rng: &mut impl UnityRandom,
) -> Result<Vec<SpawnedStructure>, String> {
    let templates = &data.structures.templates;
    let queue = prepare_queue(templates, rng)?;
    let doors = named_doors(data, facility);

    let mut available = SlotSet::default();
    for sp in structure_spawnpoints(data, facility) {
        available.add(sp);
    }
    let mut missing: HashSet<usize> = HashSet::new();
    let mut spawned = Vec::new();
    for id in queue {
        if missing.contains(&id) {
            continue;
        }
        let template = &templates[id];
        let candidates: Vec<usize> = available
            .iter()
            .filter(|(_, sp)| sp.data.compatible.contains(&template.structure_type))
            .map(|(i, _)| i)
            .collect();
        if candidates.is_empty() {
            missing.insert(id);
            continue;
        }
        let index = candidates[rng.range_i32(0, candidates.len() as i32) as usize];
        let sp = available.remove(index);
        let trigger = &sp.data.trigger_door_name;
        spawned.push(SpawnedStructure {
            template: id,
            prefab: template.prefab.clone(),
            asset_id: template.asset_id,
            structure_type: template.structure_type,
            position: sp.position,
            rotation: sp.rotation,
            spawnpoint: sp.data.path.clone(),
            deferred_until_door: (!trigger.is_empty() && doors.contains(trigger))
                .then(|| trigger.clone()),
        });
    }
    Ok(spawned)
}

/// `PrepareQueueForStructures`: each template draws its amount from its curve; the first
/// `MinAmount` instances go first in template order, the rest follow in random order.
fn prepare_queue(
    templates: &[StructureTemplate],
    rng: &mut impl UnityRandom,
) -> Result<Vec<usize>, String> {
    let mut queue = Vec::new();
    let mut optional = Vec::new();
    for (i, template) in templates.iter().enumerate() {
        let curve = AnimationCurve::new(&template.curve)
            .map_err(|e| format!("{}: {e}", template.prefab))?;
        let min_amount = curve.evaluate(0.0).floor() as i32;
        let amount = curve.evaluate(rng.range_f32(0.0, 1.0)).floor() as i32;
        for j in 0..amount {
            if j < min_amount {
                queue.push(i)
            } else {
                optional.push(i)
            }
        }
    }
    while !optional.is_empty() {
        let index = rng.range_i32(0, optional.len() as i32) as usize;
        queue.push(optional.remove(index));
    }
    Ok(queue)
}
