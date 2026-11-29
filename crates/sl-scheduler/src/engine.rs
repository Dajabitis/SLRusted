//! The policy engine. It turns declarations and measurements into an ordered admission list.
//!
//! Contract with the integrator:
//! - call [`AdaptiveScheduler::schedule`] once per decision opportunity with a snapshot of the
//!   owner queue and completions drained since the previous call;
//! - dispatch only [`Decision::admissions`] to the existing worker pool;
//! - apply budget/worker advisory values only at a safe execution boundary;
//! - merge task outputs in `Decision::admissions` order (`sequence`), never in completion order;
//! - keep the owner queue bounded; the engine reports overflow but cannot own the queue.
//!
//! The engine never calls `Instant::now()`, spawns a thread, touches game state or cancels work.

use std::collections::{BTreeMap, HashSet};

use crate::capacity::{CpuCapacity, EffectiveCapacity, ExternalCpuBudget};
use crate::cost::CostModel;
use crate::policy::{ControlContext, Controller, Health, PolicyConfig, PolicyMode};
use crate::types::{
    Admission, DeferReason, Deferral, Diagnostic, Fraction, Priority, SchedulerInput, SubsystemId,
    TaskId, TaskRequest, Timestamp, micros,
};

/// Number of deadline misses that saturates the pressure input in one decision window.
const PRESSURE_MISS_CAP: u64 = 4;
/// A task is aged after waiting longer than twice its measured cost (or twice the decision
/// interval while its cost is still unknown).
const AGING_COST_MULTIPLIER: u64 = 2;
/// A hard deadline closer than one measured cost is reported as at risk.
const DEADLINE_RISK_MULTIPLIER: u64 = 1;
/// Queue wait becomes full pressure only after eight measured costs. This leaves room for the
/// starvation guard (four costs) to act while health is still `Normal`.
const PRESSURE_WAIT_HORIZON_MULTIPLIER: u64 = 8;
/// Upper bound on forced admissions of starving optional tasks per window.
const MAX_STARVATION_ADMISSIONS: usize = 2;
/// Bounds the diagnostic vector; `Decision::suppressed_diagnostics` reports the remainder.
const MAX_DIAGNOSTICS: usize = 64;

/// Result of one policy pass. Every list is deterministic for the same inputs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Decision {
    pub at: Timestamp,
    pub admissions: Vec<Admission>,
    pub deferrals: Vec<Deferral>,
    pub diagnostics: Vec<Diagnostic>,
    pub budget_ns: u64,
    pub budget_fraction: Fraction,
    pub worker_quota: usize,
    pub mode: PolicyMode,
    pub health: Health,
    pub pressure: Fraction,
    pub overload_subsystem: Option<SubsystemId>,
    pub queue_limit_exceeded: bool,
    pub suppressed_diagnostics: usize,
}

impl Decision {
    #[must_use]
    pub fn admitted(&self, id: TaskId) -> bool {
        self.admissions.iter().any(|a| a.request.id == id)
    }
}

/// CPU budget and scheduling policy for one server instance.
pub struct AdaptiveScheduler {
    capacity: CpuCapacity,
    config: PolicyConfig,
    cost: CostModel,
    controller: Controller,
    last_schedule: Option<Timestamp>,
    last_decision: Option<Timestamp>,
    external: Option<ExternalCpuBudget>,
    pending_external: Option<ExternalCpuBudget>,
    pending_mode_change: Option<(PolicyMode, PolicyMode)>,
    overload_subsystem: Option<SubsystemId>,
}

impl AdaptiveScheduler {
    pub fn new(
        capacity: CpuCapacity,
        config: PolicyConfig,
        now: Timestamp,
    ) -> Result<Self, crate::types::ConfigError> {
        config.validate()?;
        let controller = Controller::new(config.mode, capacity, now, &config);
        Ok(Self {
            capacity,
            config,
            cost: CostModel::new(crate::policy::DEFAULT_COST_ALPHA),
            controller,
            last_schedule: None,
            last_decision: None,
            external: None,
            pending_external: None,
            pending_mode_change: None,
            overload_subsystem: None,
        })
    }

