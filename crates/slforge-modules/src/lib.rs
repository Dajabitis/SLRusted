//! Statically linked Rust modules and explicitly exported services.
#![forbid(unsafe_code)]

pub mod abi;
pub mod export;
pub mod managed_v1;
mod negotiation;
pub mod scene;
pub use negotiation::{ContractFingerprint, ServiceBinding, StampedServiceEvent};

use serde::{Deserialize, Serialize};
use sl_plugin_api::{EventBus, SubscriptionGroup};
use std::any::Any;
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

const MAX_EVENTS: usize = 256;
// Together with MAX_EVENTS and the payload limit, these bound one encoded event drain.
const MAX_EVENT_NAME_BYTES: usize = 1024;
const PARITY_EVEN: i32 = 0;
const PARITY_ODD: i32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Parameter {
    pub name: String,
    pub cs_type: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Method {
    pub name: String,
    pub cs_name: String,
    pub parameters: Vec<Parameter>,
    pub result: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Dto {
    pub name: String,
    pub fields: Vec<Parameter>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EnumValue {
    pub name: String,
    pub value: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EnumType {
    pub name: String,
    pub values: Vec<EnumValue>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub name: String,
    pub cs_name: String,
    pub payload: String,
}

/// Explicit public contract. Internal Rust types are not exported automatically.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Contract {
    pub service_id: String,
    pub version: u32,
    pub namespace: String,
    pub class_name: String,
    pub dtos: Vec<Dto>,
    pub enums: Vec<EnumType>,
    pub methods: Vec<Method>,
    pub events: Vec<Event>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceEvent {
    pub service: String,
    pub version: u32,
    pub name: String,
    pub payload: Vec<u8>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ServiceError {
    pub code: String,
    pub message: String,
}
impl ServiceError {
    pub fn new(code: &str, message: &str) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

/// Methods are registered by service, not in a global operation enum.
pub trait Service: Any {
    fn call(&mut self, method: &str, args: &[u8]) -> Result<Vec<u8>, ServiceError>;
    fn take_events(&mut self) -> Vec<ServiceEvent> {
        Vec::new()
    }
    fn take_dropped_events(&mut self) -> usize {
        0
    }
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

pub trait GameModule {
    fn id(&self) -> &str;
    fn version(&self) -> u32;
    fn dependencies(&self) -> &[(&str, u32)] {
        &[]
    }
    fn register(&self, app: &mut ModuleContext<'_>) -> Result<(), String>;
}

struct Entry {
    owner: String,
    contract: Contract,
    fingerprint: ContractFingerprint,
    generation: Arc<negotiation::ServiceGeneration>,
    service: Box<dyn Service>,
}

struct ModuleEntry {
    version: u32,
    dependencies: Vec<String>,
    group: Option<SubscriptionGroup>,
    #[allow(dead_code)]
    lifetime: Option<Arc<()>>,
}

#[derive(Default)]
pub struct GameApp {
    modules: BTreeMap<String, ModuleEntry>,
    services: BTreeMap<String, Entry>,
    events: VecDeque<StampedServiceEvent>,
    dropped_events: usize,
}

pub struct ModuleContext<'a> {
    owner: &'a str,
    dependencies: &'a [(&'a str, u32)],
    app: &'a mut GameApp,
    bus: Option<&'a mut EventBus>,
    group: Option<SubscriptionGroup>,
    lifetime: Option<Arc<()>>,
}

impl ModuleContext<'_> {
    /// Bind an exported service only from an explicitly declared dependency.
    /// Registration may acquire a capability, never mutate an earlier provider.
    pub fn bind_dependency(&self, contract: &Contract) -> Result<ServiceBinding, ServiceError> {
        let provider = self.app.services.get(&contract.service_id).ok_or_else(|| {
            ServiceError::new("not_found", "dependency service is not registered")
        })?;
        if !self
            .dependencies
            .iter()
            .any(|(id, _)| *id == provider.owner.as_str())
        {
            return Err(ServiceError::new(
                "undeclared_dependency",
                "provider is not a dependency",
            ));
        }
        self.app.bind_service(
            &contract.service_id,
            contract.version,
            contract.fingerprint()?,
        )
    }

    pub fn register_service(
        &mut self,
        contract: Contract,
        service: impl Service + 'static,
    ) -> Result<(), String> {
        if contract.service_id.is_empty()
            || contract.service_id.len() > MAX_EVENT_NAME_BYTES
            || contract.version == 0
            || contract
                .events
                .iter()
                .any(|event| event.name.len() > MAX_EVENT_NAME_BYTES)
        {
            return Err("invalid service identity".into());
        }
        if self.app.services.contains_key(&contract.service_id) {
            return Err("duplicate service ID".into());
        }
        let fingerprint = contract.fingerprint().map_err(|error| error.message)?;
        self.app.services.insert(
            contract.service_id.clone(),
            Entry {
                owner: self.owner.into(),
                contract,
                fingerprint,
                generation: Arc::new(negotiation::ServiceGeneration),
                service: Box::new(service),
            },
        );
        Ok(())
    }

    /// Subscribes to a typed server event, bound to this module's group and lifetime:
    /// `unregister_module_with_bus` removes it. Requires registration through
    /// `GameApp::register_module_with_bus`; the plain `register_module` path has no bus.
    pub fn subscribe<E: Any + Send>(
        &mut self,
        handler: impl FnMut(&mut E) + Send + Sync + 'static,
    ) -> Result<(), String> {
        self.subscribe_with_priority(0, handler)
    }

    pub fn subscribe_with_priority<E: Any + Send>(
        &mut self,
        priority: i32,
        handler: impl FnMut(&mut E) + Send + Sync + 'static,
    ) -> Result<(), String> {
        let (Some(bus), Some(group), Some(lifetime)) =
            (self.bus.as_deref_mut(), self.group, self.lifetime.as_ref())
        else {
            return Err("no event bus bound to this module registration".into());
        };
        bus.subscribe_scoped::<E>(Some(group), priority, Arc::downgrade(lifetime), handler)
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}

impl GameApp {
    /// Registers without an event bus: `ModuleContext::subscribe` calls fail.
    /// Kept for service-only modules and tests.
    pub fn register_module(&mut self, module: &impl GameModule) -> Result<(), String> {
        let mut local_bus = EventBus::default();
        self.register_module_with_bus(module, Some(&mut local_bus))
    }

    /// Registers with the server event bus: module subscriptions are group-scoped
    /// and removed by `unregister_module_with_bus`.
    pub fn register_module_with_bus(
        &mut self,
        module: &(impl GameModule + ?Sized),
        bus: Option<&mut EventBus>,
    ) -> Result<(), String> {
        let id = module.id();
        if id.is_empty() || module.version() == 0 || self.modules.contains_key(id) {
            return Err("invalid or duplicate module".into());
        }
        for (dependency, version) in module.dependencies() {
            if self.modules.get(*dependency).map(|entry| entry.version) != Some(*version) {
                return Err(format!("missing module {dependency} version {version}"));
            }
        }
        let (group, lifetime) = match bus.as_deref() {
            Some(bus_ref) => {
                let group = bus_ref.new_group().map_err(|e| e.to_string())?;
                (Some(group), Some(Arc::new(())))
            }
            None => (None, None),
        };
        let mut context = ModuleContext {
            owner: id,
            dependencies: module.dependencies(),
            app: self,
            bus,
            group,
            lifetime: lifetime.clone(),
        };
        // A failed trusted initializer must not leave a partially registered service or
        // live callback. This is not a sandbox and cannot recover from aborting modules.
        let registered = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            module.register(&mut context)
        }))
        .unwrap_or_else(|_| Err(format!("module {id} panicked during registration")));
        if let Err(error) = registered {
            if let (Some(bus_ref), Some(group)) = (context.bus.as_deref_mut(), group) {
                bus_ref.unsubscribe_group(group);
            }
            self.services.retain(|_, entry| entry.owner != id);
            return Err(error);
        }
        self.modules.insert(
            id.into(),
            ModuleEntry {
                version: module.version(),
                dependencies: module
                    .dependencies()
                    .iter()
                    .map(|(id, _)| (*id).into())
                    .collect(),
                group,
                lifetime,
            },
        );
        Ok(())
    }

    /// Removes the module and every bus subscription it registered.
    pub fn unregister_module_with_bus(&mut self, id: &str, bus: &mut EventBus) -> bool {
        let group = self.modules.get(id).and_then(|entry| entry.group);
        let removed = self.unregister_module(id);
        if removed && let Some(group) = group {
            bus.unsubscribe_group(group);
        }
        removed
    }

    pub fn unregister_module(&mut self, id: &str) -> bool {
        if self
            .modules
            .values()
            .any(|entry| entry.dependencies.iter().any(|dependency| dependency == id))
        {
            return false;
        }
        if self.modules.remove(id).is_none() {
            return false;
        }
        self.services.retain(|_, entry| entry.owner != id);
        self.events
            .retain(|event| self.services.contains_key(&event.event.service));
        true
    }

    pub fn service_mut<T: Service>(&mut self, id: &str) -> Option<&mut T> {
        self.services
            .get_mut(id)?
            .service
            .as_any_mut()
            .downcast_mut()
    }

    pub fn contracts(&self) -> Vec<Contract> {
        self.services
            .values()
            .map(|entry| entry.contract.clone())
            .collect()
    }

    /// Negotiate an exact wire schema against the current native provider.
    pub fn bind_service(
        &self,
        service: &str,
        version: u32,
        fingerprint: ContractFingerprint,
    ) -> Result<ServiceBinding, ServiceError> {
        let entry = self
            .services
            .get(service)
            .ok_or_else(|| ServiceError::new("not_found", "service not found"))?;
        if entry.contract.version != version {
            return Err(ServiceError::new(
                "version_mismatch",
                "service version mismatch",
            ));
        }
        if entry.fingerprint != fingerprint {
            return Err(ServiceError::new(
                "schema_mismatch",
                "service wire schema mismatch",
            ));
        }
        Ok(ServiceBinding {
            service: service.into(),
            generation: Arc::downgrade(&entry.generation),
        })
    }

    /// Check that a previously negotiated binding still names the live provider.
    /// Hosts must do this again before replaying a cached response.
    pub fn check_binding(&self, binding: &ServiceBinding) -> Result<(), ServiceError> {
        let live = self.services.get(&binding.service).is_some_and(|entry| {
            std::ptr::eq(Arc::as_ptr(&entry.generation), binding.generation.as_ptr())
        });
        if !live {
            return Err(ServiceError::new(
                "stale_binding",
                "service binding has retired",
            ));
        }
        Ok(())
    }

    /// Dispatch through a binding, including when a previously queued call is executed.
    pub fn call_bound(
        &mut self,
        binding: &ServiceBinding,
        method: &str,
        args: &[u8],
    ) -> Result<Vec<u8>, ServiceError> {
        self.check_binding(binding)?;
        let entry = self
            .services
            .get_mut(&binding.service)
            .expect("live binding");
        Self::dispatch(entry, method, args)
    }

    /// A buffered event matches only its original, still-live provider generation.
    pub fn event_for<'a>(
        &self,
        binding: &ServiceBinding,
        stamped: &'a StampedServiceEvent,
    ) -> Result<Option<&'a ServiceEvent>, ServiceError> {
        self.check_binding(binding)?;
        Ok((stamped.event.service == binding.service
            && stamped.generation.ptr_eq(&binding.generation))
        .then_some(&stamped.event))
    }

    pub fn call(
        &mut self,
        service: &str,
        version: u32,
        method: &str,
        args: &[u8],
    ) -> Result<Vec<u8>, ServiceError> {
        let entry = self
            .services
            .get_mut(service)
            .ok_or_else(|| ServiceError::new("not_found", "service not found"))?;
        if entry.contract.version != version {
            return Err(ServiceError::new(
                "version_mismatch",
                "service version mismatch",
            ));
        }
        Self::dispatch(entry, method, args)
    }

    fn dispatch(entry: &mut Entry, method: &str, args: &[u8]) -> Result<Vec<u8>, ServiceError> {
        if !entry
            .contract
            .methods
            .iter()
            .any(|item| item.name == method)
        {
            return Err(ServiceError::new("not_found", "method not exported"));
        }
        entry.service.call(method, args)
    }

    /// Legacy ABI-22 drain. Generation-aware hosts should use drain_stamped_events.
    pub fn drain_events(&mut self) -> Vec<ServiceEvent> {
        self.drain_stamped_events()
            .into_iter()
            .map(|stamped| stamped.event)
            .collect()
    }

    /// Collect raw provider events and retain their registration identity. A recipient
    /// should call event_for when it finally consumes a queued event.
    pub fn drain_stamped_events(&mut self) -> Vec<StampedServiceEvent> {
        for (id, entry) in &mut self.services {
            self.dropped_events = self
                .dropped_events
                .saturating_add(entry.service.take_dropped_events());
            for event in entry.service.take_events() {
                let valid = event.service == *id
                    && event.version == entry.contract.version
                    && entry
                        .contract
                        .events
                        .iter()
                        .any(|item| item.name == event.name)
                    && event.payload.len() <= 1024;
                if valid && self.events.len() < MAX_EVENTS {
                    self.events.push_back(StampedServiceEvent {
                        event,
                        generation: Arc::downgrade(&entry.generation),
                    });
                } else {
                    self.dropped_events = self.dropped_events.saturating_add(1);
                }
            }
        }
        self.events.drain(..).collect()
    }

    pub fn take_dropped_events(&mut self) -> usize {
        std::mem::take(&mut self.dropped_events)
    }
}

