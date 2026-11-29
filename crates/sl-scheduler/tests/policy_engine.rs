//! Integration tests for the public slice of the adaptive policy engine.
//!
//! They exercise `AdaptiveScheduler` only through its owner-facing API: no threads, no wall
//! clock and no background work are involved.

use std::time::Duration;

use sl_scheduler::{
    AdaptiveScheduler, Completion, ControlBounds, CpuCapacity, DeferReason, Diagnostic,
    ExternalCpuBudget, FixedPolicy, Fraction, Health, PolicyConfig, PolicyMode, Priority,
    SchedulerInput, SubsystemId, TaskId, TaskKind, TaskRequest, Timestamp, WorkerSnapshot,
};

const SUBSYSTEM: SubsystemId = SubsystemId::new(1);
const KIND_A: TaskKind = TaskKind::new(10);
const KIND_B: TaskKind = TaskKind::new(11);

fn t(micros: u64) -> Timestamp {
    Timestamp::from_micros(micros)
}

fn task(
    id: u64,
    priority: Priority,
    kind: TaskKind,
    mandatory: bool,
    enqueued_at: Timestamp,
) -> TaskRequest {
    TaskRequest {
        id: TaskId::new(id),
        subsystem: SUBSYSTEM,
        kind,
        priority,
        mandatory,
        deadline: None,
        enqueued_at,
    }
}

fn completion(id: u64, kind: TaskKind, duration: Duration) -> Completion {
    Completion {
        id: TaskId::new(id),
        subsystem: SUBSYSTEM,
        kind,
        duration,
        wait: Duration::ZERO,
    }
}

fn input<'a>(
    now: Timestamp,
    queue: &'a [TaskRequest],
    completions: &'a [Completion],
    workers: WorkerSnapshot,
) -> SchedulerInput<'a> {
    SchedulerInput {
        now,
        queue,
        completions,
        workers,
        tick_duration: Duration::ZERO,
        deadline_misses: 0,
        lock_wait: Duration::ZERO,
    }
}

fn scheduler(config: PolicyConfig, capacity: CpuCapacity) -> AdaptiveScheduler {
    AdaptiveScheduler::new(capacity, config, t(0)).expect("default policy config must validate")
}

fn ids(decision: &sl_scheduler::Decision) -> Vec<u64> {
    let mut ids: Vec<u64> = decision
        .admissions
        .iter()
        .map(|admission| admission.request.id.get())
        .collect();
    ids.sort_unstable();
    ids
}

#[test]
fn identical_histories_produce_identical_decisions() {
    let config = PolicyConfig::default();
    let capacity = CpuCapacity::new(4, 4_000_000);
    let mut first = scheduler(config, capacity);
    let mut second = scheduler(config, capacity);

    let now = t(50_000);
    let queue = [
        task(1, Priority::Critical, KIND_A, true, now),
        task(2, Priority::High, KIND_B, false, now),
        task(3, Priority::Background, KIND_A, false, now),
    ];
    let completions = [completion(10, KIND_A, Duration::from_millis(2))];
    let workers = WorkerSnapshot::new(4, 0);

    let one = first.schedule(input(now, &queue, &completions, workers));
    let two = second.schedule(input(now, &queue, &completions, workers));
    assert_eq!(one, two);
}

#[test]
fn splitting_a_queue_at_the_same_timestamp_keeps_the_same_admission_set() {
    let config = PolicyConfig::default();
    let capacity = CpuCapacity::new(4, 4_000_000);
    let now = t(0);
    let workers = WorkerSnapshot::new(4, 0);
    let first_task = task(1, Priority::High, KIND_A, false, now);
    let second_task = task(2, Priority::Normal, KIND_B, false, now);

    let mut single = scheduler(config, capacity);
    let combined = single.schedule(input(
        now,
        &[first_task.clone(), second_task.clone()],
        &[],
        workers,
    ));

    let mut split = scheduler(config, capacity);
    let part_one = split.schedule(input(now, &[first_task], &[], workers));
    let part_two = split.schedule(input(now, &[second_task], &[], workers));

    let mut split_ids = ids(&part_one);
    split_ids.extend(ids(&part_two));
    split_ids.sort_unstable();
    assert_eq!(ids(&combined), split_ids);
}

#[test]
fn mandatory_work_is_admitted_even_when_its_cost_overruns_the_budget() {
    let mut engine = scheduler(PolicyConfig::default(), CpuCapacity::new(1, 1_000_000));
    let mandatory = task(1, Priority::High, KIND_A, true, t(0));
    let optional = task(2, Priority::Normal, KIND_B, false, t(0));
    let completions = [completion(10, KIND_A, Duration::from_millis(100))];
    let workers = WorkerSnapshot::new(1, 0);

    let decision = engine.schedule(SchedulerInput {
        deadline_misses: 4,
        ..input(
            t(50_000),
            &[mandatory.clone(), optional],
            &completions,
            workers,
        )
    });

    assert_eq!(decision.health, Health::Emergency);
    assert!(decision.admitted(mandatory.id));
    assert!(!decision.deferrals.iter().any(|d| d.id == mandatory.id));
    assert!(decision.diagnostics.iter().any(
        |diagnostic| matches!(diagnostic, Diagnostic::MandatoryOverrun { id, .. } if *id == mandatory.id)
    ));
}

