//! SCP-2176 Ghostlight projectile config and shatter state (`Scp2176Projectile`).
//!
//! Wave 2 owner: Slice 9e (`author-scp-throwables`).

use sl_net::{MirrorServer, world::World};
use sl_physics::Hit;
use sl_proto::Schema;

use crate::geometry::Vec3;

use super::RawProjectile;

pub const RPC_MAKE_SOUND: &str =
    "System.Void InventorySystem.Items.ThrowableProjectiles.Scp2176Projectile::RpcMakeSound()";

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub(crate) struct Config {
    pub(crate) lockdown_duration: f32,
}

impl Config {
    pub(crate) fn resolve(_raw: &RawProjectile) -> Option<Self> {
        // Implemented in Wave 2 Slice 9e (`author-scp-throwables`).
        None
    }

    pub(crate) fn initial_end(&self, _now: f64, _fuse: f64) -> f64 {
        f64::INFINITY
    }
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default)]
pub(crate) struct ProjectileState {
    pub(crate) activated: bool,
    pub(crate) played_drop_sound: bool,
    pub(crate) shatter_now: bool,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn on_bounce(
    _cfg: &Config,
    _state: &mut ProjectileState,
    _fuse: f64,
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
pub(crate) fn sync_after_step(
    _cfg: &Config,
    _state: &mut ProjectileState,
    _net_id: u32,
    _component: u8,
    _template: &sl_proto::ObjectTemplate,
    _schema: &Schema,
    _world: &mut World,
    _server: &mut MirrorServer,
    _now: f64,
) {
}