/// Demonstrates an exported native module without pretending to implement client audio.
pub struct CounterModule;

/// Modules deliberately linked into the server and available to the exporter.
pub fn register_builtin_modules(app: &mut GameApp) -> Result<(), String> {
    app.register_module(&CounterModule)
}

/// Builtins on the server bus, so Rust modules can subscribe like managed plugins.
pub fn register_builtin_modules_with_bus(
    app: &mut GameApp,
    bus: &mut EventBus,
) -> Result<(), String> {
    app.register_module_with_bus(&CounterModule, Some(bus))
}

impl GameModule for CounterModule {
    fn id(&self) -> &str {
        "slforge.example.counter"
    }
    fn version(&self) -> u32 {
        1
    }
    fn register(&self, app: &mut ModuleContext<'_>) -> Result<(), String> {
        app.register_service(counter_contract(), CounterService::default())
    }
}

#[derive(Default)]
pub struct CounterService {
    value: i64,
    events: Vec<ServiceEvent>,
    dropped_events: usize,
    history: Vec<i64>,
}

impl CounterService {
    pub fn value(&self) -> i64 {
        self.value
    }
    pub fn increment(&mut self, amount: i64) -> Result<i64, ServiceError> {
        self.value = self
            .value
            .checked_add(amount)
            .ok_or_else(|| ServiceError::new("overflow", "counter overflow"))?;
        if self.history.len() == 32 {
            self.history.remove(0);
        }
        self.history.push(self.value);
        if self.events.len() == MAX_EVENTS {
            self.dropped_events = self.dropped_events.saturating_add(1);
            return Ok(self.value);
        }
        let mut payload = abi::Writer::default();
        payload.i64(self.value);
        self.events.push(ServiceEvent {
            service: "slforge.example.counter".into(),
            version: 1,
            name: "changed".into(),
            payload: payload.into_bytes(),
        });
        Ok(self.value)
    }
}

