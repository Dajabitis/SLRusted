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
    if host.check().is_err() || host.depth.load(Ordering::Acquire) != 0 {
        return Err("wrong owner or phase");
    }
    let ctx = host.cost_sink_token;
    {
        let mut bridges = BRIDGES.try_lock().map_err(|_| "registration in progress")?;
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
    let binding = BRIDGES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&host.cost_sink_token);
    if let Some(binding) = binding
        && let Some((_, lease)) = binding.live
        && let Some(registry) = binding.registry.upgrade()
    {
        let _ = registry.retire(&lease);
        // Even when a forced detach was off-owner, dropping the lease prevents
        // a future invocation of that managed generation.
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
    if host.depth.load(Ordering::Acquire) != 0 || host.in_damage_patch.swap(true, Ordering::AcqRel)
    {
        return Err(MedkitPolicyError::Busy);
    }
    let _phase = PureCallback(&host.in_damage_patch);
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

// 1 binds one fresh token; 0 retires that token. Neither operation accepts a
// caller-supplied pointer or acts on a string, player, effect, or inventory.
unsafe extern "C" fn register(ctx: usize, token: u64, schema: u32, operation: i32) -> i32 {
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
        if host.check().is_err() || host.in_damage_patch.load(Ordering::Acquire) {
            return 3;
        }
        let Some(registry) = binding.registry.upgrade() else {
            return 3;
        };
        match operation {
            0 => {
                if binding
                    .live
                    .as_ref()
                    .is_none_or(|(current, _)| *current != token)
                {
                    return 3;
                }
                let (_, lease) = binding.live.take().unwrap();
                // A failed retirement still invalidates the callback: the policy
                // holds only a weak lease.
                if registry.retire(&lease).is_ok() {
                    0
                } else {
                    3
                }
            }
            1 => {
                if host.depth.load(Ordering::Acquire) != 1 || token <= binding.last_token {
                    return 1;
                }
                binding.last_token = token;
                if binding.live.is_some() {
                    return 4;
                }
                let host = binding.host.clone();
                let lease = Arc::new(());
                match registry.register(SCHEMA, Arc::downgrade(&lease), move |a| {
                    invoke(&host, token, a)
                }) {
                    Ok(()) => {
                        binding.live = Some((token, lease));
                        0
                    }
                    Err(MedkitPolicyError::Conflict) => 4,
                    Err(_) => 1,
                }
            }
            _ => 1,
        }
    })
    .unwrap_or(2)
}
