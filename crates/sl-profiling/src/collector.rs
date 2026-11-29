//! Bounded per-thread record buffers.
//!
//! Recording is not implied by the `profiling` feature. A consumer must start a
//! collection session (the server does that only when `SLRUSTED_PROFILE_OUT` is
//! set). The session has a hard cap on retained spans; attempts to add a span
//! past the cap increment an explicit dropped-sample counter instead of growing
//! memory. Collection sessions, not individual drains, are capped, so draining
//! early never reopens capacity.

#[cfg(feature = "profiling")]
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
#[cfg(feature = "profiling")]
use std::sync::{Arc, Mutex};

/// Default cap on spans retained by one collection session.
pub const DEFAULT_SAMPLE_LIMIT: usize = 100_000;
/// Operator-configurable upper bound. Keeps an accidental environment typo from
/// turning a profiling run into an unbounded allocation.
pub const MAX_SAMPLE_LIMIT: usize = 1_000_000;

/// One completed span. CPU fields are `None` if the platform has no CPU clock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpanRecord {
    pub name: String,
    pub category: String,
    pub thread: String,
    pub wall_ns: u64,
    pub inclusive_cpu_ns: Option<u64>,
    pub exclusive_cpu_ns: Option<u64>,
    /// Wall minus CPU of this thread. Includes preemption, sleeps and blocking
    /// syscalls; it is not a process-wide wait measurement.
    pub wait_ns: Option<u64>,
    pub deadline_ns: Option<u64>,
    pub deadline_missed: bool,
    /// The guard was destroyed before its still-open children. Finalization was
    /// deferred until those children closed, and this flag marks the resulting
    /// record as synthetically nested rather than lexically nested.
    pub out_of_order: bool,
}

/// Records drained from one collection session.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecordBatch {
    pub records: Vec<SpanRecord>,
    /// Spans that were completed but not retained because the cap was reached,
    /// or that could not be finalized at all. Cumulative since session start.
    pub dropped_samples: u64,
    pub sample_limit: usize,
}

impl RecordBatch {
    /// True only when no completed sample was lost.
    pub const fn complete(&self) -> bool {
        self.dropped_samples == 0
    }
}

#[cfg(feature = "profiling")]
pub(crate) struct ThreadCollector {
    pub(crate) thread: String,
    pub(crate) records: Mutex<Vec<SpanRecord>>,
}

#[cfg(feature = "profiling")]
static REGISTRY: Mutex<Vec<Arc<ThreadCollector>>> = Mutex::new(Vec::new());

#[cfg(feature = "profiling")]
static COLLECTION_ENABLED: AtomicBool = AtomicBool::new(false);
#[cfg(feature = "profiling")]
static COLLECTION_DEPTH: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "profiling")]
static SAMPLE_LIMIT: AtomicUsize = AtomicUsize::new(DEFAULT_SAMPLE_LIMIT);
#[cfg(feature = "profiling")]
static RESERVED_SAMPLES: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "profiling")]
static DROPPED_SAMPLES: AtomicU64 = AtomicU64::new(0);
#[cfg(feature = "profiling")]
static NEXT_SPAN_ID: AtomicU64 = AtomicU64::new(1);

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

/// RAII token for an active collection session.
///
/// Nested sessions keep the first session's limit and only disable recording
/// when the outermost token is dropped.
pub struct CollectionGuard {
    #[cfg(feature = "profiling")]
    active: bool,
    #[cfg(not(feature = "profiling"))]
    _private: (),
}

impl Drop for CollectionGuard {
    fn drop(&mut self) {
        #[cfg(feature = "profiling")]
        if self.active && COLLECTION_DEPTH.fetch_sub(1, Ordering::AcqRel) == 1 {
            COLLECTION_ENABLED.store(false, Ordering::Release);
        }
        #[cfg(not(feature = "profiling"))]
        let _ = self;
    }
}

