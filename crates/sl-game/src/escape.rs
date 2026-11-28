//! `Escape.ServerHandlePlayer` for civilians at the surface exit.

use mirror_proto::{NetworkWriter, message_id, pack};

use crate::geometry::{Bounds, Vec3};
use crate::roles::role;

pub const MESSAGE: &str = "Escape+EscapeMessage";
// Escape.DefaultEscapeZone: center (124, 289, 31), size (25, 25, 25).
const ZONE: Bounds = Bounds {
    min: [111.5, 276.5, 18.5],
    max: [136.5, 301.5, 43.5],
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

    pub fn message(self, alive_time: f64) -> Vec<u8> {
        let mut w = NetworkWriter::new();
        w.write_u8(self as u8).write_u16(alive_time.ceil() as u16);
        pack(message_id(MESSAGE), w.as_bytes())
    }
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
            let packet = cuffed.message(10.01);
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
            Scenario::for_player(role::SCIENTIST, [124.0, 263.0, 31.0], 10.0),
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
