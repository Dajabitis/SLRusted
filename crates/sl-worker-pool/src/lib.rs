//! One shared compute runtime for SLRusted subsystems.
//!
//! The crate is isolated from the game state: callers submit closures over immutable snapshots
//! and apply returned values on the owner thread. The default parallel mode creates a fixed set
//! of long-lived workers with per-worker deques, cross-worker stealing and bounded injection
//! queues. [`Runtime::sequential`] executes the same jobs inline in submission order.
//!
//! # Example
//!
//! ```
//! use sl_worker_pool::{Runtime, RuntimeConfig};
//!
//! let runtime = Runtime::new(RuntimeConfig::default().with_workers(2))?;
//! let first = runtime.spawn(|| 20usize)?;
//! let second = runtime.spawn(|| 22usize)?;
//! assert_eq!(first.wait()? + second.wait()?, 42);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod config;
mod metadata;
mod runtime;
mod telemetry;

pub use config::{
    ConfigError, DEFAULT_MAX_NESTING, DEFAULT_QUEUE_CAPACITY, ExecutionMode, MAX_WORKERS,
    RuntimeConfig, SubmitPolicy, affinity_cpu_count, cgroup_cpu_limit, cgroup_cpuset_count,
    recommended_workers,
};
pub use metadata::{
    GroupBudget, GroupId, Lane, ResourceId, TaskId, TaskSpec, default_group_budget,
};
pub use runtime::{
    JoinHandle, Runtime, RuntimeError, RuntimeHandle, Scope, ScopeError, SubmitError, TaskFailure,
};
pub use telemetry::RuntimeStats;

#[cfg(feature = "rayon-bridge")]
mod bridge;
#[cfg(feature = "rayon-bridge")]
pub use bridge::{BridgeError, RayonBridge};
