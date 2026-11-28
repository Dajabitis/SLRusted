//! Exact, opt-in profiling for SLRusted.
//!
//! Everything in this crate is compiled out unless the `profiling` feature is
//! enabled. Normal server builds pay no hot-path cost: `begin()` is a constant
//! no-op, per-thread collectors are not registered and no global lock is taken.
//!
//! When enabled, spans are thread-local RAII guards. Wall time comes from a
//! monotonic clock, CPU time from per-thread OS clocks, and wait time is derived
//! as wall minus thread CPU. Exclusive CPU subtracts the inclusive CPU of nested
//! spans on the same thread. Percentiles are exact nearest-rank values over raw
//! samples, not histogram bucket bounds.

pub mod alloc;
pub mod clock;
pub mod collector;
pub mod report;
pub mod span;
pub mod stats;

#[cfg(feature = "profiling")]
pub use alloc::CountingAllocator;
pub use alloc::{AllocSnapshot, allocation_snapshot, count_copy};
pub use collector::{SpanRecord, collect_records};
pub use report::{ProfileData, ReportGuard};
pub use span::{Scope, SpanGuard, begin, scopes};
pub use stats::{MetricSummary, ScopeSummary, percentile_exact, summarize};

/// Whether span recording and allocation counters are compiled into this build.
pub const fn is_enabled() -> bool {
    cfg!(feature = "profiling")
}
