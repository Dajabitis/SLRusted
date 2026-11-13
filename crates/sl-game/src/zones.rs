//! `RoomUtils`: which room, and so which `FacilityZone`, a position is in.

use std::collections::HashMap;

use sl_mapgen::Facility;
use sl_net::ConnectionId;

use crate::geometry::Vec3;

/// `MapGeneration.FacilityZone`.
pub mod zone {
    pub const NONE: i32 = 0;
    pub const LIGHT_CONTAINMENT: i32 = 1;
    pub const HEAVY_CONTAINMENT: i32 = 2;
    pub const ENTRANCE: i32 = 3;
    pub const SURFACE: i32 = 4;
    pub const OTHER: i32 = 5;
}

/// `RoomIdentifier.GridScale`.
const GRID_SCALE: Vec3 = [15.0, 100.0, 15.0];

/// `RoomUtils.PositionToCoords` (`Mathf.RoundToInt` rounds halves to even).
pub fn coords(position: Vec3) -> [i32; 3] {
    std::array::from_fn(|i| (position[i] / GRID_SCALE[i]).round_ties_even() as i32)
}

/// `RoomIdentifier.RoomsByCoords`: every room registers the grid cell of its position.
#[derive(Default)]
pub struct Rooms {
    zones: HashMap<[i32; 3], i32>,
    /// `CurrentRoomPlayerCache.TryGetLastValid`: the zone of the last room each player was in.
    last_known: HashMap<ConnectionId, i32>,
}

impl Rooms {
    pub fn new(facility: &Facility) -> Self {
        Self {
            zones: facility
                .rooms
                .iter()
                .map(|r| (coords(r.position), r.zone))
                .collect(),
            last_known: HashMap::new(),
        }
    }

    /// `Vector3.GetZone`: the zone of the room registered at the position's cell. The original
    /// falls back to raycasting room colliders above and below; that fallback is not ported.
    pub fn zone_at(&self, position: Vec3) -> i32 {
        self.zones
            .get(&coords(position))
            .copied()
            .unwrap_or(zone::NONE)
    }

    /// `CurrentRoomPlayerCache` update: a player's current zone, remembered while it is valid.
    pub fn track(&mut self, conn: ConnectionId, position: Vec3) -> i32 {
        let zone = self.zone_at(position);
        if zone != zone::NONE {
            self.last_known.insert(conn, zone);
        }
        zone
    }

    /// `GetLastKnownZone`.
    pub fn last_known_zone(&self, conn: ConnectionId) -> i32 {
        self.last_known.get(&conn).copied().unwrap_or(zone::NONE)
    }

    pub fn forget(&mut self, conn: ConnectionId) {
        self.last_known.remove(&conn);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_cells_round_halves_to_even() {
        assert_eq!(coords([7.4, 0.0, -7.4]), [0, 0, 0]);
        assert_eq!(coords([7.5, 49.0, 22.5]), [0, 0, 2]);
        assert_eq!(coords([30.0, -1000.0, -15.0]), [2, -10, -1]);
    }

    #[test]
    fn last_known_zone_survives_unknown_cells() {
        let mut rooms = Rooms::default();
        rooms.zones.insert([0, 0, 0], zone::LIGHT_CONTAINMENT);
        assert_eq!(rooms.track(1, [1.0, 1.0, 1.0]), zone::LIGHT_CONTAINMENT);
        assert_eq!(rooms.track(1, [500.0, 1.0, 1.0]), zone::NONE);
        assert_eq!(rooms.last_known_zone(1), zone::LIGHT_CONTAINMENT);
        rooms.forget(1);
        assert_eq!(rooms.last_known_zone(1), zone::NONE);
    }
}
