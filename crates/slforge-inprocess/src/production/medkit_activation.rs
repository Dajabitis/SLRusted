//! Optional bridge for the same exclusive stock Medkit policy used by Rust.
//! Only the trusted host registrar and copied activation fields cross the ABI.

use super::{Arc, AtomicBool, EventBus, Host, Mutex, Ordering, Weak};
use sl_plugin_api::medkit_activation::{
    MedkitActivation, MedkitDecision, MedkitPolicy, MedkitPolicyError, SCHEMA,
};
use std::collections::BTreeMap;

type Registrar = unsafe extern "C" fn(usize, u64, u32, i32) -> i32;
pub(super) type SetterFn = unsafe extern "C" fn(u32, usize, Registrar, usize) -> i32;
pub(super) type Setter = unsafe extern "system" fn(u32, usize, Registrar, usize) -> i32;
pub(super) type InvokeFn = unsafe extern "C" fn(u64, i32, u64, u32, f32, i32) -> i32;
pub(super) type Invoke = unsafe extern "system" fn(u64, i32, u64, u32, f32, i32) -> i32;

// This registry is only touched at load/unload boundaries, never on a policy call.
// The binding token is opaque. It is not a pointer or a mutable gameplay handle.
struct Binding {
    host: Weak<Host>,
    registry: Weak<MedkitPolicy>,
    last_token: u64,
    live: Option<(u64, Arc<()>)>,
}
static BRIDGES: Mutex<BTreeMap<usize, Binding>> = Mutex::new(BTreeMap::new());

pub(super) fn attach(host: &Arc<Host>, bus: &mut EventBus) -> Result<(), &'static str> {
    let (Some(setter), Some(_)) = (&host.set_medkit_activation, &host.invoke_medkit_activation)
    else {
        return Ok(()); // Bridge unavailable on older managed hosts.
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
            return Err("Medkit activation bridge already attached");
        }
        bridges.insert(
            ctx,
            Binding {
                host: Arc::downgrade(host),
                registry: Arc::downgrade(bus.medkit_policy()),
                last_token: 0,
                live: None,
            },
        );
    }
    // SAFETY: the managed setter validates the version, registrar width and token.
    // The fixed registrar has process lifetime, but this binding has host lifetime.
    if unsafe { setter(SCHEMA, std::mem::size_of::<Registrar>(), register, ctx) } != 0 {
        detach(host);
        return Err("managed host rejected SetMedkitActivationBridgeV1");
    }
    Ok(())
}