    #[must_use]
    pub const fn config(&self) -> &PolicyConfig {
        &self.config
    }

    #[must_use]
    pub const fn cost_model(&self) -> &CostModel {
        &self.cost
    }

    #[must_use]
    pub const fn mode(&self) -> PolicyMode {
        self.controller.mode()
    }

    #[must_use]
    pub const fn health(&self) -> Health {
        self.controller.health()
    }

    #[must_use]
    pub const fn budget_fraction(&self) -> Fraction {
        self.controller.fraction()
    }

    #[must_use]
    pub const fn worker_quota(&self) -> usize {
        self.controller.worker_quota()
    }

    /// Applies a new operator configuration. The owner must call this at a safe boundary
    /// (outside plugin dispatch, replication serialization and a damage commit).
    pub fn set_config(&mut self, config: PolicyConfig) -> Result<(), crate::types::ConfigError> {
        config.validate()?;
        if config.mode != self.config.mode {
            self.pending_mode_change = Some((self.config.mode, config.mode));
            self.controller
                .set_mode(config.mode, self.capacity, &config);
        }
        self.config = config;
        Ok(())
    }

    /// Publishes a host-coordinator budget. It is applied on the next decision boundary, never
    /// while a task is running. `None` removes the override.
    pub fn set_external_budget(&mut self, budget: Option<ExternalCpuBudget>) {
        self.pending_external = budget;
    }

