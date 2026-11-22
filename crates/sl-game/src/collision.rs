//! The facility's collision world: the colliders of every generated room and room connector,
//! with door panels grouped by their door's net id so closed doors block and open ones do not;
//! the structures the distributor spawned; and the elevator chambers as moving bodies.
//!
//! Every static collider is owned by a room (`Placement` owner = room index + 1): room
//! colliders by their own room, connectors and structures by the room they stand in. Chambers
//! are owned by `ELEVATOR_OWNER`, since the room they are in changes as they move.

use std::collections::HashMap;

use sl_mapgen::{Facility, SpawnedStructure};
use sl_physics::PhysicsWorld;
use sl_physics::data::{ColliderFile, DataError, WorldBuilder};

use crate::geometry::Vec3;
use crate::zones::coords;

/// The owner of the colliders of elevator chambers.
pub const ELEVATOR_OWNER: u32 = u32::MAX;

/// One animated door panel: its hierarchy path from the identity root, the closed -> open world
/// translation, and the authored-pose offset from closed (nonzero for doors that spawn open).
pub type DoorPanelMotion = (String, Vec3, Vec3);

/// Animated door panels by door net id. Colliders below a panel path ride its motion.
pub type DoorPanelMap = HashMap<u32, Vec<DoorPanelMotion>>;

/// What the collision world holds besides the rooms and connectors.
#[derive(Clone, Copy, Debug, Default)]
pub struct Extras<'a> {
    /// Structures by prefab name, at their pose.
    pub structures: &'a [SpawnedStructure],
    /// Elevator chambers: (net id, prefab name); their body id is the net id.
    pub chambers: &'a [(u32, String)],
    /// Animated door panels by door net id (see `DoorPanelMotion`). `None` keeps every door
    /// collider static.
    pub door_panels: Option<&'a DoorPanelMap>,
}

/// The index of the room a position is in: the room registered at its grid cell, else the
/// closest room.
pub fn room_of(facility: &Facility, position: Vec3) -> Option<usize> {
    let cell = coords(position);
    facility
        .rooms
        .iter()
        .position(|r| coords(r.position) == cell)
        .or_else(|| {
            facility
                .rooms
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    let d: f32 = (0..3).map(|k| (r.position[k] - position[k]).powi(2)).sum();
                    (i, d)
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| i)
        })
}

/// Builds the collision world. `owners` maps (prefab instance, identity path) to the net id of
/// the spawned object (see `MapObject::instance` and `MapObject::path`). Also returns the
/// prefabs that have no collider data.
pub fn build_collisions(
    data: &ColliderFile,
    facility: &Facility,
    owners: &HashMap<(usize, String), u32>,
    extras: Extras,
) -> Result<(PhysicsWorld, Vec<String>), DataError> {
    let layer = |name: &str| data.layers.iter().position(|l| l == name).map(|i| i as u8);
    let door_layer = layer("Door");
    let glass_layer = layer("Glass");
    let room_owner = |p: Vec3| room_of(facility, p).map_or(0, |i| i as u32 + 1);
    let mut builder = WorldBuilder::new(data);
    let mut missing = Vec::new();
    let mut panel_groups: Vec<u32> = Vec::new();
    let mut place =
        |key: String, instance: usize, owner: u32, position, rotation| -> Result<(), DataError> {
            // Door panels and breakable windows are grouped by the net id of the object they
            // belong to, so opening a door or breaking a window disables exactly its colliders.
            let group_of = |c: &sl_physics::data::ColliderData| -> u32 {
                if c.layer != door_layer.unwrap_or(u8::MAX)
                    && c.layer != glass_layer.unwrap_or(u8::MAX)
                {
                    return 0;
                }
                c.identity
                    .as_ref()
                    .and_then(|identity| owners.get(&(instance, identity.clone())))
                    .copied()
                    .unwrap_or(0)
            };
            // Animated door panels: a collider below a panel's hierarchy path rides that
            // panel's closed -> open translation (the longest matching path wins).
            let panel_of = |c: &sl_physics::data::ColliderData| -> (Vec3, Vec3) {
                let group = group_of(c);
                if group == 0 {
                    return ([0.0; 3], [0.0; 3]);
                }
                let Some(panels) = extras.door_panels.and_then(|m| m.get(&group)) else {
                    return ([0.0; 3], [0.0; 3]);
                };
                let mut best: Option<(&str, Vec3, Vec3)> = None;
                for (path, delta, base) in panels {
                    if (c.path == *path || c.path.starts_with(&format!("{path}/")))
                        && best.is_none_or(|(p, _, _)| path.len() > p.len())
                    {
                        best = Some((path, *delta, *base));
                    }
                }
                match best {
                    Some((_, delta, base)) => {
                        if !panel_groups.contains(&group) {
                            panel_groups.push(group);
                        }
                        (delta, base)
                    }
                    None => ([0.0; 3], [0.0; 3]),
                }
            };
            let found = builder
                .add_prefab_with_panels(&key, position, rotation, owner, group_of, panel_of)?;
            if !found {
                missing.push(key);
            }
            Ok(())
        };
    for (index, room) in facility.rooms.iter().enumerate() {
        place(
            format!("room:{}", room.room),
            index,
            index as u32 + 1,
            room.position,
            room.rotation,
        )?;
    }
    for (index, connector) in facility.connectors.iter().enumerate() {
        place(
            format!("connector:{}", connector.prefab),
            facility.rooms.len() + index,
            room_owner(connector.position),
            connector.position,
            connector.rotation,
        )?;
    }
    for s in extras.structures {
        // Structures have no prefab instance of the map: no door panels to group.
        place(
            format!("structure:{}", s.prefab),
            usize::MAX,
            room_owner(s.position),
            s.position,
            s.rotation,
        )?;
    }
    drop(place);
    // A chamber's own door panels are left out (only floor doors open and close) and so are
    // its triggers.
    for (net_id, prefab) in extras.chambers {
        let key = format!("elevator:{prefab}");
        let found = builder.add_body(*net_id, &key, ELEVATOR_OWNER, |c| {
            !c.trigger && Some(c.layer) != door_layer
        })?;
        if !found {
            missing.push(key);
        }
    }
    let mut physics = builder.build_with_dynamics()?;
    for group in panel_groups {
        physics.register_group_panels(group);
    }
    Ok((physics, missing))
}
