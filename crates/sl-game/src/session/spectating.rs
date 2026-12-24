//! Server-side state for `SpectatorNetworking.SpectatedNetIdSyncMessage` and
//! `SpectatableVisibilityManager`'s hidden players.

use std::collections::{HashMap, HashSet};

use mirror_proto::NetworkReader;
use sl_net::world::{HOST_CONNECTION, World};
use sl_net::{ConnectionId, MirrorServer};

use super::Session;
use crate::geometry::Vec3;
use crate::players::Players;
use crate::roles::{PlayerRole, role};

pub const SPECTATED_NET_ID_SYNC_MESSAGE: &str =
    "PlayerRoles.Spectating.SpectatorNetworking+SpectatedNetIdSyncMessage";

/// `SpectatableVisibilityMessages.SpectatableVisibilityMessage`: a hidden player's player id
/// (`WriteReferenceHub`) and the new state.
pub const SPECTATABLE_VISIBILITY_MESSAGE: &str =
    "PlayerRoles.Spectating.SpectatableVisibilityMessages+SpectatableVisibilityMessage";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetError {
    Malformed,
}

/// Tracks `SpectatorRole.SyncedSpectatedNetId` by observer connection.
#[derive(Debug, Default)]
pub struct Spectating {
    targets: HashMap<i32, u32>,
    /// `SpectatableVisibilityManager._forcedHiddenPlayers`: players the Remote Admin hid from
    /// every spectator list, by connection.
    hidden: HashSet<i32>,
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

    /// `SpectatorRole` observers of a target (`ServerSendPulse` sends the pulse to them too).
    pub fn observers_of(&self, net_id: u32) -> Vec<i32> {
        let mut observers: Vec<i32> = self
            .targets
            .iter()
            .filter_map(|(&observer, &target)| (target == net_id).then_some(observer))
            .collect();
        observers.sort_unstable();
        observers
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

    /// `SpectatableVisibilityManager.SetHidden`: remember the state; the caller broadcasts the
    /// message.
    pub fn set_hidden(&mut self, conn: i32, hidden: bool) {
        if hidden {
            self.hidden.insert(conn);
        } else {
            self.hidden.remove(&conn);
        }
    }

    /// `SpectatableVisibilityManager.IsHidden`.
    pub fn is_hidden(&self, conn: i32) -> bool {
        self.hidden.contains(&conn)
    }

    /// The hidden players, sorted for a stable replay order.
    pub fn hidden_players(&self) -> Vec<i32> {
        let mut out: Vec<i32> = self.hidden.iter().copied().collect();
        out.sort_unstable();
        out
    }

    /// `ReferenceHub.OnPlayerRemoved` for the hidden set (its own target tracking too).
    pub fn forget_hidden(&mut self, conn: i32) {
        self.hidden.remove(&conn);
    }

    /// Forget a connection as an observer and, when known, as a target.
    pub fn on_disconnected(&mut self, conn: i32, net_id: Option<u32>) -> Vec<i32> {
        self.targets.remove(&conn);
        let Some(net_id) = net_id else {
            return Vec::new();
        };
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

impl Session {
    /// Copies the Ready viewer's server-side role anchor, or the role anchor
    /// of its currently selected player target. This is not a camera transform.
    /// Non-player/unresolved targets fall back to the viewer's own role anchor.
    pub fn ready_effective_player_view_position(
        &self,
        viewer: ConnectionId,
        players: &Players,
        world: &World,
        server: &MirrorServer,
    ) -> Option<Vec3> {
        if viewer <= HOST_CONNECTION || !server.is_ready(viewer) {
            return None;
        }
        let viewer_handle = players.get(viewer)?;
        if world.player(viewer) != Some(viewer_handle.net_id)
            || self.plugin_player_incarnation(viewer) == 0
        {
            return None;
        }
        let own = self.role(viewer)?;
        let finite = |position: &Vec3| position.iter().all(|coordinate| coordinate.is_finite());
        if matches!(own.role, role::SPECTATOR | role::OVERWATCH)
            && let Some(target_net_id) = self.spectating.target_of(viewer).filter(|id| *id != 0)
            && let Some(position) = self.player_order().iter().copied().find_map(|conn| {
                let handle = players.get(conn)?;
                if handle.net_id != target_net_id || world.player(conn) != Some(target_net_id) {
                    return None;
                }
                self.role(conn).map(|state| state.position).filter(finite)
            })
        {
            return Some(position);
        }
        finite(&own.position).then_some(own.position)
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
