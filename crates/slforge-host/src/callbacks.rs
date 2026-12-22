//! Owner-thread custody for native-to-managed callbacks.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::ThreadId,
};

const MAX_CALL_DEPTH: u8 = 8;

/// Decrements the managed-callback depth even when managed code throws or Rust returns early.
#[doc(hidden)]
pub struct CallbackGuard<'a>(pub &'a std::sync::atomic::AtomicU8);
impl Drop for CallbackGuard<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Release);
    }
}

/// Owner-thread admission is independent of the managed entry points a runtime selects.
pub struct OwnerCallbacks {
    owner: ThreadId,
    #[doc(hidden)]
    pub active: AtomicBool,
    #[doc(hidden)]
    pub depth: std::sync::atomic::AtomicU8,
    // Damage and Medkit policy callbacks may not access live game state.
    #[doc(hidden)]
    pub in_damage_patch: AtomicBool,
}

impl OwnerCallbacks {
    #[doc(hidden)]
    pub fn on_current_thread() -> Self {
        Self {
            owner: std::thread::current().id(),
            active: AtomicBool::new(true),
            depth: std::sync::atomic::AtomicU8::new(0),
            in_damage_patch: AtomicBool::new(false),
        }
    }

    pub fn check(&self) -> Result<(), String> {
        if !self.active.load(Ordering::Acquire) {
            return Err("managed host stopped".into());
        }
        if self.owner != std::thread::current().id() {
            return Err("managed host called from the wrong thread".into());
        }
        Ok(())
    }

    pub fn ensure_idle(&self) -> Result<(), String> {
        if self.owner != std::thread::current().id() {
            return Err("managed host called from the wrong thread".into());
        }
        if self.depth.load(Ordering::Acquire) != 0 {
            return Err("managed shutdown called during a callback".into());
        }
        Ok(())
    }

    #[doc(hidden)]
    pub fn enter(&self) -> Result<CallbackGuard<'_>, String> {
        self.check()?;
        self.depth
            .try_update(Ordering::AcqRel, Ordering::Acquire, |depth| {
                (depth < MAX_CALL_DEPTH).then_some(depth + 1)
            })
            .map_err(|_| "SLForge nested callback limit exceeded".to_string())?;
        Ok(CallbackGuard(&self.depth))
    }

    pub fn game_state_allowed(&self) -> bool {
        self.owner == std::thread::current().id()
            && self.active.load(Ordering::Acquire)
            && !self.in_damage_patch.load(Ordering::Acquire)
            && self.depth.load(Ordering::Acquire) == 1
    }

    pub fn with_call<T>(&self, call: impl FnOnce() -> T) -> Result<T, String> {
        let _guard = self.enter()?;
        Ok(call())
    }

    pub fn with_pure_call<T>(&self, call: impl FnOnce() -> T) -> Result<T, String> {
        self.ensure_idle()?;
        self.check()?;
        if self.in_damage_patch.swap(true, Ordering::AcqRel) {
            return Err("managed policy is already running".into());
        }
        struct PurePhase<'a>(&'a AtomicBool);
        impl Drop for PurePhase<'_> {
            fn drop(&mut self) {
                self.0.store(false, Ordering::Release);
            }
        }
        let _phase = PurePhase(&self.in_damage_patch);
        self.with_call(call)
    }
}

/// Only the creator may retire this admission. A borrowed view from a named Host cannot
/// deactivate it and skip its real managed Stop. The owner itself never leaves its thread.
pub struct OwnedCallbacks {
    callbacks: Arc<OwnerCallbacks>,
    thread: std::marker::PhantomData<std::rc::Rc<()>>,
}

impl OwnedCallbacks {
    pub fn on_current_thread() -> Self {
        Self {
            callbacks: Arc::new(OwnerCallbacks::on_current_thread()),
            thread: std::marker::PhantomData,
        }
    }

    pub fn view(&self) -> &Arc<OwnerCallbacks> {
        &self.callbacks
    }

    pub fn retire_if_idle(&self) -> Result<(), String> {
        self.callbacks.ensure_idle()?;
        self.callbacks.active.store(false, Ordering::Release);
        Ok(())
    }
}