    /// Produces an ordered admission plan. No task is started here.
    pub fn schedule(&mut self, input: SchedulerInput<'_>) -> Decision {
        let mut diagnostics = Vec::new();
        let regressed = self
            .last_schedule
            .is_some_and(|last| input.now.get() < last.get());
        if regressed {
            diagnostics.push(Diagnostic::ClockRegression {
                from: self.last_schedule.unwrap_or(input.now),
                to: input.now,
            });
        }
        self.last_schedule = Some(input.now);

        let decision_due = self
            .last_decision
            .is_none_or(|last| input.now.elapsed_since(last) >= self.config.decision_interval);
        if decision_due && !regressed {
            self.apply_pending_external(&mut diagnostics);
            self.emit_mode_change(&mut diagnostics);
            let effective = self.effective_capacity();
            for completion in input.completions {
                self.cost.observe(completion);
            }
            let (pressure, source, source_diagnostic) = self.measure_pressure(&input, effective);
            self.overload_subsystem = source;
            if let Some(diagnostic) = source_diagnostic {
                diagnostics.push(diagnostic);
            }
            let ctx = ControlContext {
                now: input.now,
                pressure,
                source,
                queue_len: input.queue.len(),
                lock_wait: input.lock_wait,
                capacity: effective,
                external: self.external,
                config: &self.config,
            };
            diagnostics.extend(self.controller.step(&ctx));
            self.last_decision = Some(input.now);
        } else if !regressed {
            // Completions still feed the cost model even if the controller is in cooldown:
            // measured cost must not wait for an actuator step.
            for completion in input.completions {
                self.cost.observe(completion);
            }
        }

        let effective = self.effective_capacity();
        let fraction = self.controller.fraction();
        let budget_ns = fraction.mul_u64(effective.budget_ns);
        let pressure = self.controller.last_pressure();

        let mut duplicates = HashSet::new();
        let mut ranked = Vec::with_capacity(input.queue.len());
        for (position, request) in input.queue.iter().enumerate() {
            if !duplicates.insert(request.id) {
                diagnostics.push(Diagnostic::DuplicateTask { id: request.id });
                ranked.push(AdmissionCandidate {
                    request: request.clone(),
                    rank: request.priority,
                    rank_value: request.priority.rank().min(3),
                    wait_ns: micros(request.wait(input.now)).saturating_mul(1_000),
                    reference_ns: self.reference_cost_ns(request),
                    position,
                    duplicate: true,
                });
                continue;
            }
            let (rank, wait_ns, reference_ns) = self.effective_priority(request, input.now);
            if rank != request.priority
                && let Some(deadline) = request.deadline
            {
                diagnostics.push(Diagnostic::DeadlineAtRisk {
                    id: request.id,
                    subsystem: request.subsystem,
                    remaining_micros: deadline.slack(input.now).as_micros().min(u64::MAX as u128)
                        as u64,
                });
            }
            ranked.push(AdmissionCandidate {
                request: request.clone(),
                rank,
                rank_value: rank.rank().min(3),
                wait_ns,
                reference_ns,
                position,
                duplicate: false,
            });
        }
        ranked.sort_by_key(candidate_key);

        let mut slots = if input.workers.busy > input.workers.total {
            diagnostics.push(Diagnostic::InvalidWorkerCount {
                total: input.workers.total,
                busy: input.workers.busy,
            });
            0
        } else {
            input.workers.free().min(self.controller.worker_quota())
        };
        if regressed {
            slots = 0;
        }

        let mut class_budget = [0u64; 4];
        for (index, &reserve) in self.config.priority_reserve.iter().enumerate() {
            class_budget[index] = reserve.mul_u64(budget_ns);
        }
        let mut class_spent = [0u64; 4];
        let mut subsystem_optional_spent = BTreeMap::new();
        let subsystem_cap = self.config.max_share_per_subsystem.mul_u64(budget_ns);
        let mut total_spent = 0u64;
        let mut probes = 0usize;
        let mut starvation_admissions = 0usize;
        let mut admissions = Vec::new();
        let mut deferrals = Vec::new();
        let queue_limit_exceeded = input.queue.len() > self.config.max_queue_depth;
        if queue_limit_exceeded {
            diagnostics.push(Diagnostic::QueueOverflow {
                depth: input.queue.len(),
                limit: self.config.max_queue_depth,
            });
        }

        // Mandatory work first: it is never dropped for a TPS metric, even during overload.
        for candidate in ranked.iter().filter(|c| c.request.mandatory) {
            self.admit_mandatory(
                candidate,
                &mut slots,
                budget_ns,
                &mut total_spent,
                &mut class_spent,
                &mut admissions,
                &mut deferrals,
                &mut diagnostics,
            );
        }

        for (queue_index, candidate) in ranked.iter().filter(|c| !c.request.mandatory).enumerate() {
            let reason = if candidate.duplicate {
                Some(DeferReason::DuplicateTaskId)
            } else if slots == 0 {
                Some(DeferReason::WorkerLimit)
            } else if self.controller.health() == Health::Emergency {
                Some(DeferReason::Emergency)
            } else if queue_limit_exceeded && queue_index >= self.config.max_queue_depth {
                Some(DeferReason::QueueOverflow)
            } else if self.controller.health() == Health::Degraded
                && candidate.request.priority == Priority::Background
            {
                Some(DeferReason::Degraded)
            } else {
                self.admit_optional(
                    candidate,
                    &mut slots,
                    budget_ns,
                    class_budget,
                    &mut class_spent,
                    subsystem_cap,
                    &mut subsystem_optional_spent,
                    &mut total_spent,
                    &mut probes,
                    &mut starvation_admissions,
                    &mut admissions,
                    &mut diagnostics,
                )
            };
            if let Some(reason) = reason {
                deferrals.push(Deferral {
                    id: candidate.request.id,
                    subsystem: candidate.request.subsystem,
                    reason,
                });
            }
        }

        admissions.sort_by(|a, b| {
            (
                a.effective_priority.rank(),
                a.request.deadline.map(|d| d.at.get()).unwrap_or(u64::MAX),
                a.request.priority.rank(),
                a.request.subsystem.get(),
                a.request.kind.get(),
                a.request.id.get(),
            )
                .cmp(&(
                    b.effective_priority.rank(),
                    b.request.deadline.map(|d| d.at.get()).unwrap_or(u64::MAX),
                    b.request.priority.rank(),
                    b.request.subsystem.get(),
                    b.request.kind.get(),
                    b.request.id.get(),
                ))
        });
        for (index, admission) in admissions.iter_mut().enumerate() {
            admission.sequence = index + 1;
        }

        let (diagnostics, suppressed) = cap_diagnostics(diagnostics);
        Decision {
            at: input.now,
            admissions,
            deferrals,
            diagnostics,
            budget_ns,
            budget_fraction: fraction,
            worker_quota: self.controller.worker_quota(),
            mode: self.controller.mode(),
            health: self.controller.health(),
            pressure,
            overload_subsystem: self.overload_subsystem,
            queue_limit_exceeded,
            suppressed_diagnostics: suppressed,
        }
    }

