//! `Session` integration for `Scp018Projectile` (per-step player/door/window collision & final
//! `ExplosionType.SCP018` detonation) and `Scp2176Projectile` (`ServerShatter`: room light flicker,
//! `HczTesla` `ServerOverloadTesla`, and `DoorVariant.DoorsByRoom` `Lockdown2176`).
//!
//! Wave 2 owner: Slice 9e (`author-scp-throwables`).

use sl_net::{MirrorServer, world::World};

use super::Session;
use crate::grenades::{Config, Projectile};
use crate::players::Players;

impl Session {
    pub(crate) fn update_scp_throwables(
        &mut self,
        _players: &Players,
        _world: &mut World,
        _server: &mut MirrorServer,
        _now: f64,
        _simulation_scale: f32,
    ) {
        // Implemented in Wave 2 Slice 9e (`author-scp-throwables`).
    }

    pub(crate) fn detonate_scp_throwable(
        &mut self,
        projectile: Projectile,
        _config: &Config,
        _players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        // Implemented in Wave 2 Slice 9e (`author-scp-throwables`).
        projectile.destroy(world, server, now);
    }
}
