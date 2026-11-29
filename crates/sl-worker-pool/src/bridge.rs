//! Optional Rayon bridge for Rapier and other CPU libraries.
//!
//! A Rayon pool normally creates its own OS threads. Here each Rayon worker loop is submitted
//! as one long-lived job to the shared pool, so Rapier's `parallel` feature can use the same
//! worker budget without spawning a second pool. The bridge is opt-in and is not production
//! wiring: its owner must drop it before the runtime and must not submit nested jobs to the
//! same saturated pool from inside Rayon code.

use std::io;
use std::sync::Arc;

use rayon::ThreadPoolBuilder;

use crate::{GroupBudget, GroupId, RuntimeHandle, SubmitError, TaskSpec};

/// Failure while attaching a foreign compute backend to the pool.
#[derive(Clone, Debug, thiserror::Error)]
pub enum BridgeError {
    #[error("the Rayon bridge needs at least one worker")]
    ZeroWorkers,
    #[error("requested {requested} Rayon workers but the pool has {available}")]
    TooManyWorkers { requested: usize, available: usize },
    #[error("the Rayon bridge requires a parallel runtime")]
    SequentialRuntime,
    #[error("failed to submit a Rayon worker job: {0}")]
    Submit(SubmitError),
    #[error("failed to build the Rayon pool: {0}")]
    Build(String),
}

/// A Rayon pool whose worker loops occupy jobs in the shared pool.
pub struct RayonBridge {
    pool: Option<Arc<rayon::ThreadPool>>,
    runtime: RuntimeHandle,
    group: GroupId,
    previous_budget: GroupBudget,
}

impl RayonBridge {
    /// Attaches `workers` Rayon worker loops to `runtime` using `group`'s budget.
    pub fn attach(
        runtime: &RuntimeHandle,
        group: GroupId,
        workers: usize,
    ) -> Result<Self, BridgeError> {
        if workers == 0 {
            return Err(BridgeError::ZeroWorkers);
        }
        let available = runtime.total_workers();
        if runtime.is_sequential() {
            return Err(BridgeError::SequentialRuntime);
        }
        if workers > available {
            return Err(BridgeError::TooManyWorkers {
                requested: workers,
                available,
            });
        }

        let previous_budget = runtime.group_budget(group);
        runtime
            .set_group_budget(
                group,
                GroupBudget::with_in_flight(u32::try_from(workers).unwrap_or(u32::MAX), workers),
            )
            .map_err(BridgeError::Submit)?;

        let worker_runtime = runtime.clone();
        let spec = TaskSpec {
            group,
            ..TaskSpec::default()
        };
        let builder = ThreadPoolBuilder::new()
            .num_threads(workers)
            .spawn_handler(move |builder| {
                let spec = spec.clone();
                worker_runtime
                    .spawn_with(spec, move || builder.run())
                    .map_err(|error| io::Error::other(error.to_string()))?;
                Ok(())
            });

        let pool = match builder.build() {
            Ok(pool) => Arc::new(pool),
            Err(error) => {
                let _ = runtime.set_group_budget(group, previous_budget);
                return Err(BridgeError::Build(error.to_string()));
            }
        };
        Ok(Self {
            pool: Some(pool),
            runtime: runtime.clone(),
            group,
            previous_budget,
        })
    }

    /// The pool to pass to `PhysicsWorld::physics_pipeline.set_thread_pool`.
    pub fn pool(&self) -> Arc<rayon::ThreadPool> {
        Arc::clone(self.pool.as_ref().expect("the bridge is still attached"))
    }

    /// Runs work on the bridged Rayon pool.
    pub fn install<F, R>(&self, job: F) -> R
    where
        F: FnOnce() -> R + Send,
        R: Send,
    {
        self.pool
            .as_ref()
            .expect("the bridge is still attached")
            .install(job)
    }
}

impl Drop for RayonBridge {
    fn drop(&mut self) {
        // Dropping the Rayon pool lets its worker loops return; only then may the shared pool
        // run its own shutdown barrier.
        self.pool.take();
        let _ = self
            .runtime
            .set_group_budget(self.group, self.previous_budget);
    }
}
