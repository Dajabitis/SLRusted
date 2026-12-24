# SLForge Benchmark Suite — Build Queue

Updated: 2026-12-23 (Stage 4 production integration)

Priority note: NextGen Stage 3 `Q-01..Q-06` and DX `Q-DX-03..Q-DX-06` have been executed and
accepted at their bounded scopes. The benchmark workstream remains **NOT READY**; preparation is
complete but independent review is not started and every pair is NOT COMPARABLE. Stage 4 was
static-only and the heavy slot was released to Sem. No benchmark build/test/run has been started.
This file schedules work; it does not claim any heavy job ran.

| Gate | Work | State |
|---|---|---|
| Q-B-01 | Isolated worktree/branch from b9e60ccf; Stage 3/DX immutable; D: free space. | **PASS (Lead)** — branch `feature/slforge-bench`. |
| Q-B-02 | Prepare six roles, shared defaults, architecture, methodology, scenario policy. | **PASS (preparation)** — baseline, shared defaults, architecture, methodology and all four domain artifacts present; independent review role not started. |
| Q-B-03 | Domain harnesses and fixed-input manifests (event, interop, scheduler, lifecycle), with all scenarios NOT RUN. | **PASS (static) / NOT RUN** — 4 manifests, 23 cases, every case NOT RUN and NOT COMPARABLE; no harness built. |
| Q-B-04 | Reporting: machine-readable schema, validation, p50/p95/p99, throughput, allocations, regression checks, synthetic-only tests. | **DELIVERED (static)** — `benchmarks/reporting/` schema, CLI, 29 synthetic-only tests; `docs/bench/REPORTING.md`. |
| Q-B-05 | Static contract checks: no production edits, JSON validity, all scenarios NOT RUN, no invented numbers, harness output/CLI consistency. | **PARTIAL (static)** — manifests/schema parsed, manifest guard reports 0 MEASURED, no production edits; C# harnesses not compiled and their CLIs not executed. |
| Q-B-06 | Reporting-tool unit tests on synthetic data only (no benchmark execution). | **PASS (static)** — 29 tests passed on synthetic fixtures, clearly not evidence. |
| Q-B-07 | Independent review of methodology, reproducibility and anti-inflation controls. | **NOT STARTED** — prepared package awaits review. |
| Q-B-08 | Build all benchmark harnesses in Release on an open slot (after Q-B-03..Q-B-07 are ready). | **QUEUED / NOT RUN** — heavy; not ready. |
| Q-B-09 | Execute cold and warm matrices for legacy/NextGen on identical inputs. | **QUEUED / NOT RUN** — heavy; blocked by NOT COMPARABLE pairs. |
| Q-B-10 | Validate raw results, compute reports and check regressions against a recorded baseline. | **QUEUED / NOT RUN** — needs measured data. |
| Q-B-11 | Independent review of actual run artifacts and environment equivalence. | **QUEUED / NOT RUN** — needs Q-B-09/Q-B-10. |
| Q-B-12 | Local commit on `feature/slforge-bench`; no push/merge/release. | **DONE** — local commit `7f63220e`; no push, merge or release. Subsequent local commits remain local-only. |

## Explicit priority marker

NextGen and DX gates are complete. The benchmark still must not build or run until Q-B-07
independent review accepts the prepared package. Even after a slot opens, Q-B-09 cannot start
while event, interop, scheduler and lifecycle pairs are NOT COMPARABLE; a real paired boundary or
reviewed adapter is required first. If a slot opens later, the Lead records the exact reserved
environment, commit, command and output path in a new run entry before starting.

Benchmark runs remain prohibited for this acceptance increment; no numbers may be reported.
