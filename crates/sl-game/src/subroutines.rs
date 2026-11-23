//! `SubroutineMessage`: how the abilities of SCP roles talk. A client's command and the server's
//! confirmation (the "RPC") both carry the subroutine's `SyncIndex` (its index in
//! `SubroutineManagerModule.AllSubroutines` + 1), the owner, the role and the subroutine's own
//! bytes.

use mirror_proto::{NetworkReader, NetworkWriter, ReadError};

use crate::fpc::{read_player_id, write_player_id};

pub const SUBROUTINE_MESSAGE: &str = "PlayerRoles.Subroutines.SubroutineMessage";

/// `ServerSendRpc` payloads longer than this are sent empty (`SubroutineMessage.Write`).
const MAX_PAYLOAD: usize = 65790;

/// A decoded `SubroutineMessage`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubroutineMessage {
    /// `SyncIndex`; 0 is an empty message.
    pub index: u8,
    /// The player id of the role's owner.
    pub target: i32,
    pub role: i8,
    pub payload: Vec<u8>,
}

impl SubroutineMessage {
    pub fn read(r: &mut NetworkReader) -> Result<Self, ReadError> {
        let index = r.read_u8()?;
        if index == 0 {
            return Ok(Self {
                index,
                target: 0,
                role: -1,
                payload: Vec::new(),
            });
        }
        let target = read_player_id(r)?;
        let role = r.read_i8()?;
        let mut len = r.read_u8()? as usize;
        if len == 255 {
            len += r.read_u16()? as usize;
        }
        Ok(Self {
            index,
            target,
            role,
            payload: r.read_bytes(len)?.to_vec(),
        })
    }

    pub fn write(&self, w: &mut NetworkWriter) {
        w.write_u8(self.index);
        if self.index == 0 {
            return;
        }
        write_player_id(w, self.target);
        w.write_i8(self.role);
        let len = if self.payload.len() > MAX_PAYLOAD {
            0
        } else {
            self.payload.len()
        };
        w.write_u8(len.min(255) as u8);
        if len >= 255 {
            w.write_u16((len - 255) as u16);
        }
        w.write_bytes(&self.payload[..len]);
    }
}

/// `AbilityCooldown`: when an ability was last used and when it is ready again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AbilityCooldown {
    pub initial_time: f64,
    pub next_use: f64,
}

impl Default for AbilityCooldown {
    /// `Clear`.
    fn default() -> Self {
        Self {
            initial_time: 0.0,
            next_use: 1.0,
        }
    }
}

impl AbilityCooldown {
    pub fn is_ready(&self, now: f64) -> bool {
        now >= self.next_use
    }

    pub fn trigger(&mut self, cooldown: f64, now: f64) {
        self.initial_time = now;
        self.next_use = now + cooldown;
    }

    /// `WriteCooldown`.
    pub fn write(&self, w: &mut NetworkWriter) {
        w.write_f64(self.next_use).write_f64(self.initial_time);
    }

    /// `Remaining = 0`: ready now, with no initial time.
    pub fn clear_remaining(&mut self, now: f64) {
        self.initial_time = 0.0;
        self.next_use = now;
    }
}

/// `TolerantAbilityCooldown`: `IsReady` with a tolerance, and `Trigger` stacks the cooldown
/// onto `NextUse` while it is not ready (the exact check, not the tolerant one).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TolerantAbilityCooldown {
    pub cooldown: AbilityCooldown,
    pub tolerance: f64,
}

impl Default for TolerantAbilityCooldown {
    /// `new TolerantAbilityCooldown()` (tolerance 0.2).
    fn default() -> Self {
        Self {
            cooldown: AbilityCooldown::default(),
            tolerance: 0.2,
        }
    }
}

impl TolerantAbilityCooldown {
    pub fn tolerant_is_ready(&self, now: f64) -> bool {
        now >= self.cooldown.next_use - self.tolerance
    }

    pub fn trigger(&mut self, cooldown: f64, now: f64) {
        if self.cooldown.is_ready(now) {
            self.cooldown.trigger(cooldown, now);
        } else {
            self.cooldown.next_use += cooldown;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let m = SubroutineMessage {
            index: 7,
            target: 300,
            role: 0,
            payload: vec![2; 260],
        };
        let mut w = NetworkWriter::new();
        m.write(&mut w);
        let bytes = w.as_bytes();
        // Index, player id 300 = 255 + 45, role, length 255 + ushort 5.
        assert_eq!(&bytes[..7], &[7, 255, 45, 0, 255, 5, 0]);
        assert_eq!(
            SubroutineMessage::read(&mut NetworkReader::new(bytes)).unwrap(),
            m
        );
        let empty = SubroutineMessage::read(&mut NetworkReader::new(&[0])).unwrap();
        assert_eq!(empty.index, 0);
    }
}
