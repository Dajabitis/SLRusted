//! Lock-free counters exposed as a consistent snapshot.

use std::sync::atomic::{AtomicU64, Ordering};

/// Cumulative runtime measurements. Durations are nanoseconds summed over all jobs.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RuntimeStats {
    pub workers_total: usize,
    pub workers_active: usize,
    pub workers_parked: usize,
    pub active_worker_budget: usize,
    pub tasks_submitted: u64,
    pub tasks_executed: u64,
    pub tasks_failed: u64,
    pub tasks_rejected: u64,
    pub overloads: u64,
    pub steals: u64,
    pub queue_depth: usize,
    pub queue_wait_ns_total: u64,
    pub execution_ns_total: u64,
    pub worker_idle_ns_total: u64,
}

#[derive(Default)]
pub(crate) struct Metrics {
    submitted: AtomicU64,
    executed: AtomicU64,
    failed: AtomicU64,
    rejected: AtomicU64,
    overloads: AtomicU64,
    steals: AtomicU64,
    queue_wait_ns: AtomicU64,
    execution_ns: AtomicU64,
    worker_idle_ns: AtomicU64,
}

impl Metrics {
    pub(crate) fn add(&self, counter: Metric, value: u64) {
        let target = match counter {
            Metric::Submitted => &self.submitted,
            Metric::Executed => &self.executed,
            Metric::Failed => &self.failed,
            Metric::Rejected => &self.rejected,
            Metric::Overloads => &self.overloads,
            Metric::Steals => &self.steals,
            Metric::QueueWaitNs => &self.queue_wait_ns,
            Metric::ExecutionNs => &self.execution_ns,
            Metric::WorkerIdleNs => &self.worker_idle_ns,
        };
        target.fetch_add(value, Ordering::Relaxed);
    }

    pub(crate) fn snapshot(&self, mut stats: RuntimeStats) -> RuntimeStats {
        stats.tasks_submitted = self.submitted.load(Ordering::Relaxed);
        stats.tasks_executed = self.executed.load(Ordering::Relaxed);
        stats.tasks_failed = self.failed.load(Ordering::Relaxed);
        stats.tasks_rejected = self.rejected.load(Ordering::Relaxed);
        stats.overloads = self.overloads.load(Ordering::Relaxed);
        stats.steals = self.steals.load(Ordering::Relaxed);
        stats.queue_wait_ns_total = self.queue_wait_ns.load(Ordering::Relaxed);
        stats.execution_ns_total = self.execution_ns.load(Ordering::Relaxed);
        stats.worker_idle_ns_total = self.worker_idle_ns.load(Ordering::Relaxed);
        stats
    }
}

pub(crate) enum Metric {
    Submitted,
    Executed,
    Failed,
    Rejected,
    Overloads,
    Steals,
    QueueWaitNs,
    ExecutionNs,
    WorkerIdleNs,
}
