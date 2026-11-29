//! Long-lived work-stealing pool with bounded queues and explicit budgets.
//!
//! Invariants:
//! - one authoritative set of job queues; workers never copy or own game state;
//! - every job is counted from submission until completion, so shutdown can drain safely;
//! - jobs carry their nesting depth, so a worker can assist nested work instead of blocking;
//! - scoped jobs are lifetime-erased but cannot outlive the `scope` call.

use std::any::Any;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::ops::Deref;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use crossbeam_deque::{Stealer, Worker as Deque};

use crate::config::{ConfigError, RuntimeConfig, SubmitPolicy};
use crate::metadata::{GroupBudget, GroupId, Lane, TaskId, TaskSpec, default_group_budget};
use crate::telemetry::{Metric, Metrics, RuntimeStats};

static NEXT_RUNTIME_ID: AtomicU64 = AtomicU64::new(1);

thread_local! {
    static CURRENT: RefCell<Current> = RefCell::new(Current::default());
}

#[derive(Clone, Default)]
struct Current {
    id: Option<u64>,
    weak: Option<Weak<Shared>>,
    worker: Option<usize>,
    depth: usize,
}

/// Failure to construct a pool.
#[derive(Clone, Debug, thiserror::Error)]
pub enum RuntimeError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error("failed to start worker thread {index}: {message}")]
    Thread { index: usize, message: String },
}

/// Why a job was not queued.
#[derive(Clone, Debug, thiserror::Error, Eq, PartialEq)]
pub enum SubmitError {
    #[error("runtime is shutting down")]
    Shutdown,
    #[error("bounded task queue is full")]
    QueueFull,
    #[error("the task group budget is exhausted")]
    BudgetExhausted,
    #[error("nested job depth {0} exceeds the configured limit")]
    NestingLimit(usize),
    #[error("operation requires the parallel runtime")]
    SequentialMode,
}

/// Outcome of a completed job.
#[derive(Clone, Debug, thiserror::Error, Eq, PartialEq)]
pub enum TaskFailure {
    #[error("task panicked: {0}")]
    Panic(String),
    #[error("worker did not produce a job result")]
    MissingResult,
}

impl TaskFailure {
    fn from_panic(payload: &(dyn Any + Send + 'static)) -> Self {
        Self::Panic(panic_message(payload))
    }

    fn from_message(message: impl Into<String>) -> Self {
        Self::Panic(message.into())
    }
}

/// Error from a scoped batch.
#[derive(Clone, Debug, thiserror::Error, Eq, PartialEq)]
pub enum ScopeError {
    #[error("runtime is shutting down")]
    Shutdown,
    #[error("scoped task panicked: {0}")]
    TaskPanic(String),
}

#[derive(Clone, Debug, Default)]
struct JobOutcome {
    panic: Option<String>,
    failed: bool,
}

impl JobOutcome {
    fn from_panic(payload: &(dyn Any + Send + 'static)) -> Self {
        Self {
            panic: Some(panic_message(payload)),
            failed: true,
        }
    }
}

fn panic_message(payload: &(dyn Any + Send + 'static)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_owned()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "unknown panic payload".to_owned()
    }
}

type JobCall = Box<dyn FnOnce() -> JobOutcome + Send + 'static>;

struct SignalState {
    outcome: Option<JobOutcome>,
}

struct Signal {
    done: std::sync::atomic::AtomicBool,
    state: Mutex<SignalState>,
    wake: Condvar,
}

impl Signal {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            done: std::sync::atomic::AtomicBool::new(false),
            state: Mutex::new(SignalState { outcome: None }),
            wake: Condvar::new(),
        })
    }

    fn is_done(&self) -> bool {
        self.done.load(Ordering::Acquire)
    }

    fn complete(&self, outcome: JobOutcome) {
        *self.state.lock().unwrap_or_else(|error| error.into_inner()) = SignalState {
            outcome: Some(outcome),
        };
        self.done.store(true, Ordering::Release);
        self.wake.notify_all();
    }

    fn outcome(&self) -> JobOutcome {
        self.state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .outcome
            .clone()
            .unwrap_or_default()
    }

    fn wait(&self) {
        let mut guard = self.state.lock().unwrap_or_else(|error| error.into_inner());
        while !self.is_done() {
            guard = self
                .wake
                .wait(guard)
                .unwrap_or_else(|error| error.into_inner());
        }
    }

    fn wait_timeout(&self, timeout: Duration) {
        let mut guard = self.state.lock().unwrap_or_else(|error| error.into_inner());
        if !self.is_done() {
            let (next, _) = self
                .wake
                .wait_timeout(guard, timeout)
                .unwrap_or_else(|error| error.into_inner());
            guard = next;
        }
        drop(guard);
    }
}

