//! `Escape.ServerHandlePlayer` for civilians at the surface exit.

use mirror_proto::{NetworkWriter, message_id, pack};

use crate::geometry::{Bounds, Vec3};
use crate::roles::role;

pub const MESSAGE: &str = "Escape+EscapeMessage";
// PB1 Escape.DefaultEscapeZone divides the 25 m size around this world-space center.
const ZONE_CENTER: Vec3 = [-22.08, 296.0, -71.8];
const ZONE_EXTENT: f32 = 12.5;
const ZONE: Bounds = Bounds {
    min: [
        ZONE_CENTER[0] - ZONE_EXTENT,
        ZONE_CENTER[1] - ZONE_EXTENT,
        ZONE_CENTER[2] - ZONE_EXTENT,
    ],
    max: [
        ZONE_CENTER[0] + ZONE_EXTENT,
        ZONE_CENTER[1] + ZONE_EXTENT,
        ZONE_CENTER[2] + ZONE_EXTENT,
    ],
};
// Escape.MinAliveTime.
const MIN_ALIVE_TIME: f64 = 10.0;

/// `Escape.EscapeScenarioType` values sent in the owner's notification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Scenario {
    ClassD = 1,
    CuffedClassD = 2,
    Scientist = 3,
    CuffedScientist = 4,
}

impl Scenario {
    pub fn for_player(role_id: i8, position: Vec3, alive_time: f64) -> Option<Self> {
        if alive_time < MIN_ALIVE_TIME || !ZONE.contains(position) {
            return None;
        }
        match role_id {
            role::CLASS_D => Some(Self::ClassD),
            role::SCIENTIST => Some(Self::Scientist),
            _ => None,
        }
    }

    pub fn restrained(self, cuffed: bool, changes_team: bool) -> Option<Self> {
        match (self, cuffed, changes_team) {
            (_, true, false) => None,
            (Self::ClassD, true, true) => Some(Self::CuffedClassD),
            (Self::Scientist, true, true) => Some(Self::CuffedScientist),
            _ => Some(self),
        }
    }

    pub fn new_role(self) -> i8 {
        match self {
            Self::ClassD | Self::CuffedScientist => role::CHAOS_CONSCRIPT,
            Self::CuffedClassD => role::NTF_PRIVATE,
            Self::Scientist => role::NTF_SPECIALIST,
        }
    }

    pub fn from_id(id: u8) -> Option<Self> {
        [
            Self::ClassD,
            Self::CuffedClassD,
            Self::Scientist,
            Self::CuffedScientist,
        ]
        .into_iter()
        .find(|scenario| *scenario as u8 == id)
    }
}

pub fn in_zone(position: Vec3) -> bool {
    ZONE.contains(position)
}

/// `Escape.EscapeMessage` with an `EscapeScenarioType`.
pub fn message(scenario: u8, alive_time: f64) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    w.write_u8(scenario).write_u16(alive_time.ceil() as u16);
    pack(message_id(MESSAGE), w.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restrained_scenarios_follow_the_native_roles_and_config() {
        for (free, cuffed, role) in [
            (Scenario::ClassD, Scenario::CuffedClassD, role::NTF_PRIVATE),
            (
                Scenario::Scientist,
                Scenario::CuffedScientist,
                role::CHAOS_CONSCRIPT,
            ),
        ] {
            assert_eq!(free.restrained(true, true), Some(cuffed));
            assert_eq!(free.restrained(true, false), None);
            assert_eq!(free.restrained(false, false), Some(free));
            assert_eq!(cuffed.new_role(), role);
            let packet = message(cuffed as u8, 10.01);
            assert_eq!(&packet[2..], &[cuffed as u8, 11, 0]);
        }
    }

    #[test]
    fn civilian_only_after_ten_seconds_inside_the_surface_zone() {
        assert_eq!(Scenario::for_player(role::CLASS_D, ZONE.min, 9.99), None);
        assert_eq!(
            Scenario::for_player(role::FACILITY_GUARD, ZONE.min, 10.0),
            None
        );
        assert_eq!(
            Scenario::for_player(
                role::SCIENTIST,
                [ZONE_CENTER[0], ZONE.min[1].next_down(), ZONE_CENTER[2]],
                10.0
            ),
            None
        );
        assert_eq!(
            Scenario::for_player(role::SCIENTIST, [f32::NAN, 289.0, 31.0], 10.0),
            None
        );
        assert_eq!(
            Scenario::for_player(role::CLASS_D, ZONE.min, 10.0),
            Some(Scenario::ClassD)
        );
        assert_eq!(
            Scenario::for_player(role::SCIENTIST, ZONE.max, 10.0),
            Some(Scenario::Scientist)
        );
    }
}
