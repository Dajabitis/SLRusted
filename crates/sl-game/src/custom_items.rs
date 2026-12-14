//! Custom item registry: plugin-defined item types rendered with a vanilla
//! appearance type, plus per-instance state keyed by the native item serial.
//!
//! Definitions and instances are separate identities (the documented SLForge
//! model): a definition is a stable `String` id owned by one plugin
//! generation; an instance is the native serial plus a never-reused
//! per-session generation, so a wrapped serial can never alias a stale
//! handle. Instance entries survive drop/pickup/locker/914 transfers because
//! they are keyed by serial, and they are removed by
//! `Inventories::destroy_item_state` — the same funnel that destroys every
//! other per-serial item state (consume, admin remove, strip, disconnect,
//! SCP-914 processing, pickup retirement).
//!
//! Owner generations follow the `PluginEpochs` rule (slots are never reused,
//! generations only increase): re-registering after unregister issues a
//! higher generation, and handles stamped with older generations are
//! rejected even if the same serial and type id come back.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};

/// Process-wide instance generation source. Generations are never reissued
/// within the process, so a handle from a previous `Session` (round restart)
/// can never alias a same-serial instance in the new one.
static NEXT_INSTANCE_GENERATION: AtomicU64 = AtomicU64::new(0);
static NEXT_TYPE_GENERATION: AtomicU64 = AtomicU64::new(0);

fn next_generation(counter: &AtomicU64) -> Option<u64> {
    counter
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
        .ok()
        .map(|n| n + 1)
}

/// Why a type registration was refused.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RegisterError {
    /// Invalid id/owner/appearance shape.
    Invalid,
    /// The type id is taken (by any owner) or the registry is full.
    Conflict,
}

/// Upper bound on simultaneously registered custom item types.
pub const MAX_CUSTOM_ITEM_TYPES: usize = 1024;
/// Upper bound on one instance state payload (mirrors the CASSIE host cap).
pub const MAX_CUSTOM_ITEM_STATE_BYTES: usize = 16384;
/// Upper bound on a type id or owner id, in bytes.
pub const MAX_CUSTOM_ITEM_ID_BYTES: usize = 128;

/// A custom item type id: one short UTF-8 token, no whitespace, control
/// characters or path separators (the same shape as plugin ids).
pub fn is_valid_custom_item_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_CUSTOM_ITEM_ID_BYTES
        && id != "."
        && id != ".."
        && !id
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '/' || c == '\\')
}

/// One registered custom item type. `appearance` is a vanilla `ItemType`
/// value: clients only ever see the native item.
#[derive(Clone, Debug)]
pub struct CustomItemTypeDef {
    pub id: String,
    pub appearance: i32,
    pub owner: String,
    /// Process-wide registration generation, unique even across owner changes.
    pub generation: u64,
}

/// One live custom item instance, keyed by its native serial.
#[derive(Clone, Debug)]
pub struct CustomItemInstance {
    pub type_id: String,
    /// Never-reused process-wide instance generation (the handle generation).
    pub instance_generation: u64,
    /// Definition generation captured at spawn; stale after re-registration.
    pub type_generation: u64,
    /// Plugin-owned opaque state, preserved across transfers.
    pub state: String,
}

#[derive(Default)]
pub struct CustomItems {
    types: BTreeMap<String, CustomItemTypeDef>,
    instances: HashMap<u16, CustomItemInstance>,
}

impl CustomItems {
    pub(crate) fn inherit_types(&mut self, previous: &mut Self) {
        self.types = std::mem::take(&mut previous.types);
        previous.instances.clear();
    }

    pub(crate) fn snapshot(&self, serial: u16) -> Option<Box<sl_plugin_api::ConsumedCustomItem>> {
        let instance = self.instances.get(&serial)?;
        let def = self.types.get(&instance.type_id)?;
        if instance.type_generation != def.generation {
            return None;
        }
        Some(Box::new(sl_plugin_api::ConsumedCustomItem {
            type_id: instance.type_id.clone(),
            type_generation: instance.type_generation,
            generation: instance.instance_generation,
            state: instance.state.clone(),
        }))
    }

