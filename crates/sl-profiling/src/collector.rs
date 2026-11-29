//! Per-thread record buffers. Hot paths never take a global lock.

#[cfg(feature = "profiling")]
use std::sync::{Arc, Mutex};

/// One completed span. CPU fields are `None` if the platform has no CPU clock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpanRecord {
    pub name: String,
    pub category: String,
    pub thread: String,
    pub wall_ns: u64,
    pub inclusive_cpu_ns: Option<u64>,
    pub exclusive_cpu_ns: Option<u64>,
    pub wait_ns: Option<u64>,
    pub deadline_ns: Option<u64>,
    pub deadline_missed: bool,
}

#[cfg(feature = "profiling")]
pub(crate) struct ThreadCollector {
    pub(crate) thread: String,
    pub(crate) records: Mutex<Vec<SpanRecord>>,
}

#[cfg(feature = "profiling")]
static REGISTRY: Mutex<Vec<Arc<ThreadCollector>>> = Mutex::new(Vec::new());

#[cfg(all(test, feature = "profiling"))]
pub(crate) static TEST_COLLECTION_LOCK: Mutex<()> = Mutex::new(());

#[cfg(feature = "profiling")]
thread_local! {
    static LOCAL: Arc<ThreadCollector> = {
        let collector = Arc::new(ThreadCollector {
            thread: format!("{:?}", std::thread::current().id()),
            records: Mutex::new(Vec::new()),
        });
        if let Ok(mut registry) = REGISTRY.lock() {
            registry.push(Arc::clone(&collector));
        }
        collector
    };
}

#[cfg(feature = "profiling")]
pub(crate) fn local_collector() -> Arc<ThreadCollector> {
    LOCAL.with(Arc::clone)
}

/// Drains all completed spans from all threads that recorded anything.
///
/// Returns an empty vector in builds without the `profiling` feature.
pub fn collect_records() -> Vec<SpanRecord> {
    #[cfg(not(feature = "profiling"))]
    {
        Vec::new()
    }
    #[cfg(feature = "profiling")]
    {
        let mut result = Vec::new();
        let mut registry = REGISTRY
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        for collector in registry.iter() {
            let mut records = collector
                .records
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            result.append(&mut records);
        }
        registry.retain(|collector| Arc::strong_count(collector) > 1);
        result
    }
}

#[cfg(all(test, feature = "profiling"))]
mod tests {
    use super::*;

    #[test]
    fn completed_thread_records_remain_available_after_join() {
        let _test_guard = TEST_COLLECTION_LOCK.lock().unwrap();
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let (finish_tx, finish_rx) = std::sync::mpsc::channel();
        let thread = std::thread::spawn(move || {
            let collector = local_collector();
            ready_tx.send(Arc::downgrade(&collector)).unwrap();
            finish_rx.recv().unwrap();
            collector.records.lock().unwrap().push(SpanRecord {
                name: "completed-thread".into(),
                category: "test".into(),
                thread: collector.thread.clone(),
                wall_ns: 1,
                inclusive_cpu_ns: None,
                exclusive_cpu_ns: None,
                wait_ns: None,
                deadline_ns: None,
                deadline_missed: false,
            });
        });
        let collector = ready_rx.recv().unwrap();
        // Keep another test from draining the global registry during this assertion.
        let _registry = REGISTRY.lock().unwrap();
        finish_tx.send(()).unwrap();
        thread.join().unwrap();
        let collector = collector.upgrade().expect("records survive thread exit");
        assert!(
            collector
                .records
                .lock()
                .unwrap()
                .iter()
                .any(|r| r.name == "completed-thread")
        );
    }
}