    fn effective_capacity(&self) -> EffectiveCapacity {
        self.capacity.effective(
            self.external,
            self.config.headroom,
            self.config.decision_interval,
        )
    }

    fn apply_pending_external(&mut self, diagnostics: &mut Vec<Diagnostic>) {
        if self.pending_external == self.external {
            return;
        }
        self.external = self.pending_external;
        if let Some(budget) = self.external {
            diagnostics.push(Diagnostic::ExternalBudget {
                revision: budget.revision,
                fraction: budget.fraction,
            });
        }
    }

    fn emit_mode_change(&mut self, diagnostics: &mut Vec<Diagnostic>) {
        if let Some((from, to)) = self.pending_mode_change.take() {
            diagnostics.push(Diagnostic::ModeChanged { from, to });
        }
    }

    fn reference_cost_ns(&self, request: &TaskRequest) -> u64 {
        self.cost.known_ns(request.kind).unwrap_or_else(|| {
            micros(self.config.decision_interval)
                .saturating_mul(1_000)
                .max(1)
        })
    }

    fn effective_priority(&self, request: &TaskRequest, now: Timestamp) -> (Priority, u64, u64) {
        let wait_ns = micros(request.wait(now)).saturating_mul(1_000);
        let reference_ns = self.reference_cost_ns(request);
        let mut rank = request.priority.rank();
        if wait_ns >= reference_ns.saturating_mul(AGING_COST_MULTIPLIER) {
            rank = rank.saturating_sub(1);
        }
        if let Some(deadline) = request.deadline {
            let slack_ns = micros(deadline.slack(now)).saturating_mul(1_000);
            let risk = slack_ns <= reference_ns.saturating_mul(DEADLINE_RISK_MULTIPLIER);
            if risk {
                if deadline.is_hard() && request.mandatory {
                    rank = 0;
                } else {
                    rank = rank.saturating_sub(1);
                }
            }
        }
        if !request.mandatory {
            rank = rank.max(1);
        }
        (
            Priority::from_rank(rank).unwrap_or(Priority::Background),
            wait_ns,
            reference_ns,
        )
    }