    /// Registers a type for `owner`, returning the issued owner generation.
    pub fn register(
        &mut self,
        id: &str,
        appearance: i32,
        owner: &str,
    ) -> Result<u64, RegisterError> {
        if !is_valid_custom_item_id(id) || !is_valid_custom_item_id(owner) || appearance < 0 {
            return Err(RegisterError::Invalid);
        }
        if self.types.contains_key(id) || self.types.len() >= MAX_CUSTOM_ITEM_TYPES {
            return Err(RegisterError::Conflict);
        }
        // A new owner of the same public ID must not receive the old owner's events.
        let generation = next_generation(&NEXT_TYPE_GENERATION).ok_or(RegisterError::Conflict)?;
        self.types.insert(
            id.to_owned(),
            CustomItemTypeDef {
                id: id.to_owned(),
                appearance,
                owner: owner.to_owned(),
                generation,
            },
        );
        Ok(generation)
    }

    /// Removes one type definition (its live instances are destroyed by the
    /// caller through the returned serials).
    pub fn unregister_type(&mut self, id: &str) -> Option<Vec<u16>> {
        self.types.remove(id)?;
        Some(self.take_instances_of(|instance| instance.type_id == id))
    }

    /// Removes every type owned by `owner` and every instance of those
    /// types. Returns the destroyed instance serials (sorted); the caller
    /// removes the corresponding items from inventories/world.
    pub fn unregister_owner(&mut self, owner: &str) -> Vec<u16> {
        let removed: Vec<String> = self
            .types
            .values()
            .filter(|def| def.owner == owner)
            .map(|def| def.id.clone())
            .collect();
        if removed.is_empty() {
            return Vec::new();
        }
        for id in &removed {
            self.types.remove(id);
        }
        self.take_instances_of(|instance| removed.iter().any(|id| id == &instance.type_id))
    }

    fn take_instances_of(&mut self, matches: impl Fn(&CustomItemInstance) -> bool) -> Vec<u16> {
        let mut serials: Vec<u16> = self
            .instances
            .iter()
            .filter(|(_, instance)| matches(instance))
            .map(|(&serial, _)| serial)
            .collect();
        serials.sort_unstable();
        for serial in &serials {
            self.instances.remove(serial);
        }
        serials
    }

    /// Tags a freshly spawned native item (`serial` must be live and not
    /// already a custom instance — the serial-wrap alias guard). Returns the
    /// instance generation stamped into the handle.
    pub fn spawn(&mut self, serial: u16, type_id: &str) -> Option<u64> {
        if serial == 0 || self.instances.contains_key(&serial) {
            return None;
        }
        let def = self.types.get(type_id)?;
        let generation = next_generation(&NEXT_INSTANCE_GENERATION)?;
        self.instances.insert(
            serial,
            CustomItemInstance {
                type_id: type_id.to_owned(),
                instance_generation: generation,
                type_generation: def.generation,
                state: String::new(),
            },
        );
        Some(generation)
    }

    /// Removes the instance entry for a serial whose native item state is
    /// being destroyed. Called from `Inventories::destroy_item_state`.
    pub fn on_item_destroyed(&mut self, serial: u16) {
        self.instances.remove(&serial);
    }

    /// The live instance behind a `(serial, generation)` handle, when the
    /// generation still matches and its type generation is current.
    pub fn lookup(&self, serial: u16, generation: u64) -> Option<&CustomItemInstance> {
        let instance = self.instances.get(&serial)?;
        if instance.instance_generation != generation {
            return None;
        }
        let def = self.types.get(&instance.type_id)?;
        if def.generation != instance.type_generation {
            return None;
        }
        Some(instance)
    }

    /// The custom type id for a serial, without a generation check. This is
    /// an observation aid (for example enriching item events), never an
    /// identity proof for mutation.
    pub fn type_id_of(&self, serial: u16) -> Option<&str> {
        self.instances.get(&serial).map(|i| i.type_id.as_str())
    }

    pub fn type_def(&self, id: &str) -> Option<&CustomItemTypeDef> {
        self.types.get(id)
    }

    pub fn set_state(&mut self, serial: u16, generation: u64, state: &str) -> bool {
        if state.len() > MAX_CUSTOM_ITEM_STATE_BYTES {
            return false;
        }
        let valid = self
            .lookup(serial, generation)
            .is_some_and(|instance| instance.instance_generation == generation);
        if !valid {
            return false;
        }
        // The lookup above borrowed immutably; re-borrow mutably now that the
        // generation is known to match.
        if let Some(instance) = self.instances.get_mut(&serial) {
            instance.state = state.to_owned();
            true
        } else {
            false
        }
    }

