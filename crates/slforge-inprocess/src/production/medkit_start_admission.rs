//! Optional managed adapter for the exclusive Rust stock Medkit start policy.
//! Only the trusted registrar and copied decision inputs cross the ABI.

use super::{Arc, AtomicBool, EventBus, Host, Mutex, Ordering, Weak};
use netcorehost::hostfxr::ManagedFunction;
use sl_plugin_api::medkit_start_admission::{
    MedkitStartAdmission, MedkitStartDecision, MedkitStartPolicy, MedkitStartPolicyError, SCHEMA,
};
use std::collections::BTreeMap;

type Registrar = unsafe extern "C" fn(usize, u64, u32, i32) -> i32;
pub(super) type SetterFn = unsafe extern "C" fn(u32, usize, Registrar, usize) -> i32;
pub(super) type Setter = unsafe extern "system" fn(u32, usize, Registrar, usize) -> i32;
pub(super) type InvokeFn = unsafe extern "C" fn(u64, i32, u64, u32, i32) -> i32;
pub(super) type Invoke = unsafe extern "system" fn(u64, i32, u64, u32, i32) -> i32;

pub(super) struct Exports {
    pub setter: ManagedFunction<Setter>,
    pub invoke: ManagedFunction<Invoke>,
}

// This registry is only touched at load/unload boundaries, never on a policy call.
// The binding token is opaque. It is not a pointer or a mutable gameplay handle.
struct Binding {
    host: Weak<Host>,
    registry: Weak<MedkitStartPolicy>,
    last_token: u64,
    live: Option<(u64, Arc<()>)>,
}
static BRIDGES: Mutex<BTreeMap<usize, Binding>> = Mutex::new(BTreeMap::new());

pub(super) fn attach(host: &Arc<Host>, bus: &mut EventBus) -> Result<(), &'static str> {
    let Some(exports) = &host.medkit_start_bridge else {
        return Ok(()); // Incomplete or absent pair: no native binding is installed.
    };
    if host.check().is_err() || host.callbacks.depth.load(Ordering::Acquire) != 0 {
        return Err("wrong owner or phase");
    }
    let ctx = host.cost_sink_token;
    {
        let mut bridges = BRIDGES.try_lock().map_err(|error| match error {
            std::sync::TryLockError::WouldBlock => "registration in progress",
            std::sync::TryLockError::Poisoned(_) => "registration disabled: table poisoned",
        })?;
        bridges.retain(|_, binding| binding.host.strong_count() != 0);
        if bridges.contains_key(&ctx) {
            return Err("Medkit start admission bridge already attached");
        }
        bridges.insert(
            ctx,
            Binding {
                host: Arc::downgrade(host),
                registry: bus.medkit_start_policy_for_host(),
                last_token: 0,
                live: None,
            },
        );
    }
    // SAFETY: the managed setter validates the version, registrar width and token.
    // The fixed registrar has process lifetime, but this binding has host lifetime.
    if unsafe { (exports.setter)(SCHEMA, std::mem::size_of::<Registrar>(), register, ctx) } != 0 {
        detach(host);
        return Err("managed host rejected SetMedkitStartBridgeV1");
    }
    Ok(())
}

pub(super) fn detach(host: &Host) {
    let (binding, poisoned) = {
        let (mut bridges, poisoned) = retirement_lock(&BRIDGES, || {});
        (bridges.remove(&host.cost_sink_token), poisoned)
    };
    if poisoned {
        eprintln!("SLForge: Medkit start admission table poisoned; detached lease");
    }
    if let Some(binding) = binding
        && let Some((_, lease)) = binding.live
    {
        Revoked {
            registry: binding.registry,
            lease,
        }
        .finish();
    }
}

struct AdmissionPhase<'a> {
    gameplay: &'a AtomicBool,
    services: &'a AtomicBool,
}

impl<'a> AdmissionPhase<'a> {
    fn enter(gameplay: &'a AtomicBool, services: &'a AtomicBool) -> Option<Self> {
        if gameplay.swap(true, Ordering::AcqRel) {
            return None;
        }
        let phase = Self { gameplay, services };
        services.store(true, Ordering::Release);
        Some(phase)
    }
}

impl Drop for AdmissionPhase<'_> {
    fn drop(&mut self) {
        self.services.store(false, Ordering::Release);
        self.gameplay.store(false, Ordering::Release);
    }
}

