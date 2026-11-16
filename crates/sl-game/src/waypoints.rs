//! Relative positioning: positions travel as an offset from the closest waypoint
//! (`RelativePosition`), so they stay precise in a 16-bit fixed point format.
//!
//! The waypoints here are the `NetIdWaypoint`s of spawned objects (clients number them from 32
//! in the order of their net ids, so both sides agree on the ids without sending them) and the
//! movable waypoints of elevator chambers (`ElevatorWaypoint`), whose ids are synced and which
//! take every position inside the chamber's bounds.

use mirror_proto::{NetworkReader, NetworkWriter, ReadError};

/// `NetIdWaypoint.Offset`.
const FIRST_ID: u8 = 32;
/// `RelativePosition.Accuracy`.
const ACCURACY: f32 = 256.0;

#[derive(Clone, Debug, Default)]
pub struct Waypoints {
    /// (waypoint id, world position).
    list: Vec<(u8, [f32; 3])>,
    movable: Vec<Movable>,
}

/// An `ElevatorWaypoint`: the chamber's pose and its bounds (center local to the chamber, size).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Movable {
    id: u8,
    position: [f32; 3],
    rotation: [f32; 4],
    center: [f32; 3],
    size: [f32; 3],
}

fn rotate(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    crate::geometry::rotate(q, v)
}

fn conjugate(q: [f32; 4]) -> [f32; 4] {
    [-q[0], -q[1], -q[2], q[3]]
}

impl Movable {
    /// `ElevatorChamber.WorldspaceBounds.Contains`.
    fn contains(&self, pos: [f32; 3]) -> bool {
        let origin = crate::geometry::add(self.position, rotate(self.rotation, self.center));
        let local = rotate(conjugate(self.rotation), crate::geometry::sub(pos, origin));
        (0..3).all(|i| local[i].abs() <= self.size[i] / 2.0)
    }
}

/// A `RelativePosition`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RelativePosition {
    pub waypoint: u8,
    pub x: i16,
    pub y: i16,
    pub z: i16,
    pub out_of_range: bool,
}

fn compress(v: f32) -> (i16, bool) {
    let n = v * ACCURACY;
    if n < -32768.0 {
        (i16::MIN, false)
    } else if n > 32767.0 {
        (i16::MAX, false)
    } else {
        // `(short)num` truncates toward zero.
        (n as i16, true)
    }
}

