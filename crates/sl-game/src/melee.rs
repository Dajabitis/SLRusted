//! Shared melee hitreg helpers (`MeleeAutoSync`, `TolerantAbilityCooldown`, `FpcBacktracker`
//! bounds clamping and primary-target selection) used by `Jailbird` and `Scp1509Item`.

use mirror_proto::{NetworkReader, ReadError};

use crate::fpc::read_player_id;
use crate::geometry::{Vec3, dot, length, normalized, rotate, sub};
use crate::waypoints::RelativePosition;

/// `MeleeAutoSync.HitregRadius`.
pub const HITREG_RADIUS: f32 = 1.5;
/// `MeleeAutoSync.HitregOffset`.
pub const HITREG_OFFSET: f32 = 1.5;
/// `MeleeAutoSync.MaxDotProduct`.
pub const MAX_DOT_PRODUCT: f32 = 0.05;
/// `FpcBacktracker` attacker backtrack window (`0.1f`).
pub const OWNER_BACKTRACK_SECONDS: f64 = 0.1;
/// `FpcBacktracker` attacker forward-velocity forecast (`0.15f`).
pub const OWNER_FORECAST_SECONDS: f32 = 0.15;
/// `FpcBacktracker` target backtrack window (`0.4f`).
pub const TARGET_BACKTRACK_SECONDS: f64 = 0.4;

/// `MeleeAutoSync.HitResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitResult {
    HitPlayer = 0,
    KilledPlayer = 1,
    HitWall = 2,
    Missed = 3,
}

/// `TolerantAbilityCooldown`: tracks `next_use` while allowing client jitter `tolerance`.
#[derive(Clone, Copy, Debug, Default)]
pub struct TolerantCooldown {
    next_use: f64,
}

impl TolerantCooldown {
    pub fn clear(&mut self) {
        self.next_use = 0.0;
    }

    pub fn trigger(&mut self, now: f64, duration: f64) {
        self.next_use = now + duration.max(0.0);
    }

    /// `TolerantAbilityCooldown.Trigger`: ready now sets `now + cooldown`, otherwise the
    /// cooldown extends the pending `NextUse` (rapid inputs queue, they do not reset).
    pub fn trigger_tolerant(&mut self, now: f64, duration: f64) {
        if now >= self.next_use {
            self.next_use = now + duration.max(0.0);
        } else {
            self.next_use += duration.max(0.0);
        }
    }

    pub fn is_ready(&self, now: f64, tolerance: f64) -> bool {
        now + tolerance.max(0.0) >= self.next_use
    }

    pub fn remaining(&self, now: f64) -> f64 {
        (self.next_use - now).max(0.0)
    }
}

/// Decoded `MeleeAutoSync.ServerAttack(NetworkReader)` payload:
/// `[owner_rel_pos(8B), claimed_cam_rot(Quaternion 16B), count(u8), count * (player_id, target_rel_pos(8B))]`.
#[derive(Clone, Debug, PartialEq)]
pub struct MeleeAttackPacket {
    pub owner_position: RelativePosition,
    pub claimed_rotation: [f32; 4],
    pub targets: Vec<(i32, RelativePosition)>,
}

impl MeleeAttackPacket {
    pub fn read(r: &mut NetworkReader) -> Result<Self, ReadError> {
        let owner_position = RelativePosition::read(r)?;
        let claimed_rotation = read_finite_quaternion(r)?;
        let count = usize::from(r.read_u8()?);
        let mut targets = Vec::with_capacity(count);
        for _ in 0..count {
            let player_id = read_player_id(r)?;
            let pos = RelativePosition::read(r)?;
            targets.push((player_id, pos));
        }
        Ok(Self {
            owner_position,
            claimed_rotation,
            targets,
        })
    }
}

