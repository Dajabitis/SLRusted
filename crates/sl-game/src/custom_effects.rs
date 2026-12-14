//! Custom effect registry: plugin-defined, server-only effect types and
//! per-player instances. No client-visible id is invented — instances live
//! only in this store and act through server-side tick behaviour (periodic
//! heal) plus typed plugin events.
//!
//! Definitions follow the custom-items ownership rule: stable `String` id,
//! one owner and process-unique registration generations.
//! Instances are keyed by a process-unique generation and bound to the
//! holder's connection incarnation captured at application, so stale
//! handles (previous round, previous registration, dead instance) are
//! always rejected. The store is indexed by connection so per-tick work
//! touches only players who actually carry custom effects.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};

use sl_net::ConnectionId;

use crate::custom_items::{RegisterError, is_valid_custom_item_id};

/// Process-wide instance generation source (shared rule with custom items:
/// generations are never reissued within the process).
static NEXT_INSTANCE_GENERATION: AtomicU64 = AtomicU64::new(0);
static NEXT_TYPE_GENERATION: AtomicU64 = AtomicU64::new(0);

fn next_generation(counter: &AtomicU64) -> Option<u64> {
    counter
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
        .ok()
        .map(|n| n + 1)
}

/// Reapplication creates a new, independently timed stack. Bound memory per holder.
pub const MAX_CUSTOM_EFFECT_STACKS: usize = 128;

/// Upper bound on simultaneously registered custom effect types.
pub const MAX_CUSTOM_EFFECT_TYPES: usize = 1024;
/// Maximum intensity for applications (handler-adjusted values included).
pub const MAX_CUSTOM_EFFECT_INTENSITY: f32 = 10_000.0;
/// Maximum application duration in seconds.
pub const MAX_CUSTOM_EFFECT_DURATION: f32 = 3600.0;
/// Maximum periodic heal rate in HP/s.
pub const MAX_CUSTOM_EFFECT_HEAL_PER_SEC: f32 = 1000.0;
pub const MIN_TICK_INTERVAL: f32 = 0.05;
pub const MAX_TICK_INTERVAL: f32 = 60.0;

/// One registered custom effect type.
#[derive(Clone, Debug)]
pub struct CustomEffectTypeDef {
    pub id: String,
    pub owner: String,
    /// Unique registration generation; a stale unregister never removes a replacement.
    pub generation: u64,
    /// Periodic callback/heal interval in seconds (validated at registration).
    pub tick_interval: f64,
}

/// One live custom effect instance on one player connection.
#[derive(Clone, Debug)]
pub struct CustomEffectInstance {
    pub conn: ConnectionId,
    /// Connection incarnation captured at application.
    pub incarnation: u64,
    /// Identity snapshot for events (never re-resolved after capture).
    pub net_id: u32,
    pub player_id: i32,
    pub type_id: String,
    /// Registration generation captured at application.
    pub type_generation: u64,
    /// Process-unique instance generation (the handle generation).
    pub instance_generation: u64,
    pub intensity: f32,
    pub heal_per_sec: f32,
    /// Simulation time at which the effect expires.
    pub expires_at: f64,
    /// Simulation time of the next scheduled tick.
    pub next_tick_at: f64,
    /// Healing accrued at previous rates since the last tick.
    pub accrued_heal: f64,
    /// Simulation time of the last accounting boundary (tick or parameter update).
    pub last_tick_at: f64,
    /// Periodic interval captured from the definition at application.
    pub tick_interval: f64,
    /// Plugin-owned opaque state.
    pub state: String,
}

#[derive(Default)]
pub struct CustomEffects {
    pub(crate) types: BTreeMap<String, CustomEffectTypeDef>,
    pub(crate) instances: HashMap<u64, CustomEffectInstance>,
    pub(crate) by_conn: HashMap<ConnectionId, Vec<u64>>,
}

impl CustomEffects {
    pub fn is_empty(&self) -> bool {
        self.instances.is_empty()
    }

    /// Number of live instances (diagnostics/tests).
    pub fn instance_count(&self) -> usize {
        self.instances.len()
    }

    pub fn type_def(&self, id: &str) -> Option<&CustomEffectTypeDef> {
        self.types.get(id)
    }

