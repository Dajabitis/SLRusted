//! Synchronous permission for a stock Medkit to start; not an activation patch.
use crate::EventBus;
pub use crate::medkit_activation::MedkitPolicyError as MedkitStartPolicyError;
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, ThreadId},
};

pub const MEDKIT_START_ADMISSION: &str = "Medicine.MedkitStartAdmission";
pub const SCHEMA: u32 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MedkitStartAdmission {
    pub connection_id: i32,
    pub player_incarnation: u64,
    pub serial: u16,
    /// Copied native effect intensity; 0 means disabled. The plugin decides
    /// what to do with it; the server does not define a threshold here.
    pub bleeding_intensity: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MedkitStartDecision {
    /// Continue the existing native behavior; never force an invalid start.
    UseVanilla,
    /// Decline this valid stock Medkit request without creating a use.
    DenyStart,
}

type Decide = dyn Fn(MedkitStartAdmission) -> Result<MedkitStartDecision, MedkitStartPolicyError>
    + Send
    + Sync;

struct Binding {
    lease: Weak<()>,
    decide: Arc<Decide>,
}

struct Evaluation<'a>(&'a AtomicBool);

impl Drop for Evaluation<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// One exclusive policy on this EventBus, owned by a live plugin generation.
pub struct MedkitStartPolicy {
    owner: ThreadId,
    binding: Mutex<Option<Binding>>,
    active: AtomicBool,
    evaluating: AtomicBool,
}

impl EventBus {
    pub fn medkit_start_policy(&mut self) -> &MedkitStartPolicy {
        self.shared_medkit_start_policy()
    }

    /// The optional managed host must not keep an EventBus alive after detach.
    #[doc(hidden)]
    pub fn medkit_start_policy_for_host(&mut self) -> Weak<MedkitStartPolicy> {
        Arc::downgrade(self.shared_medkit_start_policy())
    }

    fn shared_medkit_start_policy(&mut self) -> &Arc<MedkitStartPolicy> {
        self.medkit_start_policy.get_or_insert_with(|| {
            Arc::new(MedkitStartPolicy {
                owner: thread::current().id(),
                binding: Mutex::new(None),
                active: AtomicBool::new(false),
                evaluating: AtomicBool::new(false),
            })
        })
    }

    /// The empty/retired path does not acquire a lock or call a plugin.
    pub fn active_medkit_start_policy(&self) -> Option<&MedkitStartPolicy> {
        self.medkit_start_policy
            .as_deref()
            .filter(|policy| policy.active.load(Ordering::Acquire))
    }
}

impl MedkitStartPolicy {
    pub fn register(
        &self,
        schema: u32,
        lease: Weak<()>,
        decide: impl Fn(MedkitStartAdmission) -> Result<MedkitStartDecision, MedkitStartPolicyError>
        + Send
        + Sync
        + 'static,
    ) -> Result<(), MedkitStartPolicyError> {
        use MedkitStartPolicyError as Error;
        if self.owner != thread::current().id() {
            return Err(Error::WrongThread);
        }
        if schema != SCHEMA {
            return Err(Error::InvalidSchema);
        }
        if self.evaluating.load(Ordering::Acquire) {
            return Err(Error::Busy);
        }
        let Some(_live) = lease.upgrade() else {
            return Err(Error::Stale);
        };
        let mut slot = self.binding.try_lock().map_err(|_| Error::Busy)?;
        if slot
            .as_ref()
            .is_some_and(|row| row.lease.strong_count() != 0)
        {
            return Err(Error::Conflict);
        }
        let stale = slot.replace(Binding {
            lease,
            decide: Arc::new(decide),
        });
        self.active.store(true, Ordering::Release);
        drop(slot);
        drop(stale);
        Ok(())
    }

    pub fn retire(&self, lease: &Arc<()>) -> Result<bool, MedkitStartPolicyError> {
        use MedkitStartPolicyError as Error;
        if self.owner != thread::current().id() {
            return Err(Error::WrongThread);
        }
        if self.evaluating.load(Ordering::Acquire) {
            return Err(Error::Busy);
        }
        let mut slot = self.binding.try_lock().map_err(|_| Error::Busy)?;
        if slot
            .as_ref()
            .is_none_or(|row| !row.lease.ptr_eq(&Arc::downgrade(lease)))
        {
            return Ok(false);
        }
        let retired = slot.take();
        self.active.store(false, Ordering::Release);
        drop(slot);
        drop(retired);
        Ok(true)
    }

