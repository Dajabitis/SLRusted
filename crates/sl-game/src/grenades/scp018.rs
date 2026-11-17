//! SCP-018 superball projectile config and bounce state (`Scp018Projectile`).
//!
//! Wave 2 owner: Slice 9e (`author-scp-throwables`).

use sl_physics::Hit;
use sl_proto::Schema;

use crate::geometry::Vec3;
use sl_net::{MirrorServer, world::World};

use super::RawProjectile;

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub(crate) struct Config {
    pub(crate) friendly_fire_time: f64,
    pub(crate) max_velocity: f32,
}

impl Config {
    pub(crate) fn resolve(_raw: &RawProjectile) -> Option<Self> {
        // Implemented in Wave 2 Slice 9e (`author-scp-throwables`).
        None
    }

    pub(crate) fn initial_end(&self, now: f64, fuse: f64) -> f64 {
        now + fuse
    }
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default)]
pub(crate) struct ProjectileState {
    pub(crate) activated_at: Option<f64>,
    pub(crate) last_bounce_pos: Option<Vec3>,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn on_bounce(
    _cfg: &Config,
    _state: &mut ProjectileState,
    _position: &mut Vec3,
    _velocity: &mut Vec3,
    _end: &mut f64,
    _resting: &mut bool,
    _hit: &Hit,
    _sim_time: f64,
) -> bool {
    false
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn on_spawned(
    _cfg: &Config,
    _net_id: u32,
    _component: u8,
    _schema: &Schema,
    _world: &mut World,
    _server: &mut MirrorServer,
    _now: f64,
) {
}
