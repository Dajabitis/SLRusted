# SLForge Benchmark Suite — Decisions

Updated: 2026-12-23 (Stage 4 production integration)

| ID | Decision | Rationale / state |
|---|---|---|
| D-B-001 | Use standalone .NET console harnesses, not BenchmarkDotNet or other packages. | Avoids package downloads/build weight in a frozen slot; keeps the raw protocol auditable. Limitation: no external benchmark framework validation. Still **NOT RUN**. |
| D-B-002 | All preparation only; every scenario stays **NOT RUN** until the heavy slot opens. | User constraint; Sem holds the slot. Completed cases get `MEASURED` only with real raw samples. |
| D-B-003 | Do not modify production access modifiers to expose internals for benchmarking. If no real callable boundary exists for a lane, mark the pair **NOT COMPARABLE**. | Protects runtime; avoids manufactured/surrogate comparisons. |
| D-B-004 | One process per `(case, lane, phase)`; cold uses zero warmup, warm uses fixed warmup. | Isolates JIT/first-call effects and cross-lane contamination. |
| D-B-005 | Reporting must reject unrun/invalid/mismatched comparisons and never invent samples. | Prevents NOT RUN or synthetic unit-test data from becoming performance claims. |
| D-B-006 | Score future heavy work in order: Stage 3 Q-02..Q-06, DX Q-DX-03..06, then benchmark suite. | Explicit user priority. |
| D-B-007 | Branch `feature/slforge-bench` from accepted DX checkpoint `b9e60ccf`; Stage 3 `27a03f93` stays untouched. | New direction must not alter accepted artifacts. |
| D-B-008 | Do not commit game data, private captures, secrets, logs or result baselines with private data. | Existing repository rules; synthetic inputs only. |
| D-B-009 | No push, merge, tag or release; local commit on the benchmark branch only. | User constraint. |
| D-B-010 | After Stage 3 and DX accepted at their bounded scopes, keep the benchmark **NOT READY / NOT RUN** and do not start heavy gates. | Event, interop, scheduler and reporting are incomplete; only lifecycle is prepared. The priority slot is no longer the blocker. No benchmark number is claimed. Stage 4 note: preparation is now complete, but the heavy gate stays closed pending independent review and real paired boundaries. |
| D-B-011 | Use one canonical inputs digest across C# harnesses and the Python reporting tool: SHA-256 over UTF-8 compact JSON with object keys sorted ascending ordinal and no insignificant whitespace. | Prevents a lane or report from silently hashing the same inputs differently; replaces the lifecycle harness's earlier non-canonical digest. |
| D-B-012 | Classify every event, interop, scheduler and lifecycle pair **NOT COMPARABLE** in the Stage 4 preparation. | Legacy event dispatch, legacy scheduler drain and host-owned interop ingress have no public standalone paired boundary; NextGen has no lifecycle managed load/reload, ABI/wire counterpart, and no reviewed adapter exists. Surrogates are prohibited (D-B-003). |
| D-B-013 | Stage 4 is static-only: Python reporting tests with synthetic fixtures and static manifest/JSON checks are permitted; no .NET/Cargo build, benchmark run or measurement is permitted. | User constraint; the heavy slot was released to Sem. Synthetic fixtures are tooling tests, never performance evidence. |