    /// This decision has no live game access. A nested, stale, invalid or
    /// failed evaluation leaves admission to the existing native rules.
    pub fn evaluate(&self, request: MedkitStartAdmission) -> MedkitStartDecision {
        use MedkitStartDecision::UseVanilla;
        if self.owner != thread::current().id()
            || request.connection_id < 0
            || request.player_incarnation == 0
            || request.serial == 0
            || self.evaluating.load(Ordering::Acquire)
        {
            return UseVanilla;
        }
        let Ok(mut slot) = self.binding.try_lock() else {
            return UseVanilla;
        };
        let Some(row) = slot.as_ref() else {
            return UseVanilla;
        };
        let Some(live) = row.lease.upgrade() else {
            let stale = slot.take();
            self.active.store(false, Ordering::Release);
            drop(slot);
            drop(stale);
            return UseVanilla;
        };
        let decide = Arc::clone(&row.decide);
        self.evaluating.store(true, Ordering::Release);
        let _evaluation = Evaluation(&self.evaluating);
        drop(slot);
        // Keep only this decision and lease while foreign code runs. Owner
        // affinity plus the evaluation flag decline reentry without a lock.
        let result = catch_unwind(AssertUnwindSafe(|| decide(request)))
            .ok()
            .and_then(Result::ok)
            .unwrap_or(UseVanilla);
        if Arc::strong_count(&live) > 1 {
            result
        } else {
            UseVanilla
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use MedkitStartDecision::{DenyStart, UseVanilla};
    use MedkitStartPolicyError as Error;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn start_decision_releases_lock_and_declines_reentry() {
        let request = MedkitStartAdmission {
            connection_id: 1,
            player_incarnation: 101,
            serial: 201,
            bleeding_intensity: 51,
        };
        let mut bus = EventBus::default();
        let host_handle = bus.medkit_start_policy_for_host();
        let registry = host_handle.upgrade().unwrap();
        let lease = Arc::new(());
        let weak = Arc::downgrade(&lease);
        let decision_lease = weak.clone();
        let fail = Arc::new(AtomicBool::new(false));
        let decision_fail = fail.clone();
        registry
            .register(SCHEMA, weak, move |request| {
                let registry = host_handle.upgrade().unwrap();
                let lease = decision_lease.upgrade().unwrap();
                assert!(registry.binding.try_lock().is_ok());
                assert_eq!(registry.evaluate(request), UseVanilla);
                assert_eq!(registry.retire(&lease), Err(Error::Busy));
                assert_eq!(
                    registry.register(SCHEMA, Arc::downgrade(&lease), |_| Ok(UseVanilla)),
                    Err(Error::Busy)
                );
                assert!(
                    !decision_fail.load(Ordering::Acquire),
                    "fixture admission unwind"
                );
                Ok(DenyStart)
            })
            .unwrap();
        assert_eq!(registry.evaluate(request), DenyStart);
        fail.store(true, Ordering::Release);
        assert_eq!(registry.evaluate(request), UseVanilla);
        fail.store(false, Ordering::Release);
        assert_eq!(registry.evaluate(request), DenyStart);
        assert_eq!(registry.retire(&lease), Ok(true));
        assert!(bus.active_medkit_start_policy().is_none());

        // Losing the authoritative owner while a copied decision still
        // holds a temporary lease must not publish that decision.
        let owner = Arc::new(Mutex::new(Some(Arc::new(()))));
        let weak = Arc::downgrade(owner.lock().unwrap().as_ref().unwrap());
        registry
            .register(SCHEMA, weak, move |_| {
                let _retired = owner.lock().unwrap().take();
                Ok(DenyStart)
            })
            .unwrap();
        assert_eq!(registry.evaluate(request), UseVanilla);
        assert_eq!(registry.evaluate(request), UseVanilla);
        assert!(bus.active_medkit_start_policy().is_none());
    }

    #[test]
    fn stock_medkit_start_uses_one_exact_lease_and_falls_back_to_native() {
        let request = MedkitStartAdmission {
            connection_id: 1,
            player_incarnation: 101,
            serial: 201,
            bleeding_intensity: 51,
        };
        let mut bus = EventBus::default();
        assert!(bus.active_medkit_start_policy().is_none());
        let registry = bus.medkit_start_policy();
        let lease = Arc::new(());
        let other = Arc::new(());
        let weak = Arc::downgrade(&other);
        assert_eq!(
            registry.register(SCHEMA + 1, weak.clone(), |_| Ok(DenyStart)),
            Err(Error::InvalidSchema)
        );
        let calls = Arc::new(AtomicUsize::new(0));
        let record = calls.clone();
        registry
            .register(SCHEMA, Arc::downgrade(&lease), move |_| {
                record.fetch_add(1, Ordering::Relaxed);
                Ok(DenyStart)
            })
            .unwrap();
        assert_eq!(
            registry.register(SCHEMA, weak.clone(), |_| Ok(UseVanilla)),
            Err(Error::Conflict)
        );
        assert_eq!(registry.retire(&other), Ok(false));
        assert_eq!(registry.evaluate(request), DenyStart);
        assert_eq!(
            registry.evaluate(MedkitStartAdmission {
                player_incarnation: 0,
                ..request
            }),
            UseVanilla
        );
        {
            let _busy = registry.binding.lock().unwrap();
            assert_eq!(registry.evaluate(request), UseVanilla);
        }
        thread::scope(|threads| {
            threads
                .spawn(|| {
                    assert_eq!(registry.evaluate(request), UseVanilla);
                    assert_eq!(registry.retire(&lease), Err(Error::WrongThread));
                })
                .join()
                .unwrap();
        });
        assert_eq!(calls.load(Ordering::Relaxed), 1);

        drop(lease);
        assert_eq!(registry.evaluate(request), UseVanilla);
        assert_eq!(calls.load(Ordering::Relaxed), 1);

        registry
            .register(SCHEMA, weak.clone(), |_| Err(Error::Handler))
            .unwrap();
        assert_eq!(registry.evaluate(request), UseVanilla);
        assert_eq!(registry.retire(&other), Ok(true));
        registry
            .register(SCHEMA, weak, |_| panic!("fixture policy panic"))
            .unwrap();
        assert_eq!(registry.evaluate(request), UseVanilla);
        assert_eq!(registry.retire(&other), Ok(true));
        assert!(bus.active_medkit_start_policy().is_none());
    }
}
