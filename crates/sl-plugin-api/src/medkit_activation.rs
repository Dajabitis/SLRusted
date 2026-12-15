//! Owner-thread policy for one application-owned stock Medkit activation.
//! It can suppress the vanilla effect payload, not the use or its completion.

use crate::EventBus;
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, ThreadId},
};

pub const MEDKIT_ACTIVATION: &str = "Medicine.MedkitActivation";
pub const SCHEMA: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MedkitActivation {
    pub connection_id: i32,
    pub player_incarnation: u64,
    pub serial: u16,
    pub vanilla_instant_heal: f32,
    pub vanilla_cleanses: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MedkitDecision {
    UseVanilla,
    /// Suppress only the stock Medkit heal and cleanse, not consumption.
    SuppressVanillaPayload,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MedkitPolicyError {
    InvalidSchema,
    Conflict,
    Stale,
    WrongThread,
    Busy,
    Handler,
}

type Policy = dyn Fn(MedkitActivation) -> Result<MedkitDecision, MedkitPolicyError> + Send + Sync;

struct Registration {
    lifetime: Weak<()>,
    decide: Box<Policy>,
}

/// An exclusive, nonblocking policy scoped to a single live plugin generation.
pub struct MedkitPolicy {
    owner: ThreadId,
    registration: Mutex<Option<Registration>>,
    active: AtomicBool,
}

impl EventBus {
    /// Acquire on the simulation thread. There is no policy storage on a vanilla bus.
    pub fn medkit_policy(&mut self) -> &Arc<MedkitPolicy> {
        self.medkit_policy.get_or_insert_with(|| {
            Arc::new(MedkitPolicy {
                owner: thread::current().id(),
                registration: Mutex::new(None),
                active: AtomicBool::new(false),
            })
        })
    }

    /// The empty fast path does not lock or call an adapter.
    pub fn active_medkit_policy(&self) -> Option<&MedkitPolicy> {
        self.medkit_policy
            .as_deref()
            .filter(|policy| policy.active.load(Ordering::Acquire))
    }
}

impl MedkitPolicy {
    pub fn register(
        &self,
        schema: u32,
        lifetime: Weak<()>,
        decide: impl Fn(MedkitActivation) -> Result<MedkitDecision, MedkitPolicyError>
        + Send
        + Sync
        + 'static,
    ) -> Result<(), MedkitPolicyError> {
        if self.owner != thread::current().id() {
            return Err(MedkitPolicyError::WrongThread);
        }
        if schema != SCHEMA {
            return Err(MedkitPolicyError::InvalidSchema);
        }
        if lifetime.strong_count() == 0 {
            return Err(MedkitPolicyError::Stale);
        }
        let mut slot = self
            .registration
            .try_lock()
            .map_err(|_| MedkitPolicyError::Busy)?;
        if slot
            .as_ref()
            .is_some_and(|row| row.lifetime.strong_count() != 0)
        {
            return Err(MedkitPolicyError::Conflict);
        }
        let stale = slot.replace(Registration {
            lifetime,
            decide: Box::new(decide),
        });
        self.active.store(true, Ordering::Release);
        drop(slot);
        // Drop user-owned captures outside the registry lock.
        drop(stale);
        Ok(())
    }

    /// Revoke this exact generation. A different live registration is not affected.
    pub fn retire(&self, lifetime: &Arc<()>) -> Result<bool, MedkitPolicyError> {
        if self.owner != thread::current().id() {
            return Err(MedkitPolicyError::WrongThread);
        }
        let mut slot = self
            .registration
            .try_lock()
            .map_err(|_| MedkitPolicyError::Busy)?;
        let owner = Arc::downgrade(lifetime);
        if slot.as_ref().is_none_or(|row| !row.lifetime.ptr_eq(&owner)) {
            return Ok(false);
        }
        let retired = slot.take();
        self.active.store(false, Ordering::Release);
        drop(slot);
        drop(retired);
        Ok(true)
    }

    /// Evaluate only a valid copy of the authoritative activation. On a
    /// rejected, stale, or recursive call always run the original payload.
    pub fn evaluate(&self, activation: MedkitActivation) -> MedkitDecision {
        use MedkitDecision::UseVanilla;
        if self.owner != thread::current().id()
            || activation.player_incarnation == 0
            || activation.serial == 0
            || !activation.vanilla_instant_heal.is_finite()
            || activation.vanilla_instant_heal < 0.0
        {
            return UseVanilla;
        }
        let Ok(mut slot) = self.registration.try_lock() else {
            return UseVanilla;
        };
        let Some(row) = slot.as_ref() else {
            return UseVanilla;
        };
        let Some(_live) = row.lifetime.upgrade() else {
            let stale = slot.take();
            self.active.store(false, Ordering::Release);
            drop(slot);
            drop(stale);
            return UseVanilla;
        };
        catch_unwind(AssertUnwindSafe(|| (row.decide)(activation)))
            .ok()
            .and_then(Result::ok)
            .unwrap_or(UseVanilla)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use MedkitDecision::{SuppressVanillaPayload, UseVanilla};
    use MedkitPolicyError::{Busy, Conflict, Handler, InvalidSchema, Stale, WrongThread};

    fn hit() -> MedkitActivation {
        MedkitActivation {
            connection_id: 1,
            player_incarnation: 101,
            serial: 201,
            vanilla_instant_heal: 65.,
            vanilla_cleanses: true,
        }
    }

    #[test]
    fn exact_generation_and_exclusive_registration() {
        let mut bus = EventBus::default();
        assert!(bus.active_medkit_policy().is_none());
        let next = Arc::new(());
        let old = Arc::new(());
        let w = Arc::downgrade(&old);
        let policy = bus.medkit_policy().clone();
        let suppress = |_| Ok(SuppressVanillaPayload);
        assert_eq!(policy.register(0, w.clone(), suppress), Err(InvalidSchema));
        assert!(bus.active_medkit_policy().is_none());
        policy.register(SCHEMA, w.clone(), suppress).unwrap();
        assert_eq!(
            policy.register(SCHEMA, Arc::downgrade(&next), |_| Ok(UseVanilla)),
            Err(Conflict)
        );
        assert_eq!(policy.retire(&next), Ok(false));
        assert_eq!(policy.evaluate(hit()), SuppressVanillaPayload);
        drop(old);
        assert_eq!(policy.register(SCHEMA, w, suppress), Err(Stale));
        assert_eq!(policy.evaluate(hit()), UseVanilla);
        assert!(bus.active_medkit_policy().is_none());
        policy
            .register(SCHEMA, Arc::downgrade(&next), suppress)
            .unwrap();
        assert_eq!(policy.evaluate(hit()), SuppressVanillaPayload);
        assert_eq!(policy.retire(&next), Ok(true));
        assert!(bus.active_medkit_policy().is_none());
    }

    #[test]
    fn wrong_thread_recursive_failure_and_invalid_input_fall_through() {
        let mut bus = EventBus::default();
        let owner = Arc::new(());
        let owner_weak = Arc::downgrade(&owner);
        let registry = bus.medkit_policy().clone();
        let within_callback = Arc::downgrade(&registry);
        let within_lease = owner_weak.clone();
        registry
            .register(SCHEMA, owner_weak, move |a| {
                let same = within_callback.upgrade().unwrap();
                assert_eq!(same.evaluate(a), UseVanilla);
                assert_eq!(
                    same.register(SCHEMA, within_lease.clone(), |_| Ok(SuppressVanillaPayload)),
                    Err(Busy)
                );
                match a.serial {
                    201 => Ok(SuppressVanillaPayload),
                    202 => Err(Handler),
                    203 => panic!("fixture handler panic"),
                    _ => panic!("unexpected fixture serial"),
                }
            })
            .unwrap();
        for serial in [0, 202, 203] {
            assert_eq!(
                registry.evaluate(MedkitActivation { serial, ..hit() }),
                UseVanilla
            );
        }
        for hp in [f32::NAN, f32::INFINITY, -1.] {
            assert_eq!(
                registry.evaluate(MedkitActivation {
                    vanilla_instant_heal: hp,
                    ..hit()
                }),
                UseVanilla
            );
        }
        thread::scope(|s| {
            s.spawn(|| {
                assert_eq!(registry.evaluate(hit()), UseVanilla);
                assert_eq!(registry.retire(&owner), Err(WrongThread));
            })
            .join()
            .unwrap()
        });
        assert_eq!(registry.evaluate(hit()), SuppressVanillaPayload);
    }
}
