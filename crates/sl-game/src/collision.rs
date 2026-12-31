//! The facility's collision world: the colliders of every generated room and room connector,
//! with door panels grouped by their door's net id so closed doors block and open ones do not;
//! the structures the distributor spawned; and the elevator chambers as moving bodies.
//!
//! Every static collider is owned by a room (`Placement` owner = room index + 1): room
//! colliders by their own room, connectors and structures by the room they stand in. Chambers
//! are owned by `ELEVATOR_OWNER`, since the room they are in changes as they move.

use std::collections::HashMap;

use sl_mapgen::{Facility, SpawnedStructure};
use sl_physics::data::{ColliderData, ColliderFile, DataError, ShapeData, WorldBuilder};
use sl_physics::{Filter, PanelMotion, PhysicsWorld};

use crate::chopper::{ANIMATED, CHOPPER_GROUP, ChopperFile, body_id};
use crate::elevators::gate_b_animation as gate_b;
use crate::lockers::{LockerPanel, STRUCTURE_PLACEMENT_BASE, matching_motions};

use crate::geometry::{Vec3, add, rotate, scale};
use crate::zones::coords;

/// The owner of the colliders of elevator chambers.
pub const ELEVATOR_OWNER: u32 = u32::MAX;

/// One animated door panel: its hierarchy path from the identity root, the closed -> open world
/// translation, and the authored-pose offset from closed (nonzero for doors that spawn open).
pub type DoorPanelMotion = (String, Vec3, Vec3);

/// Animated door panels by door net id. Colliders below a panel path ride its motion.
pub type DoorPanelMap = HashMap<u32, Vec<DoorPanelMotion>>;

/// Every spawn of an identity whose `(prefab instance, path)` key is not unique: a prefab can
/// hold duplicate sibling names, and the colliders are attributed to the nearest spawn.
pub type DuplicateOwners = HashMap<(usize, String), Vec<(u32, Vec3)>>;

/// Spawned identities keyed by room instance and Unity component source key.
pub type SourceOwners = HashMap<(usize, String), u32>;

/// `WallableSmallNodeRoomConnector` wall panels get their own collision groups, distinct from the
/// door's net id (which groups the moving door panels): the forward/back wall panels stay solid
/// while the door opens. The groups are derived from the door's net id so they never collide with
/// a net-id group (`net_id * 4` is a multiple of 4, net ids are not) nor with each other.
pub fn wall_panel_group(net_id: u32, forward: bool) -> u32 {
    net_id * 4 + if forward { 1 } else { 2 }
}

/// `ElevatorSquish` triggers toggle independently of the chamber shell and doors.
pub(crate) fn elevator_pit_group(net_id: u32) -> u32 {
    0x4000_0000 | net_id
}

/// The animated motion of the collider at `path`, when a panel's hierarchy path is its ancestor.
/// The longest matching path wins for nested transforms (a leaf inside an animated frame).
fn panel_motion_for(panels: Option<&Vec<DoorPanelMotion>>, path: &str) -> (Vec<PanelMotion>, Vec3) {
    let Some(panels) = panels else {
        return (Vec::new(), [0.0; 3]);
    };
    let mut best: Option<(&str, Vec3, Vec3)> = None;
    for (panel, delta, base) in panels {
        if (path == panel || path.starts_with(&format!("{panel}/")))
            && best.is_none_or(|(p, _, _)| panel.len() > p.len())
        {
            best = Some((panel, *delta, *base));
        }
    }
    match best {
        Some((_, delta, base)) => (vec![PanelMotion::sliding(delta, base)], [0.0; 3]),
        None => (Vec::new(), [0.0; 3]),
    }
}

