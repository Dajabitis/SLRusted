//! Optional, versioned bridge for one application-owned target. The host token is
//! opaque, scoped to this process and never dereferenced. Both registration and
//! gameplay dispatch are synchronous on the simulation thread.

use super::{Arc, AtomicBool, EventBus, Host, Mutex, Ordering, Weak};
use sl_plugin_api::damage_patch::{
    DamageArguments, DamagePatch, DamagePatchError, DamagePatches, DamagePrefix, SCHEMA,
};
use std::collections::BTreeMap;

type Register = unsafe extern "C" fn(usize, u64, u32, i32, i32, *const u8, i32) -> i32;
pub(super) type SetterFn = unsafe extern "C" fn(u32, usize, Register, usize) -> i32;
pub(super) type Setter = unsafe extern "system" fn(u32, usize, Register, usize) -> i32;
pub(super) type InvokeFn = unsafe extern "C" fn(u64, f32, f32, f32, *mut f32) -> i32;
pub(super) type Invoke = unsafe extern "system" fn(u64, f32, f32, f32, *mut f32) -> i32;

// Only touched at attach and lifecycle boundaries, never on a gameplay callback.
struct Binding {
    host: Weak<Host>,
    registry: Weak<DamagePatches>,
    leases: BTreeMap<u64, Arc<()>>,
}
static BRIDGES: Mutex<BTreeMap<usize, Binding>> = Mutex::new(BTreeMap::new());

pub(super) fn attach(host: &Arc<Host>, bus: &mut EventBus) -> Result<(), &'static str> {
    let (Some(setter), Some(_)) = (&host.set_damage_patches, &host.invoke_damage_patch) else {
        return Ok(()); // Legacy host. Patch registration is not advertised.
    };
    let token = host.cost_sink_token;
    if host.check().is_err() || host.callbacks.depth.load(Ordering::Acquire) != 0 {
        return Err("wrong owner or phase");
    }
    {
        let mut bridges = BRIDGES.try_lock().map_err(|_| "registration in progress")?;
        if bridges.contains_key(&token) {
            return Err("damage bridge already attached");
        }
        bridges.insert(
            token,
            Binding {
                host: Arc::downgrade(host),
                registry: Arc::downgrade(bus.damage_patches()),
                leases: BTreeMap::new(),
            },
        );
    }
    // SAFETY: the trusted host checks schema and callback size before retaining
    // this process-lifetime function pointer. Token is revoked at shutdown.
    if unsafe { setter(SCHEMA, std::mem::size_of::<Register>(), register, token) } != 0 {
        detach(host);
        return Err("managed host rejected SetDamagePatchBridgeV1");
    }
    Ok(())
}

pub(super) fn detach(host: &Host) {
    let binding = BRIDGES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&host.cost_sink_token);
    if let Some(binding) = binding
        && let Some(registry) = binding.registry.upgrade()
    {
        for lease in binding.leases.values() {
            let _ = registry.retire(lease);
        }
        // If a forced detach was off-thread, dropping all leases still makes
        // every pending callback inert before the next dispatch.
    }
}

struct InPatch<'a>(&'a AtomicBool);
impl Drop for InPatch<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

fn invoke(
    host: &Weak<Host>,
    token: u64,
    args: DamageArguments,
    current: f32,
) -> Result<DamagePrefix, DamagePatchError> {
    let host = host.upgrade().ok_or(DamagePatchError::Stale)?;
    let callback = host
        .invoke_damage_patch
        .as_ref()
        .ok_or(DamagePatchError::Invalid)?;
    if host.callbacks.depth.load(Ordering::Acquire) != 0 || host.callbacks.in_damage_patch.swap(true, Ordering::AcqRel)
    {
        return Err(DamagePatchError::Busy);
    }
    let _phase = InPatch(&host.callbacks.in_damage_patch);
    let _guard = host.enter_callback().map_err(|_| DamagePatchError::Stale)?;
    let mut value = f32::NAN;
    // SAFETY: only copied scalars and a stack output borrowed for this call.
    let status = unsafe { callback(token, args.amount, args.multiplier, current, &mut value) };
    match status {
        0 => Ok(DamagePrefix::Continue(value)),
        1 => Ok(DamagePrefix::Skip(value)),
        _ => Err(DamagePatchError::Handler),
    }
}

fn scalar(result: DamagePrefix) -> Result<f32, DamagePatchError> {
    match result {
        DamagePrefix::Continue(value) => Ok(value),
        DamagePrefix::Skip(_) => Err(DamagePatchError::Invalid),
    }
}

// SAFETY: the managed host supplies a borrowed UTF-8 id valid for this call only.
// Kind 0 removes an existing generation-scoped token; no text is used on removal.
unsafe extern "C" fn register(
    ctx: usize,
    token: u64,
    schema: u32,
    kind: i32,
    order: i32,
    ptr: *const u8,
    len: i32,
) -> i32 {
    std::panic::catch_unwind(|| {
        if schema != SCHEMA || token == 0 {
            return 1;
        }
        let Ok(mut bridges) = BRIDGES.try_lock() else {
            return 2;
        };
        let Some(binding) = bridges.get_mut(&ctx) else {
            return 3;
        };
        let Some(host) = binding.host.upgrade() else {
            return 3;
        };
        if host.check().is_err() || host.callbacks.in_damage_patch.load(Ordering::Acquire) {
            return 3;
        }
        let Some(registry) = binding.registry.upgrade() else {
            return 3;
        };
        if kind == 0 {
            let Some(lease) = binding.leases.remove(&token) else {
                return 3;
            };
            return if registry.retire(&lease).is_ok() {
                0
            } else {
                3
            };
        }
        if host.callbacks.depth.load(Ordering::Acquire) != 1
            || binding.leases.contains_key(&token)
            || ptr.is_null()
            || !(1..=128).contains(&len)
        {
            return 1;
        }
        // SAFETY: non-null, bounded and borrowed from trusted managed code.
        let bytes = unsafe { std::slice::from_raw_parts(ptr, len as usize) };
        let Ok(id) = std::str::from_utf8(bytes) else {
            return 1;
        };
        let host = binding.host.clone();
        let patch = match kind {
            1 => DamagePatch::prefix(move |args| invoke(&host, token, args, 0.0)),
            2 => DamagePatch::replace(move |args| scalar(invoke(&host, token, args, 0.0)?)),
            3 => DamagePatch::postfix(move |args, current| {
                scalar(invoke(&host, token, args, current)?)
            }),
            _ => return 1,
        };
        let lease = Arc::new(());
        match registry.register(id, schema, order, Arc::downgrade(&lease), patch) {
            Ok(()) => {
                binding.leases.insert(token, lease);
                0
            }
            Err(DamagePatchError::Conflict) => 4,
            Err(_) => 1,
        }
    })
    .unwrap_or(2)
}
