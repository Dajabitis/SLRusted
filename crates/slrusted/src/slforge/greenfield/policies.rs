use super::super::{NativeCallKind, enter_native_call, service_ctx};
use core::ffi::c_void;
use sl_plugin_api::{
    EventBus,
    damage_patch::{DamageArguments, DamagePatch, DamagePatchError, DamagePatches, DamagePrefix},
    medkit_activation::{MedkitDecision, MedkitPolicy, MedkitPolicyError},
    medkit_start_admission::{MedkitStartDecision, MedkitStartPolicy},
};
use slforge_host::callbacks::OwnerCallbacks;
use std::{
    cell::Cell,
    collections::BTreeMap,
    sync::{Arc, Weak},
};

#[repr(C)]
struct MedkitInput {
    incarnation: u64,
    connection: i32,
    serial: u32,
    heal: f32,
    flags: i32,
}

#[repr(C)]
struct DamageInput {
    amount: f32,
    multiplier: f32,
    current: f32,
}

type Invoke = unsafe extern "C" fn(isize, u64, *const c_void, *mut f32) -> i32;
pub(super) type Register =
    unsafe extern "C" fn(*mut (), u64, u32, i32, *const u8, i32, Option<Invoke>) -> i32;

const DAMAGE_PREFIX: u32 = 1;
const DAMAGE_REPLACEMENT: u32 = 2;
const DAMAGE_POSTFIX: u32 = 3;
const MEDKIT_ACTIVATION: u32 = 4;
const MEDKIT_START: u32 = 5;

thread_local! {
    static MEDKIT_START_ACTIVE: Cell<bool> = const { Cell::new(false) };
}

pub(in crate::slforge) fn services_allowed() -> bool {
    MEDKIT_START_ACTIVE.with(|active| !active.get())
}

struct MedkitStartPhase;

impl Drop for MedkitStartPhase {
    fn drop(&mut self) {
        MEDKIT_START_ACTIVE.with(|active| active.set(false));
    }
}

struct Binding {
    kind: u32,
    lifetime: Arc<()>,
}

pub(in crate::slforge) struct PolicyBridge {
    owner: isize,
    callbacks: Arc<OwnerCallbacks>,
    damage: Weak<DamagePatches>,
    activation: Weak<MedkitPolicy>,
    start: Weak<MedkitStartPolicy>,
    bindings: BTreeMap<u64, Binding>,
    last_id: u64,
}

impl PolicyBridge {
    pub(in crate::slforge) fn new(
        owner: isize,
        callbacks: Arc<OwnerCallbacks>,
        bus: &mut EventBus,
    ) -> Self {
        Self {
            owner,
            callbacks,
            damage: Arc::downgrade(bus.damage_patches()),
            activation: Arc::downgrade(bus.medkit_policy()),
            start: bus.medkit_start_policy_for_host(),
            bindings: BTreeMap::new(),
            last_id: 0,
        }
    }

    fn remove(&mut self, id: u64) -> i32 {
        let Some(binding) = self.bindings.get(&id) else {
            return 0;
        };
        let lifetime = &binding.lifetime;
        let removed = match binding.kind {
            MEDKIT_ACTIVATION => self
                .activation
                .upgrade()
                .is_none_or(|p| p.retire(lifetime).is_ok()),
            MEDKIT_START => self
                .start
                .upgrade()
                .is_none_or(|p| p.retire(lifetime).is_ok()),
            _ => self
                .damage
                .upgrade()
                .is_none_or(|p| p.retire(lifetime).is_ok()),
        };
        if !removed {
            return 3;
        }
        self.bindings.remove(&id);
        0
    }