/// Both landmarks must have the exact unique authored identity on the solid
/// layer. An uncertain anchor leaves the original body untouched.
fn has_gate_b_landmarks(data: &ColliderFile, colliders: &[ColliderData]) -> bool {
    let Some(default_layer) = data.layers.iter().position(|layer| layer == "Default") else {
        return false;
    };
    let get = |path: &str| {
        let mut found = colliders.iter().filter(|c| c.path == path);
        let c = found.next()?;
        (found.next().is_none()
            && usize::from(c.layer) == default_layer
            && !c.trigger
            && c.identity.as_deref() == Some(gate_b::PREFAB)
            && c.identity_source.is_some())
        .then_some(c)
    };
    let (Some(platform), Some(bridge)) =
        (get(gate_b::PLATFORM_COLLIDER), get(gate_b::BRIDGE_COLLIDER))
    else {
        return false;
    };
    // The Gate B root moved between PB1 and PB2 build 27538155. Both anchors
    // must come from the same qualified root, even for mixed input files.
    same_gate_b_root(
        platform.identity_source.as_deref(),
        bridge.identity_source.as_deref(),
    ) && matches!(platform.shape, ShapeData::Mesh { convex: true, .. })
        && matches!(bridge.shape, ShapeData::Box { .. })
}

fn same_gate_b_root(platform: Option<&str>, bridge: Option<&str>) -> bool {
    platform == bridge
        && matches!(
            platform,
            Some("resources.assets:77699" | "resources.assets:77858")
        )
}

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
    /// Identities that appear more than once in a room prefab (duplicate sibling names, e.g. the
    /// two `BlastDoor`s under `GateA`): their net ids and world positions, in spawn order. Their
    /// colliders are grouped by the placement they were authored at instead of the last spawn
    /// winning the (instance, path) key.
    pub duplicate_owners: Option<&'a DuplicateOwners>,
    /// Exact owner lookup for extracts that record the collider's source key.
    pub source_owners: Option<&'a SourceOwners>,
    /// The animated flaps of locker chambers and SCP pedestals, keyed by the prefab they belong
    /// to (see `LockerPanel`). A locker has no net id when the world is built - structures spawn
    /// afterwards - so its chamber groups are numbered by `LockerPanelSet` and the collision
    /// world registers their panels, bounds and rigid-body colliders in one pass.
    pub locker_panels: Option<&'a [LockerPanel]>,
    /// The extracted OH-58D clips. When present, its colliders are registered as one animated
    /// body instead of being baked into the room's static geometry.
    pub chopper: Option<&'a ChopperFile>,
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

// `SpawnableClutterConnector.CheckClutterConflicts`: exact authored room
// blockers are already registered when the connector registers its rooms. A
// conflicting TargetClutter is destroyed on both Unity client and server.
// This models that static decoration lifecycle, never changing motor queries.
type ClutterWorldBounds = (Vec3, Vec3);

fn clutter_world_bounds(
    bounds: &sl_physics::data::ClutterBoundsData,
    position: Vec3,
    rotation: [f32; 4],
) -> Option<ClutterWorldBounds> {
    let center = add(position, rotate(rotation, bounds.center));
    let half = rotate(rotation, bounds.size_vector).map(|x| x.abs() * 0.5);
    center
        .iter()
        .chain(half.iter())
        .all(|x| x.is_finite())
        .then_some((center, half))
}

fn clutter_intersects(a: ClutterWorldBounds, b: ClutterWorldBounds) -> bool {
    (0..3).all(|axis| (a.0[axis] - b.0[axis]).abs() <= a.1[axis] + b.1[axis])
}

fn room_clutter_blockers(data: &ColliderFile, facility: &Facility) -> Vec<ClutterWorldBounds> {
    let mut blockers = Vec::new();
    for room in &facility.rooms {
        let key = format!("room:{}", room.room);
        if let Some(bounds) = data.clutter_conflicts.room_blockers.get(&key) {
            blockers.extend(
                bounds
                    .iter()
                    .filter_map(|b| clutter_world_bounds(b, room.position, room.rotation)),
            );
        }
    }
    blockers
}

