//! `Session` integration for `Scp1853` and `Poisoned` (activation from `ItemType::SCP1853`,
//! `Scp207` <-> `Scp1853` `Poisoned` conflict, danger stack evaluation, `Poisoned` tick curve +
//! `TargetRpcReceivePulse`, and RemoteAdmin `danger` query).
//!
//! Wave 2 owner: Slice 9d (`author-scp1853`).

use sl_net::{ConnectionId, MirrorServer, world::World};

use super::Session;
use crate::damage::DamageHandler;
use crate::effects::Effect;
use crate::players::Players;

impl Session {
    pub(crate) fn on_scp1853_used(
        &mut self,
        conn: ConnectionId,
        now: f64,
        players: &Players,
        world: &mut World,
    ) {
        // Enable Scp1853 at intensity >= 1; full danger-stack & Scp207 conflict logic in Slice 9d.
        let next = self
            .effects
            .intensity(conn, Effect::Scp1853)
            .saturating_add(1)
            .max(1);
        self.effects
            .set_state(conn, Effect::Scp1853, next, 0.0, now, players, world);
    }

    pub(crate) fn on_scp1853_cola_conflict(
        &mut self,
        _conn: ConnectionId,
        _now: f64,
        _players: &Players,
        _world: &mut World,
    ) {
        // Implemented in Wave 2 Slice 9d (`author-scp1853`).
    }

    pub(crate) fn on_scp1853_damaged(
        &mut self,
        _victim: ConnectionId,
        _attacker: Option<ConnectionId>,
        _handler: &DamageHandler,
        _health_dealt: f32,
        _now: f64,
    ) {
        // Implemented in Wave 2 Slice 9d (`author-scp1853`).
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn on_poisoned_tick(
        &mut self,
        _conn: ConnectionId,
        _tick_count: u32,
        _players: &Players,
        _world: &mut World,
        _server: &mut MirrorServer,
        _now: f64,
    ) {
        // Implemented in Wave 2 Slice 9d (`author-scp1853`).
    }

    pub(crate) fn update_scp1853(
        &mut self,
        _players: &Players,
        _world: &mut World,
        _now: f64,
        _dt: f32,
    ) {
        // Implemented in Wave 2 Slice 9d (`author-scp1853`).
    }

    /// RemoteAdmin `danger` command report (`None` when `Scp1853` is not active on `target`).
    pub fn danger_info(
        &self,
        target: ConnectionId,
        display_name: &str,
        _now: f64,
    ) -> Option<String> {
        let intensity = self.effects.intensity(target, Effect::Scp1853);
        if intensity == 0 {
            return None;
        }
        Some(format!(
            "{display_name} has <color=#65dbeb>0</color> danger stacks. <color=#80eb65>x1</color> stat boost."
        ))
    }
}
