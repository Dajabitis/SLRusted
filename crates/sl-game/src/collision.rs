//! The facility's collision world: the colliders of every generated room and room connector,
//! with door panels grouped by their door's net id so closed doors block and open ones do not.

use std::collections::HashMap;

use sl_mapgen::Facility;
use sl_physics::PhysicsWorld;
use sl_physics::data::{ColliderFile, DataError, WorldBuilder};

/// Builds the collision world. `owners` maps (prefab instance, identity path) to the net id of
/// the spawned object (see `MapObject::instance` and `MapObject::path`). Also returns the
/// prefabs that have no collider data.
pub fn build_collisions(
    data: &ColliderFile,
    facility: &Facility,
    owners: &HashMap<(usize, String), u32>,
) -> Result<(PhysicsWorld, Vec<String>), DataError> {
    let door_layer = data
        .layers
        .iter()
        .position(|l| l == "Door")
        .map(|i| i as u8);
    let mut builder = WorldBuilder::new(data);
    let mut missing = Vec::new();
    let mut place = |key: String, instance: usize, position, rotation| -> Result<(), DataError> {
        let found = builder.add_prefab(&key, position, rotation, |c| {
            match (&c.identity, door_layer) {
                (Some(identity), Some(door)) if c.layer == door => owners
                    .get(&(instance, identity.clone()))
                    .copied()
                    .unwrap_or(0),
                _ => 0,
            }
        })?;
        if !found {
            missing.push(key);
        }
        Ok(())
    };
    for (index, room) in facility.rooms.iter().enumerate() {
        place(
            format!("room:{}", room.room),
            index,
            room.position,
            room.rotation,
        )?;
    }
    for (index, connector) in facility.connectors.iter().enumerate() {
        place(
            format!("connector:{}", connector.prefab),
            facility.rooms.len() + index,
            connector.position,
            connector.rotation,
        )?;
    }
    Ok((builder.build(), missing))
}