fn blocked_clutter_rows<'a>(
    data: &'a ColliderFile,
    key: &str,
    position: Vec3,
    rotation: [f32; 4],
    blockers: &[ClutterWorldBounds],
    group_of: impl Fn(&ColliderData) -> u32,
) -> Vec<&'a ColliderData> {
    let Some(root_name) = key.strip_prefix("connector:") else {
        return Vec::new();
    };
    let Some(default_layer) = data.layers.iter().position(|name| name == "Default") else {
        return Vec::new();
    };
    let Some(targets) = data.clutter_conflicts.connector_targets.get(key) else {
        return Vec::new();
    };
    let Some(rows) = data.prefabs.get(key) else {
        return Vec::new();
    };
    let mut blocked = Vec::new();
    for target in targets {
        let Some(bounds) = clutter_world_bounds(&target.bounds, position, rotation) else {
            continue;
        };
        if !blockers.iter().any(|b| clutter_intersects(*b, bounds)) {
            continue;
        }
        // If a row binding is stale or a target contains anything other than
        // authored ordinary static decoration, retain the entire target. No
        // names-only inference or blanket collision disabling.
        if target.bounds.source.is_empty()
            || target.collider_indices.is_empty()
            || target.collider_indices.len() != target.row_bindings.len()
            || !target.collider_indices.windows(2).all(|w| w[0] < w[1])
        {
            continue;
        }
        let exact: Option<Vec<_>> = target
            .collider_indices
            .iter()
            .zip(&target.row_bindings)
            .map(|(&index, binding)| {
                let row = rows.get(index)?;
                (binding.index == index
                    && binding.path == row.path
                    && binding.matrix == row.matrix
                    && binding.identity_source == row.identity_source
                    && usize::from(row.layer) == default_layer
                    && !row.trigger
                    && !row.pit_killer
                    && row.keycard_reader.is_none()
                    && row.wall_panel.is_none()
                    && row.animated.is_none()
                    && row.attachments.is_empty()
                    && row.identity.as_deref().is_none_or(|id| id == root_name)
                    && group_of(row) == 0)
                    .then_some(row)
            })
            .collect();
        if let Some(exact) = exact {
            blocked.extend(exact);
        }
    }
    blocked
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
    build_collisions_with_executor(data, facility, owners, extras, None)
}

