use std::collections::HashMap;

use sl_physics::PhysicsWorld;

use crate::geometry::{Bounds, Vec3, add, length, scale, sqr_distance, sub};
use crate::zones::{GRID_SCALE, Rooms, coords};

pub(crate) type PortalId = (u32, usize);

#[derive(Clone, Copy)]
struct Portal {
    id: PortalId,
    position: Vec3,
}

#[derive(Default)]
pub(crate) struct Layout {
    doors_by_room: HashMap<usize, Vec<Portal>>,
}

impl Layout {
    pub(crate) fn new(
        rooms: &Rooms,
        physics: Option<&PhysicsWorld>,
        portals: impl IntoIterator<Item = (PortalId, Vec3)>,
    ) -> Self {
        // `IRoomConnector.WorldDirections` and `DoorVariant.RegisterRooms`.
        const PROBES: [Vec3; 4] = [
            [0.0, 0.0, 1.0],
            [0.0, 0.0, -1.0],
            [-1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
        ];
        let mut layout = Self::default();
        for (id, position) in portals {
            for room in PROBES
                .into_iter()
                .filter_map(|probe| rooms.room_at(add(position, probe), physics))
            {
                let doors = layout.doors_by_room.entry(room).or_default();
                if doors.last().is_none_or(|last| last.id != id) {
                    doors.push(Portal { id, position });
                }
            }
        }
        layout
    }

    fn doors(&self, room: usize) -> &[Portal] {
        self.doors_by_room.get(&room).map_or(&[], Vec::as_slice)
    }

    /// `Scp244TransferCondition.GenerateTransferConditions`.
    fn conditions(
        &self,
        position: Vec3,
        diameter: f32,
        rooms: &Rooms,
        physics: Option<&PhysicsWorld>,
    ) -> Vec<Condition> {
        let Some((source, origin)) = rooms
            .room_at(position, physics)
            .and_then(|room| Some((room, rooms.room_position(room)?)))
        else {
            return vec![Condition {
                area: centered(position, [diameter * 2.0; 3]),
                doors: Vec::new(),
            }];
        };

        let source_cell = std::array::from_fn(|i| coords(origin)[i] as f32 * GRID_SCALE[i]);
        let mut source_area = centered(source_cell, GRID_SCALE);
        source_area.encapsulate(origin);
        if let Some(bounds) = rooms.renderer_bounds(source) {
            encapsulate(&mut source_area, bounds);
        }
        let source_center = center(source_area);
        let start = coords(position);
        let mut candidates = vec![source_area];
        for door in self.doors(source) {
            // `Scp244TransferCondition.BorderDoorCheck`: sample past the room boundary.
            let adjacent = coords(add(origin, scale(sub(door.position, origin), 1.05)));
            if adjacent != start
                && let Some(area) = rooms
                    .grid_room(adjacent)
                    .and_then(|room| rooms.renderer_bounds(room))
            {
                candidates.push(area);
            }
        }

        let mut conditions = Vec::new();
        let mut seen = Vec::new();
        for &area in &candidates {
            let target_center = center(area);
            if seen.contains(&target_center) || area.sqr_distance(position) >= diameter * diameter {
                continue;
            }
            seen.push(target_center);
            // `DoorDetectionThickness` and `MinimalDoorGapSqrt`.
            let mut detector = centered(source_center, [3.0, 100.0, 3.0]);
            detector.encapsulate(target_center);
            let mut doors = Vec::new();
            for room in [source_center, target_center]
                .into_iter()
                .filter_map(|point| rooms.grid_room(coords(point)))
            {
                for door in self.doors(room) {
                    if !doors.contains(&door.id)
                        && detector.contains(door.position)
                        && candidates
                            .iter()
                            .filter(|area| area.sqr_distance(door.position) <= 9.0)
                            .nth(1)
                            .is_some()
                    {
                        doors.push(door.id);
                    }
                }
            }
            conditions.push(Condition { area, doors });
        }
        conditions
    }
}

struct Condition {
    area: Bounds,
    doors: Vec<PortalId>,
}

#[derive(Default)]
pub(super) struct Transfer {
    last_sample: Option<(Vec3, f64)>,
    conditions: Vec<Condition>,
    current: Option<Bounds>,
}

impl Transfer {
    pub(super) fn resample(&mut self) {
        self.last_sample = None;
    }

    pub(super) fn active(&self) -> bool {
        self.current.is_some()
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn step(
        &mut self,
        layout: &Layout,
        rooms: &Rooms,
        physics: Option<&PhysicsWorld>,
        mut open: impl FnMut(PortalId) -> bool,
        position: Vec3,
        max_diameter: f32,
        diameter: f32,
        growth: f32,
        now: f64,
    ) {
        // `Scp244DeployablePickup.UpdateCurrentRoom`: limit room lookups for moving jars.
        if self
            .last_sample
            .is_none_or(|(previous, at)| now >= at + 2.2 && sqr_distance(previous, position) >= 1.0)
        {
            self.conditions = layout.conditions(position, max_diameter, rooms, physics);
            self.last_sample = Some((position, now));
        }
        let mut areas = self
            .conditions
            .iter()
            .filter(|condition| condition.doors.iter().copied().all(&mut open))
            .map(|condition| condition.area);
        let mut target = areas.next().unwrap_or_else(|| Bounds::point([0.0; 3]));
        for area in areas {
            encapsulate(&mut target, area);
        }
        let extent = centered(position, [diameter; 3]);
        target.min = std::array::from_fn(|i| target.min[i].max(extent.min[i]));
        target.max = std::array::from_fn(|i| target.max[i].min(extent.max[i]));

        // `UpdateConditions`: soften changes close to the current bounds and snap after a jump.
        let previous = self.current.unwrap_or_else(|| Bounds::point([0.0; 3]));
        let previous_center = center(previous);
        let target_center = center(target);
        self.current = Some(if sqr_distance(previous_center, target_center) < 100.0 {
            let previous_size = sub(previous.max, previous.min);
            let target_size = sub(target.max, target.min);
            let speed = if previous_size[0] == target_size[0] || previous_size[2] == target_size[2]
            {
                growth * 0.5
            } else {
                growth * 2.0
            };
            centered(
                move_towards(previous_center, target_center, speed * 0.5),
                move_towards(previous_size, target_size, speed),
            )
        } else {
            target
        });
    }

    pub(super) fn distance(&self, point: Vec3, shrink: f32) -> f32 {
        self.current.map_or(0.0, |area| {
            let center = center(area);
            let size = sub(area.max, area.min).map(|width| (width - shrink).max(0.0));
            centered(center, size).sqr_distance(point).sqrt()
        })
    }

    /// The current cloud bounds, for sight occlusion (`Scp244Utils.IntersectRay`).
    pub(super) fn bounds(&self) -> Option<Bounds> {
        self.current
    }

    #[cfg(test)]
    pub(super) fn set_bounds(&mut self, area: Bounds) {
        self.current = Some(area);
    }
}

fn centered(center: Vec3, size: Vec3) -> Bounds {
    let half = scale(size, 0.5);
    Bounds {
        min: sub(center, half),
        max: add(center, half),
    }
}

fn center(area: Bounds) -> Vec3 {
    scale(add(area.min, area.max), 0.5)
}

fn encapsulate(target: &mut Bounds, area: Bounds) {
    target.encapsulate(area.min);
    target.encapsulate(area.max);
}

fn move_towards(start: Vec3, target: Vec3, distance: f32) -> Vec3 {
    let delta = sub(target, start);
    let remaining = length(delta);
    if remaining <= distance {
        target
    } else {
        add(start, scale(delta, distance / remaining))
    }
}