/// Starts span recording with a hard cap on retained samples.
///
/// With the `profiling` feature disabled this is a no-op token.
#[inline]
pub fn start_collection(max_samples: usize) -> CollectionGuard {
    #[cfg(feature = "profiling")]
    {
        let limit = max_samples.min(MAX_SAMPLE_LIMIT);
        let depth = COLLECTION_DEPTH.fetch_add(1, Ordering::AcqRel) + 1;
        if depth == 1 {
            SAMPLE_LIMIT.store(limit, Ordering::Relaxed);
            RESERVED_SAMPLES.store(0, Ordering::Relaxed);
            DROPPED_SAMPLES.store(0, Ordering::Relaxed);
            COLLECTION_ENABLED.store(true, Ordering::Release);
        }
        CollectionGuard { active: true }
    }
    #[cfg(not(feature = "profiling"))]
    {
        let _ = max_samples;
        CollectionGuard { _private: () }
    }
}

/// Whether spans are currently being recorded. This is distinct from
/// [`crate::is_enabled`], which only reports compiled-in support.
#[inline]
pub fn collection_enabled() -> bool {
    #[cfg(feature = "profiling")]
    {
        COLLECTION_ENABLED.load(Ordering::Acquire)
    }
    #[cfg(not(feature = "profiling"))]
    {
        false
    }
}

/// Hard cap for the current session.
#[inline]
pub fn sample_limit() -> usize {
    #[cfg(feature = "profiling")]
    {
        SAMPLE_LIMIT.load(Ordering::Relaxed)
    }
    #[cfg(not(feature = "profiling"))]
    {
        0
    }
}

/// Samples lost in the current session, including spans that could not be
/// finalized after out-of-order destruction.
#[inline]
pub fn dropped_samples() -> u64 {
    #[cfg(feature = "profiling")]
    {
        DROPPED_SAMPLES.load(Ordering::Relaxed)
    }
    #[cfg(not(feature = "profiling"))]
    {
        0
    }
}

/// Reads `SLRUSTED_PROFILE_MAX_SAMPLES`, clamped to [`MAX_SAMPLE_LIMIT`].
pub fn configured_sample_limit() -> usize {
    let requested = std::env::var("SLRUSTED_PROFILE_MAX_SAMPLES")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(DEFAULT_SAMPLE_LIMIT);
    requested.min(MAX_SAMPLE_LIMIT)
}

#[cfg(feature = "profiling")]
pub(crate) fn next_span_id() -> u64 {
    NEXT_SPAN_ID.fetch_add(1, Ordering::Relaxed)
}

#[cfg(feature = "profiling")]
pub(crate) fn note_dropped_sample() {
    if collection_enabled() {
        DROPPED_SAMPLES.fetch_add(1, Ordering::Relaxed);
    }
}

#[cfg(feature = "profiling")]
pub(crate) fn local_collector() -> Arc<ThreadCollector> {
    LOCAL.with(Arc::clone)
}

#[cfg(feature = "profiling")]
pub(crate) fn push_record(collector: &ThreadCollector, record: SpanRecord) {
    if !collection_enabled() {
        note_dropped_sample();
        return;
    }
    let limit = sample_limit();
    if RESERVED_SAMPLES
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |reserved| {
            (reserved < limit).then_some(reserved + 1)
        })
        .is_err()
    {
        note_dropped_sample();
        return;
    }
    let mut records = collector
        .records
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    records.push(record);
}