impl Service for CounterService {
    fn call(&mut self, method: &str, args: &[u8]) -> Result<Vec<u8>, ServiceError> {
        let mut args = abi::Reader::new(args);
        let mut out = abi::Writer::default();
        match method {
            "get" => {
                args.finish()?;
                out.i64(self.value);
            }
            "history" => {
                args.finish()?;
                let len = u32::try_from(self.history.len())
                    .map_err(|_| ServiceError::new("overflow", "history too large"))?;
                out.u32(len);
                for value in &self.history {
                    out.i64(*value);
                }
            }
            "parity" => {
                args.finish()?;
                out.i32(if self.value % 2 == 0 {
                    PARITY_EVEN
                } else {
                    PARITY_ODD
                });
            }
            "increment" => {
                let amount = args.i64()?;
                args.finish()?;
                out.i64(self.increment(amount)?);
            }
            _ => return Err(ServiceError::new("not_found", "method not found")),
        }
        Ok(out.into_bytes())
    }
    fn take_events(&mut self) -> Vec<ServiceEvent> {
        std::mem::take(&mut self.events)
    }
    fn take_dropped_events(&mut self) -> usize {
        std::mem::take(&mut self.dropped_events)
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

pub fn counter_contract() -> Contract {
    Contract {
        service_id: "slforge.example.counter".into(),
        version: 1,
        namespace: "SLForge.Counter".into(),
        class_name: "CounterService".into(),
        dtos: vec![Dto {
            name: "CounterSnapshot".into(),
            fields: vec![Parameter {
                name: "value".into(),
                cs_type: "long".into(),
            }],
        }],
        enums: vec![EnumType {
            name: "CounterParity".into(),
            values: vec![
                EnumValue {
                    name: "Even".into(),
                    value: PARITY_EVEN,
                },
                EnumValue {
                    name: "Odd".into(),
                    value: PARITY_ODD,
                },
            ],
        }],
        methods: vec![
            Method {
                name: "get".into(),
                cs_name: "GetAsync".into(),
                parameters: vec![],
                result: "CounterSnapshot".into(),
            },
            Method {
                name: "increment".into(),
                cs_name: "IncrementAsync".into(),
                parameters: vec![Parameter {
                    name: "amount".into(),
                    cs_type: "long".into(),
                }],
                result: "CounterSnapshot".into(),
            },
            Method {
                name: "history".into(),
                cs_name: "GetHistoryAsync".into(),
                parameters: vec![],
                result: "IReadOnlyList<CounterSnapshot>".into(),
            },
            Method {
                name: "parity".into(),
                cs_name: "GetParityAsync".into(),
                parameters: vec![],
                result: "CounterParity".into(),
            },
        ],
        events: vec![Event {
            name: "changed".into(),
            cs_name: "Changed".into(),
            payload: "CounterSnapshot".into(),
        }],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_runtime_requires_declared_providers_and_rolls_back_panics() {
        struct Broken;
        impl GameModule for Broken {
            fn id(&self) -> &str {
                "broken"
            }
            fn version(&self) -> u32 {
                1
            }
            fn register(&self, cx: &mut ModuleContext<'_>) -> Result<(), String> {
                let mut contract = counter_contract();
                contract.service_id = self.id().into();
                cx.register_service(contract, CounterService::default())?;
                panic!("fixture: registration interrupted")
            }
        }

        let mut app = GameApp::default();
        app.register_module(&CounterModule).unwrap();
        let context = ModuleContext {
            owner: "not-a-consumer",
            dependencies: &[],
            app: &mut app,
            bus: None,
            group: None,
            lifetime: None,
        };
        let err = context.bind_dependency(&counter_contract()).unwrap_err();
        assert_eq!(err.code, "undeclared_dependency");
        assert!(
            app.register_module(&Broken)
                .unwrap_err()
                .contains("panicked")
        );
        assert!(!app.unregister_module("broken"));
        assert_eq!(app.contracts(), vec![counter_contract()]);
        assert!(app.unregister_module(CounterModule.id()));
    }

    #[test]
    fn counter_event_backlog_is_bounded_and_losses_are_reported() {
        let mut app = GameApp::default();
        app.register_module(&CounterModule).unwrap();
        let counter = app
            .service_mut::<CounterService>("slforge.example.counter")
            .unwrap();
        for _ in 0..(MAX_EVENTS + 3) {
            counter.increment(1).unwrap();
        }
        assert_eq!(app.drain_events().len(), MAX_EVENTS);
        assert_eq!(app.take_dropped_events(), 3);
    }

    #[test]
    fn service_rejects_event_identifiers_that_cannot_fit_a_bounded_drain() {
        let mut app = GameApp::default();
        let mut contract = counter_contract();
        contract.events[0].name = "x".repeat(MAX_EVENT_NAME_BYTES + 1);
        let mut context = ModuleContext {
            owner: "test",
            dependencies: &[],
            app: &mut app,
            bus: None,
            group: None,
            lifetime: None,
        };
        assert!(
            context
                .register_service(contract, CounterService::default())
                .is_err()
        );
    }

    fn encode_i64(value: i64) -> Vec<u8> {
        let mut out = abi::Writer::default();
        out.i64(value);
        out.into_bytes()
    }
    fn decode_i64(bytes: &[u8]) -> i64 {
        let mut r = abi::Reader::new(bytes);
        let value = r.i64().unwrap();
        r.finish().unwrap();
        value
    }

    #[test]
    fn module_registration_service_calls_events_and_removal() {
        let mut app = GameApp::default();
        app.register_module(&CounterModule).unwrap();
        assert!(app.register_module(&CounterModule).is_err());
        assert_eq!(
            decode_i64(
                &app.call("slforge.example.counter", 1, "increment", &encode_i64(3))
                    .unwrap()
            ),
            3
        );
        assert_eq!(
            app.service_mut::<CounterService>("slforge.example.counter")
                .unwrap()
                .value(),
            3
        );
        let events = app.drain_events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].name, "changed");
        assert_eq!(decode_i64(&events[0].payload), 3);
        assert_eq!(
            app.call("slforge.example.counter", 2, "get", &[])
                .unwrap_err()
                .code,
            "version_mismatch"
        );
        assert_eq!(
            app.call("slforge.example.counter", 1, "increment", &[1, 2, 3])
                .unwrap_err()
                .code,
            "invalid_argument"
        );
        assert!(app.unregister_module("slforge.example.counter"));
        assert_eq!(
            app.call("slforge.example.counter", 1, "get", &[])
                .unwrap_err()
                .code,
            "not_found"
        );
    }

    #[test]
    fn direct_native_calls_deliver_events_and_dependencies_block_removal() {
        struct Dependent;
        impl GameModule for Dependent {
            fn id(&self) -> &str {
                "dependent"
            }
            fn version(&self) -> u32 {
                1
            }
            fn dependencies(&self) -> &[(&str, u32)] {
                &[("slforge.example.counter", 1)]
            }
            fn register(&self, _: &mut ModuleContext<'_>) -> Result<(), String> {
                Ok(())
            }
        }
        let mut app = GameApp::default();
        assert!(app.register_module(&Dependent).is_err());
        app.register_module(&CounterModule).unwrap();
        app.register_module(&Dependent).unwrap();
        assert!(!app.unregister_module("slforge.example.counter"));
        app.service_mut::<CounterService>("slforge.example.counter")
            .unwrap()
            .increment(2)
            .unwrap();
        let events = app.drain_events();
        assert_eq!(decode_i64(&events[0].payload), 2);
        assert!(app.unregister_module("dependent"));
        assert!(app.unregister_module("slforge.example.counter"));
    }

    #[test]
    fn failed_registration_removes_services_it_added() {
        struct Failing;
        impl GameModule for Failing {
            fn id(&self) -> &str {
                "failing"
            }
            fn version(&self) -> u32 {
                1
            }
            fn register(&self, app: &mut ModuleContext<'_>) -> Result<(), String> {
                app.register_service(counter_contract(), CounterService::default())?;
                Err("startup failed".into())
            }
        }
        let mut app = GameApp::default();
        assert!(app.register_module(&Failing).is_err());
        assert!(app.contracts().is_empty());
        assert!(app.register_module(&CounterModule).is_ok());
    }

    #[test]
    fn module_bus_subscription_lives_and_dies_with_registration() {
        use std::sync::{Arc, Mutex};
        struct Subscriber(Arc<Mutex<Vec<i32>>>);
        impl GameModule for Subscriber {
            fn id(&self) -> &str {
                "test.subscriber"
            }
            fn version(&self) -> u32 {
                1
            }
            fn register(&self, ctx: &mut ModuleContext<'_>) -> Result<(), String> {
                let seen = Arc::clone(&self.0);
                ctx.subscribe::<sl_plugin_api::ConnectionOpened>(move |event| {
                    seen.lock().unwrap().push(event.connection_id);
                })
            }
        }
        let seen = Arc::new(Mutex::new(Vec::new()));
        let mut app = GameApp::default();
        let mut bus = EventBus::default();
        app.register_module_with_bus(&Subscriber(Arc::clone(&seen)), Some(&mut bus))
            .unwrap();
        assert_eq!(
            bus.dispatch(&mut sl_plugin_api::ConnectionOpened { connection_id: 7 }),
            1
        );
        assert_eq!(*seen.lock().unwrap(), vec![7]);
        assert!(app.unregister_module_with_bus("test.subscriber", &mut bus));
        assert_eq!(
            bus.dispatch(&mut sl_plugin_api::ConnectionOpened { connection_id: 8 }),
            0
        );
        assert_eq!(*seen.lock().unwrap(), vec![7]);
    }
}
