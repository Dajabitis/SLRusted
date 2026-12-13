//! `Scp106PocketExitFinder` and `SafeLocationFinder`: the candidate poses the SCP-106 pocket
//! dimension exits to, the far-from-the-SCPs pick among them, and the safe position cast from
//! one. SCP-330's `TeleportOutcome` (black candy) uses the same poses of LCZ and HCZ.
//!
//! A pose is a `RoomCullingConnection` (each spawned connector) or a `BasicDoor`, both reduced
//! to a position and a forward vector. Connector candidates are gated by `connector_link`
//! (template carries the connection component, exactly two linked rooms, both cullable);
//! door templates register their rooms through `TryGetRoom` probes like `DoorVariant`, plain
//! connectors through grid cells like `RoomConnector`. A door's forward is still the object
//! root's, because the `DoorVariant` component's local rotation is not extracted.

use rand::Rng;
use sl_physics::PhysicsWorld;

use crate::doors::{Doors, ExitDoor};
use crate::geometry::{Vec3, add, euler, rotate, scale};
use crate::session::Session;
use crate::zones::{Rooms, coords, zone};

/// `Scp106PocketExitFinder.BlacklistedRooms` (`RoomName` values, in enum order).
pub const BLACKLISTED_ROOMS: [i32; 6] = [
    18, // Hcz079
    3,  // LczCheckpointA
    4,  // LczCheckpointB
    13, // HczCheckpointToEntranceZone
    1,  // LczClassDSpawn
    25, // HczTesla
];
/// `Scp106PocketExitFinder.BlacklistedDoors`.
/// `TeleportOutcome.PossibleZones`.
pub const POSSIBLE_ZONES: [i32; 2] = [zone::LIGHT_CONTAINMENT, zone::HEAVY_CONTAINMENT];
/// `SafeLocationFinder.GroundOffset`.
const GROUND_OFFSET: f32 = 0.25;
/// `Scp106PocketExitFinder.MaxDistanceSqr`.
const MAX_DISTANCE_SQR: f32 = 750.0;
/// `Scp106PocketExitFinder.ZombieSqrModifier`.
const ZOMBIE_SQR_MODIFIER: f32 = 0.3;
/// `IRoomConnector.WorldDirections`: forward, back, left, right (world axes).
pub(crate) const CONNECTOR_OFFSETS: [Vec3; 4] = [
    [0.0, 0.0, 1.0],
    [0.0, 0.0, -1.0],
    [-1.0, 0.0, 0.0],
    [1.0, 0.0, 0.0],
];

/// A `Transform.GetPositionAndRotation` pose, with only the forward axis the finder uses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub position: Vec3,
    pub forward: Vec3,
}

/// One spawned connector (`RoomCullingConnection.transform`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConnectorPose {
    pub position: Vec3,
    pub rotation: [f32; 4],
    /// The spawned template carries a `RoomCullingConnection`; without one the
    /// connector never enters `AllInstances` and cannot form a `RoomLink`.
    pub has_culling_connection: bool,
    /// The template is a door connector: its rooms register through
    /// `RoomUtils.TryGetRoom` probes (grid + raycast), not grid cells alone.
    pub is_door: bool,
}

/// `RoomCullingConnection.OnRoomsRegistered` + `RoomLink.Valid`: a connector
/// links exactly two neighbour rooms, both carrying a `CullableRoom`. Plain
/// connectors probe grid cells (`RoomConnector.RegisterRooms`); door
/// connectors probe through `room_at` (`DoorVariant.RegisterRooms` →
/// `RoomUtils.TryGetRoom`). Returns the linked room pair when valid.
pub fn connector_link(
    rooms: &Rooms,
    pose: &ConnectorPose,
    room_at: &dyn Fn(Vec3) -> Option<usize>,
) -> Option<[usize; 2]> {
    if !pose.has_culling_connection {
        return None;
    }
    let mut linked: Vec<usize> = Vec::with_capacity(2);
    for offset in CONNECTOR_OFFSETS {
        let probe = add(pose.position, offset);
        let found = if pose.is_door {
            room_at(probe)
        } else {
            rooms.grid_room(coords(probe))
        };
        if let Some(room) = found
            && !linked.contains(&room)
        {
            linked.push(room);
        }
    }
    if linked.len() == 2 && linked.iter().all(|&r| rooms.room_cullable(r)) {
        Some([linked[0], linked[1]])
    } else {
        None
    }
}