/// Drains all completed spans from all threads that recorded anything.
///
/// The sample cap applies to the whole session, so draining does not restore
/// capacity. The returned batch explicitly carries the number of dropped
/// samples; callers must not describe its percentiles as complete when it is
/// nonzero.
pub fn collect_records() -> RecordBatch {
    #[cfg(not(feature = "profiling"))]
    {
        RecordBatch::default()
    }
    #[cfg(feature = "profiling")]
    {
        let mut result = RecordBatch {
            records: Vec::new(),
            dropped_samples: DROPPED_SAMPLES.load(Ordering::Relaxed),
            sample_limit: sample_limit(),
        };
        let mut registry = REGISTRY
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        for collector in registry.iter() {
            let mut records = collector
                .records
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            result.records.append(&mut records);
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
        let _session = start_collection(16);
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let (finish_tx, finish_rx) = std::sync::mpsc::channel();
        let thread = std::thread::spawn(move || {
            let collector = local_collector();
            ready_tx.send(Arc::downgrade(&collector)).unwrap();
            finish_rx.recv().unwrap();
            push_record(
                &collector,
                SpanRecord {
                    name: "completed-thread".into(),
                    category: "test".into(),
                    thread: collector.thread.clone(),
                    wall_ns: 1,
                    inclusive_cpu_ns: None,
                    exclusive_cpu_ns: None,
                    wait_ns: None,
                    deadline_ns: None,
                    deadline_missed: false,
                    out_of_order: false,
                },
            );
        });
        let collector = ready_rx.recv().unwrap();
        {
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
        // This test owns the record it created; leave no sample for the next one.
        let _ = collect_records();
    }

    #[test]
    fn session_cap_drops_samples_instead_of_growing_the_buffer() {
        let _test_guard = TEST_COLLECTION_LOCK.lock().unwrap();
        {
            let _session = start_collection(2);
            assert_eq!(sample_limit(), 2);
            for index in 0..3 {
                push_record(
                    &local_collector(),
                    SpanRecord {
                        name: format!("span-{index}"),
                        category: "test".into(),
                        thread: "test".into(),
                        wall_ns: 1,
                        inclusive_cpu_ns: None,
                        exclusive_cpu_ns: None,
                        wait_ns: None,
                        deadline_ns: None,
                        deadline_missed: false,
                        out_of_order: false,
                    },
                );
            }
            let batch = collect_records();
            assert_eq!(batch.records.len(), 2);
            assert_eq!(batch.dropped_samples, 1);
            assert!(!batch.complete());
            // Draining did not restore capacity.
            push_record(
                &local_collector(),
                SpanRecord {
                    name: "after-drain".into(),
                    category: "test".into(),
                    thread: "test".into(),
                    wall_ns: 1,
                    inclusive_cpu_ns: None,
                    exclusive_cpu_ns: None,
                    wait_ns: None,
                    deadline_ns: None,
                    deadline_missed: false,
                    out_of_order: false,
                },
            );
            assert!(collect_records().records.is_empty());
        }
        assert!(!collection_enabled());
    }

    #[test]
    fn configured_limit_is_clamped_to_the_hard_cap() {
        let _test_guard = TEST_COLLECTION_LOCK.lock().unwrap();
        let _session = start_collection(MAX_SAMPLE_LIMIT.saturating_add(10));
        assert_eq!(sample_limit(), MAX_SAMPLE_LIMIT);
    }

    #[test]
    fn nested_sessions_keep_the_first_limit_and_live_until_the_last_guard() {
        let _test_guard = TEST_COLLECTION_LOCK.lock().unwrap();
        let outer = start_collection(3);
        let inner = start_collection(99);
        assert_eq!(sample_limit(), 3);
        drop(outer);
        assert!(collection_enabled());
        drop(inner);
        assert!(!collection_enabled());
    }

    #[test]
    fn finished_threads_are_pruned_after_drain() {
        let _test_guard = TEST_COLLECTION_LOCK.lock().unwrap();
        let _session = start_collection(16);
        let (tx, rx) = std::sync::mpsc::channel();
        let thread = std::thread::spawn(move || {
            let collector = local_collector();
            tx.send(Arc::downgrade(&collector)).unwrap();
        });
        let weak = rx.recv().unwrap();
        thread.join().unwrap();
        assert!(weak.strong_count() > 0);
        let batch = collect_records();
        assert!(batch.records.is_empty());
        assert_eq!(weak.strong_count(), 0);
    }

    #[test]
    fn zero_limit_discards_every_sample() {
        let _test_guard = TEST_COLLECTION_LOCK.lock().unwrap();
        let _session = start_collection(0);
        push_record(
            &local_collector(),
            SpanRecord {
                name: "discarded".into(),
                category: "test".into(),
                thread: "test".into(),
                wall_ns: 1,
                inclusive_cpu_ns: None,
                exclusive_cpu_ns: None,
                wait_ns: None,
                deadline_ns: None,
                deadline_missed: false,
                out_of_order: false,
            },
        );
        let batch = collect_records();
        assert!(batch.records.is_empty());
        assert_eq!(batch.dropped_samples, 1);
    }
}
