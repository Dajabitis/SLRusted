//! Port of `HazardsDistributor` (server side): environmental hazards (sinkholes) at their
//! spawnpoints, each with the spawn chance from the server config.

use crate::data::MapGenData;
use crate::generator::Facility;
use crate::math::{add, qmul, rotate};
use crate::structures::UnityRandom;

/// An environmental hazard spawned by the distributor.
#[derive(Clone, Debug, PartialEq)]
pub struct SpawnedHazard {
    pub prefab: String,
    pub script: String,
    pub asset_id: Option<u32>,
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    /// `HazardSpawnpointBase.SpawnScale`, set as the hazard's local scale (it has no parent).
    pub scale: [f32; 3],
    pub spawnpoint: String,
}

/// `HazardsDistributor.PlaceSpawnables`. `spawn_chance` maps a spawnpoint script to its
/// `MaximumSpawnChance` (a percentage read from the server config, e.g. `sinkhole_spawn_chance`).
pub fn distribute_hazards(
    data: &MapGenData,
    facility: &Facility,
    spawn_chance: impl Fn(&str) -> f32,
    rng: &mut impl UnityRandom,
) -> Vec<SpawnedHazard> {
    let mut hazards = Vec::new();
    for room in &facility.rooms {
        for sp in data
            .room(&room.room)
            .hazard_spawnpoints
            .iter()
            .filter(|sp| sp.active)
        {
            // Spawns unless MaximumSpawnChance <= Random.Range(0, 100).
            if spawn_chance(&sp.script) <= rng.range_i32(0, 100) as f32 {
                continue;
            }
            hazards.push(SpawnedHazard {
                prefab: sp.hazard_prefab.clone(),
                script: sp.hazard_script.clone(),
                asset_id: sp.asset_id,
                position: add(room.position, rotate(room.rotation, sp.local_position)),
                rotation: qmul(room.rotation, sp.local_rotation),
                scale: sp.scale,
                spawnpoint: sp.path.clone(),
            });
        }
    }
    hazards
}
