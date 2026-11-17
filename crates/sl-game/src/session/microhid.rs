//! `Session` integration for `MicroHIDItem` (per-tick windup/firing beam `SphereCastAll`,
//! `MicroHidDamageHandler`, `BreakableDoor` forced opening, and `MicroHID` self-explosion).
//!
//! Wave 2 owner: Slice 9a (`author-microhid`).

use sl_net::{MirrorServer, world::World};

use super::{Log, Session};
use crate::players::Players;

impl Session {
    pub(crate) fn update_microhid(
        &mut self,
        _players: &Players,
        _world: &mut World,
        _server: &mut MirrorServer,
        _now: f64,
        _dt: f32,
    ) -> Vec<Log> {
        // Implemented in Wave 2 Slice 9a (`author-microhid`).
        Vec::new()
    }
}