    fn measure_pressure(
        &self,
        input: &SchedulerInput<'_>,
        effective: EffectiveCapacity,
    ) -> (Fraction, Option<SubsystemId>, Option<Diagnostic>) {
        let window_ns = effective.budget_ns.max(1);
        let tick_ns = micros(input.tick_duration).saturating_mul(1_000);
        let tick_pressure = Fraction::from_ratio(tick_ns, window_ns);
        let miss_pressure = Fraction::from_ratio(
            input.deadline_misses.min(PRESSURE_MISS_CAP as u32) as u64,
            PRESSURE_MISS_CAP,
        );
        let mut wait_pressure = Fraction::ZERO;
        let mut sources: BTreeMap<SubsystemId, (u64, u64, u64)> = BTreeMap::new();

        for completion in input.completions {
            let duration_ns = micros(completion.duration).saturating_mul(1_000);
            let wait_ns = micros(completion.wait).saturating_mul(1_000);
            let measured = self.cost.known_ns(completion.kind).unwrap_or(duration_ns);
            let overrun_ns = duration_ns.saturating_sub(measured);
            let entry = sources.entry(completion.subsystem).or_default();
            entry.0 = entry.0.saturating_add(overrun_ns);
            entry.1 = entry.1.saturating_add(wait_ns);
            entry.2 = entry.2.saturating_add(1);
            let wait_horizon = duration_ns
                .max(1)
                .saturating_mul(PRESSURE_WAIT_HORIZON_MULTIPLIER);
            wait_pressure = wait_pressure.max(Fraction::from_ratio(wait_ns, wait_horizon));
        }

        for request in input.queue {
            let wait_ns = micros(request.wait(input.now)).saturating_mul(1_000);
            let cost_ns = self.reference_cost_ns(request);
            let entry = sources.entry(request.subsystem).or_default();
            entry.1 = entry.1.saturating_add(wait_ns);
            if wait_ns > 0 {
                let wait_horizon = cost_ns.saturating_mul(PRESSURE_WAIT_HORIZON_MULTIPLIER);
                wait_pressure = wait_pressure.max(Fraction::from_ratio(wait_ns, wait_horizon));
            }
        }

        let queue_pressure =
            Fraction::from_ratio(input.queue.len() as u64, self.config.max_queue_depth as u64);
        let pressure = tick_pressure
            .max(miss_pressure)
            .max(wait_pressure)
            .max(queue_pressure);

        let mut overload = None;
        let mut best_score = 0u64;
        for (&subsystem, &(overrun_ns, wait_ns, samples)) in &sources {
            // Bias by measured overrun first, then accumulated wait; id tie-break is stable.
            let score = overrun_ns.saturating_add(wait_ns / samples.max(1));
            if score > best_score {
                best_score = score;
                overload = Some((subsystem, overrun_ns, wait_ns));
            }
        }
        let source = overload.map(|(subsystem, _, _)| subsystem);
        let diagnostic = if pressure >= self.config.enter_pressure {
            overload.map(
                |(subsystem, overrun_ns, wait_ns)| Diagnostic::OverloadSource {
                    subsystem,
                    overrun_ns,
                    wait_ns,
                },
            )
        } else {
            None
        };
        (pressure, source, diagnostic)
    }

