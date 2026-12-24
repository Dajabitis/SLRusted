# SLForge Benchmark Suite — Methodology Rules

Version: 1, prepared 2026-12-23. This is a protocol for future runs, not a
result report.

## 1. Evidence states

- Benchmarks in this tree are **NOT RUN**. A scenario manifest or a harness is
  not a measurement.
- `MEASURED` is valid only after a real run at a recorded commit, with the
  command, binary identity, host description and raw samples retained.
- Unit tests of reporting code use synthetic, clearly marked data. They must not
  be exported as benchmark results or cited as SLForge performance.
- No extrapolation from suite tests, compile times or another machine is allowed.

## 2. Comparison protocol

For each case, `legacy` and `nextgen` are built from the same commit and run in
separate processes with the same config, seed, payload, batch sizes and
handler/worker counts. Both lanes use the same input digest. A difference in any
fixed input makes the pair not comparable.

Phases:

1. **cold** — a fresh process with no benchmark-loop warmup; the first measured
   batch includes first-call JIT and cache costs. Every measured batch is
   retained as a per-batch sample; only the first sample is a first-call cold
   sample and the later samples in that same process are warm-core. Cold
   percentiles are over the retained per-batch samples of that cold process and
   must be reported with this contract, never as nine cold repetitions.
2. **warm** — fixed warmup followed by measured repetitions.

The worker's code must be built once in Release. Do not rebuild between phases
or lanes. The runner records JIT/GC runtime settings. Cold and warm numbers are
never merged.

## 3. JIT, GC and environment controls

- `TieredCompilation=false` and `TieredPGO=false` are set for the benchmark
  projects. For comparison, both lanes use the same settings.
- One `(caseId, lane, phase)` per process. Do not interleave legacy/NextGen in
  one process.
- Before measurement: force one full blocking collection and wait for finalizers
  before the phase begins. This is outside the timed region and is the only
  forced collection; do not repeat it per sample or per repetition.
- Do not call `GC.Collect` between samples or inside a measured loop.
- Use workstation, non-concurrent GC by default. If a scenario requires another
  mode, it is a separate configuration and case ID; never compare across modes.
- Use the same processor affinity, process priority, build configuration and
  OS for both lanes, and record them. A future runner should record CPU model,
  core count, memory, OS and .NET runtime version.
- Do not run benchmarks concurrently with builds, tests, servers or other
  benchmarks. The heavy slot must be reserved first.

## 4. Time and allocations

- Timer: `Stopwatch.GetTimestamp`, converted with the host's frequency.
- Retain every measured batch as a sample (`ops`, `elapsedNs`, `allocatedBytes`).
  A run retains `repetitions * ceil(measuredOps / batchOps)` samples whose `ops`
  sum to `measuredOps * repetitions`. Derive per-batch ns/op and throughput
  samples. Latency percentiles are distributions of these per-batch samples, not
  individual call durations, unless a scenario explicitly measures per-call
  latency and says so. One aggregate sample per repetition is NOT the protocol.
- Percentiles: nearest-rank, p50/p95/p99. Report the number of samples with
  every percentile.
- Allocation accounting must state the method. Single-threaded cases use
  `GC.GetAllocatedBytesForCurrentThread`; multi-threaded cases use
  `GC.GetTotalAllocatedBytes(precise:false)` around the phase. Values are
  net bytes, not per-type allocation profiles.
- Never drop a slow or allocating sample silently. Report invalid/failed
  samples, their count and reasons.

## 5. Workload design

- Event: vary handler count and priority mix; include subscription, revocation,
  cancellation and dispatch. Same handler delegate count and behavior on both
  lanes.
- Interop: use only real ABI/serialization entry points. Payload size is part
  of the case. A boundary without a NextGen counterpart is NOT COMPARABLE.
- Scheduler: include one-shot, periodic, queue backlog, mass cancellation and
  plugin unload. Fixed clocks/ticks must be identical for both lanes.
- Lifecycle: separate load, reload and unload; measure retained/residual state
  and generation cleanup. Leak checks are separate evidence from timings.
- Use deterministic synthetic payloads. No game data, private captures, secrets
  or player data are committed.

## 6. Anti-inflation rules

- One measurement surface at a time; no inlining of unrelated setup into the
  timed region and no removal of required production safety checks for speed.
- Both lanes use the same safety checks and observable work. Do not disable
  validation, exception isolation or owner-thread guards in one lane.
- Report all planned cases, including errors and refusals. A faster result
  obtained by skipping required work is INVALID, not a win.
- Report cold and warm separately; never present only a favourable phase.
- Regression verdicts require a stated threshold, minimum sample count and
  identical inputs. A single noisy run is not proof of regression or improvement.
- No claimed SLForge speedup exists until both lanes complete the same queued
  matrix and the Independent Review accepts the protocol and results.

## 7. Priority when the slot opens

1. Stage 3 `Q-02` … `Q-06`
2. DX `Q-DX-03` … `Q-DX-06`
3. Benchmark Suite queues `Q-B-*`

Until the Lead releases the slot: no `dotnet` build, no `cargo` build, no
benchmark run, no load test, no game/server launch. Lightweight Python checks
and reporting-tool unit tests with synthetic data are permitted.