impl Waypoints {
    /// `NetIdWaypoint.Update`: ids by ascending net id. `objects` are (net id, world position).
    pub fn from_net_ids(mut objects: Vec<(u32, [f32; 3])>) -> Self {
        objects.sort_by_key(|(net_id, _)| *net_id);
        let list = objects
            .into_iter()
            .take(255 - FIRST_ID as usize)
            .enumerate()
            .map(|(i, (_, p))| (FIRST_ID + i as u8, p))
            .collect();
        Self {
            list,
            movable: Vec::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Whether `id` is a movable waypoint (an elevator chamber).
    pub fn is_movable(&self, id: u8) -> bool {
        self.movable.iter().any(|m| m.id == id)
    }

    /// `ElevatorChamber.WorldspaceBounds.Contains`, including the surface cabins.
    pub fn inside_elevator(&self, position: [f32; 3]) -> bool {
        self.movable.iter().any(|m| m.contains(position))
    }

    /// Places a movable waypoint (an elevator chamber).
    pub fn set_movable(
        &mut self,
        id: u8,
        position: [f32; 3],
        rotation: [f32; 4],
        center: [f32; 3],
        size: [f32; 3],
    ) {
        let m = Movable {
            id,
            position,
            rotation,
            center,
            size,
        };
        match self.movable.iter_mut().find(|x| x.id == id) {
            Some(x) => *x = m,
            None => self.movable.push(m),
        }
    }

    /// `new RelativePosition(worldPos)`: the closest waypoint (the last of equals), or id 0; an
    /// elevator chamber the position is in comes first.
    pub fn relative(&self, pos: [f32; 3]) -> RelativePosition {
        if let Some(m) = self.movable.iter().rev().find(|m| m.contains(pos)) {
            let local = rotate(conjugate(m.rotation), crate::geometry::sub(pos, m.position));
            let (x, ok_x) = compress(local[0]);
            let (y, ok_y) = compress(local[1]);
            let (z, ok_z) = compress(local[2]);
            return RelativePosition {
                waypoint: m.id,
                x,
                y,
                z,
                out_of_range: !(ok_x && ok_y && ok_z),
            };
        }
        let mut best = (f32::MAX, None);
        for (id, p) in &self.list {
            let d: f32 = (0..3).map(|i| (pos[i] - p[i]).powi(2)).sum();
            if d <= best.0 {
                best = (d, Some((*id, *p)));
            }
        }
        let Some((waypoint, origin)) = best.1 else {
            return RelativePosition {
                waypoint: 0,
                x: 0,
                y: 0,
                z: 0,
                out_of_range: false,
            };
        };
        let (x, ok_x) = compress(pos[0] - origin[0]);
        let (y, ok_y) = compress(pos[1] - origin[1]);
        let (z, ok_z) = compress(pos[2] - origin[2]);
        RelativePosition {
            waypoint,
            x,
            y,
            z,
            out_of_range: !(ok_x && ok_y && ok_z),
        }
    }

    /// Whether a position is inside any elevator chamber's bounds
    /// (`ElevatorChamber.WorldspaceBounds.Contains`).
    pub fn in_movable(&self, position: [f32; 3]) -> bool {
        self.movable.iter().any(|m| m.contains(position))
    }

    /// `RelativePosition.Position`.
    pub fn world(&self, rel: &RelativePosition) -> [f32; 3] {
        let offset = [
            rel.x as f32 / ACCURACY,
            rel.y as f32 / ACCURACY,
            rel.z as f32 / ACCURACY,
        ];
        if let Some(m) = self.movable.iter().find(|m| m.id == rel.waypoint) {
            return crate::geometry::add(m.position, rotate(m.rotation, offset));
        }
        match self.list.iter().find(|(id, _)| *id == rel.waypoint) {
            Some((_, p)) => std::array::from_fn(|i| p[i] + offset[i]),
            None => offset,
        }
    }

    /// `WaypointBase.GetRelativeRotation`: only movable waypoints change orientation.
    pub(crate) fn relative_rotation(&self, id: u8, rotation: [f32; 4]) -> [f32; 4] {
        self.movable
            .iter()
            .find(|m| m.id == id)
            .map_or(rotation, |m| {
                crate::geometry::multiply(conjugate(m.rotation), rotation)
            })
    }
}

impl RelativePosition {
    /// No waypoint (id 0).
    pub const NONE: RelativePosition = RelativePosition {
        waypoint: 0,
        x: 0,
        y: 0,
        z: 0,
        out_of_range: false,
    };

    /// `ReadRelativePosition`.
    pub fn read(r: &mut NetworkReader) -> Result<Self, ReadError> {
        let waypoint = r.read_u8()?;
        if waypoint == 0 {
            return Ok(Self::NONE);
        }
        Ok(Self {
            waypoint,
            x: r.read_i16()?,
            y: r.read_i16()?,
            z: r.read_i16()?,
            out_of_range: false,
        })
    }

    pub fn write(&self, w: &mut NetworkWriter) {
        w.write_u8(self.waypoint);
        if self.waypoint > 0 {
            w.write_i16(self.x).write_i16(self.y).write_i16(self.z);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closest_waypoint_by_net_id_order() {
        let w = Waypoints::from_net_ids(vec![(9, [100.0, 0.0, 0.0]), (3, [0.0, 0.0, 0.0])]);
        let r = w.relative([1.0, 2.0, -0.5]);
        assert_eq!(
            (r.waypoint, r.x, r.y, r.z, r.out_of_range),
            (32, 256, 512, -128, false)
        );
        assert_eq!(w.world(&r), [1.0, 2.0, -0.5]);
        assert_eq!(w.relative([99.0, 0.0, 0.0]).waypoint, 33);
        assert!(w.relative([500.0, 0.0, 0.0]).out_of_range);
    }
}