    #[allow(clippy::too_many_arguments)]
    fn admit_mandatory(
        &self,
        candidate: &AdmissionCandidate,
        slots: &mut usize,
        budget_ns: u64,
        total_spent: &mut u64,
        class_spent: &mut [u64; 4],
        admissions: &mut Vec<Admission>,
        deferrals: &mut Vec<Deferral>,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        if candidate.duplicate {
            deferrals.push(Deferral {
                id: candidate.request.id,
                subsystem: candidate.request.subsystem,
                reason: DeferReason::DuplicateTaskId,
            });
            return;
        }
        if *slots == 0 {
            deferrals.push(Deferral {
                id: candidate.request.id,
                subsystem: candidate.request.subsystem,
                reason: DeferReason::WorkerLimit,
            });
            return;
        }
        let estimated_ns = self.cost.known_ns(candidate.request.kind).unwrap_or(0);
        let remaining = budget_ns.saturating_sub(*total_spent);
        if estimated_ns > remaining {
            diagnostics.push(Diagnostic::MandatoryOverrun {
                id: candidate.request.id,
                subsystem: candidate.request.subsystem,
                estimated_ns: estimated_ns.saturating_sub(remaining),
            });
        }
        *slots -= 1;
        *total_spent = total_spent.saturating_add(estimated_ns);
        class_spent[candidate.rank_value] =
            class_spent[candidate.rank_value].saturating_add(estimated_ns);
        admissions.push(Admission {
            request: candidate.request.clone(),
            effective_priority: candidate.rank,
            estimated_ns,
            sequence: 0,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn admit_optional(
        &self,
        candidate: &AdmissionCandidate,
        slots: &mut usize,
        budget_ns: u64,
        class_budget: [u64; 4],
        class_spent: &mut [u64; 4],
        subsystem_cap: u64,
        subsystem_spent: &mut BTreeMap<SubsystemId, u64>,
        total_spent: &mut u64,
        probes: &mut usize,
        starvation_admissions: &mut usize,
        admissions: &mut Vec<Admission>,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Option<DeferReason> {
        let subsystem = candidate.request.subsystem;
        let spent = subsystem_spent.get(&subsystem).copied().unwrap_or(0);
        if spent >= subsystem_cap {
            return Some(DeferReason::SubsystemCap);
        }
        let estimated_ns = match self.cost.known_ns(candidate.request.kind) {
            Some(cost) => cost,
            None => {
                if *probes >= self.config.max_unknown_probes {
                    return Some(DeferReason::UnknownCostProbeLimit);
                }
                *probes += 1;
                diagnostics.push(Diagnostic::UnknownCostProbe {
                    id: candidate.request.id,
                    kind: candidate.request.kind,
                });
                0
            }
        };
        let class_remaining =
            class_budget[candidate.rank_value].saturating_sub(class_spent[candidate.rank_value]);
        let total_remaining = budget_ns.saturating_sub(*total_spent);
        let starving = candidate.wait_ns
            >= candidate
                .reference_ns
                .saturating_mul(AGING_COST_MULTIPLIER.saturating_mul(2))
            && self.controller.health() == Health::Normal
            && *starvation_admissions < MAX_STARVATION_ADMISSIONS;
        if estimated_ns > 0
            && (class_remaining < estimated_ns || total_remaining < estimated_ns)
            && !starving
        {
            return Some(DeferReason::BudgetExhausted);
        }
        if starving && estimated_ns > 0 {
            *starvation_admissions += 1;
            diagnostics.push(Diagnostic::StarvationGuard {
                id: candidate.request.id,
                subsystem,
                wait_micros: micros_from_ns(candidate.wait_ns),
            });
        }
        *slots -= 1;
        *total_spent = total_spent.saturating_add(estimated_ns);
        class_spent[candidate.rank_value] =
            class_spent[candidate.rank_value].saturating_add(estimated_ns);
        subsystem_spent.insert(subsystem, spent.saturating_add(estimated_ns));
        admissions.push(Admission {
            request: candidate.request.clone(),
            effective_priority: candidate.rank,
            estimated_ns,
            sequence: 0,
        });
        None
    }
}

#[derive(Clone, Debug)]
struct AdmissionCandidate {
    request: TaskRequest,
    rank: Priority,
    rank_value: usize,
    wait_ns: u64,
    reference_ns: u64,
    position: usize,
    duplicate: bool,
}

fn candidate_key(candidate: &AdmissionCandidate) -> (usize, u64, usize, u16, u16, u64, usize) {
    (
        candidate.rank_value,
        candidate
            .request
            .deadline
            .map(|d| d.at.get())
            .unwrap_or(u64::MAX),
        candidate.request.priority.rank(),
        candidate.request.subsystem.get(),
        candidate.request.kind.get(),
        candidate.request.id.get(),
        candidate.position,
    )
}

fn micros_from_ns(ns: u64) -> u64 {
    ns / 1_000
}

fn cap_diagnostics(diagnostics: Vec<Diagnostic>) -> (Vec<Diagnostic>, usize) {
    let suppressed = diagnostics.len().saturating_sub(MAX_DIAGNOSTICS);
    let mut kept = diagnostics;
    kept.truncate(MAX_DIAGNOSTICS);
    (kept, suppressed)
}