/// Reads and validates a finite normalized-able `Quaternion` (`4x f32`).
pub fn read_finite_quaternion(r: &mut NetworkReader) -> Result<[f32; 4], ReadError> {
    let q = [r.read_f32()?, r.read_f32()?, r.read_f32()?, r.read_f32()?];
    if !q.iter().all(|v| v.is_finite()) {
        return Err(ReadError::InvalidData("non-finite quaternion"));
    }
    let norm_sq: f32 = q.iter().map(|v| v * v).sum();
    if norm_sq < 1e-8 {
        return Ok([0.0, 0.0, 0.0, 1.0]);
    }
    let inv = norm_sq.sqrt().recip();
    Ok(q.map(|v| v * inv))
}

/// Clamps `claimed` to the axis-aligned bounding box formed by `samples` (plus optional `forecast`
/// point), matching `FpcBacktracker`: `bounds.ClosestPoint(claimedPos)`.
pub fn clamp_to_history_bounds(
    current: Vec3,
    samples: &[Vec3],
    forecast_point: Option<Vec3>,
    claimed: Vec3,
) -> Vec3 {
    if !claimed.iter().all(|v| v.is_finite()) {
        return current;
    }
    let (mut min, mut max) = (current, current);
    for &p in samples {
        for k in 0..3 {
            min[k] = min[k].min(p[k]);
            max[k] = max[k].max(p[k]);
        }
    }
    if let Some(f) = forecast_point {
        for k in 0..3 {
            min[k] = min[k].min(f[k]);
            max[k] = max[k].max(f[k]);
        }
    }
    std::array::from_fn(|k| claimed[k].clamp(min[k], max[k]))
}

/// Forward unit vector from a camera rotation quaternion (`rotation * Vector3.forward`).
pub fn camera_forward(rotation: [f32; 4]) -> Vec3 {
    normalized(rotate(rotation, [0.0, 0.0, 1.0]))
}

/// `DetectedHubs.GetPrimaryTarget(camera)`: picks the candidate `(id, center_of_mass)` with the
/// highest `dot(camera_forward, normalize(target - camera_pos))`.
pub fn select_primary_target<T: Copy>(
    camera_pos: Vec3,
    camera_forward: Vec3,
    candidates: &[(T, Vec3)],
) -> Option<T> {
    candidates
        .iter()
        .filter_map(|&(id, pos)| {
            let delta = sub(pos, camera_pos);
            let dist = length(delta);
            let dir = if dist > 1e-5 {
                [delta[0] / dist, delta[1] / dist, delta[2] / dist]
            } else {
                camera_forward
            };
            let score = dot(camera_forward, dir);
            score.is_finite().then_some((id, score))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
}

#[cfg(test)]
mod tests {
    use mirror_proto::NetworkWriter;

    use super::*;
    use crate::fpc::write_player_id;

    #[test]
    fn melee_attack_packet_round_trips_and_rejects_nan_quaternion() {
        let owner = RelativePosition {
            waypoint: 2,
            x: 10,
            y: 20,
            z: -30,
            out_of_range: false,
        };
        let target = RelativePosition {
            waypoint: 2,
            x: 50,
            y: 20,
            z: 100,
            out_of_range: false,
        };
        let mut w = NetworkWriter::new();
        owner.write(&mut w);
        for c in [0.0f32, 0.0, 0.0, 1.0] {
            w.write_f32(c);
        }
        w.write_u8(1);
        write_player_id(&mut w, 7);
        target.write(&mut w);

        let parsed = MeleeAttackPacket::read(&mut NetworkReader::new(w.as_bytes())).unwrap();
        assert_eq!(parsed.owner_position, owner);
        assert_eq!(parsed.targets, vec![(7, target)]);

        let mut bad = NetworkWriter::new();
        owner.write(&mut bad);
        bad.write_f32(f32::NAN)
            .write_f32(0.0)
            .write_f32(0.0)
            .write_f32(1.0)
            .write_u8(0);
        assert!(MeleeAttackPacket::read(&mut NetworkReader::new(bad.as_bytes())).is_err());
    }
}