    /// Number of live instances (diagnostics/tests).
    pub fn instance_count(&self) -> usize {
        self.instances.len()
    }

    /// Number of registered types (diagnostics/tests).
    pub fn type_count(&self) -> usize {
        self.types.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registration_generations_never_repeat_for_an_owner() {
        let mut store = CustomItems::default();
        let first = store.register("probe:tonic", 21, "probe").unwrap();
        let gen1 = store.spawn(7, "probe:tonic").unwrap();
        assert!(store.lookup(7, gen1).is_some());
        // Duplicate registration conflicts, whoever asks.
        assert_eq!(
            store.register("probe:tonic", 21, "probe"),
            Err(RegisterError::Conflict)
        );
        assert_eq!(
            store.register("probe:tonic", 21, "other"),
            Err(RegisterError::Conflict)
        );
        // Unregister (reload) destroys the instance; re-register bumps.
        assert_eq!(store.unregister_owner("probe"), vec![7]);
        assert!(store.lookup(7, gen1).is_none());
        let second = store.register("probe:tonic", 21, "probe").unwrap();
        assert!(second > first);
        // The pre-reload handle stays rejected after serial reuse, and the
        // new instance generation is process-unique (never reissued).
        let gen2 = store.spawn(7, "probe:tonic").unwrap();
        assert!(gen2 != gen1);
        assert!(store.lookup(7, gen1).is_none());
        assert!(store.lookup(7, gen2).is_some());
        // A fresh store (round restart) cannot resurrect the old handle.
        let restarted = CustomItems::default();
        assert!(restarted.lookup(7, gen2).is_none());
    }

    #[test]
    fn distinct_owners_and_restarts_do_not_alias_consumed_items() {
        let mut store = CustomItems::default();
        let first = store.register("probe:tonic", 21, "alpha").unwrap();
        let item = store.spawn(7, "probe:tonic").unwrap();
        assert!(store.set_state(7, item, "dose:2"));
        let completion = store.snapshot(7).unwrap();
        assert_eq!(store.unregister_owner("alpha"), vec![7]);
        let second = store.register("probe:tonic", 21, "beta").unwrap();
        assert_ne!(first, second);
        let fresh = store.spawn(7, "probe:tonic").unwrap();
        assert_eq!(completion.type_generation, first);
        assert_eq!(completion.state, "dose:2");
        assert_ne!(completion.generation, fresh);
        let mut restarted = CustomItems::default();
        restarted.inherit_types(&mut store);
        assert!(restarted.lookup(7, fresh).is_none());
        assert_eq!(
            restarted.type_def("probe:tonic").unwrap().generation,
            second
        );
        assert!(restarted.spawn(7, "probe:tonic").is_some());
    }

    #[test]
    fn invalid_ids_state_bounds_and_serial_alias_are_refused() {
        let mut store = CustomItems::default();
        assert_eq!(
            store.register("has space", 21, "probe"),
            Err(RegisterError::Invalid)
        );
        assert_eq!(store.register("", 21, "probe"), Err(RegisterError::Invalid));
        assert_eq!(
            store.register("probe:tonic", -1, "probe"),
            Err(RegisterError::Invalid)
        );
        assert_eq!(
            store.register("probe:tonic", 21, "bad owner"),
            Err(RegisterError::Invalid)
        );
        store.register("probe:tonic", 21, "probe").unwrap();
        let generation = store.spawn(9, "probe:tonic").unwrap();
        // A live serial cannot be tagged twice (wrap alias guard).
        assert_eq!(store.spawn(9, "probe:tonic"), None);
        assert_eq!(store.spawn(0, "probe:tonic"), None);
        assert_eq!(store.spawn(10, "probe:missing"), None);
        let oversized = "x".repeat(MAX_CUSTOM_ITEM_STATE_BYTES + 1);
        assert!(!store.set_state(9, generation, &oversized));
        assert!(store.set_state(9, generation, "charged:1"));
        assert_eq!(store.lookup(9, generation).unwrap().state, "charged:1");
        assert!(!store.set_state(9, generation + 1, "stale"));
        store.on_item_destroyed(9);
        assert!(store.lookup(9, generation).is_none());
        assert_eq!(store.type_id_of(9), None);
    }
}
