//! Server-side state for `SpectatorNetworking.SpectatedNetIdSyncMessage`.

use std::collections::HashMap;

use mirror_proto::NetworkReader;

use crate::roles::PlayerRole;

pub const SPECTATED_NET_ID_SYNC_MESSAGE: &str =
    "PlayerRoles.Spectating.SpectatorNetworking+SpectatedNetIdSyncMessage";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetError {
    Malformed,
}

/// Tracks `SpectatorRole.SyncedSpectatedNetId` by observer connection.
#[derive(Debug, Default)]
pub struct Spectating {
    targets: HashMap<i32, u32>,
}

impl Spectating {
    /// `SpectatorNetworking` accepts the target net id from a SpectatorRole; Overwatch bypasses
    /// `SpectatorModule.IsSpectatingAllowed`. A missing target hub is allowed by the game.
    pub fn set_target(
        &mut self,
        observer: i32,
        observer_role: PlayerRole,
        net_id: u32,
        target_spectating_allowed: Option<bool>,
    ) -> Result<bool, TargetError> {
        if !matches!(
            observer_role.role,
            crate::roles::role::SPECTATOR | crate::roles::role::OVERWATCH
        ) {
            return Ok(false);
        }
        let over_watch = observer_role.role == crate::roles::role::OVERWATCH;
        if !over_watch && target_spectating_allowed == Some(false) {
            return Ok(false);
        }
        self.targets.insert(observer, net_id);
        Ok(true)
    }

    /// Read the generated Mirror message body, which contains exactly one UInt32 net id.
    pub fn read_target(payload: &[u8]) -> Result<u32, TargetError> {
        let mut reader = NetworkReader::new(payload);
        let net_id = reader.read_u32().map_err(|_| TargetError::Malformed)?;
        if reader.remaining() != 0 {
            return Err(TargetError::Malformed);
        }
        Ok(net_id)
    }

    pub fn target_of(&self, observer: i32) -> Option<u32> {
        self.targets.get(&observer).copied()
    }

    pub fn is_spectating(&self, observer: i32, target_net_id: u32) -> bool {
        self.target_of(observer) == Some(target_net_id)
    }

    /// Apply `SpectatorRole.SpawnObject`/role transition target reset semantics.
    pub fn on_role_changed(&mut self, conn: i32, is_spectator: bool) {
        if is_spectator {
            self.targets.insert(conn, 0);
        } else {
            self.targets.remove(&conn);
        }
    }

    /// Clear observers of a target that no longer has a spectatable role.
    pub fn on_target_role_changed(&mut self, net_id: u32, remains_spectatable: bool) -> Vec<i32> {
        if remains_spectatable {
            return Vec::new();
        }
        let mut observers: Vec<_> = self
            .targets
            .iter()
            .filter_map(|(&observer, &target)| (target == net_id).then_some(observer))
            .collect();
        observers.sort_unstable();
        for observer in &observers {
            self.targets.insert(*observer, 0);
        }
        observers
    }

    /// Forget a connection both as an observer and as a target.
    pub fn on_disconnected(&mut self, conn: i32, net_id: u32) -> Vec<i32> {
        self.targets.remove(&conn);
        let mut observers: Vec<_> = self
            .targets
            .iter()
            .filter_map(|(&observer, &target)| (target == net_id).then_some(observer))
            .collect();
        observers.sort_unstable();
        for observer in &observers {
            self.targets.insert(*observer, 0);
        }
        observers
    }
}

/// Resolve and validate one incoming target selection.
pub fn handle_target_message(
    state: &mut Spectating,
    observer: i32,
    observer_role: PlayerRole,
    payload: &[u8],
    target_spectating_allowed: Option<bool>,
) -> Result<bool, TargetError> {
    let target = Spectating::read_target(payload)?;
    state.set_target(observer, observer_role, target, target_spectating_allowed)
}
