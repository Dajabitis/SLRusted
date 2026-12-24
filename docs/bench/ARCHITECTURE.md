# SLForge Benchmark Suite — Architecture

State: **IMPLEMENTED + STATIC VERIFIED; BENCHMARK RUNS NOT RUN.**

Base: DX checkpoint `b9e60ccf` (Stage 3 `27a03f93`, unchanged). Branch
`feature/slforge-bench`, worktree `D:\SLRusted-Coordination\SLForge-Bench`.
This direction adds benchmark scenarios and reporting only. It does not edit
production runtime, Stage 3, DX deliverables, or the DX worktree.

## Purpose

Prepare a reproducible comparison of the existing SLForge managed path
("legacy") and the additive NextGen runtime on the same synthetic inputs:

| Domain | Required coverage |
|---|---|
| Event | Dispatch, subscribe/revoke, cancellation, scaling by handler count |
| Interop | Rust/C# border crossing, marshalling, serialization, allocations |
| Scheduler | Timers, queues, mass cancellation, unload, load scenarios |
| Lifecycle | Load, reload, unload, resource release and leak checks |

No benchmark has been compiled or executed. Every runnable scenario remains
**NOT RUN** until the workstream is complete and a heavy slot is approved. No
throughput, latency or allocation number exists in this tree unless it was
produced later by a real run and explicitly labelled `MEASURED`.

## Lane definitions (must be resolved per domain)

- **legacy** — the existing managed SLForge path exercised at a supported or
  explicitly documented boundary. Where the legacy entry point is `internal`,
  the adapter must not change production access modifiers and must not copy
  production logic to manufacture a comparison. A host-boundary scenario is
  acceptable only if the real legacy path runs.
- **nextgen** — `SLForge.NextGen.Runtime` (or `crates/slforge-nextgen-runtime`)
  through its real public API.

If a domain has no executable NextGen counterpart, that pair is recorded as
**NOT COMPARABLE** with the reason. It is not replaced by a surrogate or an
estimated number. The same rule applies to blocked legacy entry points.

As prepared on this branch, all four domains are **NOT COMPARABLE**: the legacy
event dispatch, legacy scheduler drain and host-owned interop ingress have no
public standalone paired boundary, and NextGen has no lifecycle managed
load/reload or ABI/wire counterpart. The NextGen scheduler and parts of the
event/interop surface are callable in isolation, but isolated NextGen numbers
are not a comparison and are not collected here.

## Fixed inputs and equivalence

Each domain owns `scenarios.json`, the only source of per-case inputs. A case
must fix at least: event kind and payload shape, handler count, priority mix,
seed, batch size, measured operations, warmup operations, repetitions, lane
names, and any worker/partition count. Both lanes use the same generator and
the same values. Changing a value creates a new `caseId`; it does not edit a
baseline.

Lane selection must not change the input, subscription order, cancellation
work, payload bytes, or sampling cadence. Where a lane's public API cannot
express the same operation, the case is invalid rather than approximated.

## Cold and warm measurement

One worker process is used for one `(caseId, lane, phase)` cell.

- **cold**: startup process with `warmupOps = 0`; setup may construct objects but
  must not call the code under measurement. The first measured batch includes
  JIT and first-call costs.
- **warm**: the same process path, but the worker executes the fixed `warmupOps`
  before measurement. Timed results include only the measured batches.
- Build settings in `benchmarks/Directory.Build.props` disable tiered
  compilation and tiered PGO for both lanes. The environment and JIT mode are
  recorded per result. The runner must not rebuild between cold and warm.

`MICROBENCH_GC` in the environment selects the fixed GC policy. The default is
workstation non-concurrent GC as declared in the props file. A full collection
is forced before a phase begins and is excluded from the timed region. No
`GC.Collect` occurs inside a timed loop. GC collection counts, pause totals
where available, and total allocated bytes are recorded as confounders.

## Measurement contract

Each domain harness is a standalone .NET console project under its directory.
It must not add NuGet benchmark packages and must not reference the benchmark
tree from production projects. A runner accepts at least:

```
--lane legacy|nextgen --phase cold|warm --case <caseId>
--config <scenarios.json> --out <result.json>
```

The output is one JSON object with at least:

- `schemaVersion`, `suite`, `caseId`, `domain`, `lane`, `phase`,
  `status` (`MEASURED`, `INVALID`, or `NOT RUN`), `notRunReason` when unrun;
- `inputs` (the fixed configuration values actually used) and their digest;
- `environment` (OS, architecture, runtime version, JIT/GC settings, processor
  count, process count, command line);
- `warmupOps`, `measuredOps`, `batchOps`, `repetitions`;
- `samples`: each with `ops`, `elapsedNs`, `allocatedBytes`, plus an
  `allocationsKind` (`thread-net` or `process-total`) when the cell is
  `MEASURED`; `NOT RUN` cells use an empty sample array and null/absent
  `allocationsKind`;
- optional `notes` and `invalidReason`.

The `inputsDigest` is the SHA-256 of the canonical JSON of `inputs` (object keys
sorted ascending ordinal, no insignificant whitespace, UTF-8); the shared
`benchmarks/shared/NotRunHarness.cs`, `benchmarks/shared/BenchmarkSupport.cs`, the
lifecycle harness and `benchmarks/reporting/bench_report.py` implement the same
algorithm. The event, interop and scheduler harnesses link both shared files:
supported standalone lanes invoke the real public production boundary and write a
MEASURED envelope after sampling; unsupported lanes use the shared NOT RUN writer
and record production type identities only. The lifecycle harness has no supported
measurement boundary and never invokes the production APIs named in its manifest.

Timing uses `Stopwatch.GetTimestamp`. No logging, file I/O, JSON serialization
or console output occurs inside a timed region. Warmup output is not recorded
as a measured sample. Invalid or failed samples are retained with a reason;
nothing is trimmed or winsorised by the harness. The harness never writes a
number when status is `NOT RUN`; an empty sample list is the correct unrun
result.

The reporting tool may compute per-batch ns/op, p50/p95/p99 (nearest-rank),
throughput, and allocation bytes per operation only from `MEASURED` samples. It
must reject a comparison when either side is missing, unrun, invalid, or was
measured with a different input digest, environment fingerprint, or case
configuration.

## Layout

- `benchmarks/configs/` — shared defaults and future environment locks.
- `benchmarks/event/`, `benchmarks/interop/`, `benchmarks/scheduler/`,
  `benchmarks/lifecycle/` — domain manifests, harness projects and domain notes.
- `benchmarks/shared/` — shared C# measurement protocol/MEASURED writer and NOT RUN guard.
- `benchmarks/reporting/` — machine-readable schema, validator, percentile and
  regression tooling with synthetic-only unit tests.
- `benchmarks/README.md` — build/run instructions for a future open slot.
- `docs/bench/METHODOLOGY.md` — methodology and anti-inflation rules.
- `docs/bench/status/` — Lead-owned governance records, plus the independent
  reviewer's report.

## Status vocabulary

- **IMPLEMENTED** — files exist and are described here.
- **STATIC VERIFIED** — structural and static checks passed; no execution claim.
- **RUNTIME VERIFIED** — a specific command executed here. Python tooling tests
  and static checkers count only for the tooling, not for runner execution.
- **NOT RUN** — prepared benchmark scenario with no measured samples.
- **ACCEPTED** — the Lead accepts this direction at the evidence level stated.

No benchmark measurement is accepted in this stage. Reporting-tool tests use
synthetic inputs and are not performance evidence.
