//! The map editor's `Elevator`: a cabin of the game between two stops of the map's choosing.
//!
//! Clients drive only the elevators whose doors they know, so here the server says where the cabin
//! is, as ProjectMER does: with spawn messages, which move an object that exists already. Its
//! passengers are in the frame of an invisible `WaypointToy` that moves with it.

use std::collections::HashSet;

use serde_json::json;
use sl_map_editor::{CABIN_CENTER, CABIN_SIZE, DoorSpec, ElevatorSpec, PlacedKind, Pose};
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer};

use super::{Kind, Session, checked};
use crate::admin_toys::PlacedToy;
use crate::doors::{Doors, MAX_DISTANCE};
use crate::geometry::{Vec3, add, conjugate, length, multiply, rotate, sqr_distance, sub};
use crate::objects::{instantiate, set_sync_var};
use crate::session::rebase_chamber_history;

pub(super) const CABIN: &str = "ElevatorChamber";
const CABIN_SCRIPT: &str = "Interactables.Interobjects.StandardElevatorChamber";
/// The cabin's own leaves. No client closes them.
pub(super) const CABIN_LEAVES: &str = "ElevatorChamber/Elevator Door/Door";
/// No `ElevatorGroup` of the game, so no client finds doors for the cabin and moves it itself.
const GROUP: i32 = 1000;
/// Where a door is from the cabin that stops at it: the elevator doors' `_targetPosition`.
const STOP_DOOR: Vec3 = [0.0, -0.003_637_245, 2.007_760_0];
/// The door that closes the cabin, and its size. ProjectMER has it at x = 0.12 and not turned: there it
/// slides open away from the doors of most stops, and leaves half a meter to walk through.
const CABIN_DOOR: Vec3 = [0.15, 0.0, 1.844];
const CABIN_DOOR_TURN: [f32; 4] = [0.0, 1.0, 0.0, 0.0];
const CABIN_DOOR_SCALE: Vec3 = [1.0, 1.0, 0.35516];
const PRISON_DOOR: i32 = 11;
const TRAVEL_TIME: std::ops::RangeInclusive<f32> = 0.5..=600.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    /// At its stop, with open doors.
    Ready,
    Closing {
        until: f64,
    },
    Moving {
        since: f64,
    },
}

#[derive(Debug)]
pub(super) struct Elevator {
    stops: [Vec3; 2],
    rotation: [f32; 4],
    travel_time: f32,
    close_time: f32,
    /// Net ids of the doors at the stops, of the cabin's door and of the passengers' waypoint.
    doors: [u32; 2],
    cabin_door: u32,
    frame: u32,
    frame_waypoint: u8,
    /// The cabin's own waypoint, and the bounds in which clients use it.
    waypoint: u8,
    bounds: [Vec3; 2],
    /// Where it is, or where it leaves from.
    stop: usize,
    phase: Phase,
    called: bool,
    position: Vec3,
    /// Clients are not told yet where it is.
    moved: bool,
}

impl Elevator {
    fn owns(&self, id: u32) -> bool {
        self.doors.contains(&id) || self.cabin_door == id
    }

    /// Inside the cabin's walls.
    fn holds(&self, position: Vec3) -> bool {
        let local = rotate(conjugate(self.rotation), sub(position, self.position));
        (0..3).all(|i| (local[i] - CABIN_CENTER[i]).abs() <= CABIN_SIZE[i] / 2.0)
    }

    fn is_waypoint(&self, id: u8) -> bool {
        id == self.frame_waypoint || id == self.waypoint
    }

    fn at(&self, local: Vec3) -> Vec3 {
        add(self.position, rotate(self.rotation, local))
    }

    /// Goes on to the next phase and place. The doors of the stop it stands at are open.
    fn advance(&mut self, now: f64) {
        match self.phase {
            Phase::Ready if self.called => {
                let until = now + f64::from(self.close_time);
                self.phase = Phase::Closing { until };
            }
            Phase::Closing { until } if now >= until => self.phase = Phase::Moving { since: now },
            Phase::Moving { since } => {
                let way = ((now - since) as f32 / self.travel_time).clamp(0.0, 1.0);
                let eased = way * way * (3.0 - 2.0 * way);
                let (from, to) = (self.stops[self.stop], self.stops[1 - self.stop]);
                self.position = std::array::from_fn(|i| from[i] + (to[i] - from[i]) * eased);
                self.moved = true;
                if way >= 1.0 {
                    self.position = to;
                    self.stop = 1 - self.stop;
                    self.phase = Phase::Ready;
                }
            }
            Phase::Ready | Phase::Closing { .. } => {}
        }
        self.called = false;
    }
}

