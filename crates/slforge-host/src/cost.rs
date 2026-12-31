//! Bounded per-plugin call cost attribution.
//!
//! The managed host measures each plugin handler and reports `(plugin id, operation, elapsed ns)`
//! through an opaque sink token. The token never dereferences a managed pointer, and the registry
//! owns only aggregates, never game objects. This gives the adaptive scheduler an input without
//! moving CLR code onto a worker thread.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

const MAX_NAME: usize = 128;
const MAX_KEYS: usize = 1024;

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct CostStat {
    calls: u64,
    total_ns: u64,
    max_ns: u64,
    rejections: u64,
    recent: Recent,
}

/// What came since [`CostRegistry::take_recent`] was asked last.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct Recent {
    calls: u64,
    total_ns: u64,
    max_ns: u64,
}

#[derive(Default)]
struct CostInner {
    // Two borrowed lookups avoid constructing an owned pair on every callback.
    // The limit counts (plugin, operation) pairs, not top-level map entries.
    entries: BTreeMap<String, BTreeMap<String, CostStat>>,
    keys: usize,
    dropped_records: u64,
    /// Without those that a plugin has reported for others, as its own time holds theirs.
    total_ns: u64,
}

impl CostInner {
    fn update(&mut self, plugin: &str, operation: &str, f: impl FnOnce(&mut CostStat)) -> bool {
        if let Some(stat) = self
            .entries
            .get_mut(plugin)
            .and_then(|ops| ops.get_mut(operation))
        {
            f(stat);
            return true;
        }
        if self.keys >= MAX_KEYS {
            self.dropped_records = self.dropped_records.saturating_add(1);
            return false;
        }
        let mut stat = CostStat::default();
        f(&mut stat);
        self.entries
            .entry(plugin.to_owned())
            .or_default()
            .insert(operation.to_owned(), stat);
        self.keys += 1;
        true
    }
}

/// Aggregated measurements for one plugin/operation pair.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CostSnapshot {
    pub plugin_id: String,
    pub operation: String,
    pub calls: u64,
    pub total_ns: u64,
    pub max_ns: u64,
    pub rejections: u64,
    pub dropped_records: u64,
}

/// A bounded aggregate registry shared with the managed host through an opaque token.
#[derive(Default)]
pub struct CostRegistry {
    inner: Mutex<CostInner>,
}

impl CostRegistry {
    pub fn record(&self, plugin_id: &str, operation: &str, elapsed_ns: u64) -> bool {
        if plugin_id.is_empty()
            || plugin_id.len() > MAX_NAME
            || operation.is_empty()
            || operation.len() > MAX_NAME
        {
            return false;
        }
        let mut inner = lock(&self.inner);
        if !plugin_id.contains('/') {
            inner.total_ns = inner.total_ns.saturating_add(elapsed_ns);
        }
        inner.update(plugin_id, operation, |stat| {
            stat.calls = stat.calls.saturating_add(1);
            stat.total_ns = stat.total_ns.saturating_add(elapsed_ns);
            stat.max_ns = stat.max_ns.max(elapsed_ns);
            let recent = &mut stat.recent;
            recent.calls += 1;
            recent.total_ns = recent.total_ns.saturating_add(elapsed_ns);
            recent.max_ns = recent.max_ns.max(elapsed_ns);
        })
    }

    pub fn record_rejection(&self, plugin_id: &str, operation: &str) {
        if plugin_id.is_empty()
            || plugin_id.len() > MAX_NAME
            || operation.is_empty()
            || operation.len() > MAX_NAME
        {
            return;
        }
        lock(&self.inner).update(plugin_id, operation, |stat| {
            stat.rejections = stat.rejections.saturating_add(1);
        });
    }

    /// Drop every aggregate belonging to one plugin. The integrator calls this after a successful
    /// unload so retired plugin IDs cannot keep reporting old measurements.
    pub fn discard_plugin(&self, plugin_id: &str) -> usize {
        let mut inner = lock(&self.inner);
        let removed = inner.entries.remove(plugin_id).map_or(0, |ops| ops.len());
        inner.keys -= removed;
        removed
    }