#[test]
fn starvation_guard_admits_an_old_task_whose_class_budget_is_spent() {
    let mut engine = scheduler(PolicyConfig::default(), CpuCapacity::new(4, 4_000_000));
    let now = t(200_000);
    let recent = task(1, Priority::High, KIND_A, false, now);
    let old = task(2, Priority::High, KIND_B, false, t(120_000));
    let completions = [
        completion(10, KIND_A, Duration::from_millis(30)),
        completion(11, KIND_B, Duration::from_millis(20)),
    ];
    let workers = WorkerSnapshot::new(4, 0);

    let decision = engine.schedule(input(now, &[recent, old.clone()], &completions, workers));

    assert_eq!(decision.health, Health::Normal);
    assert!(decision.admitted(old.id));
    assert!(decision.diagnostics.iter().any(
        |diagnostic| matches!(diagnostic, Diagnostic::StarvationGuard { id, .. } if *id == old.id)
    ));
}

#[test]
fn measured_cost_replaces_bounded_unknown_cost_probes() {
    let config = PolicyConfig {
        max_unknown_probes: 1,
        ..PolicyConfig::default()
    };
    let mut engine = scheduler(config, CpuCapacity::new(4, 4_000_000));
    let workers = WorkerSnapshot::new(4, 0);
    let now_one = t(50_000);
    let queue_one: Vec<_> = (1..=4)
        .map(|id| task(id, Priority::High, KIND_A, false, now_one))
        .collect();

    let first = engine.schedule(input(now_one, &queue_one, &[], workers));
    assert_eq!(first.admissions.len(), 1);
    assert_eq!(first.admissions[0].estimated_ns, 0);
    assert_eq!(
        first
            .deferrals
            .iter()
            .filter(|d| d.reason == DeferReason::UnknownCostProbeLimit)
            .count(),
        3
    );
    assert!(
        first
            .diagnostics
            .iter()
            .any(|d| matches!(d, Diagnostic::UnknownCostProbe { .. }))
    );

    let now_two = t(100_000);
    let queue_two: Vec<_> = (1..=4)
        .map(|id| task(id, Priority::High, KIND_A, false, now_two))
        .collect();
    let completions = [completion(10, KIND_A, Duration::from_millis(60))];

    let second = engine.schedule(input(now_two, &queue_two, &completions, workers));
    assert!(second.admissions.is_empty());
    assert_eq!(second.deferrals.len(), 4);
    assert!(
        second
            .deferrals
            .iter()
            .all(|d| d.reason == DeferReason::BudgetExhausted)
    );
}

#[test]
fn external_budget_is_applied_at_the_decision_boundary() {
    let mut engine = scheduler(PolicyConfig::default(), CpuCapacity::new(4, 4_000_000));
    let workers = WorkerSnapshot::new(4, 0);
    let before = engine.schedule(input(t(0), &[], &[], workers));

    engine.set_external_budget(Some(
        ExternalCpuBudget::share(Fraction::from_percent(50), 7)
            .expect("non-zero share must validate"),
    ));
    let early = engine.schedule(input(t(10_000), &[], &[], workers));
    assert!(
        !early
            .diagnostics
            .iter()
            .any(|d| matches!(d, Diagnostic::ExternalBudget { .. }))
    );

    let after = engine.schedule(input(t(50_000), &[], &[], workers));
    assert!(
        after
            .diagnostics
            .iter()
            .any(|d| matches!(d, Diagnostic::ExternalBudget { revision: 7, .. }))
    );
    assert_eq!(after.budget_ns, before.budget_ns / 2);
}

#[test]
fn fixed_and_bounded_hybrid_modes_are_reported_to_the_owner() {
    let fixed = PolicyConfig {
        mode: PolicyMode::Fixed,
        fixed: FixedPolicy {
            worker_quota: 2,
            fraction: Fraction::from_permille(600),
        },
        ..PolicyConfig::default()
    };
    let mut engine = scheduler(fixed, CpuCapacity::new(4, 4_000_000));
    let decision = engine.schedule(SchedulerInput {
        deadline_misses: 4,
        ..input(t(50_000), &[], &[], WorkerSnapshot::new(4, 0))
    });
    assert_eq!(decision.mode, PolicyMode::Fixed);
    assert_eq!(decision.budget_fraction, Fraction::from_permille(600));
    assert_eq!(decision.worker_quota, 2);
    assert_eq!(decision.health, Health::Emergency);

    let hybrid = PolicyConfig {
        mode: PolicyMode::BoundedHybrid,
        hybrid_bounds: ControlBounds {
            max_workers: 2,
            max_fraction: Fraction::from_permille(500),
            ..ControlBounds::default()
        },
        ..PolicyConfig::default()
    };
    let mut engine = scheduler(hybrid, CpuCapacity::new(8, 8_000_000));
    let decision = engine.schedule(SchedulerInput {
        deadline_misses: 4,
        ..input(t(50_000), &[], &[], WorkerSnapshot::new(8, 0))
    });
    assert_eq!(decision.mode, PolicyMode::BoundedHybrid);
    assert!(decision.budget_fraction <= Fraction::from_permille(500));
    assert!(decision.worker_quota <= 2);
}

#[test]
fn clock_regression_never_dispatches_work() {
    let mut engine = scheduler(PolicyConfig::default(), CpuCapacity::new(4, 4_000_000));
    let queue = [task(1, Priority::High, KIND_A, false, t(0))];
    let workers = WorkerSnapshot::new(4, 0);

    let forward = engine.schedule(input(t(2_000), &queue, &[], workers));
    assert!(!forward.admissions.is_empty());

    let backward = engine.schedule(input(t(1_500), &queue, &[], workers));
    assert!(backward.admissions.is_empty());
    assert!(
        backward
            .diagnostics
            .iter()
            .any(|d| matches!(d, Diagnostic::ClockRegression { .. }))
    );
}