impl super::MapObjects {
    /// The elevator a door, or the cabin itself, belongs to, by the cabin's net id.
    pub(super) fn elevator_of(&self, id: u32) -> Option<u32> {
        if self.elevators.contains_key(&id) {
            return Some(id);
        }
        let mut elevators = self.elevators.iter();
        elevators.find(|(_, e)| e.owns(id)).map(|(cabin, _)| *cabin)
    }

    /// A door at a stop was spawned again under another net id.
    pub(super) fn renumber_stop(&mut self, old: u32, new: u32) {
        let doors = self.elevators.values_mut().flat_map(|e| &mut e.doors);
        doors.filter(|id| **id == old).for_each(|id| *id = new);
    }
}

impl Session {
    pub(in crate::session) fn spawn_map_elevator(
        &mut self,
        spec: &ElevatorSpec,
        pose: &Pose,
        doors: &mut Doors,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Result<u32, String> {
        // The cabin has one size.
        let pose = Pose {
            scale: [1.0; 3],
            ..*pose
        };
        let pose = checked(&pose).ok_or("an elevator has an unusable position")?;
        let top = add(pose.position, rotate(pose.rotation, spec.top_offset));
        if !top.iter().all(|v| v.is_finite() && v.abs() <= 100_000.0)
            || length(spec.top_offset) < 0.1
        {
            return Err("an elevator needs a top_offset, such as (0, 10, 0)".into());
        }
        let (close_time, bounds) = self
            .elevators
            .standard_cabin()
            .ok_or("elevators need elevators.json")?;
        let mut template = self.map_prefab(Kind::Elevator, CABIN)?;
        template.local_position = pose.position;
        let mut made = Vec::new();
        let mut elevator = Elevator {
            stops: [pose.position, top],
            rotation: pose.rotation,
            travel_time: spec
                .travel_time
                .clamp(*TRAVEL_TIME.start(), *TRAVEL_TIME.end()),
            close_time,
            doors: [0; 2],
            cabin_door: 0,
            frame: 0,
            frame_waypoint: 0,
            waypoint: 0,
            bounds,
            stop: 0,
            phase: Phase::Ready,
            called: false,
            position: pose.position,
            moved: false,
        };
        let door = |kind, open| DoorSpec {
            kind,
            open,
            locked: false,
            permissions: 0,
            require_all: true,
        };
        let turned = multiply(pose.rotation, CABIN_DOOR_TURN);
        let wanted = [
            (
                door(spec.door, true),
                add(pose.position, rotate(pose.rotation, STOP_DOOR)),
                pose.rotation,
                [1.0; 3],
            ),
            (
                door(spec.door, false),
                add(top, rotate(pose.rotation, STOP_DOOR)),
                pose.rotation,
                [1.0; 3],
            ),
            (
                door(PRISON_DOOR, true),
                elevator.at(CABIN_DOOR),
                turned,
                CABIN_DOOR_SCALE,
            ),
        ];
        let mut result = Ok(());
        for (door, position, rotation, scale) in wanted {
            let at = Pose {
                position,
                rotation,
                scale,
            };
            match self.spawn_map_door(&door, &at, doors, world, server, now) {
                Ok(id) => made.push(id),
                Err(e) => {
                    result = Err(e);
                    break;
                }
            }
        }
        if result.is_ok() {
            result = self.spawn_frame(&mut elevator, world, server, now);
        }
        let waypoint = self.waypoints.claim_id().filter(|_| result.is_ok());
        let Some(waypoint) = waypoint else {
            self.destroy_map_objects(&made, doors, world, server, now);
            if elevator.frame != 0 {
                self.destroy_placed_toys(&[elevator.frame], world, server, now);
            }
            result?;
            return Err("no more elevators fit: every position anchor is used".into());
        };
        elevator.doors = [made[0], made[1]];
        elevator.cabin_door = made[2];
        elevator.waypoint = waypoint;
        let mut object = instantiate(&template);
        for (name, value) in [
            ("AssignedGroup", json!(GROUP)),
            ("_waypointId", json!(waypoint)),
        ] {
            let set = set_sync_var(
                &self.schema,
                &template,
                &mut object,
                CABIN_SCRIPT,
                name,
                value,
            );
            if let Err(e) = set {
                log::warn!("elevator cabin: {e}");
            }
        }
        let kind = Kind::Elevator;
        let cabin = self.spawn_map_object(kind, template, object, &pose, doors, world, server, now);
        let [center, size] = bounds;
        self.waypoints
            .set_movable(waypoint, pose.position, pose.rotation, center, size);
        if let Some(dynamics) = self.physics.as_mut().and_then(|p| p.dynamics_mut()) {
            dynamics.set_chamber_waypoint(cabin, center, size);
        }
        self.map_objects.elevators.insert(cabin, elevator);
        Ok(cabin)
    }

    fn spawn_frame(
        &mut self,
        elevator: &mut Elevator,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Result<(), String> {
        let toy = PlacedToy {
            kind: PlacedKind::Waypoint {
                // Before the cabin's own waypoint and any other, anywhere in the cabin.
                priority: length(CABIN_SIZE) / 2.0 + 1.0,
                visualize: false,
            },
            position: elevator.at(CABIN_CENTER),
            rotation: elevator.rotation,
            scale: CABIN_SIZE,
            smoothing: 0,
            is_static: false,
            room: [0; 3],
            hidden: false,
            parent: 0,
        };
        let made = self.spawn_placed_toys(&[toy], world, server, now).pop();
        elevator.frame = made
            .ok_or("no waypoint for the cabin")?
            .map_err(|e| e.to_string())?;
        elevator.frame_waypoint = self
            .admin_toys
            .waypoint_of(elevator.frame)
            .ok_or("no waypoint for the cabin")?;
        Ok(())
    }

    /// Takes away what belongs to a cabin.
    pub(super) fn forget_map_elevator(
        &mut self,
        cabin: u32,
        doors: &mut Doors,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let Some(elevator) = self.map_objects.elevators.remove(&cabin) else {
            return;
        };
        let [lower, upper] = elevator.doors;
        let ids = [lower, upper, elevator.cabin_door];
        self.destroy_map_objects(&ids, doors, world, server, now);
        self.destroy_placed_toys(&[elevator.frame], world, server, now);
        self.waypoints.remove_movable(elevator.waypoint);
    }

    pub(in crate::session) fn is_map_elevator(&self, net_id: u32) -> bool {
        self.map_objects.elevator_of(net_id).is_some()
    }

    /// A player pressed a button of a stop's door or of the cabin. Whether it sets off.
    pub(in crate::session) fn call_map_elevator(
        &mut self,
        net_id: u32,
        collider: Option<u8>,
        player: Vec3,
        world: &World,
        doors: &Doors,
        is_allowed: impl FnOnce() -> bool,
    ) -> bool {
        let objects = &mut self.map_objects;
        let Some(cabin) = objects.elevator_of(net_id) else {
            return false;
        };
        let Some(elevator) = objects.elevators.get_mut(&cabin) else {
            return false;
        };
        let button = if net_id == cabin {
            let panels = objects.placed.get(&cabin).map(|c| &c.template.colliders);
            panels
                .into_iter()
                .flatten()
                .find(|panel| panel.elevator_panel.is_some() && collider == Some(panel.collider_id))
                .map(|panel| elevator.at(panel.point))
        } else if net_id == elevator.cabin_door {
            // Next to the cabin's own panel, and easily pressed instead of it.
            (collider.is_some() && elevator.holds(player)).then_some(player)
        } else {
            collider.and_then(|id| doors.interaction_point(net_id, id))
        };
        let near = button.is_some_and(|at| sqr_distance(player, at) <= MAX_DISTANCE * MAX_DISTANCE);
        let locked = elevator
            .doors
            .iter()
            .any(|door| doors.locks(world, *door) != 0);
        if !near || locked || elevator.called || elevator.phase != Phase::Ready || !is_allowed() {
            return false;
        }
        elevator.called = true;
        true
    }

    /// Moves the cabins with everyone in them, before players and items move.
    pub(in crate::session) fn update_map_elevators(
        &mut self,
        world: &mut World,
        doors: &mut Doors,
        now: f64,
    ) {
        let mut elevators = std::mem::take(&mut self.map_objects.elevators);
        for (&cabin, elevator) in &mut elevators {
            let before = elevator.position;
            let riders = self.riders(elevator);
            elevator.advance(now);
            // Nobody else opens the way into the shaft, or closes the cabin.
            let open = elevator.phase == Phase::Ready;
            for (door, open) in [
                (elevator.cabin_door, open),
                (elevator.doors[elevator.stop], open),
                (elevator.doors[1 - elevator.stop], false),
            ] {
                if doors.target_states(world, door).first() == Some(&!open) {
                    doors.set_open(world, door, open);
                }
            }
            if elevator.moved {
                self.pose_map_elevator(cabin, elevator, world);
                let step = sub(elevator.position, before);
                rebase_chamber_history(&mut self.history, elevator.waypoint, |p| add(p, step));
                for conn in riders {
                    if let Some(role) = self.roles.get_mut(&conn) {
                        role.position = add(role.position, step);
                    }
                }
            }
            let motion = self
                .physics
                .as_ref()
                .and_then(|physics| physics.dynamics()?.chamber_motion(cabin));
            if let Some(motion) = motion {
                self.waypoints.set_physics_sample(elevator.waypoint, motion);
            }
        }
        self.map_objects.elevators = elevators;
    }

    fn riders(&self, elevator: &Elevator) -> HashSet<ConnectionId> {
        self.fpc
            .iter()
            .filter(|(_, fpc)| elevator.is_waypoint(fpc.position.waypoint))
            .filter(|(conn, _)| {
                self.roles
                    .get(conn)
                    .is_some_and(|role| role.is_alive() && elevator.holds(role.position))
            })
            .map(|(conn, _)| *conn)
            .collect()
    }

    fn pose_map_elevator(&mut self, cabin: u32, elevator: &Elevator, world: &mut World) {
        let rotation = elevator.rotation;
        let parts = [
            (cabin, elevator.position),
            (elevator.cabin_door, elevator.at(CABIN_DOOR)),
        ];
        for (id, position) in parts {
            if let Some(object) = world.get_mut(id) {
                object.position = position;
            }
        }
        if let Some(physics) = self.physics.as_mut() {
            physics.set_body_pose(cabin, elevator.position, rotation);
            // A door's colliders were placed where it was made.
            let way = sub(elevator.position, elevator.stops[0]);
            physics.set_body_pose(elevator.cabin_door, way, [0.0, 0.0, 0.0, 1.0]);
        }
        let [center, size] = elevator.bounds;
        self.waypoints
            .set_movable(elevator.waypoint, elevator.position, rotation, center, size);
        self.admin_toys.carry(
            elevator.frame,
            elevator.at(CABIN_CENTER),
            world,
            &mut self.waypoints,
        );
    }

    /// Tells clients where the cabins are. Those inside learn it when it stops: until then nothing
    /// around them moves, so the floor, the walls and the passengers cannot come apart.
    pub(in crate::session) fn send_map_elevators(
        &mut self,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let mut elevators = std::mem::take(&mut self.map_objects.elevators);
        let moved = elevators.iter_mut().filter(|(_, elevator)| elevator.moved);
        for (&cabin, elevator) in moved {
            elevator.moved = false;
            let mut inside = HashSet::new();
            if elevator.phase != Phase::Ready {
                inside = self.riders(elevator);
                let watching: Vec<_> = self
                    .roles
                    .keys()
                    .filter(|conn| {
                        let watched = self.spectated_net_id(**conn);
                        let watched = watched.and_then(|id| world.get(id)?.owner());
                        watched.is_some_and(|player| inside.contains(&player))
                    })
                    .copied()
                    .collect();
                inside.extend(watching);
            }
            let told = |conn: ConnectionId| !inside.contains(&conn);
            world.send_pose(server, cabin, told, false, now);
            world.send_pose(server, elevator.cabin_door, told, false, now);
            world.send_pose(server, elevator.frame, told, true, now);
        }
        self.map_objects.elevators = elevators;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn elevator() -> Elevator {
        Elevator {
            stops: [[1.0, 0.0, 0.0], [1.0, 8.0, 4.0]],
            rotation: [0.0, 0.0, 0.0, 1.0],
            travel_time: 4.0,
            close_time: 2.0,
            doors: [1, 2],
            cabin_door: 3,
            frame: 4,
            frame_waypoint: 5,
            waypoint: 6,
            bounds: [[0.0; 3], [5.0; 3]],
            stop: 0,
            phase: Phase::Ready,
            called: false,
            position: [1.0, 0.0, 0.0],
            moved: false,
        }
    }

    #[test]
    fn it_closes_travels_and_comes_back() {
        let mut lift = elevator();
        lift.advance(0.0);
        assert_eq!((lift.phase, lift.moved), (Phase::Ready, false));
        for (start, from, to) in [(1.0, 0, 1), (10.0, 1, 0)] {
            lift.called = true;
            lift.advance(start);
            lift.advance(start + 1.9);
            assert_eq!(lift.position, lift.stops[from], "its doors close first");
            lift.advance(start + 2.0);
            lift.advance(start + 4.0);
            assert_eq!(lift.position, [1.0, 4.0, 2.0]);
            assert_ne!(lift.phase, Phase::Ready);
            lift.advance(start + 6.0);
            assert_eq!((lift.position, lift.stop), (lift.stops[to], to));
            assert_eq!(lift.phase, Phase::Ready);
        }
    }

    #[test]
    fn it_holds_who_is_between_its_walls() {
        let lift = elevator();
        assert!(lift.holds([1.0, 1.0, 0.0]));
        assert!(!lift.holds([1.0, 1.0, 2.2]), "in front of its door");
        assert!(!lift.holds([1.0, -1.0, 0.0]), "under it");
    }
}
