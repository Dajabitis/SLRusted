//! Trusted, linked modules in the one production GameApp, on the owner thread.
//! No shared-library loader, second event bus or managed callback is required.
use super::is_valid_plugin_id;
use sl_plugin_api::EventBus;
use slforge_modules::{
    GameApp, GameModule, ModuleContext, ServiceBinding, ServiceError, abi, counter_contract,
};
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};

/// The Rust module's existing GameModule ID, version and dependency list are its
/// manifest. Sort by ID among ready modules so input/link order is irrelevant.
/// Reject the entire graph before running any initializer.
fn plan<'a>(modules: &[&'a dyn GameModule]) -> Result<Vec<&'a dyn GameModule>, String> {
    let mut pending = BTreeMap::new();
    for &module in modules {
        let id = module.id();
        if !is_valid_plugin_id(id) || module.version() == 0 || pending.insert(id, module).is_some()
        {
            return Err(format!("invalid or duplicate linked module: {id}"));
        }
    }
    for &module in modules {
        let mut seen = BTreeSet::new();
        for &(id, version) in module.dependencies() {
            if !seen.insert(id) {
                return Err(format!("duplicate dependency {id} for {}", module.id()));
            }
            if pending.get(id).map(|p| p.version()) != Some(version) {
                return Err(format!("{} requires {id} version {version}", module.id()));
            }
        }
    }
    let mut order = Vec::with_capacity(pending.len());
    while !pending.is_empty() {
        let Some((&id, &module)) = pending.iter().find(|(_, m)| {
            m.dependencies()
                .iter()
                .all(|(dep, _)| !pending.contains_key(*dep))
        }) else {
            return Err(format!(
                "linked module dependency cycle: {:?}",
                pending.keys()
            ));
        };
        pending.remove(id);
        order.push(module);
    }
    Ok(order)
}

/// A linked consumer, not a second service registry. The status command reads
/// the live Counter provider through a checked per-generation Rust binding.
#[derive(Default)]
struct CounterStatus(OnceCell<ServiceBinding>);

impl GameModule for CounterStatus {
    fn id(&self) -> &str {
        "slforge.example.counter-status"
    }
    fn version(&self) -> u32 {
        1
    }
    fn dependencies(&self) -> &[(&str, u32)] {
        &[("slforge.example.counter", 1)]
    }
    fn register(&self, cx: &mut ModuleContext<'_>) -> Result<(), String> {
        let binding = cx
            .bind_dependency(&counter_contract())
            .map_err(|e| e.message)?;
        self.0
            .set(binding)
            .map_err(|_| "counter-status is already bound".into())
    }
}

impl CounterStatus {
    fn value(&self, app: &mut GameApp) -> Result<i64, ServiceError> {
        let binding = self
            .0
            .get()
            .ok_or_else(|| ServiceError::new("not_bound", "missing counter binding"))?;
        let bytes = app.call_bound(binding, "get", &[])?;
        let mut reader = abi::Reader::new(&bytes);
        let value = reader.i64()?;
        reader.finish()?;
        Ok(value)
    }
}

/// Holds activation order, not GameApp or bus ownership. Real shutdown passes
/// the live bus. On early-return Drop, expiring scoped lifetimes also makes
/// handlers inert; EventBus prunes their storage on dispatch or subscription.
#[derive(Default)]
pub(super) struct Linked {
    order: Vec<String>,
    status: CounterStatus,
}

impl Linked {
    pub(super) fn start(
        app: &mut GameApp,
        bus: &mut EventBus,
        providers: &[&dyn GameModule],
    ) -> Result<Self, String> {
        let mut linked = Self::default();
        let mut modules: Vec<&dyn GameModule> = vec![&linked.status];
        modules.extend_from_slice(providers);
        for module in plan(&modules)? {
            if let Err(error) = app.register_module_with_bus(module, Some(bus)) {
                retire(&mut linked.order, app, Some(bus));
                return Err(format!("linked module {}: {error}", module.id()));
            }
            linked.order.push(module.id().to_owned());
        }
        Ok(linked)
    }

    pub(super) fn report(&self, app: &mut GameApp) -> Result<String, ServiceError> {
        let value = self.status.value(app)?;
        Ok(format!(
            "Rust-only; modules: {}; counter={value}",
            self.order.join(", ")
        ))
    }

    pub(super) fn shutdown(mut self, app: &mut GameApp, bus: Option<&mut EventBus>) {
        retire(&mut self.order, app, bus);
    }
}

fn retire(order: &mut Vec<String>, app: &mut GameApp, mut bus: Option<&mut EventBus>) {
    while let Some(id) = order.pop() {
        let removed = match bus.as_deref_mut() {
            Some(bus) => app.unregister_module_with_bus(&id, bus),
            None => app.unregister_module(&id),
        };
        if !removed {
            crate::log(format!("SLForge: failed to retire linked module {id}"));
        }
    }
}
