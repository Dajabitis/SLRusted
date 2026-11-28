//! Per-thread record buffers. Hot paths never take a global lock.

#[cfg(feature = "profiling")]
use std::sync::{Arc, Mutex, Weak};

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
static REGISTRY: Mutex<Vec<Weak<ThreadCollector>>> = Mutex::new(Vec::new());

#[cfg(feature = "profiling")]
thread_local! {
    static LOCAL: Arc<ThreadCollector> = {
        let collector = Arc::new(ThreadCollector {
            thread: format!("{:?}", std::thread::current().id()),
            records: Mutex::new(Vec::new()),
        });
        if let Ok(mut registry) = REGISTRY.lock() {
            registry.push(Arc::downgrade(&collector));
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
        registry.retain(|collector| collector.strong_count() > 0);
        for collector in registry.iter().filter_map(Weak::upgrade) {
            let mut records = collector
                .records
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            result.append(&mut records);
        }
        result
    }
}