    /// Registers a type for `owner` with a periodic tick interval.
    pub fn register(
        &mut self,
        id: &str,
        owner: &str,
        tick_interval: f32,
    ) -> Result<u64, RegisterError> {
        if !is_valid_custom_item_id(id)
            || !is_valid_custom_item_id(owner)
            || !tick_interval.is_finite()
            || !(MIN_TICK_INTERVAL..=MAX_TICK_INTERVAL).contains(&tick_interval)
        {
            return Err(RegisterError::Invalid);
        }
        if self.types.contains_key(id) || self.types.len() >= MAX_CUSTOM_EFFECT_TYPES {
            return Err(RegisterError::Conflict);
        }
        let generation = next_generation(&NEXT_TYPE_GENERATION).ok_or(RegisterError::Conflict)?;
        self.types.insert(
            id.to_owned(),
            CustomEffectTypeDef {
                id: id.to_owned(),
                owner: owner.to_owned(),
                generation,
                tick_interval: f64::from(tick_interval),
            },
        );
        Ok(generation)
    }

    fn take_instances(
        &mut self,
        matches: impl Fn(&CustomEffectInstance) -> bool,
    ) -> Vec<CustomEffectInstance> {
        let generations: Vec<u64> = self
            .instances
            .values()
            .filter(|instance| matches(instance))
            .map(|instance| instance.instance_generation)
            .collect();
        let mut removed = Vec::with_capacity(generations.len());
        for generation in generations {
            if let Some(instance) = self.remove(generation) {
                removed.push(instance);
            }
        }
        removed.sort_by_key(|instance| instance.instance_generation);
        removed
    }

    /// Removes one type definition and every instance of it.
    pub fn unregister_type(
        &mut self,
        id: &str,
        generation: u64,
    ) -> Option<Vec<CustomEffectInstance>> {
        if self.types.get(id)?.generation != generation {
            return None;
        }
        self.types.remove(id);
        Some(self.take_instances(|instance| instance.type_id == id))
    }

    /// The plugin host survives a new round. Move its definitions but not player state.
    pub(crate) fn inherit_types(&mut self, previous: &mut Self) -> Vec<CustomEffectInstance> {
        self.types = std::mem::take(&mut previous.types);
        previous.take_instances(|_| true)
    }

    pub(crate) fn has_capacity(&self, conn: ConnectionId) -> bool {
        self.by_conn
            .get(&conn)
            .is_none_or(|list| list.len() < MAX_CUSTOM_EFFECT_STACKS)
    }

    /// Removes every type owned by `owner` and every instance of those types.
    pub fn unregister_owner(&mut self, owner: &str) -> Vec<CustomEffectInstance> {
        let removed_ids: Vec<String> = self
            .types
            .values()
            .filter(|def| def.owner == owner)
            .map(|def| def.id.clone())
            .collect();
        if removed_ids.is_empty() {
            return Vec::new();
        }
        for id in &removed_ids {
            self.types.remove(id);
        }
        self.take_instances(|instance| removed_ids.iter().any(|id| id == &instance.type_id))
    }

