# SLForge Benchmark Suite — Acceptance

Updated: 2026-12-23 (Stage 4 production integration)

## Current verdict

**PREPARATION COMPLETE, NOT READY / NOT ACCEPTED.** All four benchmark domains now have a
harness project, a fixed-input `NOT RUN` scenario manifest and a README, and the reporting
schema/tool/tests and reporting protocol are present. The independent benchmark review has not
started.

Every scenario remains **NOT RUN** and **NOT COMPARABLE**. No benchmark was compiled, executed,
or measured; no performance result, improvement, regression or speedup is claimed, and there are
no measured samples in this tree.

Stage 3 and DX are accepted at their bounded scopes. That does not execute or accept any
benchmark gate. The heavy slot released to Sem is **not** used by this direction.

## Acceptance criteria (preparation scope)

| # | Criterion | State |
|---|---|---|
| B1 | Separate worktree/branch from DX checkpoint `b9e60ccf`; production runtime, Stage 3 and DX untouched. | **PASS (Lead)** — branch `feature/slforge-bench`; no production edits. |
| B2 | Six agents: Event, Interop, Scheduler, Lifecycle, Reporting, Independent Review. | **PARTIAL** — Event/Interop/Scheduler/Reporting artifacts delivered in Stage 4 by `dx-cli` (task-50) on top of the earlier notes; independent review not started. |
| B3 | Event scenarios: dispatch, subscribe/revoke, cancellation, handler-count scaling; legacy/NextGen on identical inputs. | **DELIVERED (static), NOT RUN / NOT COMPARABLE** — harness + 6-case manifest (`benchmarks/event/`); legacy dispatch is internal/host-owned. |
| B4 | Interop scenarios: Rust/C# transitions, marshalling, serialization, allocations; no surrogate targets. | **DELIVERED (static), NOT RUN / NOT COMPARABLE** — harness + 4-case manifest (`benchmarks/interop/`); no NextGen ABI/wire counterpart. |
| B5 | Scheduler scenarios: timers, queues, mass cancellation, unload and load. | **DELIVERED (static), NOT RUN / NOT COMPARABLE** — harness + 6-case manifest (`benchmarks/scheduler/`); legacy scheduler drain is internal. |
| B6 | Lifecycle scenarios: load, reload, unload, resource release and leak checks. | **DELIVERED (static), NOT RUN / NOT COMPARABLE** — harness + 7-case manifest; canonical digest aligned. |
| B7 | Methodology fixes cold/warm phases, JIT warmup, GC control, fixed configs, process isolation and identical inputs; every runnable case is NOT RUN. | **PASS (documented)** — methodology and shared defaults present; no case has run. |
| B8 | Reporting handles machine-readable results, comparisons, p50/p95/p99, throughput, allocations and regression detection; rejects unrun/invalid data. | **DELIVERED (static), NO REPORTABLE DATA** — schema, `bench_report.py`, synthetic-only tests and `docs/bench/REPORTING.md`; refuses NOT RUN/INVALID. |
| B9 | No invented performance numbers; tests, if any, use clearly marked synthetic data. | **PASS (static)** — no numeric benchmark results exist; reporting tests use synthetic fixtures only. |
| B10 | Independent review PASS; methodology reproducibility and anti-inflation controls checked. | **NOT STARTED** — no independent review yet. |
| B11 | Heavy builds and load runs not started; queue priorities recorded and heavy gates remain queued. | **PASS** — no benchmark build, test, run, game or server; heavy gates NOT RUN. |
| B12 | Local commit only; no push/merge/release; status docs and queue final. | **DONE** — local commit `7f63220e` on `feature/slforge-bench`; no push, merge or release. Subsequent local commits remain local-only. |

## Static verification performed

- Python reporting unit tests (synthetic fixtures only): **29 passed**.
- Manifest static guard: **4 manifests, 23 cases, 0 MEASURED**.
- JSON manifests and the raw-result schema parsed successfully.
- No C# harness was compiled; source and project references were reviewed statically only.
- No benchmark measurement was produced.

## Non-claims

- No benchmark has been run; no latency, throughput or allocation figures exist.
- No legacy-vs-NextGen speedup or comparability is implied by scenario existence; every pair is
  explicitly NOT COMPARABLE.
- No production `.NET`/Rust runtime was modified or built by this direction.
- No game/server was launched.
- The NextGen and DX bounded acceptances do not extend to the Benchmark Suite.
