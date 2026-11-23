//! `DisarmingHandlers` requests and `DisarmedPlayers` custody entries.

use crate::players::Players;
use mirror_proto::{NetworkReader, NetworkWriter, message_id, pack};
use sl_net::ConnectionId;
use std::collections::{BTreeMap, HashMap};

pub const REQUEST: &str = "InventorySystem.Disarming.DisarmMessage";
pub const LIST: &str = "InventorySystem.Disarming.DisarmedPlayersListMessage";
/// `DisarmingHandlers.ServerDisarmingDistanceSqrt` and `DisarmedPlayers.AutoDisarmDistanceSquared`.
pub(crate) const REQUEST_DISTANCE_SQUARED: f32 = 20.0;
pub(crate) const RELEASE_DISTANCE_SQUARED: f32 = 8100.0;
const REQUEST_COOLDOWN: f64 = 0.8;

#[derive(Default)]
pub(crate) struct Disarming {
    pub(crate) entries: BTreeMap<ConnectionId, ConnectionId>,
    cooldowns: HashMap<ConnectionId, f64>,
    pub(crate) dirty: bool,
}

impl Disarming {
    pub(crate) fn read(payload: &[u8]) -> Option<(u32, bool)> {
        let mut r = NetworkReader::new(payload);
        let target = r.read_u32().ok()?;
        let flag = r.read_u8().ok()?;
        (flag <= 1 && r.remaining() == 0).then_some((target, flag != 0))
    }

    pub(crate) fn accept(&mut self, conn: ConnectionId, now: f64) -> bool {
        let last = self.cooldowns.get(&conn).copied().unwrap_or(0.0);
        if now < last + REQUEST_COOLDOWN {
            return false;
        }
        self.cooldowns.insert(conn, now);
        true
    }

    pub(crate) fn release(&mut self, conn: ConnectionId) {
        self.dirty |= self.entries.remove(&conn).is_some();
    }

    pub(crate) fn forget(&mut self, conn: ConnectionId) {
        self.release(conn);
        let before = self.entries.len();
        self.entries.retain(|_, owner| *owner != conn);
        self.dirty |= before != self.entries.len();
        self.cooldowns.remove(&conn);
    }

    pub(crate) fn snapshot(&self, players: &Players) -> Vec<u8> {
        let entries: Vec<_> = self
            .entries
            .iter()
            .filter_map(|(&target, &owner)| {
                // Disarmer 0 is the admin sentinel (DisarmCommand): no hub, net id 0.
                let disarmer = if owner == 0 {
                    0
                } else {
                    players.get(owner)?.net_id
                };
                Some((players.get(target)?.net_id, disarmer))
            })
            .take(u8::MAX as usize)
            .collect();
        let mut w = NetworkWriter::new();
        w.write_u8(entries.len() as u8);
        for (target, owner) in entries {
            w.write_u32(target).write_u32(owner);
        }
        pack(message_id(LIST), w.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn requests_validate_flags_lengths_and_cooldowns() {
        assert_eq!(Disarming::read(&[9, 0, 0, 0, 1]), Some((9, true)));
        assert_eq!(Disarming::read(&[0, 0, 0, 0, 0]), Some((0, false)));
        for invalid in [&[1, 0, 0, 0][..], &[1, 0, 0, 0, 2], &[1, 0, 0, 0, 1, 0]] {
            assert!(Disarming::read(invalid).is_none());
        }
        let mut state = Disarming::default();
        assert!(!state.accept(1, 0.79));
        assert!(state.accept(1, 1.0));
        assert!(!state.accept(1, 1.79));
        assert!(state.accept(2, 1.79));
        state.entries.insert(2, 1);
        state.forget(1);
        assert!(state.entries.is_empty());
        assert!(state.dirty);
    }
}
