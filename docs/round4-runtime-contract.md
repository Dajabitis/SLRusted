# Round 4 runtime execution contract — proposal

Baseline: `572d7bb1f0ab8d1851190f61cbe0ec9d6c4694cf`. This is a review proposal, not a new implemented API. Shared API or call-site changes require the owner review described in `round4-handoff.md`.

* The game thread exclusively owns authoritative `Session`, `World`, transport, lifecycle and commit order. Workers receive immutable snapshots and disjoint output slots. A scope must drain accepted work, including during unwind, before borrowed inputs or outputs can be mutated or dropped.
* The dependency graph owner establishes resource conflicts, dependencies and stable commit order before submission. `TaskSpec` declarations do not cause the worker pool to enforce a DAG. Completion order is never authoritative order.
* Tag prepared work with the relevant world identity, generation/incarnation and revisions. Validate coverage and stamps at the owner before applying results. On mismatch, rejection, panic or incomplete output, discard the affected preparation and use the existing authoritative sequential path. Never expose partially written results as complete.
* Mandatory work cannot disappear when the bounded task or byte queue, budget, or scheduler admission rejects it. Opportunistic work may be discarded only when its existing caller has a correct sequential path. Do not retain borrowed results beyond the scope or create an unbounded retry queue.
* One CPU budget includes the game thread, the shared pool, Rapier and other concurrent execution. A quota describes admission, not guaranteed CPU time. No subsystem may create an independent executor without integration review. Owner assistance needs an explicit accounting rule and must not silently add an extra CPU to an already full quota.
* Dynamic admission requires measured cost and dispatch/barrier overhead by workload and size; unknown or stale estimates must have a safe fallback. A crossover measured with synthetic work is not a production threshold. Changes must preserve fixed simulation and network rates.

## Monitor data and gaps

`RuntimeHandle::stats()` exposes instantaneous active, parked and total workers, queue depth/estimated bytes, and cumulative submitted, executed, rejected, queue-wait, execution and idle wall-time counters. Snapshots are not atomic across all fields. Calculate rates from counter deltas over a monotonic interval; do not present cumulative counts as current utilization. Execution time includes inline work and is wall time, not per-worker CPU utilization; nested work can overlap. Idle time also has defined accounting limits. It is not valid to subtract these aggregates from capacity to obtain reliable CPU usage.

`TickRuntime` keeps aggregate parallel/fallback batch counts and the last scheduler decision, but does not publish per-reason fallback counts or owner barrier wait. The scheduler sees the previous frame, an assumed empty worker snapshot at scoped entry, and zero lock wait; these are not measured live contention. Reliable per-worker CPU, queue high-water marks, separate submit/barrier/owner-assist time, admission and fallback reasons, and Rapier usage need a reviewed instrumentation contract. Such signals must distinguish gauges, counters and durations, specify units and inclusion rules, and avoid adding synchronization to the hot path without measured cost.

## Integration checklist

Compare identical ordered results and lifecycle/stamp failures against sequential execution. Include queue-full, byte-budget, shutdown and panic paths. Test 2/4/6 workers and 60/120/255 TPS under small, medium and large real workloads; report p50/p95/p99, owner wait, queueing, worker and process CPU and deterministic fingerprints. Run isolated repeated paired baselines, record competing load and reject contaminated samples. Include separately measured instrumentation overhead and a reproducible fallback reason breakdown before adopting thresholds.
