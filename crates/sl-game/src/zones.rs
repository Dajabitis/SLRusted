//! Zone lookup by position (`RoomUtils.GetZone`): the zone of the room the position belongs to.
//! The game resolves it through room bounds and raycasts; here the closest room's zone is used,
//! which agrees everywhere the facility's rooms are laid out (room centers are grid-aligned).

/// `MapGeneration.FacilityZone`.
pub mod zone {
    pub const NONE: i32 = 0;
    pub const LIGHT_CONTAINMENT: i32 = 1;
    pub const HEAVY_CONTAINMENT: i32 = 2;
    pub const ENTRANCE: i32 = 3;
    pub const SURFACE: i32 = 4;
    pub const OTHER: i32 = 5;
}

/// The generated facility's rooms: (center position, zone).
#[derive(Clone, Debug, Default)]
pub struct Zones {
    rooms: Vec<([f32; 3], i32)>,
}

impl Zones {
    /// From the generated facility's rooms.
    pub fn new(rooms: impl IntoIterator<Item = ([f32; 3], i32)>) -> Self {
        Self {
            rooms: rooms.into_iter().collect(),
        }
    }

    /// `RoomUtils.GetZone`: the zone of the closest room (`NONE` without rooms).
    pub fn zone_of(&self, position: [f32; 3]) -> i32 {
        let (mut best, mut zone) = (f32::INFINITY, zone::NONE);
        for &(center, z) in &self.rooms {
            let d = (0..3)
                .map(|k| (position[k] - center[k]).powi(2))
                .sum::<f32>();
            if d < best {
                best = d;
                zone = z;
            }
        }
        zone
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zone_by_closest_room() {
        let zones = Zones::new([
            ([0.0, 100.0, 0.0], zone::LIGHT_CONTAINMENT),
            ([0.0, 300.0, 0.0], zone::SURFACE),
        ]);
        assert_eq!(zones.zone_of([1.0, 101.0, -1.0]), zone::LIGHT_CONTAINMENT);
        assert_eq!(zones.zone_of([-2.0, 299.0, 3.0]), zone::SURFACE);
        assert_eq!(zones.zone_of([500.0, 500.0, 500.0]), zone::SURFACE);
        assert_eq!(Zones::default().zone_of([0.0; 3]), zone::NONE);
    }
}
