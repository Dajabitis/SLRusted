//! `Session` integration for custom effects: registration/application APIs,
//! the per-instance tick (heal + ticked events), and lifecycle cleanup on
//! role change / disconnect. All mutations run on the owner thread; tick
//! work touches only connections carrying custom instances.

use sl_net::{ConnectionId, MirrorServer};

use sl_plugin_api::{Cancellable, custom_effect_removed_cause as cause};

use super::Session;
use crate::custom_effects::{
    CustomEffectInstance, MAX_CUSTOM_EFFECT_DURATION, MAX_CUSTOM_EFFECT_HEAL_PER_SEC,
    MAX_CUSTOM_EFFECT_INTENSITY,
};
use crate::custom_items::RegisterError;
use crate::players::Players;

fn valid_params(intensity: f32, duration: f32, heal_per_sec: f32) -> bool {
    (0.0..=MAX_CUSTOM_EFFECT_INTENSITY).contains(&intensity)
        && duration > 0.0
        && duration <= MAX_CUSTOM_EFFECT_DURATION
        && (0.0..=MAX_CUSTOM_EFFECT_HEAL_PER_SEC).contains(&heal_per_sec)
}

fn removed_event(
    instance: &CustomEffectInstance,
    cause: i32,
) -> sl_plugin_api::CustomEffectRemoved {
    sl_plugin_api::CustomEffectRemoved {
        connection_id: instance.conn,
        net_id: instance.net_id,
        player_id: instance.player_id,
        player_incarnation: instance.incarnation,
        type_id: instance.type_id.clone(),
        instance_generation: instance.instance_generation,
        cause,
    }
}

impl Session {
    fn dispatch_effect_removed(
        &self,
        server: &mut MirrorServer,
        removed: &[CustomEffectInstance],
        cause: i32,
    ) {
        if removed.is_empty()
            || !server
                .plugin_events()
                .has_handlers::<sl_plugin_api::CustomEffectRemoved>()
        {
            return;
        }
        for instance in removed {
            server
                .plugin_events()
                .dispatch(&mut removed_event(instance, cause));
        }
    }

    /// Registers a custom effect type for `owner` with a periodic tick
    /// interval in seconds (finite, 0.05..=60). Returns the issued owner
    /// generation.
    pub fn register_custom_effect_type(
        &mut self,
        id: &str,
        owner: &str,
        tick_interval_secs: f32,
    ) -> Result<u64, RegisterError> {
        self.custom_effects.register(id, owner, tick_interval_secs)
    }

    /// Removes every custom effect type of `owner` and all its instances,
    /// dispatching Removed(OwnerUnloaded) per instance.
    pub fn unregister_custom_effect_owner(
        &mut self,
        owner: &str,
        server: &mut MirrorServer,
    ) -> usize {
        let removed = self.custom_effects.unregister_owner(owner);
        let count = removed.len();
        self.dispatch_effect_removed(
            server,
            &removed,
            sl_plugin_api::custom_effect_removed_cause::OWNER_UNLOADED,
        );
        count
    }

    /// Removes one custom effect type and all its instances.
    pub fn unregister_custom_effect_type(
        &mut self,
        id: &str,
        generation: u64,
        server: &mut MirrorServer,
    ) -> Option<usize> {
        let removed = self.custom_effects.unregister_type(id, generation)?;
        self.dispatch_effect_removed(server, &removed, cause::OWNER_UNLOADED);
        Some(removed.len())
    }

    /// The plugin host does not restart with the scene. Drop and notify old
    /// instances on the old bus before publishing the replacement Session.
    pub fn carry_custom_effect_types(&mut self, previous: &mut Self) {
        for instance in self
            .custom_effects
            .inherit_types(&mut previous.custom_effects)
        {
            previous.queue_custom_effect_removed(instance, cause::ROUND_RESTARTED);
        }
    }

    /// Independent stacks in application order; update a chosen generation
    /// to refresh it instead of creating a second stack.
    pub fn custom_effect_generations(
        &self,
        conn: ConnectionId,
        incarnation: u64,
        type_id: &str,
    ) -> Vec<u64> {
        if incarnation == 0 || self.plugin_player_incarnation(conn) != incarnation {
            return Vec::new();
        }
        self.custom_effects
            .generations_of(conn, incarnation, type_id)
    }