/// `Scp106PocketExitFinder.GetRaycastRange`.
pub fn raycast_range(zone: i32) -> f32 {
    if zone == zone::SURFACE { 45.0 } else { 11.0 }
}

/// `Scp106PocketExitFinder.GetPosesForZone`: the connectors and doors of `zone` that pass the
/// room and door filters, deduplicated by pose like `SafeLocationFinder.DuplicatePreventer`.
pub fn poses_for_zone(
    rooms: &Rooms,
    connectors: &[ConnectorPose],
    doors: &[ExitDoor],
    zone: i32,
    room_at: &dyn Fn(Vec3) -> Option<usize>,
) -> Vec<Pose> {
    let mut poses: Vec<Pose> = Vec::new();
    for connector in connectors {
        // `ValidateDestinationConnection`: valid link, and the zone filter
        // applies to both linked rooms.
        let Some(linked) = connector_link(rooms, connector, room_at) else {
            continue;
        };
        if !linked.iter().all(|&room| valid_room(rooms, room, zone)) {
            continue;
        }
        push_pose(
            &mut poses,
            Pose {
                position: connector.position,
                forward: rotate(connector.rotation, [0.0, 0.0, 1.0]),
            },
        );
    }
    for door in doors {
        // `ValidateDoor` checks every registered room; none registered passes vacuously.
        if !door.rooms.iter().all(|&room| valid_room(rooms, room, zone)) {
            continue;
        }
        push_pose(
            &mut poses,
            Pose {
                position: door.position,
                forward: door.forward,
            },
        );
    }
    poses
}

/// `Scp106PocketExitFinder.ValidateRoom`.
fn valid_room(rooms: &Rooms, room: usize, zone: i32) -> bool {
    rooms.room_zone(room) == zone
        && rooms
            .room_name(room)
            .is_some_and(|name| !BLACKLISTED_ROOMS.contains(&name))
}

/// `SafeLocationFinder.DuplicatePreventer` (`Pose` equality is approximate in Unity).
fn push_pose(poses: &mut Vec<Pose>, pose: Pose) {
    let same = poses.iter().any(|p| {
        (0..3).all(|i| (p.position[i] - pose.position[i]).abs() < 1e-4)
            && (0..3).all(|i| (p.forward[i] - pose.forward[i]).abs() < 1e-4)
    });
    if !same {
        poses.push(pose);
    }
}

/// `Scp106PocketExitFinder.GetRandomPose`: prefer a pose at least `sqrt(750)` m from every SCP
/// hub (zombies count at 30%), otherwise the pose whose summed distance is smallest. `scps` is
/// `(position, is_scp0492)`.
pub fn random_pose(poses: &[Pose], scps: &[(Vec3, bool)], rng: &mut impl Rng) -> Option<Pose> {
    if poses.is_empty() {
        return None;
    }
    if scps.is_empty() {
        return Some(poses[rng.gen_range(0..poses.len())]);
    }
    let mut far: Vec<Pose> = Vec::new();
    let mut closest: Option<(Pose, f32)> = None;
    for &pose in poses {
        let mut score = 0.0f32;
        let mut far_enough = true;
        for &(scp, zombie) in scps {
            let mut distance = crate::geometry::sqr_distance(pose.position, scp);
            if zombie {
                distance *= ZOMBIE_SQR_MODIFIER;
            }
            if distance < MAX_DISTANCE_SQR {
                far_enough = false;
            }
            score += distance;
        }
        if far_enough {
            far.push(pose);
        }
        if closest.is_none_or(|(_, best)| score < best) {
            closest = Some((pose, score));
        }
    }
    if !far.is_empty() {
        return Some(far[rng.gen_range(0..far.len())]);
    }
    closest.map(|(pose, _)| pose)
}

/// `SafeLocationFinder.GetSafePositionForPose`.
pub fn safe_position_for_pose(
    pose: &Pose,
    range: f32,
    radius: f32,
    height: f32,
    physics: &PhysicsWorld,
    rng: &mut impl Rng,
) -> Vec3 {
    let forward = if rng.r#gen::<f32>() > 0.5 {
        scale(pose.forward, -1.0)
    } else {
        pose.forward
    };
    safe_position(pose.position, forward, range, radius, height, physics, rng)
}