    fn add(&mut self, id: u64, kind: u32, order: i32, name: &str, invoke: Invoke) -> i32 {
        if id <= self.last_id {
            return 1;
        }
        let lifetime = Arc::new(());
        let lease = Arc::downgrade(&lifetime);
        let endpoint = Endpoint {
            owner: self.owner,
            callbacks: Arc::clone(&self.callbacks),
            invoke,
            id,
        };
        let status = match kind {
            DAMAGE_PREFIX | DAMAGE_REPLACEMENT | DAMAGE_POSTFIX => {
                let Some(registry) = self.damage.upgrade() else {
                    return 3;
                };
                let patch = match kind {
                    DAMAGE_PREFIX => DamagePatch::prefix(move |args| endpoint.damage(args, 0.0)),
                    DAMAGE_REPLACEMENT => {
                        DamagePatch::replace(move |args| scalar(endpoint.damage(args, 0.0)?))
                    }
                    _ => DamagePatch::postfix(move |args, current| {
                        scalar(endpoint.damage(args, current)?)
                    }),
                };
                match registry.register(
                    name,
                    sl_plugin_api::damage_patch::SCHEMA,
                    order,
                    lease,
                    patch,
                ) {
                    Ok(()) => 0,
                    Err(DamagePatchError::Conflict) => 4,
                    Err(_) => 1,
                }
            }
            MEDKIT_ACTIVATION => {
                let Some(registry) = self.activation.upgrade() else {
                    return 3;
                };
                policy_status(registry.register(
                    sl_plugin_api::medkit_activation::SCHEMA,
                    lease,
                    move |a| {
                        let input = MedkitInput {
                            incarnation: a.player_incarnation,
                            connection: a.connection_id,
                            serial: a.serial.into(),
                            heal: a.vanilla_instant_heal,
                            flags: i32::from(a.vanilla_cleanses),
                        };
                        endpoint.medkit(
                            &input,
                            MedkitDecision::UseVanilla,
                            MedkitDecision::SuppressVanillaPayload,
                        )
                    },
                ))
            }
            MEDKIT_START => {
                let Some(registry) = self.start.upgrade() else {
                    return 3;
                };
                policy_status(registry.register(
                    sl_plugin_api::medkit_start_admission::SCHEMA,
                    lease,
                    move |a| {
                        let input = MedkitInput {
                            incarnation: a.player_incarnation,
                            connection: a.connection_id,
                            serial: a.serial.into(),
                            heal: 0.0,
                            flags: a.bleeding_intensity.into(),
                        };
                        if MEDKIT_START_ACTIVE.with(|active| active.replace(true)) {
                            return Err(MedkitPolicyError::Busy);
                        }
                        let _phase = MedkitStartPhase;
                        endpoint.medkit(
                            &input,
                            MedkitStartDecision::UseVanilla,
                            MedkitStartDecision::DenyStart,
                        )
                    },
                ))
            }
            _ => 1,
        };
        if status == 0 {
            self.last_id = id;
            self.bindings.insert(id, Binding { kind, lifetime });
        }
        status
    }
}

fn policy_status(result: Result<(), MedkitPolicyError>) -> i32 {
    match result {
        Ok(()) => 0,
        Err(MedkitPolicyError::Conflict) => 4,
        Err(_) => 1,
    }
}

struct Endpoint {
    owner: isize,
    callbacks: Arc<OwnerCallbacks>,
    invoke: Invoke,
    id: u64,
}

impl Endpoint {
    fn damage(
        &self,
        args: DamageArguments,
        current: f32,
    ) -> Result<DamagePrefix, DamagePatchError> {
        let input = DamageInput {
            amount: args.amount,
            multiplier: args.multiplier,
            current,
        };
        let mut output = f32::NAN;
        // SAFETY: the managed registrar binds a matching synchronous endpoint.
        let status = self
            .callbacks
            .with_pure_call(|| unsafe {
                (self.invoke)(self.owner, self.id, (&raw const input).cast(), &mut output)
            })
            .map_err(|_| DamagePatchError::Busy)?;
        match status {
            0 => Ok(DamagePrefix::Continue(output)),
            1 => Ok(DamagePrefix::Skip(output)),
            _ => Err(DamagePatchError::Handler),
        }
    }

    fn medkit<T>(
        &self,
        input: &MedkitInput,
        vanilla: T,
        alternate: T,
    ) -> Result<T, MedkitPolicyError> {
        // SAFETY: the matching endpoint receives only this borrowed input.
        let status = self
            .callbacks
            .with_pure_call(|| unsafe {
                (self.invoke)(
                    self.owner,
                    self.id,
                    std::ptr::from_ref(input).cast(),
                    std::ptr::null_mut(),
                )
            })
            .map_err(|_| MedkitPolicyError::Busy)?;
        match status {
            0 => Ok(vanilla),
            1 => Ok(alternate),
            _ => Err(MedkitPolicyError::Handler),
        }
    }
}

fn scalar(result: DamagePrefix) -> Result<f32, DamagePatchError> {
    match result {
        DamagePrefix::Continue(value) => Ok(value),
        DamagePrefix::Skip(_) => Err(DamagePatchError::Invalid),
    }
}

pub(super) unsafe extern "C" fn register(
    token: *mut (),
    id: u64,
    kind: u32,
    order: i32,
    name: *const u8,
    len: i32,
    invoke: Option<Invoke>,
) -> i32 {
    std::panic::catch_unwind(|| {
        let Some(_guard) = enter_native_call(NativeCallKind::Service) else {
            return 3;
        };
        if !services_allowed() {
            return 3;
        }
        let Some(context) = service_ctx(token) else {
            return 3;
        };
        let Ok(mut context) = context.try_borrow_mut() else {
            return 3;
        };
        let Some(bridge) = &mut context.policies else {
            return 3;
        };
        if id == 0 || bridge.callbacks.check().is_err() {
            return 3;
        }
        if kind == 0 {
            return bridge.remove(id);
        }
        let Some(invoke) = invoke else {
            return 1;
        };
        let name = match len {
            0 => "",
            1..=128 if !name.is_null() => {
                // SAFETY: the managed owner supplies the borrowed UTF-8 registration name.
                let input = unsafe { std::slice::from_raw_parts(name, len as usize) };
                let Ok(input) = std::str::from_utf8(input) else {
                    return 1;
                };
                input
            }
            _ => return 1,
        };
        bridge.add(id, kind, order, name, invoke)
    })
    .unwrap_or(3)
}
