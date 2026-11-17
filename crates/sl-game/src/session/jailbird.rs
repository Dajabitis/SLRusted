//! `Session` integration for `JailbirdItem` (melee swings, charge movement override, charge
//! collision detection, `JailbirdDamageHandler`, `Flashed` + `Concussed`, and `ExplosionType.Jailbird`).
//!
//! Wave 2 owner: Slice 9b (`author-jailbird`).

use sl_net::{MirrorServer, world::World};

use super::{Log, Session};
use crate::players::Players;

impl Session {
    pub(crate) fn update_jailbird(
        &mut self,
        _players: &Players,
        _world: &mut World,
        _server: &mut MirrorServer,
        _now: f64,
        _dt: f32,
    ) -> Vec<Log> {
        // Implemented in Wave 2 Slice 9b (`author-jailbird`).
        Vec::new()
    }
}