pub fn build_collisions_with_executor(
    data: &ColliderFile,
    facility: &Facility,
    owners: &HashMap<(usize, String), u32>,
    extras: Extras,
    executor: Option<&sl_physics::dynamics::PhysicsExecutor>,
) -> Result<(PhysicsWorld, Vec<String>), DataError> {
    let layer = |name: &str| data.layers.iter().position(|l| l == name).map(|i| i as u8);
    let door_layer = layer("Door");
    let glass_layer = layer("Glass");
    let room_owner = |p: Vec3| room_of(facility, p).map_or(0, |i| i as u32 + 1);
    let mut builder = WorldBuilder::new(data);
    let clutter_blockers = room_clutter_blockers(data, facility);
    let mut missing = Vec::new();
    let mut panel_groups: Vec<u32> = Vec::new();
    let mut place = |key: String,
                     instance: usize,
                     placement: usize,
                     owner: u32,
                     position,
                     rotation|
     -> Result<(), DataError> {
        // The net id of the object a collider belongs to. A prefab can hold two siblings
        // with the same name (both `GateA/BlastDoor`s of the surface, two `LCZ_173` doors):
        // the (instance, path) key is then ambiguous, so the collider is attributed to the
        // placement whose pose it was authored at.
        let owner_of = |c: &sl_physics::data::ColliderData| -> u32 {
            let Some(identity) = &c.identity else {
                return 0;
            };
            let key = (instance, identity.clone());
            if instance < facility.rooms.len()
                && let (Some(source), Some(owners)) = (&c.identity_source, extras.source_owners)
                && !owners.is_empty()
            {
                return owners
                    .get(&(instance, source.clone()))
                    .copied()
                    .unwrap_or(0);
            }
            if let Some(candidates) = extras
                .duplicate_owners
                .and_then(|owners| owners.get(&key))
                .filter(|candidates| candidates.len() > 1)
            {
                let m = &c.matrix;
                let local = [m[3], m[7], m[11]];
                let world = add(position, rotate(rotation, local));
                let nearest = candidates
                    .iter()
                    .min_by(|a, b| {
                        let da: f32 = (0..3).map(|k| (a.1[k] - world[k]).powi(2)).sum();
                        let db: f32 = (0..3).map(|k| (b.1[k] - world[k]).powi(2)).sum();
                        da.total_cmp(&db)
                    })
                    .map(|owner| owner.0);
                if let Some(net_id) = nearest {
                    return net_id;
                }
            }
            owners.get(&key).copied().unwrap_or(0)
        };
        // The animated flaps of this prefab's lockers, if any (see `Extras::locker_panels`).
        // Panels are matched to this exact placement: a room prefab can be spawned twice and
        // several lockers of one prefab can stand in one room; `p.placement` picks the copy.
        let lockers: Vec<&LockerPanel> = extras
            .locker_panels
            .map(|panels| {
                panels
                    .iter()
                    .filter(|p| p.key == key && p.placement == placement)
                    .collect()
            })
            .unwrap_or_default();
        // Door panels and breakable windows are grouped by the net id of the object they
        // belong to, so opening a door or breaking a window disables exactly its colliders.
        let group_of = |c: &sl_physics::data::ColliderData| -> u32 {
            // A locker chamber's flap: the chamber's own group (numbered by `LockerPanelSet`).
            if let Some((panel, ..)) = matching_motions(&lockers, &c.path) {
                return panel.group;
            }
            // Fixed handles, keypads and the pedestal body belong to the same
            // exact locker identity as its moving panels, but never animate with them.
            if let Some(identity) = c.identity.as_deref() {
                let mut groups = lockers
                    .iter()
                    .filter(|panel| panel.identity_path == identity)
                    .map(|panel| panel.static_group);
                if let Some(group) = groups.next()
                    && groups.all(|other| other == group)
                {
                    return group;
                }
            }
            // Wallable connector wall panels: their own group, enabled by wall detection.
            if let Some(panel) = &c.wall_panel {
                let net_id = owner_of(c);
                return if net_id == 0 {
                    0
                } else {
                    wall_panel_group(net_id, panel == "forward")
                };
            }
            if c.layer != door_layer.unwrap_or(u8::MAX) && c.layer != glass_layer.unwrap_or(u8::MAX)
            {
                // `BlastDoor` is not a `DoorVariant` and its leaves are on the Default
                // layer. An identity with extracted panel travel still gets its own group
                // so its colliders can slide instead of staying at the authored pose.
                let net_id = owner_of(c);
                return if extras
                    .door_panels
                    .is_some_and(|panels| panels.contains_key(&net_id))
                {
                    net_id
                } else {
                    0
                };
            }
            owner_of(c)
        };
        // Animated panels: a collider below a panel's hierarchy path rides that panel's
        // motion, composed outermost first (a locker flap's rotation about its pivot, a door
        // leaf's slide). The longest matching path names its group.
        let panel_of = |c: &sl_physics::data::ColliderData| -> (Vec<PanelMotion>, Vec3) {
            if let Some((panel, motions, center)) = matching_motions(&lockers, &c.path) {
                if !panel_groups.contains(&panel.group) {
                    panel_groups.push(panel.group);
                }
                return (motions, center);
            }
            // The group decides: a door's leaves are grouped by its net id (the glass layer
            // for windows, the Default layer for `BlastDoor`s, which is not a
            // `DoorVariant`).
            let group = group_of(c);
            let motion = panel_motion_for(extras.door_panels.and_then(|m| m.get(&group)), &c.path);
            if !motion.0.is_empty() && !panel_groups.contains(&group) {
                panel_groups.push(group);
            }
            motion
        };
        let removed_clutter =
            blocked_clutter_rows(data, &key, position, rotation, &clutter_blockers, &group_of);
        // A chopper's colliders move with the OH-58D root: baking them into the room would leave
        // invisible walls in the air after takeoff. Exact clutter target rows use
        // references into this same prefab's ColliderData array, not path guessing.
        let keep = |c: &sl_physics::data::ColliderData| {
            !removed_clutter.iter().any(|row| std::ptr::eq(*row, c))
                && extras
                    .chopper
                    .is_none_or(|_| c.animated.as_deref() != Some(ANIMATED))
        };
        let found = builder.add_prefab_with_panels_filtered(
            &key, position, rotation, owner, group_of, panel_of, keep,
        )?;
        if !found {
            missing.push(key);
        }
        Ok(())
    };
    for (index, room) in facility.rooms.iter().enumerate() {
        place(
            format!("room:{}", room.room),
            index,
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
            usize::MAX,
            room_owner(connector.position),
            connector.position,
            connector.rotation,
        )?;
    }
    for (index, s) in extras.structures.iter().enumerate() {
        // A structure has no net id yet, so its placement id is its index; its colliders keep the
        // authored pose while the locker's flaps are grouped per chamber.
        place(
            format!("structure:{}", s.prefab),
            usize::MAX,
            STRUCTURE_PLACEMENT_BASE + index,
            room_owner(s.position),
            s.position,
            s.rotation,
        )?;
    }
    drop(place);
    // The Christmas and ordinary Outside rooms use the same six capsules below
    // `Chopper/OH-58D/Colliders`. They ride the room pose composed with the animation delta.
    for (index, room) in facility.rooms.iter().enumerate() {
        if extras.chopper.is_none() {
            break;
        }
        let key = format!("room:{}", room.room);
        if !data.prefabs.get(&key).is_some_and(|colliders| {
            colliders
                .iter()
                .any(|c| c.animated.as_deref() == Some(ANIMATED))
        }) {
            continue;
        }
        let found = builder.add_body_at(
            body_id(index),
            &key,
            room.position,
            room.rotation,
            index as u32 + 1,
            |c| c.animated.as_deref() == Some(ANIMATED),
            |_| CHOPPER_GROUP,
            |_| (Vec::new(), [0.0; 3]),
        )?;
        if !found {
            missing.push(key);
        }
    }
    // A chamber's gameplay triggers stay out of the solid collision body. PitKiller triggers
    // ride with the chamber as query-only volumes. Its own inner door leaves also move:
    // the custom Nuke/Cargo chambers animate them on layer Default inside the prefab, so they
    // would otherwise block passage at every state of the ride. The gate chambers' leaves are
    // on the Door layer and are handled with the floor doors instead.
    let mut chamber_panel_ids = Vec::new();
    let mut gate_b_ids = Vec::new();
    for (net_id, prefab) in extras.chambers {
        let key = format!("elevator:{prefab}");
        let gate_b_body = prefab == gate_b::PREFAB
            && data
                .prefabs
                .get(&key)
                .is_some_and(|c| has_gate_b_landmarks(data, c));
        let panels = extras.door_panels.and_then(|m| m.get(net_id));
        let found = builder.add_body_with_panels(
            *net_id,
            &key,
            ELEVATOR_OWNER,
            |c| {
                if c.trigger {
                    c.pit_killer
                } else {
                    Some(c.layer) != door_layer
                }
            },
            |c| {
                if c.trigger {
                    elevator_pit_group(*net_id)
                } else if (gate_b_body && gate_b::is_panel_path(&c.path))
                    || !panel_motion_for(panels, &c.path).0.is_empty()
                {
                    *net_id
                } else {
                    0
                }
            },
            |c| panel_motion_for(panels, &c.path),
        )?;
        if !found {
            missing.push(key);
        } else if gate_b_body {
            gate_b_ids.push(*net_id);
        } else if prefab == gate_b::PREFAB {
            missing.push(format!("{key} authored animation landmarks"));
        } else if panels.is_some() {
            chamber_panel_ids.push(*net_id);
        }
    }
    let mut physics = builder.build_with_dynamics_executor(executor)?;
    for group in panel_groups {
        physics.register_group_panels(group);
    }
    for id in chamber_panel_ids {
        physics.register_body_panels(id);
    }
    for id in gate_b_ids {
        if !physics.register_body_affine_panels(id, &[gate_b::PLATFORM_COLLIDER]) {
            missing.push(format!("elevator:{} animated body {id}", gate_b::PREFAB));
        }
    }
    for (id, _) in extras.chambers {
        physics.set_group_enabled(elevator_pit_group(*id), false);
    }
    // Wallable connector wall panels are inactive in the prefab; start their groups disabled.
    // `detect_connector_walls` enables the ones `ServerDetectWalls` activates.
    for (index, connector) in facility.connectors.iter().enumerate() {
        if !data.connector_walls.contains_key(&connector.prefab) {
            continue;
        }
        let instance = facility.rooms.len() + index;
        if let Some(&net_id) = owners.get(&(instance, connector.prefab.clone())) {
            physics.set_group_enabled(wall_panel_group(net_id, true), false);
            physics.set_group_enabled(wall_panel_group(net_id, false), false);
        }
    }
    Ok((physics, missing))
}