/// `SafeLocationFinder.GetSafePosition`: a sphere cast from the pose (with a random yaw jitter
/// and distance), landing on the first surface or in the open air.
pub fn safe_position(
    position: Vec3,
    direction: Vec3,
    range: f32,
    radius: f32,
    height: f32,
    physics: &PhysicsWorld,
    rng: &mut impl Rng,
) -> Vec3 {
    let direction = rotate(euler(0.0, rng.gen_range(-30.0..30.0), 0.0), direction);
    let distance = lerp(radius, range, rng.r#gen::<f32>());
    let up = [0.0, height / 2.0, 0.0];
    let origin = [
        position[0],
        position[1] + GROUND_OFFSET + radius,
        position[2],
    ];
    match physics.sphere_cast(
        origin,
        radius,
        direction,
        distance + radius,
        movement_mask(physics),
    ) {
        Some(hit) => add(add(hit.point, scale(hit.normal, radius)), up),
        None => add(add(origin, scale(direction, distance)), up),
    }
}

/// `Mathf.Lerp`: `t` is clamped into `0..=1`.
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

/// `FpcStateProcessor.Mask`: every layer that collides with `Player`.
fn movement_mask(physics: &PhysicsWorld) -> u32 {
    physics
        .layers()
        .index("Player")
        .map_or(0, |player| physics.layers().colliding_with(player))
}

impl Session {
    /// The generated facility's connector transforms (`RoomCullingConnection.AllInstances`).
    pub fn set_connectors(&mut self, facility: &sl_mapgen::Facility) {
        self.connector_poses = facility
            .connectors
            .iter()
            .map(|connector| ConnectorPose {
                position: connector.position,
                rotation: connector.rotation,
                has_culling_connection: connector.has_culling_connection,
                is_door: connector.is_door,
            })
            .collect();
    }

    /// `Scp106PocketExitFinder.GetPosesForZone` against the session's facility. Without the
    /// doors only the connectors contribute poses.
    pub fn pocket_exit_poses(&self, doors: Option<&Doors>, zone: i32) -> Vec<Pose> {
        let doors = doors.map(|doors| {
            doors.exit_finder_doors(|position| self.rooms.room_at(position, self.physics.as_ref()))
        });
        let physics = self.physics.as_ref();
        poses_for_zone(
            &self.rooms,
            &self.connector_poses,
            doors.as_deref().unwrap_or_default(),
            zone,
            &|position| self.rooms.room_at(position, physics),
        )
    }

    /// `Scp106PocketExitFinder.GetRandomPose` over `ReferenceHub.AllHubs`
    /// (`FpcStandardScp` roles, dead hubs being spectators).
    pub(crate) fn pocket_exit_pose(&self, poses: &[Pose], rng: &mut impl Rng) -> Option<Pose> {
        let scps: Vec<(Vec3, bool)> = self
            .roles
            .iter()
            .filter(|(_, role)| {
                role.is_alive()
                    && crate::roles::is_fpc(role.role)
                    && !crate::roles::is_human(role.role)
            })
            .map(|(_, role)| (role.position, role.role == crate::roles::role::SCP_049_2))
            .collect();
        random_pose(poses, &scps, rng)
    }

    /// The character controller size used for the safe-position cast (`FpcScaleController`
    /// scales the controller with its hub).
    pub(crate) fn character_size(&self, conn: sl_net::ConnectionId) -> (f32, f32) {
        let (radius, height) = self
            .roles
            .get(&conn)
            .and_then(|role| self.spawnpoints.stats(role.role as i32))
            .map_or((0.36, 1.8), |stats| (stats.radius, stats.height));
        let scale = self.scale(conn);
        (radius * scale[0].max(scale[2]), height * scale[1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_mapgen::{Facility, SpawnedRoom};

    fn room(name: i32, zone: i32, position: Vec3) -> SpawnedRoom {
        SpawnedRoom {
            room: String::new(),
            prefab: String::new(),
            name,
            shape: 0,
            zone,
            position,
            rotation: [0.0, 0.0, 0.0, 1.0],
            world_bounds: None,
            cullable: true,
            not_aligned_with_grid: false,
            additional_preculling_points: Vec::new(),
            duplicate_id: 0,
            coords: None,
            identities: Vec::new(),
        }
    }

    fn rooms(rooms: Vec<SpawnedRoom>) -> Rooms {
        Rooms::new(&Facility {
            rooms,
            ..Facility::default()
        })
    }

    fn pose(x: f32, z: f32) -> Pose {
        Pose {
            position: [x, 0.0, z],
            forward: [0.0, 0.0, 1.0],
        }
    }

    #[test]
    fn connectors_need_two_valid_rooms_of_the_zone() {
        // Two HCZ rooms 15 m apart, then a blacklisted HczTesla room.
        let rooms = rooms(vec![
            room(0, zone::HEAVY_CONTAINMENT, [0.0, 0.0, 0.0]),
            room(0, zone::HEAVY_CONTAINMENT, [15.0, 0.0, 0.0]),
            room(25, zone::HEAVY_CONTAINMENT, [30.0, 0.0, 0.0]),
        ]);
        let connectors = [
            // Between the two plain HCZ rooms.
            ConnectorPose {
                position: [7.5, 0.0, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                has_culling_connection: true,
                is_door: false,
            },
            // Links HCZ and the blacklisted HczTesla room: rejected.
            ConnectorPose {
                position: [22.5, 0.0, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                has_culling_connection: true,
                is_door: false,
            },
            // Inside a single room: only one grid cell, so `RoomLink.Valid` is false.
            ConnectorPose {
                position: [3.0, 0.0, 3.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                has_culling_connection: true,
                is_door: false,
            },
        ];
        let poses = poses_for_zone(&rooms, &connectors, &[], zone::HEAVY_CONTAINMENT, &|_| None);
        assert_eq!(poses.len(), 1);
        assert_eq!(poses[0].position, [7.5, 0.0, 0.0]);
        // The same connectors are not LCZ poses.
        assert!(
            poses_for_zone(&rooms, &connectors, &[], zone::LIGHT_CONTAINMENT, &|_| None).is_empty()
        );
    }

    #[test]
    fn connector_links_need_the_culling_connection_and_cullable_rooms() {
        let mut plain = room(0, zone::HEAVY_CONTAINMENT, [15.0, 0.0, 0.0]);
        plain.cullable = false;
        let unlinked = rooms(vec![
            room(0, zone::HEAVY_CONTAINMENT, [0.0, 0.0, 0.0]),
            plain,
        ]);
        let with_rcc = ConnectorPose {
            position: [7.5, 0.0, 0.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            has_culling_connection: true,
            is_door: false,
        };
        let without_rcc = ConnectorPose {
            has_culling_connection: false,
            ..with_rcc
        };
        assert!(
            connector_link(&unlinked, &with_rcc, &|_| None).is_none(),
            "a non-cullable linked room invalidates the link"
        );

        let linked_rooms = rooms(vec![
            room(0, zone::HEAVY_CONTAINMENT, [0.0, 0.0, 0.0]),
            room(0, zone::HEAVY_CONTAINMENT, [15.0, 0.0, 0.0]),
        ]);
        let link =
            connector_link(&linked_rooms, &with_rcc, &|_| None).expect("both rooms cullable");
        assert!(link.contains(&0) && link.contains(&1));
        assert!(
            connector_link(&linked_rooms, &without_rcc, &|_| None).is_none(),
            "no RoomCullingConnection, no candidate"
        );
        assert!(
            poses_for_zone(
                &linked_rooms,
                &[without_rcc],
                &[],
                zone::HEAVY_CONTAINMENT,
                &|_| None
            )
            .is_empty()
        );
    }

    #[test]
    fn doors_are_filtered_by_their_registered_rooms() {
        let rooms = rooms(vec![
            room(0, zone::LIGHT_CONTAINMENT, [0.0, 0.0, 0.0]),
            room(26, zone::LIGHT_CONTAINMENT, [15.0, 0.0, 0.0]),
            room(0, zone::HEAVY_CONTAINMENT, [0.0, 0.0, 15.0]),
        ]);
        let doors = [
            ExitDoor {
                position: [7.5, 0.0, 0.0],
                forward: [0.0, 0.0, 1.0],
                rooms: vec![0, 1],
            },
            // One room in the other zone: rejected.
            ExitDoor {
                position: [7.5, 0.0, 15.0],
                forward: [0.0, 0.0, 1.0],
                rooms: vec![0, 2],
            },
        ];
        let poses = poses_for_zone(&rooms, &[], &doors, zone::LIGHT_CONTAINMENT, &|_| None);
        assert_eq!(poses.len(), 1);
        assert_eq!(poses[0].position, [7.5, 0.0, 0.0]);
    }

    #[test]
    fn duplicate_poses_are_kept_once() {
        let rooms = rooms(vec![
            room(0, zone::HEAVY_CONTAINMENT, [0.0, 0.0, 0.0]),
            room(0, zone::HEAVY_CONTAINMENT, [15.0, 0.0, 0.0]),
        ]);
        let connector = ConnectorPose {
            position: [7.5, 0.0, 0.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            has_culling_connection: true,
            is_door: false,
        };
        let door = ExitDoor {
            position: [7.5, 0.0, 0.0],
            forward: [0.0, 0.0, 1.0],
            rooms: vec![0, 1],
        };
        let poses = poses_for_zone(
            &rooms,
            &[connector, connector],
            &[door.clone(), door],
            zone::HEAVY_CONTAINMENT,
            &|_| None,
        );
        assert_eq!(poses.len(), 1);
    }

    #[test]
    fn random_pose_prefers_a_far_pose_and_falls_back_to_the_least_distant() {
        let mut rng = rand::rngs::mock::StepRng::new(0, 1);
        let poses = [pose(0.0, 0.0), pose(100.0, 0.0)];
        // One SCP at the origin: the first pose is within sqrt(750) m, the second is not.
        let scps = [([0.0, 0.0, 0.0], false)];
        for _ in 0..8 {
            assert_eq!(
                random_pose(&poses, &scps, &mut rng).unwrap().position,
                [100.0, 0.0, 0.0]
            );
        }
        // Every pose is close: the smallest summed distance wins.
        let near = [pose(0.0, 0.0), pose(10.0, 0.0)];
        let scps = [([4.0, 0.0, 0.0], false)];
        assert_eq!(
            random_pose(&near, &scps, &mut rng).unwrap().position,
            [0.0, 0.0, 0.0]
        );
        // A zombie's distances count at 30%: 40 m (1600 m^2) becomes 480 m^2, under the
        // threshold, so the second pose is excluded and the first wins.
        let scps = [([100.0, 0.0, 40.0], true)];
        assert_eq!(
            random_pose(&poses, &scps, &mut rng).unwrap().position,
            [0.0, 0.0, 0.0]
        );
        // Without the modifier 1600 m^2 is above the threshold, so both poses stay usable.
        let scps = [([100.0, 0.0, 40.0], false)];
        assert!(matches!(
            random_pose(&poses, &scps, &mut rng).unwrap().position,
            [0.0, 0.0, 0.0] | [100.0, 0.0, 0.0]
        ));
        // No SCPs: any pose.
        assert!(random_pose(&poses, &[], &mut rng).is_some());
        assert!(random_pose(&[], &scps, &mut rng).is_none());
    }

    #[test]
    fn raycast_range_is_longer_on_the_surface() {
        assert_eq!(raycast_range(zone::HEAVY_CONTAINMENT), 11.0);
        assert_eq!(raycast_range(zone::SURFACE), 45.0);
    }

    #[test]
    fn safe_position_lands_a_radius_above_the_pose_when_nothing_blocks_it() {
        let physics = PhysicsWorld::new(
            sl_physics::Layers {
                names: vec!["Player".into(), "Default".into()],
                collision_matrix: vec![0b11, 0b11],
            },
            Vec::new(),
            Vec::new(),
        );
        let mut rng = rand::rngs::mock::StepRng::new(0, 1);
        let position = safe_position(
            [0.0, 100.0, 0.0],
            [0.0, 0.0, 1.0],
            10.0,
            0.5,
            1.8,
            &physics,
            &mut rng,
        );
        // `vector2` sits 0.25 m + radius above the pose; `vector` adds half the height.
        assert!((position[1] - (100.0 + 0.25 + 0.5 + 0.9)).abs() < 1e-5);
        // The horizontal move stays within the cast range.
        let horizontal = [position[0], 0.0, position[2]];
        assert!(crate::geometry::length(horizontal) <= 10.0 + 1e-4);
    }
}