fn invoke(
    weak_host: &Weak<Host>,
    token: u64,
    a: MedkitStartAdmission,
) -> Result<MedkitStartDecision, MedkitStartPolicyError> {
    let host = weak_host.upgrade().ok_or(MedkitStartPolicyError::Stale)?;
    host.check().map_err(|_| MedkitStartPolicyError::Stale)?;
    let exports = host
        .medkit_start_bridge
        .as_ref()
        .ok_or(MedkitStartPolicyError::Stale)?;
    // Keep the existing live-game denial and also gate service dispatch for
    // this decision alone. Never nest another managed callback in this phase.
    if host.callbacks.depth.load(Ordering::Acquire) != 0 {
        return Err(MedkitStartPolicyError::Busy);
    }
    let _phase = AdmissionPhase::enter(&host.callbacks.in_damage_patch, &host.in_medkit_start)
        .ok_or(MedkitStartPolicyError::Busy)?;
    let _guard = host
        .enter_callback()
        .map_err(|_| MedkitStartPolicyError::Stale)?;
    // SAFETY: the matching optional export receives copied primitives only.
    let status = unsafe {
        (exports.invoke)(
            token,
            a.connection_id,
            a.player_incarnation,
            u32::from(a.serial),
            i32::from(a.bleeding_intensity),
        )
    };
    host.check().map_err(|_| MedkitStartPolicyError::Stale)?;
    match status {
        0 => Ok(MedkitStartDecision::UseVanilla),
        1 => Ok(MedkitStartDecision::DenyStart),
        _ => Err(MedkitStartPolicyError::Handler),
    }
}

// The only waiting operation is lifecycle cleanup. Gameplay evaluation and a new
// registration still use a nonblocking path. Recover poison only to remove a lease.
fn retirement_lock<T>(
    table: &Mutex<T>,
    on_wait: impl FnOnce(),
) -> (std::sync::MutexGuard<'_, T>, bool) {
    use std::sync::TryLockError;
    match table.try_lock() {
        Ok(guard) => (guard, false),
        Err(TryLockError::Poisoned(error)) => (error.into_inner(), true),
        Err(TryLockError::WouldBlock) => {
            on_wait();
            match table.lock() {
                Ok(guard) => (guard, false),
                Err(error) => (error.into_inner(), true),
            }
        }
    }
}

enum Retirement<'a> {
    Owner,
    StartupRollback(&'a Arc<()>),
}

struct Revoked {
    registry: Weak<MedkitStartPolicy>,
    lease: Arc<()>,
}
impl Revoked {
    fn finish(self) {
        if let Some(registry) = self.registry.upgrade() {
            let _ = registry.retire(&self.lease);
        }
        // If retirement is Busy/poisoned or forced off-owner, dropping the
        // lease still invalidates the slot. Neither map nor policy is borrowed.
    }
}

fn extract_retirement(
    table: &Mutex<BTreeMap<usize, Binding>>,
    ctx: usize,
    token: u64,
    proof: Retirement<'_>,
    on_wait: impl FnOnce(),
) -> Result<Revoked, i32> {
    let mut keep_host = None;
    let (revoked, poisoned) = {
        let (mut bindings, poisoned) = retirement_lock(table, on_wait);
        let revoked = (|| {
            let binding = bindings.get_mut(&ctx).ok_or(3)?;
            let (current, lease) = binding.live.as_ref().ok_or(3)?;
            if *current != token {
                return Err(3);
            }
            match proof {
                Retirement::Owner => {
                    // Host::check checks owner/active only; it cannot call managed code.
                    keep_host = binding.host.upgrade();
                    let host = keep_host.as_ref().ok_or(3)?;
                    if host.check().is_err()
                        || host.callbacks.in_damage_patch.load(Ordering::Acquire)
                        || host.callbacks.depth.load(Ordering::Acquire) > 1
                    {
                        return Err(3);
                    }
                }
                Retirement::StartupRollback(reservation) if !Arc::ptr_eq(lease, reservation) => {
                    return Err(3);
                }
                Retirement::StartupRollback(_) => {}
            }
            binding
                .live
                .take()
                .map(|(_, lease)| Revoked {
                    registry: binding.registry.clone(),
                    lease,
                })
                .ok_or(3)
        })();
        (revoked, poisoned)
    };
    // Do not drop a host or run registry teardown while holding the map lock.
    drop(keep_host);
    if poisoned {
        eprintln!(
            "SLForge: Medkit start admission table poisoned; only lease cleanup is permitted"
        );
    }
    revoked
}

