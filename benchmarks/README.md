# SLForge Benchmark Suite

Status: **PREPARATION COMPLETE + STATIC VERIFIED; ALL BENCHMARKS NOT RUN; NO MEASUREMENT PRODUCED.**

This directory prepares a controlled comparison of the existing SLForge
managed path (`legacy`) and the additive NextGen runtime on identical inputs.
It is not a result set. No benchmark harness has been compiled or executed in
this worktree. Do not cite any number as SLForge performance unless a later run
is recorded as `MEASURED` with raw samples and review.

Read first: [methodology](../docs/bench/METHODOLOGY.md),
[architecture](../docs/bench/ARCHITECTURE.md) and
[reporting protocol](../docs/bench/REPORTING.md).

## Layout

| Path | Owner area | State |
|---|---|---|
| `event/` | Event dispatch, subscribe/revoke, cancellation, handler scaling | Real NextGen lane; legacy lane NOT RUN; 6-case manifest; **NOT COMPARABLE** |
| `interop/` | Rust/C# boundary, marshalling, serialization, allocations | Real legacy ABI round-trip for two cases; other lanes NOT RUN; 4-case manifest; **NOT COMPARABLE** |
| `scheduler/` | Timers, queues, mass cancellation, unload, load | Real NextGen lane; legacy lane NOT RUN; 6-case manifest; **NOT COMPARABLE** |
| `lifecycle/` | Load, reload, unload, resource release and leak checks | Harness + 7-case manifest; **NOT RUN / NOT COMPARABLE** |
| `reporting/` | Raw-result schema, validation, metrics, comparison guards | Python tool + synthetic-only tests; **no reportable data** |
| `configs/` | Shared defaults and future environment locks | Fixed sampling defaults |
| `shared/` | Shared C# measurement protocol, MEASURED envelope writer and NOT RUN guard | Statically reviewed only |

Each domain README states its executable target, comparability evidence and
limitations. Scenario manifests carry `"status": "NOT RUN"` and
`"comparability": { "status": "NOT COMPARABLE" }`. The domain harnesses are
standalone .NET console projects and add no NuGet benchmark dependencies to the
repository. A supported standalone lane emits a **MEASURED** envelope with real
samples when a run is authorized; unsupported lanes and the lifecycle harness
emit **NOT RUN** envelopes and do not execute the API under measurement. No run
has happened yet, so every manifest and reporting summary remains NOT RUN.

The legacy boundaries for event and scheduler are internal or inside a live
host composition, so there is no public paired entry point and no reviewed
benchmark-only adapter. Legacy interop host ingress/service also lacks a public
game-less boundary, and NextGen has no ABI/wire counterpart. Every pair is
therefore recorded as NOT COMPARABLE rather than approximated with a surrogate.
The NextGen scheduler/event lanes and legacy ABI round-trip cases are callable
in isolation and have real harness paths, but isolated lane numbers are not a
legacy/NextGen comparison: their MEASURED envelopes omit pair comparability
and must never be reported as one.

## Reporting tool

```powershell
python benchmarks/reporting/bench_report.py manifests
python benchmarks/reporting/bench_report.py validate <raw-result.json>
python benchmarks/reporting/bench_report.py summary <raw-result.json>
python benchmarks/reporting/bench_report.py compare --legacy <legacy.json> --nextgen <nextgen.json>
```

The tool is static: it never builds or runs a harness. Because no harness has
run, every manifest case is NOT RUN and `summary`/`compare` currently refuse
to produce metrics. A future standalone-lane MEASURED file can be validated and
summarised, but it has no pair comparison. See
[the reporting protocol](../docs/bench/REPORTING.md) for the envelope, the
canonical inputs digest, nearest-rank percentiles, comparison guards and exit
codes.

## Future run instructions (queued, not executed now)

The Build Queue in [docs/bench/BUILD-QUEUE.md](../docs/bench/BUILD-QUEUE.md)
controls when the heavy slot opens. Preparation for event, interop, scheduler
and reporting is complete and Q-B-12 is committed, but the independent review
is not accepted and every pair is still **NOT COMPARABLE**, so the measurement
gate remains closed. The queued work is:

1. Build the domain harnesses in Release with one shared CPU/GC environment.
2. For each case, run separate processes for every supported `lane` and
   `cold`/`warm` phase, writing raw JSON to a private run directory outside git.
   Unsupported lanes still emit NOT RUN and are not replaced by a surrogate.
3. Validate raw results with `reporting`, then generate a comparison report.
4. Keep failed, invalid and skipped cases visible; do not overwrite a baseline
   in place.
5. Submit the raw run, environment fingerprint and comparison to independent
   review before calling anything verified.

Helper commands, only after the above gate is open:

```powershell
# Example shape; exact project paths are in each domain README.
dotnet build benchmarks/event/SLForge.Benchmarks.Event/SLForge.Benchmarks.Event.csproj -c Release --no-restore
dotnet run --project benchmarks/event/SLForge.Benchmarks.Event/SLForge.Benchmarks.Event.csproj -c Release --no-build -- --lane nextgen --phase cold --case <caseId> --config benchmarks/event/scenarios.json --out <private-dir>/<name>.json
```

Do not add result JSON containing performance claims to the repository before
independent review. Never commit private fixtures, secrets, game data or
operator logs.