    /// What all plugins together have taken so far. Nothing resets it.
    pub fn total_ns(&self) -> u64 {
        lock(&self.inner).total_ns
    }

    /// Plugin, operation, calls, their time and the longest one, of what ran since the last call.
    /// The totals of [`Self::snapshot`] stay as they are.
    pub fn take_recent<T>(&self, mut each: impl FnMut(&str, &str, u64, u64, u64) -> T) -> Vec<T> {
        let mut rows = Vec::new();
        for (plugin, operations) in &mut lock(&self.inner).entries {
            for (operation, stat) in operations {
                let recent = std::mem::take(&mut stat.recent);
                if recent.calls > 0 {
                    let Recent {
                        calls,
                        total_ns,
                        max_ns,
                    } = recent;
                    rows.push(each(plugin, operation, calls, total_ns, max_ns));
                }
            }
        }
        rows
    }

    pub fn snapshot(&self) -> Vec<CostSnapshot> {
        let inner = lock(&self.inner);
        let mut rows = Vec::with_capacity(inner.keys);
        for (plugin_id, ops) in &inner.entries {
            for (operation, stat) in ops {
                rows.push(CostSnapshot {
                    plugin_id: plugin_id.clone(),
                    operation: operation.clone(),
                    calls: stat.calls,
                    total_ns: stat.total_ns,
                    max_ns: stat.max_ns,
                    rejections: stat.rejections,
                    dropped_records: inner.dropped_records,
                });
            }
        }
        rows
    }

    /// Return and clear all measurements, including the dropped-record counter. A drain is a
    /// boundary: a later snapshot reports only losses that happened after this one.
    pub fn take_snapshot(&self) -> Vec<CostSnapshot> {
        let mut inner = lock(&self.inner);
        let total_ns = inner.total_ns;
        let drained = std::mem::take(&mut *inner);
        inner.total_ns = total_ns;
        drop(inner);
        let mut rows = Vec::with_capacity(drained.keys);
        for (plugin_id, ops) in drained.entries {
            for (operation, stat) in ops {
                rows.push(CostSnapshot {
                    plugin_id: plugin_id.clone(),
                    operation,
                    calls: stat.calls,
                    total_ns: stat.total_ns,
                    max_ns: stat.max_ns,
                    rejections: stat.rejections,
                    dropped_records: drained.dropped_records,
                });
            }
        }
        rows
    }
}

static SINKS: Mutex<Option<BTreeMap<usize, Arc<CostRegistry>>>> = Mutex::new(None);
static NEXT_SINK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
const MAX_SINKS: usize = 8;

/// Register a sink without handing a Rust pointer to managed code.
pub fn issue_sink(registry: Arc<CostRegistry>) -> Result<usize, String> {
    let mut sinks = lock(&SINKS);
    let table = sinks.get_or_insert_with(BTreeMap::new);
    if table.len() >= MAX_SINKS {
        return Err("SLForge cost sink table exhausted".into());
    }
    let token = NEXT_SINK
        .try_update(
            std::sync::atomic::Ordering::AcqRel,
            std::sync::atomic::Ordering::Acquire,
            |id| id.checked_add(1),
        )
        .map_err(|_| "SLForge cost sink identifiers exhausted".to_string())?;
    table.insert(token, registry);
    Ok(token)
}

pub fn release_sink(token: usize) {
    let mut sinks = lock(&SINKS);
    if let Some(table) = sinks.as_mut() {
        table.remove(&token);
        if table.is_empty() {
            *sinks = None;
        }
    }
}

