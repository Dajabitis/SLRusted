//! `Session` integration for `Scp1509Item` (melee swing execution, `ServerProcessKill` spectator
//! resurrection, `RevivedPlayers` death cascade, and `ResurrectStatuses` sync).
//!
//! Wave 2 owner: Slice 9c (`author-scp1509`).

use sl_net::{ConnectionId, MirrorServer, world::World};

use super::{Log, Session};
use crate::damage::DamageHandler;
use crate::players::Players;

impl Session {
    pub(crate) fn update_scp1509(
        &mut self,
        _players: &Players,
        _world: &mut World,
        _server: &mut MirrorServer,
        _now: f64,
        _dt: f32,
    ) -> Vec<Log> {
        // Implemented in Wave 2 Slice 9c (`author-scp1509`).
        Vec::new()
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn on_scp1509_kill(
        &mut self,
        _victim: ConnectionId,
        _killer: Option<ConnectionId>,
        _handler: &DamageHandler,
        _players: &Players,
        _world: &mut World,
        _server: &mut MirrorServer,
        _now: f64,
    ) {
        // Implemented in Wave 2 Slice 9c (`author-scp1509`).
    }
}
