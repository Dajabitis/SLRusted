//! Adaptive scheduler policy engine.
//!
//! The crate is deliberately free of threads and I/O ownership. The owner supplies
//! monotonic timestamps, worker state, task requests and measured completions;
//! the engine returns deterministic admission decisions and diagnostics.
//!
//! Invariants:
//! - no task is skipped, dropped or force-stopped;
//! - mandatory tasks are always admitted when a worker slot exists;
//! - at most one control actuator changes per decision window;
//! - admission order is deterministic and must be committed by `sequence`.

pub mod capacity;
pub mod cost;
pub mod engine;
pub mod policy;
pub mod types;

pub use capacity::{CpuCapacity, EffectiveCapacity, ExternalCpuBudget};
pub use cost::{CostEstimate, CostModel};
pub use engine::{AdaptiveScheduler, Decision};
pub use policy::{ControlBounds, Controller, FixedPolicy, Health, PolicyConfig, PolicyMode};
pub use types::{
    Admission, BudgetChangeReason, Completion, ConfigError, Deadline, DeadlineKind, DeferReason,
    Deferral, Diagnostic, Fraction, Priority, SchedulerInput, SubsystemId, TaskId, TaskKind,
    TaskRequest, Timestamp, WorkerSnapshot,
};