/// Native sink installed in the managed host. All bytes are borrowed for this call only.
///
/// # Safety
/// `plugin_ptr` and `operation_ptr` must point to UTF-8 buffers of at least the matching
/// length, immutable and valid for this synchronous call, or be null when the length is 0.
pub unsafe extern "C" fn record_cost(
    token: usize,
    plugin_ptr: *const u8,
    plugin_len: i32,
    operation_ptr: *const u8,
    operation_len: i32,
    elapsed_ns: u64,
) {
    let _ = std::panic::catch_unwind(|| unsafe {
        let Some(registry) = lock(&SINKS)
            .as_ref()
            .and_then(|table| table.get(&token))
            .cloned()
        else {
            return;
        };
        let Some((plugin, operation)) =
            read_name(plugin_ptr, plugin_len).zip(read_name(operation_ptr, operation_len))
        else {
            registry.record_rejection("invalid", "cost_sink");
            return;
        };
        registry.record(plugin, operation, elapsed_ns);
    });
}

/// # Safety
/// For a non-null input and a valid length, the caller guarantees readable
/// immutable bytes throughout 'a. No borrow escapes record_cost; first-use
/// registry inserts copy both keys while the managed buffers are pinned.
unsafe fn read_name<'a>(ptr: *const u8, len: i32) -> Option<&'a str> {
    if !(1..=MAX_NAME as i32).contains(&len) || ptr.is_null() {
        return None;
    }
    // SAFETY: the managed caller supplies a UTF-8 buffer valid for this synchronous call.
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len as usize) };
    std::str::from_utf8(bytes).ok()
}

