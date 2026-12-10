//! The drivable Chaos car (`ChaosCarRole`, role 31): a relay-only role. The
//! owning client simulates the car locally and streams `ChaosCarFrame`s; the
//! server validates and rebroadcasts them unchanged
//! (`ChaosCarSynchronizer.ServerProcessCmd` -> `ServerSendRpc(toAll: true)`).
//! Position overrides ride `ChaosCarPositionOverrideReceiver` (owner only).

use mirror_proto::{NetworkReader, ReadError};

use crate::roles::role;
use crate::spawnpoints::{HumanRoleData, base_role};

/// Byte length of a serialized `ChaosCarFrame`: Vector3 + Quaternion + bool + float.
pub const FRAME_LEN: usize = 33;

/// `ChaosCarRole` subroutine sync indices (`SyncIndex` = position in
/// `SubroutineManagerModule.AllSubroutines` + 1, from `roles.json`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChaosCarParams {
    pub synchronizer: u8,
    pub position_override: u8,
}

impl ChaosCarParams {
    pub fn from_roles(roles: &[HumanRoleData]) -> Option<Self> {
        let data = base_role(roles, i32::from(role::DRIVABLE_CHAOS_CAR))?;
        let index = |name: &str| {
            data.subroutines
                .iter()
                .position(|s| s.script.ends_with(name))
                .map(|i| i as u8 + 1)
        };
        Some(Self {
            synchronizer: index(".ChaosCarSynchronizer")?,
            position_override: index(".ChaosCarPositionOverrideReceiver")?,
        })
    }
}

/// Validates one client frame (`ChaosCarFrame`): exact length, finite floats.
pub fn validate_frame(payload: &[u8]) -> Result<(), ReadError> {
    if payload.len() != FRAME_LEN {
        return Err(ReadError::EndOfStream {
            needed: FRAME_LEN,
            remaining: payload.len(),
        });
    }
    let mut r = NetworkReader::new(payload);
    let mut finite = true;
    for _ in 0..3 {
        finite &= r.read_f32()?.is_finite();
    }
    for _ in 0..4 {
        finite &= r.read_f32()?.is_finite();
    }
    let _braking = r.read_bool()?;
    finite &= r.read_f32()?.is_finite();
    if !finite || r.remaining() != 0 {
        return Err(ReadError::EndOfStream {
            needed: FRAME_LEN,
            remaining: r.remaining(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mirror_proto::NetworkWriter;

    #[test]
    fn frame_validation_accepts_only_well_formed_frames() {
        let mut w = NetworkWriter::new();
        w.write_f32(1.0)
            .write_f32(2.0)
            .write_f32(3.0)
            .write_f32(0.0)
            .write_f32(0.0)
            .write_f32(0.0)
            .write_f32(1.0)
            .write_bool(true)
            .write_f32(-0.25);
        let frame = w.into_bytes();
        assert_eq!(frame.len(), FRAME_LEN);
        assert!(validate_frame(&frame).is_ok());
        assert!(validate_frame(&frame[..FRAME_LEN - 1]).is_err());
        let mut nan_frame = frame.clone();
        nan_frame[0..4].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(validate_frame(&nan_frame).is_err());
    }
}
