//! First person movement sync: `FpcFromClientMessage` (a player's own movement) and
//! `FpcPositionMessage` (everyone else's, as deltas per receiver), both built on `FpcSyncData`.

use mirror_proto::{NetworkReader, NetworkWriter, ReadError};

use crate::waypoints::RelativePosition;

pub const FPC_FROM_CLIENT: &str =
    "PlayerRoles.FirstPersonControl.NetworkMessages.FpcFromClientMessage";
pub const FPC_POSITION: &str = "PlayerRoles.FirstPersonControl.NetworkMessages.FpcPositionMessage";

/// What a player's movement module holds for sync.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FpcState {
    /// `PlayerMovementState` (5 bits).
    pub movement_state: u8,
    pub position: RelativePosition,
    pub rot_h: u16,
    pub rot_v: u16,
    /// `IsGrounded`, sent to others in the custom bit.
    pub grounded: bool,
}

impl Default for FpcState {
    fn default() -> Self {
        Self {
            movement_state: 0,
            position: RelativePosition::NONE,
            rot_h: 0,
            rot_v: 0,
            grounded: true,
        }
    }
}

/// A decoded `FpcSyncData`: fields are present only when their bit is set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyncData {
    pub movement_state: u8,
    pub position: Option<RelativePosition>,
    pub rotation: Option<(u16, u16)>,
    /// The custom bit: a jump from clients, `IsGrounded` from the server.
    pub custom: bool,
}

fn read_relative(r: &mut NetworkReader) -> Result<RelativePosition, ReadError> {
    let waypoint = r.read_u8()?;
    if waypoint == 0 {
        return Ok(RelativePosition {
            waypoint,
            x: 0,
            y: 0,
            z: 0,
            out_of_range: false,
        });
    }
    Ok(RelativePosition {
        waypoint,
        x: r.read_i16()?,
        y: r.read_i16()?,
        z: r.read_i16()?,
        out_of_range: false,
    })
}

impl SyncData {
    /// `new FpcSyncData(reader)`: bits 0-4 movement state, 5 mouse look, 6 position, 7 custom.
    pub fn read(r: &mut NetworkReader) -> Result<Self, ReadError> {
        let flags = r.read_u8()?;
        let position = if flags & 0x40 != 0 {
            Some(read_relative(r)?)
        } else {
            None
        };
        let rotation = if flags & 0x20 != 0 {
            Some((r.read_u16()?, r.read_u16()?))
        } else {
            None
        };
        Ok(Self {
            movement_state: flags & 0x1F,
            position,
            rotation,
            custom: flags & 0x80 != 0,
        })
    }

    /// `new FpcSyncData(prev, ...)`: position and rotation only when they changed.
    pub fn delta(prev: &FpcState, now: &FpcState) -> Self {
        Self {
            movement_state: now.movement_state & 0x1F,
            position: (prev.position != now.position).then_some(now.position),
            rotation: (prev.rot_h != now.rot_h || prev.rot_v != now.rot_v)
                .then_some((now.rot_h, now.rot_v)),
            custom: now.grounded,
        }
    }

    pub fn write(&self, w: &mut NetworkWriter) {
        let flags = self.movement_state & 0x1F
            | if self.rotation.is_some() { 0x20 } else { 0 }
            | if self.position.is_some() { 0x40 } else { 0 }
            | if self.custom { 0x80 } else { 0 };
        w.write_u8(flags);
        if let Some(p) = &self.position {
            p.write(w);
        }
        if let Some((h, v)) = self.rotation {
            w.write_u16(h).write_u16(v);
        }
    }

    /// `FpcSyncData.TryApply` on the server's copy of a player's movement.
    pub fn apply(&self, state: &mut FpcState) {
        state.movement_state = self.movement_state;
        if let Some(p) = self.position {
            state.position = p;
        }
        if let Some((h, v)) = self.rotation {
            state.rot_h = h;
            state.rot_v = v;
        }
    }
}

/// `WriteRecyclablePlayerId`: 255s then the remainder.
fn write_player_id(w: &mut NetworkWriter, id: i32) {
    let mut n = id;
    while n >= 0 {
        w.write_u8(n.min(255) as u8);
        n -= 255;
    }
}

/// `FpcServerPositionDistributor.WriteAll`: (player id, delta) of every other visible player.
pub fn write_positions(w: &mut NetworkWriter, entries: &[(i32, SyncData)]) {
    w.write_u16(entries.len() as u16);
    for (id, data) in entries {
        write_player_id(w, *id);
        data.write(w);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_delta() {
        let pos = RelativePosition {
            waypoint: 33,
            x: 10,
            y: -2,
            z: 300,
            out_of_range: false,
        };
        let data = SyncData {
            movement_state: 3,
            position: Some(pos),
            rotation: Some((1, 2)),
            custom: true,
        };
        let mut w = NetworkWriter::new();
        data.write(&mut w);
        assert_eq!(w.as_bytes()[0], 3 | 0x20 | 0x40 | 0x80);
        assert_eq!(
            SyncData::read(&mut NetworkReader::new(w.as_bytes())).unwrap(),
            data
        );

        let mut state = FpcState::default();
        data.apply(&mut state);
        let same = SyncData::delta(&state, &state);
        assert_eq!((same.position, same.rotation), (None, None));
        let mut w = NetworkWriter::new();
        write_positions(&mut w, &[(300, same)]);
        assert_eq!(w.as_bytes(), &[1, 0, 255, 45, 3 | 0x80]);
    }
}