pub type CostSinkFn = unsafe extern "C" fn(usize, *const u8, i32, *const u8, i32, u64);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aggregates_are_bounded_and_dropped_records_are_visible() {
        let registry = CostRegistry::default();
        assert!(registry.record("fixture", "before_damage", 10));
        assert!(registry.record("fixture", "before_damage", 30));
        let snapshot = registry.snapshot();
        assert_eq!(snapshot.len(), 1);
        assert_eq!(snapshot[0].calls, 2);
        assert_eq!(snapshot[0].total_ns, 40);
        assert_eq!(snapshot[0].max_ns, 30);
        assert!(!registry.record("", "op", 1));
        assert!(!registry.record("plugin", &"x".repeat(MAX_NAME + 1), 1));
        let taken = registry.take_snapshot();
        assert_eq!(taken.len(), 1);
        assert!(registry.snapshot().is_empty());
        registry.record_rejection("fixture", "before_damage");
        assert_eq!(registry.snapshot()[0].rejections, 1);
        assert_eq!(registry.discard_plugin("fixture"), 1);
        assert!(registry.snapshot().is_empty());
    }

    #[test]
    fn recent_calls_are_given_once_and_the_totals_stay() {
        let registry = CostRegistry::default();
        let recent = || {
            registry.take_recent(|plugin, operation, calls, total, max| {
                (format!("{plugin}/{operation}"), calls, total, max)
            })
        };
        registry.record("fixture", "tick", 10);
        registry.record("fixture", "tick", 30);
        registry.record("fixture/inner", "tick", 25);
        registry.record_rejection("other", "tick");
        let expected = [
            ("fixture/tick".to_owned(), 2, 40, 30),
            ("fixture/inner/tick".to_owned(), 1, 25, 25),
        ];
        assert_eq!(recent(), expected);
        assert!(recent().is_empty());
        registry.record("fixture", "tick", 5);
        assert_eq!(recent(), [("fixture/tick".to_owned(), 1, 5, 5)]);
        assert_eq!(registry.snapshot()[0].total_ns, 45);
        assert_eq!(registry.total_ns(), 45);
        registry.take_snapshot();
        assert_eq!(registry.total_ns(), 45);
    }

    #[test]
    fn take_snapshot_clears_dropped_record_accounting() {
        let registry = CostRegistry::default();
        for index in 0..MAX_KEYS {
            assert!(registry.record(&format!("plugin-{index}"), "op", 1));
        }
        assert!(!registry.record(&format!("plugin-{}", MAX_KEYS), "op", 1));
        let first = registry.take_snapshot();
        assert!(first.iter().all(|row| row.dropped_records == 1));
        assert!(registry.snapshot().is_empty());
        assert!(registry.record("fresh", "op", 1));
        let second = registry.take_snapshot();
        assert_eq!(second.len(), 1);
        assert_eq!(
            second[0].dropped_records, 0,
            "loss was reported by the first drain"
        );
        assert!(registry.snapshot().is_empty());
    }

    #[test]
    fn pair_limit_is_global_and_keeps_existing_counts_and_sorted_snapshots() {
        let r = CostRegistry::default();
        for index in 0..MAX_KEYS - 1 {
            assert!(r.record("b", &format!("op-{index:03}"), 4));
        }
        r.record_rejection("a", "foo");
        assert!(!r.record("a", "bar", 7));
        r.record_rejection("c", "extra");
        assert!(r.record("a", "foo", 9));
        r.record_rejection("b", "op-001");
        let s = r.snapshot();
        assert_eq!(s.len(), MAX_KEYS);
        assert!(s.iter().all(|row| row.dropped_records == 2));
        assert_eq!(
            (
                &*s[0].plugin_id,
                &*s[0].operation,
                s[0].calls,
                s[0].rejections
            ),
            ("a", "foo", 1, 1)
        );
        assert_eq!(s[2].rejections, 1);
        assert_eq!(r.discard_plugin("b"), MAX_KEYS - 1);
        assert_eq!(r.discard_plugin("b"), 0);
        assert!(r.record("a", "bar", 1));
        let s = r.snapshot();
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].operation, "bar");
        assert_eq!(r.take_snapshot(), s);
        assert!(r.snapshot().is_empty());
    }

    #[test]
    fn borrowed_sink_keys_are_owned_beyond_the_call() {
        let r = Arc::new(CostRegistry::default());
        let token = issue_sink(r.clone()).unwrap();
        let mut id = *b"owner";
        let mut op = *b"tick";
        for _ in 0..2 {
            // SAFETY: both slices are readable and immutable during the call.
            unsafe { record_cost(token, id.as_ptr(), 5, op.as_ptr(), 4, 17) };
        }
        id.fill(0xff);
        op.fill(0xff);
        // SAFETY: malformed UTF-8 is valid memory and must be rejected.
        unsafe { record_cost(token, id.as_ptr(), 5, op.as_ptr(), 4, 17) };
        release_sink(token);
        let rows = r.take_snapshot();
        assert_eq!(rows.len(), 2);
        assert_eq!((&*rows[0].plugin_id, rows[0].rejections), ("invalid", 1));
        assert_eq!(
            (
                &*rows[1].plugin_id,
                &*rows[1].operation,
                rows[1].calls,
                rows[1].total_ns
            ),
            ("owner", "tick", 2, 34)
        );
    }

    #[test]
    fn sink_token_rejects_invalid_bytes_and_stale_tokens() {
        let registry = Arc::new(CostRegistry::default());
        let token = issue_sink(Arc::clone(&registry)).unwrap();
        let plugin = b"fixture";
        let operation = b"player_added";
        unsafe {
            record_cost(
                token,
                plugin.as_ptr(),
                plugin.len() as i32,
                operation.as_ptr(),
                operation.len() as i32,
                7,
            );
        }
        assert!(
            registry
                .snapshot()
                .iter()
                .any(|sample| sample.plugin_id == "fixture"
                    && sample.operation == "player_added"
                    && sample.calls == 1)
        );
        unsafe {
            record_cost(
                token,
                std::ptr::null(),
                1,
                operation.as_ptr(),
                operation.len() as i32,
                1,
            );
        }
        let snapshot = registry.snapshot();
        assert!(snapshot.iter().any(|sample| sample.plugin_id == "fixture"
            && sample.operation == "player_added"
            && sample.calls == 1
            && sample.rejections == 0));
        assert!(snapshot.iter().any(|sample| sample.plugin_id == "invalid"
            && sample.operation == "cost_sink"
            && sample.calls == 0
            && sample.rejections == 1));
        release_sink(token);
        unsafe {
            record_cost(
                token,
                plugin.as_ptr(),
                plugin.len() as i32,
                operation.as_ptr(),
                operation.len() as i32,
                3,
            );
        }
        assert!(
            registry
                .snapshot()
                .iter()
                .any(|sample| sample.plugin_id == "fixture"
                    && sample.operation == "player_added"
                    && sample.calls == 1)
        );
    }
}