    /// Inserts an applied instance. Parameters are validated by the
    /// Session before this call; the type must still be registered.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn insert(
        &mut self,
        conn: ConnectionId,
        incarnation: u64,
        net_id: u32,
        player_id: i32,
        type_id: &str,
        intensity: f32,
        heal_per_sec: f32,
        expires_at: f64,
        state: String,
        now: f64,
    ) -> Option<u64> {
        let def = self.types.get(type_id)?;
        if !self.has_capacity(conn) {
            return None;
        }
        let generation = next_generation(&NEXT_INSTANCE_GENERATION)?;
        let instance = CustomEffectInstance {
            conn,
            incarnation,
            net_id,
            player_id,
            type_id: type_id.to_owned(),
            type_generation: def.generation,
            instance_generation: generation,
            intensity,
            heal_per_sec,
            expires_at,
            next_tick_at: now + def.tick_interval,
            last_tick_at: now,
            accrued_heal: 0.0,
            tick_interval: def.tick_interval,
            state,
        };
        self.instances.insert(generation, instance);
        self.by_conn.entry(conn).or_default().push(generation);
        Some(generation)
    }

    /// Removes one instance by generation, returning it for event dispatch.
    pub fn remove(&mut self, generation: u64) -> Option<CustomEffectInstance> {
        let instance = self.instances.remove(&generation)?;
        if let Some(list) = self.by_conn.get_mut(&instance.conn) {
            list.retain(|g| *g != generation);
            if list.is_empty() {
                let conn = instance.conn;
                self.by_conn.remove(&conn);
            }
        }
        Some(instance)
    }

    /// Removes every instance of one connection (role change / disconnect).
    pub fn clear_conn(&mut self, conn: ConnectionId) -> Vec<CustomEffectInstance> {
        let generations = self.by_conn.get(&conn).cloned().unwrap_or_default();
        let mut removed = Vec::with_capacity(generations.len());
        for generation in generations {
            if let Some(instance) = self.remove(generation) {
                removed.push(instance);
            }
        }
        removed.sort_by_key(|instance| instance.instance_generation);
        removed
    }

    /// The live instance behind a `(conn, incarnation, generation)` handle.
    pub fn lookup(
        &self,
        conn: ConnectionId,
        incarnation: u64,
        generation: u64,
    ) -> Option<&CustomEffectInstance> {
        let instance = self.instances.get(&generation)?;
        if instance.conn != conn || instance.incarnation != incarnation {
            return None;
        }
        let def = self.types.get(&instance.type_id)?;
        if def.generation != instance.type_generation {
            return None;
        }
        Some(instance)
    }

    pub fn set_state(
        &mut self,
        conn: ConnectionId,
        incarnation: u64,
        generation: u64,
        state: &str,
    ) -> bool {
        if state.len() > crate::custom_items::MAX_CUSTOM_ITEM_STATE_BYTES
            || state.contains('\0')
            || self.lookup(conn, incarnation, generation).is_none()
        {
            return false;
        }
        match self.instances.get_mut(&generation) {
            Some(instance) => {
                instance.state = state.to_owned();
                true
            }
            None => false,
        }
    }

    /// Live generations in application order, not a mutable alias of the store.
    pub fn generations_of(&self, conn: ConnectionId, incarnation: u64, type_id: &str) -> Vec<u64> {
        self.by_conn
            .get(&conn)
            .into_iter()
            .flatten()
            .copied()
            .filter(|&g| {
                self.lookup(conn, incarnation, g)
                    .is_some_and(|i| i.type_id == type_id)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registration_and_handle_rules() {
        let mut store = CustomEffects::default();
        assert_eq!(
            store.register("probe:regen", "probe", 0.0),
            Err(RegisterError::Invalid)
        );
        let first = store.register("probe:regen", "probe", 0.5).unwrap();
        assert_eq!(
            store.register("probe:regen", "probe", 0.5),
            Err(RegisterError::Conflict)
        );
        let generation = store
            .insert(
                7,
                42,
                100,
                5,
                "probe:regen",
                1.0,
                10.0,
                100.0,
                "s".into(),
                90.0,
            )
            .unwrap();
        assert!(store.lookup(7, 42, generation).is_some());
        assert!(
            store.lookup(7, 41, generation).is_none(),
            "stale incarnation"
        );
        assert!(
            store.lookup(8, 42, generation).is_none(),
            "wrong connection"
        );
        assert!(store.set_state(7, 42, generation, "charged"));
        assert!(!store.set_state(7, 42, generation + 1, "stale"));
        // Owner unregister (reload) destroys instances; re-register bumps.
        let removed = store.unregister_owner("probe");
        assert_eq!(removed.len(), 1);
        assert!(store.lookup(7, 42, generation).is_none());
        let second = store.register("probe:regen", "probe", 0.5).unwrap();
        assert!(second > first);
        assert!(
            store.unregister_type("probe:regen", first).is_none(),
            "stale registration"
        );
        assert_eq!(store.type_def("probe:regen").unwrap().generation, second);
        let generation2 = store
            .insert(
                7,
                42,
                100,
                5,
                "probe:regen",
                1.0,
                10.0,
                100.0,
                String::new(),
                90.0,
            )
            .unwrap();
        assert!(generation2 != generation);
        assert!(store.lookup(7, 42, generation).is_none());
        assert_eq!(store.clear_conn(7).len(), 1);
        assert!(store.is_empty());
    }
}