struct TypedCompletion<T> {
    signal: Arc<Signal>,
    result: Mutex<Option<Result<T, TaskFailure>>>,
}

/// Handle for one queued job.
pub struct JoinHandle<T> {
    completion: Arc<TypedCompletion<T>>,
    runtime: RuntimeHandle,
    task_id: TaskId,
}

impl<T> fmt::Debug for JoinHandle<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("JoinHandle")
            .field("done", &self.completion.signal.is_done())
            .finish_non_exhaustive()
    }
}

impl<T: Send + 'static> JoinHandle<T> {
    /// Blocks until the job finishes. If called from a pool worker, other jobs are executed
    /// while waiting, so nested joins cannot deadlock a fully busy pool.
    pub fn wait(self) -> Result<T, TaskFailure> {
        loop {
            if self.completion.signal.is_done() {
                break;
            }
            if self.runtime.is_current_worker() {
                if !self.runtime.execute_one_available() {
                    self.completion
                        .signal
                        .wait_timeout(Duration::from_millis(1));
                }
            } else {
                self.completion.signal.wait();
            }
        }
        let outcome = self.completion.signal.outcome();
        let result = self
            .completion
            .result
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take();
        match result {
            Some(result) => result,
            None => Err(outcome
                .panic
                .map(TaskFailure::from_message)
                .unwrap_or(TaskFailure::MissingResult)),
        }
    }

    /// `true` once the job has produced its result.
    pub fn is_done(&self) -> bool {
        self.completion.signal.is_done()
    }

    /// Monotonic identity assigned at submission.
    pub fn task_id(&self) -> TaskId {
        self.task_id
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct QueueKey {
    group: GroupId,
    lane: Lane,
}

impl From<&TaskSpec> for QueueKey {
    fn from(spec: &TaskSpec) -> Self {
        Self {
            group: spec.group,
            lane: spec.lane,
        }
    }
}

struct Job {
    spec: TaskSpec,
    depth: usize,
    enqueued: Instant,
    signal: Arc<Signal>,
    call: JobCall,
}

#[derive(Default)]
struct State {
    shutdown: bool,
    queued: usize,
    running: usize,
    finished_workers: usize,
    parked: usize,
    active_worker_budget: usize,
    budgets: HashMap<GroupId, GroupBudget>,
    running_by_group: HashMap<GroupId, usize>,
    credits: HashMap<QueueKey, u32>,
    queues: HashMap<QueueKey, VecDeque<Job>>,
}

struct Shared {
    id: u64,
    config: RuntimeConfig,
    worker_count: usize,
    state: Mutex<State>,
    wake: Condvar,
    deques: Vec<Mutex<Deque<Job>>>,
    stealers: Vec<Stealer<Job>>,
    metrics: Metrics,
    next_task_id: AtomicU64,
    self_weak: std::sync::OnceLock<Weak<Shared>>,
}

impl Shared {
    fn new(config: RuntimeConfig, worker_count: usize) -> Self {
        let mut deques = Vec::with_capacity(worker_count);
        let mut stealers = Vec::with_capacity(worker_count);
        for _ in 0..worker_count {
            let deque = Deque::new_fifo();
            stealers.push(deque.stealer());
            deques.push(Mutex::new(deque));
        }
        let state = State {
            active_worker_budget: worker_count,
            ..State::default()
        };
        Self {
            id: NEXT_RUNTIME_ID.fetch_add(1, Ordering::Relaxed),
            config,
            worker_count,
            state: Mutex::new(state),
            wake: Condvar::new(),
            deques,
            stealers,
            metrics: Metrics::default(),
            next_task_id: AtomicU64::new(1),
            self_weak: std::sync::OnceLock::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|error| error.into_inner())
    }

    fn budget(group: GroupId, state: &State) -> GroupBudget {
        state
            .budgets
            .get(&group)
            .copied()
            .unwrap_or_else(|| default_group_budget(group))
    }

    fn can_run_group(state: &State, group: GroupId) -> bool {
        if state.shutdown {
            return true;
        }
        let budget = Self::budget(group, state);
        if budget.shares == 0 {
            return false;
        }
        budget.max_in_flight == 0
            || state.running_by_group.get(&group).copied().unwrap_or(0) < budget.max_in_flight
    }

    /// Refills credits only when no group has any left, giving every active group a fair turn.
    fn refill_if_needed(state: &mut State) {
        if state.credits.values().any(|credit| *credit > 0) {
            return;
        }
        let shares: Vec<u32> = state
            .credits
            .keys()
            .map(|key| Self::budget(key.group, state).shares)
            .collect();
        for (credit, shares) in state.credits.values_mut().zip(shares) {
            *credit = shares;
        }
    }

    fn take_permit(state: &mut State, key: QueueKey, worker: usize) -> bool {
        if !state.shutdown && worker != usize::MAX && worker >= state.active_worker_budget {
            return false;
        }
        if !Self::can_run_group(state, key.group) {
            return false;
        }
        if !state.shutdown {
            let shares = Self::budget(key.group, state).shares;
            let credit = state.credits.entry(key).or_insert(shares);
            if *credit == 0 {
                return false;
            }
            *credit -= 1;
        }
        state.running += 1;
        *state.running_by_group.entry(key.group).or_insert(0) += 1;
        true
    }

    fn release_permit(&self, group: GroupId) {
        {
            let mut state = self.lock();
            state.running = state.running.saturating_sub(1);
            let running = state.running_by_group.entry(group).or_insert(0);
            *running = running.saturating_sub(1);
        }
        self.wake.notify_all();
    }

    fn select_key(state: &State) -> Option<QueueKey> {
        let mut best: Option<(QueueKey, (u8, u32, u16))> = None;
        for (key, queue) in &state.queues {
            if queue.is_empty() || !Self::can_run_group(state, key.group) {
                continue;
            }
            let credits = state.credits.get(key).copied().unwrap_or(0);
            if !state.shutdown && credits == 0 {
                continue;
            }
            let lane = match key.lane {
                Lane::Mandatory => 1,
                Lane::Optional => 0,
            };
            let score = (lane, credits, key.group.0);
            if best.is_none_or(|(_, previous)| score > previous) {
                best = Some((*key, score));
            }
        }
        best.map(|(key, _)| key)
    }

    /// Takes one job, then either executes it or parks. `park == false` is used for
    /// work-assisted joins, which must never block forever on an empty or throttled queue.
    fn next_job(&self, worker: usize, park: bool) -> Option<(Job, bool)> {
        loop {
            let mut state = self.lock();
            if state.shutdown && state.queued == 0 && state.running == 0 {
                return None;
            }
            if !state.shutdown && worker >= state.active_worker_budget {
                if !park {
                    return None;
                }
                let started = Instant::now();
                state.parked += 1;
                state = self
                    .wake
                    .wait(state)
                    .unwrap_or_else(|error| error.into_inner());
                state.parked -= 1;
                self.metrics.add(Metric::WorkerIdleNs, elapsed_ns(started));
                continue;
            }

            Self::refill_if_needed(&mut state);
            let mut requeued = false;

            {
                let deque = self.deques[worker]
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                if let Some(job) = deque.pop() {
                    let key = QueueKey::from(&job.spec);
                    if Self::take_permit(&mut state, key, worker) {
                        state.queued = state.queued.saturating_sub(1);
                        return Some((job, false));
                    }
                    state.queues.entry(key).or_default().push_front(job);
                    requeued = true;
                }
            }

            if let Some(key) = Self::select_key(&state)
                && Self::take_permit(&mut state, key, worker)
                && let Some(job) = state
                    .queues
                    .get_mut(&key)
                    .and_then(|queue| queue.pop_front())
            {
                state.queued = state.queued.saturating_sub(1);
                return Some((job, false));
            }

            for offset in 1..self.deques.len() {
                let victim = (worker + offset) % self.deques.len();
                if let Some(job) = self.stealers[victim].steal().success() {
                    let key = QueueKey::from(&job.spec);
                    if Self::take_permit(&mut state, key, worker) {
                        state.queued = state.queued.saturating_sub(1);
                        return Some((job, true));
                    }
                    state.queues.entry(key).or_default().push_front(job);
                    requeued = true;
                }
            }

            if requeued {
                self.wake.notify_all();
            }
            if !park {
                return None;
            }
            let started = Instant::now();
            state.parked += 1;
            let (next, _) = self
                .wake
                .wait_timeout(state, self.config.park_timeout)
                .unwrap_or_else(|error| error.into_inner());
            state = next;
            state.parked -= 1;
            self.metrics.add(Metric::WorkerIdleNs, elapsed_ns(started));
        }
    }

    fn enqueue(&self, job: Job, policy: SubmitPolicy) -> Result<(), SubmitError> {
        let key = QueueKey::from(&job.spec);
        let mut state = self.lock();
        loop {
            if state.shutdown {
                return Err(SubmitError::Shutdown);
            }
            if state.queued < self.config.queue_capacity {
                break;
            }
            match policy {
                SubmitPolicy::Reject => {
                    self.metrics.add(Metric::Overloads, 1);
                    self.metrics.add(Metric::Rejected, 1);
                    return Err(SubmitError::QueueFull);
                }
                SubmitPolicy::Block => {
                    self.metrics.add(Metric::Overloads, 1);
                    state = self
                        .wake
                        .wait(state)
                        .unwrap_or_else(|error| error.into_inner());
                }
                SubmitPolicy::RunInline => {
                    self.metrics.add(Metric::Overloads, 1);
                    drop(state);
                    return self.run_inline_job(job);
                }
            }
        }

        state.queues.entry(key).or_default();
        let shares = Self::budget(key.group, &state).shares;
        state.credits.entry(key).or_insert(shares);
        if let Some(worker) = current_worker_index(self.id) {
            self.deques[worker]
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .push(job);
        } else {
            state
                .queues
                .get_mut(&key)
                .expect("the queue entry was just inserted")
                .push_back(job);
        }
        state.queued += 1;
        drop(state);
        self.wake.notify_all();
        Ok(())
    }

    fn run_inline_job(&self, job: Job) -> Result<(), SubmitError> {
        let group = job.spec.group;
        if !self.config.mode.is_sequential() {
            let mut state = self.lock();
            let key = QueueKey::from(&job.spec);
            Self::refill_if_needed(&mut state);
            if !Self::take_permit(&mut state, key, usize::MAX) {
                return Err(SubmitError::BudgetExhausted);
            }
        }
        self.run_call(job.call, job.signal, 0, false, job.depth, None);
        if !self.config.mode.is_sequential() {
            self.release_permit(group);
        }
        Ok(())
    }

    fn execute_job(&self, worker: usize, job: Job, stolen: bool) {
        let group = job.spec.group;
        let wait = elapsed_ns(job.enqueued);
        self.run_call(job.call, job.signal, wait, stolen, job.depth, Some(worker));
        self.release_permit(group);
    }

    fn run_call(
        &self,
        call: JobCall,
        signal: Arc<Signal>,
        wait_ns: u64,
        stolen: bool,
        depth: usize,
        worker: Option<usize>,
    ) {
        let previous = self.enter_job(depth, worker);
        let started = Instant::now();
        let outcome = panic::catch_unwind(AssertUnwindSafe(call))
            .unwrap_or_else(|payload| JobOutcome::from_panic(payload.as_ref()));
        self.leave_job(previous);

        self.metrics.add(Metric::Executed, 1);
        if outcome.failed || outcome.panic.is_some() {
            self.metrics.add(Metric::Failed, 1);
        }
        if stolen {
            self.metrics.add(Metric::Steals, 1);
        }
        self.metrics.add(Metric::QueueWaitNs, wait_ns);
        self.metrics.add(Metric::ExecutionNs, elapsed_ns(started));
        signal.complete(outcome);
    }

    fn submit_call(
        &self,
        spec: TaskSpec,
        signal: Arc<Signal>,
        call: JobCall,
        policy: SubmitPolicy,
    ) -> Result<TaskId, SubmitError> {
        let depth = self.current_depth() + 1;
        if depth > self.config.max_nesting {
            self.metrics.add(Metric::Rejected, 1);
            return Err(SubmitError::NestingLimit(self.config.max_nesting));
        }
        let id = TaskId(self.next_task_id.fetch_add(1, Ordering::Relaxed));

        if self.config.mode.is_sequential() {
            self.metrics.add(Metric::Submitted, 1);
            self.run_call(call, signal, 0, false, depth, None);
            return Ok(id);
        }

        let job = Job {
            spec,
            depth,
            enqueued: Instant::now(),
            signal,
            call,
        };
        self.enqueue(job, policy)?;
        self.metrics.add(Metric::Submitted, 1);
        Ok(id)
    }

    fn enter_job(&self, depth: usize, worker: Option<usize>) -> Current {
        CURRENT.with(|slot| {
            let mut current = slot.borrow_mut();
            let previous = current.clone();
            let weak = self
                .self_weak
                .get()
                .expect("the runtime handle was constructed")
                .clone();
            current.id = Some(self.id);
            current.weak = Some(weak);
            current.worker = worker;
            current.depth = depth;
            previous
        })
    }

    fn leave_job(&self, previous: Current) {
        CURRENT.with(|slot| *slot.borrow_mut() = previous);
    }

    fn current_depth(&self) -> usize {
        CURRENT.with(|slot| {
            let current = slot.borrow();
            if current.id == Some(self.id) {
                current.depth
            } else {
                0
            }
        })
    }

    fn is_current_worker(&self) -> bool {
        current_worker_index(self.id).is_some()
    }
}

fn current_worker_index(id: u64) -> Option<usize> {
    CURRENT.with(|slot| {
        let current = slot.borrow();
        if current.id == Some(id) {
            current.worker
        } else {
            None
        }
    })
}

fn set_current_worker(shared: &Arc<Shared>, worker: usize) {
    CURRENT.with(|slot| {
        let mut current = slot.borrow_mut();
        current.id = Some(shared.id);
        current.weak = Some(Arc::downgrade(shared));
        current.worker = Some(worker);
        current.depth = 0;
    });
}

fn clear_current_worker() {
    CURRENT.with(|slot| *slot.borrow_mut() = Current::default());
}

fn elapsed_ns(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

struct WorkerLoop {
    shared: Arc<Shared>,
    index: usize,
}

impl WorkerLoop {
    fn run(self) {
        set_current_worker(&self.shared, self.index);
        while let Some((job, stolen)) = self.shared.next_job(self.index, true) {
            self.shared.execute_job(self.index, job, stolen);
        }
        clear_current_worker();
        {
            let mut state = self.shared.lock();
            state.finished_workers += 1;
        }
        self.shared.wake.notify_all();
    }
}

/// Cloneable entry point shared with nested jobs and external schedulers.
#[derive(Clone)]
pub struct RuntimeHandle {
    shared: Arc<Shared>,
}

impl RuntimeHandle {
    fn new(shared: Arc<Shared>) -> Self {
        Self { shared }
    }

    /// The runtime executing the current job, if called from a pool worker or inline job.
    pub fn current() -> Option<Self> {
        CURRENT.with(|slot| {
            slot.borrow()
                .weak
                .as_ref()
                .and_then(Weak::upgrade)
                .map(Self::new)
        })
    }

    /// Submits a job with the default task spec and overload policy.
    pub fn spawn<F, T>(&self, job: F) -> Result<JoinHandle<T>, SubmitError>
    where
        F: FnOnce() -> T + Send + 'static,
        T: Send + 'static,
    {
        self.spawn_with(TaskSpec::default(), job)
    }

    /// Submits a job with declared resources and dependencies.
    pub fn spawn_with<F, T>(&self, spec: TaskSpec, job: F) -> Result<JoinHandle<T>, SubmitError>
    where
        F: FnOnce() -> T + Send + 'static,
        T: Send + 'static,
    {
        self.spawn_with_policy(spec, self.shared.config.submit_policy, job)
    }

    /// Submits a job with an explicit overload policy.
    pub fn spawn_with_policy<F, T>(
        &self,
        spec: TaskSpec,
        policy: SubmitPolicy,
        job: F,
    ) -> Result<JoinHandle<T>, SubmitError>
    where
        F: FnOnce() -> T + Send + 'static,
        T: Send + 'static,
    {
        let signal = Signal::new();
        let completion = Arc::new(TypedCompletion {
            signal: signal.clone(),
            result: Mutex::new(None),
        });
        let writer = completion.clone();
        let call: JobCall = Box::new(move || {
            let result = panic::catch_unwind(AssertUnwindSafe(job));
            let failed = result.is_err();
            let mut stored = writer
                .result
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            *stored = Some(result.map_err(|payload| TaskFailure::from_panic(payload.as_ref())));
            drop(stored);
            JobOutcome {
                failed,
                ..JobOutcome::default()
            }
        });
        let task_id = self.shared.submit_call(spec, signal, call, policy)?;
        Ok(JoinHandle {
            completion,
            runtime: self.clone(),
            task_id,
        })
    }

    /// Runs a batch of jobs that may borrow data for the duration of the call.
    ///
    /// [`Scope::spawn`] returns a submission error instead of panicking on overload. All
    /// accepted jobs finish before this method returns, including on caller panic.
    pub fn scope<'scope, F, R>(&'scope self, f: F) -> Result<R, ScopeError>
    where
        F: FnOnce(&Scope<'scope>) -> R,
    {
        if self.shared.lock().shutdown {
            return Err(ScopeError::Shutdown);
        }
        let state = Arc::new(ScopeState::default());
        let scope = Scope {
            runtime: self,
            state: state.clone(),
            marker: std::marker::PhantomData,
        };
        let user = panic::catch_unwind(AssertUnwindSafe(|| f(&scope)));
        self.scope_wait(&state);
        if let Some(message) = state.take_panic() {
            return Err(ScopeError::TaskPanic(message));
        }
        match user {
            Ok(result) => Ok(result),
            Err(payload) => panic::resume_unwind(payload),
        }
    }

    fn scope_wait(&self, state: &ScopeState) {
        let mut guard = state.lock();
        while *guard > 0 {
            if self.is_current_worker() {
                drop(guard);
                if self.execute_one_available() {
                    guard = state.lock();
                    continue;
                }
                guard = state.lock();
            }
            let (next, _) = state
                .wake
                .wait_timeout(guard, Duration::from_millis(1))
                .unwrap_or_else(|error| error.into_inner());
            guard = next;
        }
    }

    fn execute_one_available(&self) -> bool {
        let Some(worker) = current_worker_index(self.shared.id) else {
            return false;
        };
        let Some((job, stolen)) = self.shared.next_job(worker, false) else {
            return false;
        };
        self.shared.execute_job(worker, job, stolen);
        true
    }

    fn is_current_worker(&self) -> bool {
        self.shared.is_current_worker()
    }

    /// Current telemetry snapshot.
    pub fn stats(&self) -> RuntimeStats {
        let state = self.shared.lock();
        let snapshot = RuntimeStats {
            workers_total: self.shared.worker_count,
            workers_active: state.running,
            workers_parked: state.parked,
            active_worker_budget: state.active_worker_budget,
            queue_depth: state.queued,
            ..RuntimeStats::default()
        };
        drop(state);
        self.shared.metrics.snapshot(snapshot)
    }

    /// Persistent OS threads created for this pool. Zero in sequential mode.
    pub fn total_workers(&self) -> usize {
        self.shared.worker_count
    }

    /// `true` when jobs run inline on the submitting thread.
    pub fn is_sequential(&self) -> bool {
        self.shared.config.mode.is_sequential()
    }

    /// Changes how many existing workers may execute jobs. No threads are spawned or killed.
    /// `0` pauses execution; jobs already running finish normally.
    pub fn set_active_workers(&self, active: usize) -> Result<(), SubmitError> {
        if self.is_sequential() {
            return Err(SubmitError::SequentialMode);
        }
        {
            let mut state = self.shared.lock();
            if state.shutdown {
                return Err(SubmitError::Shutdown);
            }
            state.active_worker_budget = active.min(self.shared.worker_count);
        }
        self.shared.wake.notify_all();
        Ok(())
    }

    /// Changes a group's weight and/or concurrency ceiling while jobs are running.
    pub fn set_group_budget(&self, group: GroupId, budget: GroupBudget) -> Result<(), SubmitError> {
        {
            let mut state = self.shared.lock();
            if state.shutdown {
                return Err(SubmitError::Shutdown);
            }
            state.budgets.insert(group, budget);
            let queued_keys: Vec<QueueKey> = state
                .queues
                .keys()
                .copied()
                .filter(|key| key.group == group)
                .collect();
            for (key, credit) in &mut state.credits {
                if key.group == group {
                    *credit = budget.shares;
                }
            }
            for key in queued_keys {
                state.credits.insert(key, budget.shares);
            }
        }
        self.shared.wake.notify_all();
        Ok(())
    }

    /// Current budget for a group.
    pub fn group_budget(&self, group: GroupId) -> GroupBudget {
        let state = self.shared.lock();
        Shared::budget(group, &state)
    }

    /// Stops submissions, drains accepted jobs and wakes every worker. Idempotent.
    pub fn shutdown(&self) -> Result<(), SubmitError> {
        {
            let mut state = self.shared.lock();
            state.shutdown = true;
        }
        self.shared.wake.notify_all();
        if self.is_current_worker() {
            return Ok(());
        }
        loop {
            let state = self.shared.lock();
            if state.finished_workers == self.shared.worker_count {
                return Ok(());
            }
            let (next, _) = self
                .shared
                .wake
                .wait_timeout(state, self.shared.config.park_timeout)
                .unwrap_or_else(|error| error.into_inner());
            drop(next);
        }
    }
}

/// A persistent pool. Dropping it shuts it down and joins every worker thread.
pub struct Runtime {
    handle: RuntimeHandle,
    workers: Vec<std::thread::JoinHandle<()>>,
}

impl Runtime {
    /// Builds the pool. In sequential mode no OS thread is created.
    pub fn new(config: RuntimeConfig) -> Result<Self, RuntimeError> {
        config.validate()?;
        let workers = config.resolved_workers();
        let shared = Arc::new(Shared::new(config.clone(), workers));
        let _ = shared.self_weak.set(Arc::downgrade(&shared));
        let mut threads: Vec<std::thread::JoinHandle<()>> = Vec::with_capacity(workers);
        for index in 0..workers {
            let worker_shared = Arc::clone(&shared);
            let thread = match std::thread::Builder::new()
                .name(format!("{}-{index}", config.thread_name))
                .spawn(move || {
                    WorkerLoop {
                        shared: worker_shared,
                        index,
                    }
                    .run()
                }) {
                Ok(thread) => thread,
                Err(error) => {
                    {
                        let mut state = shared.lock();
                        state.shutdown = true;
                    }
                    shared.wake.notify_all();
                    for worker in threads {
                        let _ = worker.join();
                    }
                    return Err(RuntimeError::Thread {
                        index,
                        message: error.to_string(),
                    });
                }
            };
            threads.push(thread);
        }
        Ok(Self {
            handle: RuntimeHandle::new(shared),
            workers: threads,
        })
    }

    /// Sequential fallback: no threads, inline execution in submission order.
    pub fn sequential() -> Result<Self, RuntimeError> {
        Self::new(RuntimeConfig::sequential())
    }

    /// Cloneable handle for nested jobs and external schedulers.
    pub fn handle(&self) -> RuntimeHandle {
        self.handle.clone()
    }
}

impl Deref for Runtime {
    type Target = RuntimeHandle;

    fn deref(&self) -> &Self::Target {
        &self.handle
    }
}

impl fmt::Debug for Runtime {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Runtime")
            .field("workers", &self.handle.total_workers())
            .field("sequential", &self.handle.is_sequential())
            .finish_non_exhaustive()
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        let _ = self.handle.shutdown();
        let owner = std::thread::current().id();
        for worker in self.workers.drain(..) {
            // A last Arc dropped inside a job must not join itself.
            if worker.thread().id() != owner {
                let _ = worker.join();
            } else {
                drop(worker);
            }
        }
    }
}

#[derive(Default)]
struct ScopeState {
    outstanding: Mutex<usize>,
    wake: Condvar,
    first_panic: Mutex<Option<String>>,
}

impl ScopeState {
    fn lock(&self) -> MutexGuard<'_, usize> {
        self.outstanding
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }

    fn submitted(&self) {
        *self.lock() += 1;
    }

    fn finished(&self) {
        {
            let mut outstanding = self.lock();
            *outstanding = outstanding.saturating_sub(1);
        }
        self.wake.notify_all();
    }

    fn record_panic(&self, message: String) {
        let mut first = self
            .first_panic
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if first.is_none() {
            *first = Some(message);
        }
    }

    fn take_panic(&self) -> Option<String> {
        self.first_panic
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
    }
}

