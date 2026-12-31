//! What the plugins of a tick took, and whose time it was.

use std::collections::BTreeMap;

/// How the LabAPI bridge names the plugins it runs, before their own name.
pub(super) const LABAPI_PREFIX: &str = "LabAPI/";
/// The LabAPI bridge itself. What is measured for it holds the time of the plugins it runs.
pub(super) const LABAPI_BRIDGE: &str = "slforge.labapi";
/// How SLForge names the plugins whose methods it tells, before their id. What is measured for the
/// plugin itself, by event, holds the time of its methods.
pub(super) const METHODS_PREFIX: &str = "SLForge/";
/// What a plugin took besides its methods, such as making the event that they get.
pub(super) const BESIDES_METHODS: &str = "other";

/// What a plugin did since it was asked last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cost {
    pub plugin: String,
    /// Such as an event or a coroutine.
    pub operation: String,
    pub calls: u64,
    pub total_ns: u64,
    pub max_ns: u64,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Usage {
    pub(super) calls: u64,
    pub(super) total_ns: u64,
    pub(super) max_ns: u64,
}

impl Usage {
    pub(super) fn add(&mut self, other: Self) {
        self.calls += other.calls;
        self.total_ns += other.total_ns;
        self.max_ns = self.max_ns.max(other.max_ns);
    }
}

/// By plugin, then by operation.
pub(super) type Usages = BTreeMap<String, BTreeMap<String, Usage>>;

pub(super) fn add_usage(usages: &mut Usages, plugin: &str, operation: &str, usage: Usage) {
    // Looked up first, as the names are nearly always there already.
    if let Some(known) = usages.get_mut(plugin).and_then(|of| of.get_mut(operation)) {
        known.add(usage);
        return;
    }
    let of = usages.entry(plugin.to_owned()).or_default();
    of.entry(operation.to_owned()).or_default().add(usage);
}

/// What runs a plugin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Host {
    LabApi,
    SlForge,
}

/// Time a plugin took, with what it did, the longest first.
#[derive(Debug, PartialEq)]
pub(super) struct PluginRow {
    pub(super) name: String,
    pub(super) host: Host,
    pub(super) usage_ns: u64,
    /// The longest call and what it was.
    pub(super) longest: (u64, String),
    pub(super) operations: Vec<(String, u64, u64, u64)>,
}

/// Every nanosecond is there once afterwards: what the bridge did is without the LabAPI plugins that
/// it runs, and what a plugin did for an event is without its methods, which are its own then.
pub(super) fn take_apart(costs: &mut [Cost]) {
    let labapi = costs
        .iter()
        .filter(|cost| cost.plugin.starts_with(LABAPI_PREFIX))
        .map(|cost| cost.total_ns)
        .sum();
    take_out(costs, LABAPI_BRIDGE, labapi);
    let mut methods: BTreeMap<String, u64> = BTreeMap::new();
    for cost in costs.iter() {
        if let Some(plugin) = cost.plugin.strip_prefix(METHODS_PREFIX) {
            *methods.entry(plugin.to_owned()).or_default() += cost.total_ns;
        }
    }
    for (plugin, ns) in methods {
        take_out(costs, &plugin, ns);
        for cost in costs.iter_mut() {
            if cost.plugin == plugin {
                BESIDES_METHODS.clone_into(&mut cost.operation);
            } else if cost.plugin.strip_prefix(METHODS_PREFIX) == Some(&plugin) {
                cost.plugin.clone_from(&plugin);
            }
        }
    }
}

pub(super) fn take_out(costs: &mut [Cost], plugin: &str, mut ns: u64) {
    for cost in costs.iter_mut().filter(|cost| cost.plugin == plugin) {
        let inner = ns.min(cost.total_ns);
        ns -= inner;
        cost.total_ns -= inner;
        cost.max_ns = cost.max_ns.min(cost.total_ns);
    }
}

/// The plugins, the one that took longest first.
pub(super) fn rows(usages: &Usages) -> Vec<PluginRow> {
    let mut rows: Vec<PluginRow> = usages
        .iter()
        .map(|(plugin, operations)| {
            let total: u64 = operations.values().map(|usage| usage.total_ns).sum();
            let mut named: Vec<_> = operations
                .iter()
                .map(|(name, usage)| {
                    (
                        doing(name).to_owned(),
                        usage.calls,
                        usage.total_ns,
                        usage.max_ns,
                    )
                })
                .collect();
            named.sort_by_key(|operation| std::cmp::Reverse(operation.2));
            let longest = named
                .iter()
                .max_by_key(|operation| operation.3)
                .map(|operation| (operation.3, operation.0.clone()))
                .unwrap_or_default();
            PluginRow {
                name: shown(plugin),
                host: host(plugin),
                usage_ns: total,
                longest,
                operations: named,
            }
        })
        .collect();
    rows.sort_by_key(|row| std::cmp::Reverse(row.usage_ns));
    rows
}

/// SLForge runs what a plugin does by the clock as the work of its owner.
pub(super) fn doing(operation: &str) -> &str {
    match operation {
        "owner_work" => "timers",
        operation => operation,
    }
}

pub(super) fn host(plugin: &str) -> Host {
    if plugin == LABAPI_BRIDGE || plugin.starts_with(LABAPI_PREFIX) {
        Host::LabApi
    } else {
        Host::SlForge
    }
}

pub(super) fn shown(plugin: &str) -> String {
    if plugin == LABAPI_BRIDGE {
        return "LabAPI bridge".to_owned();
    }
    plugin
        .strip_prefix(LABAPI_PREFIX)
        .unwrap_or(plugin)
        .to_owned()
}