/// `WallableSmallNodeRoomConnector.ServerDetectWalls`: for each wallable connector door, raycast
/// 0.4 m forward/backward on the Default layer; a panel is needed (bit set) when no wall was hit.
/// Returns `(door net id, bitmask)` for every wallable connector. The wall panel colliders start
/// disabled (their groups are off) and are enabled here for the panels the detection activates.
pub fn detect_connector_walls(
    data: &ColliderFile,
    facility: &Facility,
    owners: &HashMap<(usize, String), u32>,
    physics: &mut PhysicsWorld,
) -> Vec<(u32, u8)> {
    let Some(default_layer) = data.layers.iter().position(|l| l == "Default") else {
        return Vec::new();
    };
    let mask = Filter::solid(1 << default_layer);
    // WallableSmallNodeRoomConnector.RayLength.
    const RAY_LENGTH: f32 = 0.4;
    let mut result = Vec::new();
    for (index, connector) in facility.connectors.iter().enumerate() {
        let Some(walls) = data.connector_walls.get(&connector.prefab) else {
            continue;
        };
        let instance = facility.rooms.len() + index;
        // The connector root carries the DoorVariant and the WallableSmallNodeRoomConnector.
        let Some(net_id) = owners.get(&(instance, connector.prefab.clone())).copied() else {
            continue;
        };
        let forward = rotate(connector.rotation, [0.0, 0.0, 1.0]);
        let forward_origin = add(
            connector.position,
            rotate(connector.rotation, walls.forward_origin),
        );
        let back_origin = add(
            connector.position,
            rotate(connector.rotation, walls.back_origin),
        );
        let mut bitmask = 0u8;
        if physics
            .raycast(forward_origin, forward, RAY_LENGTH, mask)
            .is_none()
        {
            bitmask |= 1;
        }
        if physics
            .raycast(back_origin, scale(forward, -1.0), RAY_LENGTH, mask)
            .is_none()
        {
            bitmask |= 2;
        }
        physics.set_group_enabled(wall_panel_group(net_id, true), bitmask & 1 != 0);
        physics.set_group_enabled(wall_panel_group(net_id, false), bitmask & 2 != 0);
        result.push((net_id, bitmask));
    }
    result
}

#[cfg(test)]
mod gate_b_root_tests {
    use super::same_gate_b_root;

    #[test]
    fn gate_b_accepts_pb2_without_mixing_authored_roots() {
        let pb1 = Some("resources.assets:77699");
        let pb2 = Some("resources.assets:77858");
        assert!(same_gate_b_root(pb2, pb2));
        assert!(same_gate_b_root(pb1, pb1));
        assert!(!same_gate_b_root(pb1, pb2));
        assert!(!same_gate_b_root(None, None));
        let other = Some("sharedassets2.assets:77858");
        assert!(!same_gate_b_root(other, other));
    }
}