struct ScopeFinish(Arc<ScopeState>);

impl Drop for ScopeFinish {
    fn drop(&mut self) {
        self.0.finished();
    }
}

/// Borrowed-data scope. The handle is deliberately neither `Send` nor `Sync`.
pub struct Scope<'scope> {
    runtime: &'scope RuntimeHandle,
    state: Arc<ScopeState>,
    marker: std::marker::PhantomData<*const ()>,
}

impl<'scope> Scope<'scope> {
    /// Runs `job` before [`RuntimeHandle::scope`] returns.
    pub fn spawn<F>(&self, job: F) -> Result<(), SubmitError>
    where
        F: FnOnce() + Send + 'scope,
    {
        self.spawn_with(TaskSpec::default(), job)
    }

    /// Runs `job` with declared task metadata.
    pub fn spawn_with<F>(&self, spec: TaskSpec, job: F) -> Result<(), SubmitError>
    where
        F: FnOnce() + Send + 'scope,
    {
        let state = self.state.clone();
        state.submitted();
        let finish = ScopeFinish(state.clone());
        let inner = state.clone();
        let erased: Box<dyn FnOnce() -> JobOutcome + Send + 'scope> = Box::new(move || {
            let result = panic::catch_unwind(AssertUnwindSafe(job));
            let failed = result.is_err();
            if let Err(payload) = result {
                inner.record_panic(panic_message(payload.as_ref()));
            }
            drop(finish);
            JobOutcome {
                failed,
                ..JobOutcome::default()
            }
        });
        // SAFETY: `ScopeFinish` decrements the counter on every completion path, and
        // `RuntimeHandle::scope` waits for zero before returning. The handle is !Send/!Sync,
        // so no job can be submitted after the wait. The Arc keeps this state alive.
        let call: JobCall = unsafe { std::mem::transmute(erased) };
        let signal = Signal::new();
        let policy = self.runtime.shared.config.submit_policy;
        // `finish` moves into `call`. If submission fails, the rejected call is dropped
        // immediately, which decrements the same counter exactly once.
        self.runtime
            .shared
            .submit_call(spec, signal, call, policy)
            .map(|_| ())
    }
}