struct Reserved {
    host: Arc<Host>,
    registry: Weak<MedkitStartPolicy>,
    lease: Arc<()>,
}

fn reserve(ctx: usize, token: u64) -> Result<Reserved, i32> {
    use std::sync::TryLockError;
    // This Arc outlives the map-guard scope even on an early error or unwind.
    let mut keep_host = None;
    let reservation = {
        let mut bridges = match BRIDGES.try_lock() {
            Ok(guard) => guard,
            Err(TryLockError::WouldBlock) => return Err(2),
            Err(TryLockError::Poisoned(error)) => {
                drop(error);
                eprintln!("SLForge: Medkit start admission registration disabled: table poisoned");
                return Err(2);
            }
        };
        bridges.get_mut(&ctx).ok_or(3).and_then(|binding| {
            keep_host = binding.host.upgrade();
            let host = keep_host.as_ref().ok_or(3)?;
            if host.check().is_err() || host.callbacks.in_damage_patch.load(Ordering::Acquire) {
                return Err(3);
            }
            if host.callbacks.depth.load(Ordering::Acquire) != 1 || token <= binding.last_token {
                return Err(1);
            }
            binding.last_token = token;
            if binding.live.is_some() {
                return Err(4);
            }
            let lease = Arc::new(());
            binding.live = Some((token, lease.clone()));
            Ok((binding.registry.clone(), lease))
        })
    };
    let (registry, lease) = reservation?;
    Ok(Reserved {
        host: keep_host.ok_or(3)?,
        registry,
        lease,
    })
}

fn bind(ctx: usize, token: u64) -> Result<(), i32> {
    let reservation = reserve(ctx, token)?;
    // Registry installation may drop an older plugin's captured values. Never
    // perform it, including an unwinding failure, under the map lock.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let registry = reservation.registry.upgrade().ok_or(3)?;
        let host = Arc::downgrade(&reservation.host);
        registry
            .register(SCHEMA, Arc::downgrade(&reservation.lease), move |a| {
                invoke(&host, token, a)
            })
            .map_err(|error| match error {
                MedkitStartPolicyError::Conflict => 4,
                _ => 1,
            })
    }))
    .unwrap_or(Err(2));
    if result.is_err()
        && let Ok(revoked) = extract_retirement(
            &BRIDGES,
            ctx,
            token,
            Retirement::StartupRollback(&reservation.lease),
            || {},
        )
    {
        revoked.finish();
    }
    result
}

// 1 binds one fresh token; 0 retires that token. Neither operation accepts a
// caller-supplied pointer or acts on a string, player, effect, or inventory.
unsafe extern "C" fn register(ctx: usize, token: u64, schema: u32, operation: i32) -> i32 {
    std::panic::catch_unwind(|| {
        if schema != SCHEMA || token == 0 {
            return 1;
        }
        let result = match operation {
            0 => extract_retirement(&BRIDGES, ctx, token, Retirement::Owner, || {})
                .map(Revoked::finish),
            1 => bind(ctx, token),
            _ => Err(1),
        };
        result.err().unwrap_or(0)
    })
    .unwrap_or(2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::panic::{AssertUnwindSafe, catch_unwind};

    #[test]
    fn start_admission_restores_both_dispatch_guards() {
        let gameplay = AtomicBool::new(false);
        let services = AtomicBool::new(false);
        // Existing gameplay-only phases are not converted into admission.
        gameplay.store(true, Ordering::Release);
        assert!(AdmissionPhase::enter(&gameplay, &services).is_none());
        assert!(!services.load(Ordering::Acquire));
        gameplay.store(false, Ordering::Release);

        let unwind = catch_unwind(AssertUnwindSafe(|| {
            let _phase = AdmissionPhase::enter(&gameplay, &services).unwrap();
            assert!(gameplay.load(Ordering::Acquire));
            assert!(services.load(Ordering::Acquire));
            assert!(AdmissionPhase::enter(&gameplay, &services).is_none());
            panic!("fixture unwind")
        }));
        let error = unwind.expect_err("fixture should unwind");
        assert_eq!(error.downcast_ref::<&str>(), Some(&"fixture unwind"));
        assert!(!gameplay.load(Ordering::Acquire));
        assert!(!services.load(Ordering::Acquire));
        drop(AdmissionPhase::enter(&gameplay, &services).unwrap());
        assert!(!gameplay.load(Ordering::Acquire));
        assert!(!services.load(Ordering::Acquire));
    }
}