    /// Applies a custom effect instance to a living player. Dispatches
    /// `BeforeCustomEffectApplied` first (handlers may cancel or adjust the
    /// parameters, revalidated here); returns the instance generation.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_custom_effect(
        &mut self,
        conn: ConnectionId,
        type_id: &str,
        intensity: f32,
        duration: f32,
        heal_per_sec: f32,
        state: &str,
        players: &Players,
        server: &mut MirrorServer,
    ) -> Option<u64> {
        let simulation_now = self.simulation_now;
        let handle = players.get(conn)?;
        if !self.roles.get(&conn).is_some_and(|r| r.is_alive()) {
            return None;
        }
        self.custom_effects.type_def(type_id)?;
        let incarnation = self.plugin_player_incarnation(conn);
        if incarnation == 0
            || !simulation_now.is_finite()
            || !self.custom_effects.has_capacity(conn)
            || !valid_params(intensity, duration, heal_per_sec)
            || state.len() > crate::custom_items::MAX_CUSTOM_ITEM_STATE_BYTES
            || state.contains('\0')
        {
            return None;
        }
        let (mut intensity, mut duration, mut heal_per_sec) = (intensity, duration, heal_per_sec);
        if server
            .plugin_events()
            .has_handlers::<sl_plugin_api::BeforeCustomEffectApplied>()
        {
            let mut event = sl_plugin_api::BeforeCustomEffectApplied::new(
                conn,
                handle.net_id,
                handle.player_id,
                incarnation,
                type_id.to_owned(),
                intensity,
                duration,
                heal_per_sec,
            );
            server.plugin_events().dispatch(&mut event);
            if event.is_cancelled() {
                return None;
            }
            intensity = event.intensity;
            duration = event.duration;
            heal_per_sec = event.heal_per_sec;
        }
        if !valid_params(intensity, duration, heal_per_sec) {
            return None;
        }
        let generation = self.custom_effects.insert(
            conn,
            incarnation,
            handle.net_id,
            handle.player_id,
            type_id,
            intensity,
            heal_per_sec,
            simulation_now + f64::from(duration),
            state.to_owned(),
            simulation_now,
        )?;
        if server
            .plugin_events()
            .has_handlers::<sl_plugin_api::CustomEffectApplied>()
        {
            server
                .plugin_events()
                .dispatch(&mut sl_plugin_api::CustomEffectApplied {
                    connection_id: conn,
                    net_id: handle.net_id,
                    player_id: handle.player_id,
                    player_incarnation: incarnation,
                    type_id: type_id.to_owned(),
                    instance_generation: generation,
                    intensity,
                    duration,
                });
        }
        Some(generation)
    }

    /// `(type_id, intensity, remaining_secs, heal_per_sec, state)` behind a
    /// handle, when the incarnation and generation are current.
    pub fn custom_effect_info(
        &self,
        conn: ConnectionId,
        incarnation: u64,
        generation: u64,
    ) -> Option<(String, f32, f32, f32, String)> {
        if self.plugin_player_incarnation(conn) != incarnation {
            return None;
        }
        let instance = self.custom_effects.lookup(conn, incarnation, generation)?;
        let remaining = (instance.expires_at - self.simulation_now).max(0.0) as f32;
        Some((
            instance.type_id.clone(),
            instance.intensity,
            remaining,
            instance.heal_per_sec,
            instance.state.clone(),
        ))
    }

    pub fn set_custom_effect_state(
        &mut self,
        conn: ConnectionId,
        incarnation: u64,
        generation: u64,
        state: &str,
    ) -> bool {
        self.plugin_player_incarnation(conn) == incarnation
            && self
                .custom_effects
                .set_state(conn, incarnation, generation, state)
    }

    /// Updates intensity/remaining duration/heal rate of a live instance.
    /// The duration restarts from `simulation_now`.
    #[allow(clippy::too_many_arguments)]
    pub fn update_custom_effect_params(
        &mut self,
        conn: ConnectionId,
        incarnation: u64,
        generation: u64,
        intensity: f32,
        duration: f32,
        heal_per_sec: f32,
    ) -> bool {
        let simulation_now = self.simulation_now;
        if !simulation_now.is_finite()
            || !valid_params(intensity, duration, heal_per_sec)
            || self.plugin_player_incarnation(conn) != incarnation
            || self
                .custom_effects
                .lookup(conn, incarnation, generation)
                .is_none()
        {
            return false;
        }
        let Some(instance) = self.custom_effects.instances.get_mut(&generation) else {
            return false;
        };
        if simulation_now >= instance.expires_at {
            return false;
        }
        // Updating mid-period must not retroactively apply the new rate.
        instance.accrued_heal +=
            (simulation_now - instance.last_tick_at).max(0.0) * f64::from(instance.heal_per_sec);
        instance.last_tick_at = simulation_now;
        instance.intensity = intensity;
        instance.heal_per_sec = heal_per_sec;
        instance.expires_at = simulation_now + f64::from(duration);
        true
    }

    /// Removes one instance manually, dispatching Removed(Manual).
    pub fn remove_custom_effect(
        &mut self,
        conn: ConnectionId,
        incarnation: u64,
        generation: u64,
        server: &mut MirrorServer,
    ) -> bool {
        if self.plugin_player_incarnation(conn) != incarnation
            || self
                .custom_effects
                .lookup(conn, incarnation, generation)
                .is_none()
        {
            return false;
        }
        let Some(removed) = self.custom_effects.remove(generation) else {
            return false;
        };
        self.dispatch_effect_removed(server, &[removed], cause::MANUAL);
        true
    }

    /// Clears every custom instance of a connection (role change, including
    /// death), dispatching Removed(RoleChanged) per instance.
    pub(crate) fn clear_custom_effects_on_role_change(
        &mut self,
        conn: ConnectionId,
        server: &mut MirrorServer,
    ) {
        let removed = self.custom_effects.clear_conn(conn);
        self.dispatch_effect_removed(
            server,
            &removed,
            sl_plugin_api::custom_effect_removed_cause::ROLE_CHANGED,
        );
    }

    /// Clears every custom instance of a disconnecting connection, queueing
    /// Removed(Disconnected) events with the captured identity snapshot for
    /// the next pending drain (no live server/bus access exists here).
    pub(crate) fn clear_custom_effects_on_disconnect(&mut self, conn: ConnectionId) {
        for instance in self.custom_effects.clear_conn(conn) {
            self.queue_custom_effect_removed(instance, cause::DISCONNECTED);
        }
    }

    fn queue_custom_effect_removed(&mut self, instance: CustomEffectInstance, cause: i32) {
        self.pending_world_events.push(
            crate::session::admin::PendingWorldEvent::CustomEffectRemoved {
                connection_id: instance.conn,
                net_id: instance.net_id,
                player_id: instance.player_id,
                player_incarnation: instance.incarnation,
                type_id: instance.type_id,
                instance_generation: instance.instance_generation,
                cause,
            },
        );
    }

    /// One notification per due interval (coalesce overdue ticks), and
    /// exactly the accrued HP up to the deadline, including fractional tails.
    /// No state strings are copied on idle frames.
    pub(crate) fn update_custom_effects(
        &mut self,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
        simulation_now: f64,
    ) {
        if self.custom_effects.is_empty() || !simulation_now.is_finite() {
            return;
        }
        let mut due: Vec<_> = self
            .custom_effects
            .instances
            .values()
            .filter(|i| simulation_now >= i.next_tick_at.min(i.expires_at))
            .map(|i| i.instance_generation)
            .collect();
        due.sort_unstable();
        for generation in due {
            let Some(snapshot) = self.custom_effects.instances.get(&generation) else {
                continue;
            };
            let conn = snapshot.conn;
            let stale = self.plugin_player_incarnation(conn) != snapshot.incarnation
                || players.get(conn).is_none_or(|h| {
                    h.net_id != snapshot.net_id || h.player_id != snapshot.player_id
                });
            if stale || !self.roles.get(&conn).is_some_and(|r| r.is_alive()) {
                if let Some(removed) = self.custom_effects.remove(generation) {
                    self.dispatch_effect_removed(
                        server,
                        &[removed],
                        if stale {
                            cause::DISCONNECTED
                        } else {
                            cause::ROLE_CHANGED
                        },
                    );
                }
                continue;
            }
            let Some(instance) = self.custom_effects.instances.get_mut(&generation) else {
                continue;
            };
            let expired = simulation_now >= instance.expires_at;
            let until = simulation_now.min(instance.expires_at);
            let elapsed = (until - instance.last_tick_at).max(0.0);
            let amount = (std::mem::take(&mut instance.accrued_heal)
                + elapsed * f64::from(instance.heal_per_sec)) as f32;
            instance.last_tick_at = until;
            let tick = until >= instance.next_tick_at;
            if tick {
                // Keep the original cadence without an unbounded catch-up loop.
                let periods =
                    ((until - instance.next_tick_at) / instance.tick_interval).floor() + 1.0;
                instance.next_tick_at += periods * instance.tick_interval;
            }
            let event = (tick
                && server
                    .plugin_events()
                    .has_handlers::<sl_plugin_api::CustomEffectTicked>())
            .then(|| sl_plugin_api::CustomEffectTicked {
                connection_id: conn,
                net_id: instance.net_id,
                player_id: instance.player_id,
                player_incarnation: instance.incarnation,
                type_id: instance.type_id.clone(),
                instance_generation: generation,
                intensity: instance.intensity,
                remaining: (instance.expires_at - until) as f32,
            });
            if amount > 0.0
                && let Some(h) = self.health.get(&conn)
                && h.health > 0.0
                && h.health < h.max_health
            {
                let value = (h.health + amount).min(h.max_health);
                self.set_health(conn, value, players, server, now);
            }
            if let Some(mut event) = event {
                server.plugin_events().dispatch(&mut event);
            }
            if expired && let Some(removed) = self.custom_effects.remove(generation) {
                self.dispatch_effect_removed(server, &[removed], cause::EXPIRED);
            }
        }
    }
}