pub(super) fn detach(host: &Host) {
    let (binding, poisoned) = {
        let (mut bridges, poisoned) = retirement_lock(&BRIDGES, || {});
        (bridges.remove(&host.cost_sink_token), poisoned)
    };
    if poisoned {
        eprintln!("SLForge: Medkit activation table poisoned; detached lease");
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

struct PureCallback<'a>(&'a AtomicBool);
impl Drop for PureCallback<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

fn invoke(
    weak_host: &Weak<Host>,
    token: u64,
    a: MedkitActivation,
) -> Result<MedkitDecision, MedkitPolicyError> {
    let host = weak_host.upgrade().ok_or(MedkitPolicyError::Stale)?;
    let callback = host
        .invoke_medkit_activation
        .as_ref()
        .ok_or(MedkitPolicyError::Stale)?;
    // The existing scalar patch phase disables game state across both typed targets.
    // Never enter managed code from an already-active managed callback.
    if host.callbacks.depth.load(Ordering::Acquire) != 0 || host.callbacks.in_damage_patch.swap(true, Ordering::AcqRel)
    {
        return Err(MedkitPolicyError::Busy);
    }
    let _phase = PureCallback(&host.callbacks.in_damage_patch);
    let _guard = host
        .enter_callback()
        .map_err(|_| MedkitPolicyError::Stale)?;
    // SAFETY: the matching optional export receives copied primitives only.
    let status = unsafe {
        callback(
            token,
            a.connection_id,
            a.player_incarnation,
            u32::from(a.serial),
            a.vanilla_instant_heal,
            i32::from(a.vanilla_cleanses),
        )
    };
    match status {
        0 => Ok(MedkitDecision::UseVanilla),
        1 => Ok(MedkitDecision::SuppressVanillaPayload),
        _ => Err(MedkitPolicyError::Handler),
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
    registry: Weak<MedkitPolicy>,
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
        eprintln!("SLForge: Medkit activation table poisoned; only lease cleanup is permitted");
    }
    revoked
}

struct Reserved {
    host: Arc<Host>,
    registry: Weak<MedkitPolicy>,
    lease: Arc<()>,
}

#[expect(
    clippy::needless_late_init,
    reason = "the map lock must drop before the upgraded host, including on early return"
)]
fn reserve(ctx: usize, token: u64) -> Result<Reserved, i32> {
    use std::sync::TryLockError;
    // Keep an upgraded host outside the scope of the map guard, including on errors.
    let host;
    let mut bridges = match BRIDGES.try_lock() {
        Ok(guard) => guard,
        Err(TryLockError::WouldBlock) => return Err(2),
        Err(TryLockError::Poisoned(error)) => {
            drop(error);
            eprintln!("SLForge: Medkit activation registration disabled: table poisoned");
            return Err(2);
        }
    };
    let binding = bridges.get_mut(&ctx).ok_or(3)?;
    host = binding.host.upgrade().ok_or(3)?;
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
    let registry = binding.registry.clone();
    drop(bridges);
    Ok(Reserved {
        host,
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
                MedkitPolicyError::Conflict => 4,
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
    use std::{sync::mpsc::sync_channel, thread, time::Duration};

    #[test]
    fn contended_medkit_retirement_cannot_strand_exclusive_policy() {
        let mut bus = EventBus::default();
        let registry = bus.medkit_policy().clone();
        let lifetime = Arc::new(());
        registry
            .register(SCHEMA, Arc::downgrade(&lifetime), |_| {
                Ok(MedkitDecision::SuppressVanillaPayload)
            })
            .unwrap();
        let table = Mutex::new(BTreeMap::from([(
            1,
            Binding {
                host: Weak::new(),
                registry: Arc::downgrade(&registry),
                last_token: 7,
                live: Some((7, lifetime.clone())),
            },
        )]));
        // A startup rollback must not remove a different reservation, even
        // if its numeric token was correct. No mocked Host is needed here.
        assert!(
            extract_retirement(
                &table,
                1,
                7,
                Retirement::StartupRollback(&Arc::new(())),
                || panic!("not contended")
            )
            .is_err()
        );
        assert_eq!(
            registry.register(SCHEMA, Arc::downgrade(&Arc::new(())), |_| {
                Ok(MedkitDecision::UseVanilla)
            }),
            Err(MedkitPolicyError::Conflict)
        );

        thread::scope(|s| {
            let (held_tx, held_rx) = sync_channel(0);
            let (observed_tx, observed_rx) = sync_channel(0);
            let table_ref = &table;
            let holder = s.spawn(move || {
                let held = table_ref.lock().unwrap();
                held_tx.send(()).unwrap();
                // Timeout is only a fail-safe if a regression hides contention.
                let observed = observed_rx.recv_timeout(Duration::from_secs(5));
                drop(held);
                assert!(observed.is_ok(), "retirement did not handle WouldBlock");
            });
            held_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            let revoked =
                extract_retirement(&table, 1, 7, Retirement::StartupRollback(&lifetime), || {
                    observed_tx.send(()).unwrap()
                })
                .unwrap();
            holder.join().unwrap();
            assert!(
                table.try_lock().expect("map guard not released")[&1]
                    .live
                    .is_none()
            );
            drop(lifetime);
            revoked.finish();
        });

        let new_scope = Arc::new(());
        registry
            .register(SCHEMA, Arc::downgrade(&new_scope), |_| {
                Ok(MedkitDecision::UseVanilla)
            })
            .expect("retired generation still blocks a new policy");
        assert_eq!(registry.retire(&new_scope), Ok(true));
        assert!(bus.active_medkit_policy().is_none());
    }
}
