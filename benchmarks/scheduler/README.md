# Scheduler benchmarks

Status: **NOT RUN**. Evidence state: **STATIC VERIFIED (not built)**. Pair verdict: **NOT COMPARABLE**.

This package prepares the B-03 scheduler cells (timers, queues, mass cancellation, unload and
load). No benchmark number has been produced, and none may be inferred from this directory.
The earlier investigation is preserved in
[`WIP-INVESTIGATION.md`](WIP-INVESTIGATION.md); this README supersedes its "paused" state.

## Files

| File | Purpose |
| --- | --- |
| `scenarios.json` | Six fixed scheduler cases. Every case is `NOT RUN` and `NOT COMPARABLE`. |
| `SLForge.Benchmarks.Scheduler/` | Standalone .NET 10 console harness. No NuGet packages and no benchmark framework. |
| `SLForge.Benchmarks.Scheduler/Program.cs` | Domain entry point; routes the NextGen lane to measurement and the legacy lane to the shared NOT RUN guard. |
| `SLForge.Benchmarks.Scheduler/SchedulerMeasurement.cs` | Real NextGen scheduler measurement path over public scheduler/clock/generation APIs. |
| `SLForge.Benchmarks.Scheduler/Targets.cs` | Compile-time identities of the real scheduler production types. |
| `../../shared/BenchmarkSupport.cs` | Shared invocation validation, canonical digest, sampling protocol and MEASURED envelope writer. |

The shared envelope and canonical inputs digest are documented in
[`../../docs/bench/REPORTING.md`](../../docs/bench/REPORTING.md).

## Why every pair is NOT COMPARABLE

NextGen exposes a deterministic scheduler; the legacy scheduler lane does not have a public
fixed-clock boundary.

| Concern | Legacy lane | NextGen lane | Gap |
| --- | --- | --- | --- |
| one-shot | protected `Plugin.RunOnce` over internal `OwnerQueue` | public `DeferredScheduler.Schedule/ScheduleAt` + `RunDue` | No public entry point; host owner drain required. |
| periodic | protected `Plugin.RunEvery`, `Task.Delay`-based wait | public `ScheduleRepeating` | No public fixed-tick boundary. |
| queue/backlog | internal `OwnerQueue.DrainOne/Stop` | public `MaxEntriesPerTick` + `CarriedOver`/`BudgetExhausted` | Queue pressure cannot be driven externally. |
| mass cancellation | internal owner queue / teardown | public `Cancel`, `CancelByToken`, `CancelGeneration`, `CancelAll` | No public legacy cancellation operation. |
| generation unload/load | host `PluginManager<T>` + internal owner drain | public `PluginGeneration.Enable/TryUnload` + `GenerationLeaseRegistry` | Load contracts and generation identities differ. |

Evidence locations:

- `slforge/nextgen/SLForge.NextGen.Runtime/Scheduling/DeferredScheduler.cs:89-322,561-681` —
  public deterministic scheduler and cancellation surface.
- `slforge/nextgen/SLForge.NextGen.Runtime/Scheduling/GameClock.cs:11-40` — public tick clock.
- `slforge/nextgen/SLForge.NextGen.Runtime/Lifecycle/PluginGeneration.cs` and
  `GenerationLeaseRegistry.cs` — generation ownership and lease revocation.
- `slforge/SLForge.SDK/Plugin/OwnerSchedule.cs:4` and `OwnerQueue.cs:5` — internal legacy
  scheduler types and internal owner-thread drain.
- `slforge/SLForge.SDK/Plugin/Plugin.cs:269,281` — protected `RunEvery`/`RunOnce`.
- `slforge/SLForge.SDK` — `InternalsVisibleTo` covers only `SLForge.SDK.Tests` and
  `SLForge.Host.Game`; exposing internals to benchmarks would need a production change
  (forbidden by D-B-003).

The NextGen lane is callable on its own, but it cannot be compared to a legacy lane that is not
callable under the same fixed-clock contract. No NextGen-only result may be presented as a
legacy/NextGen comparison.

## Scenario set

`scenarios.json` contains six fixed cases, all with `measuredOps = 20480` (80 batches of 256),
`repetitions = 9`, cold `warmupOps = 0` and warm `warmupOps = 2000`:

| Case ID | Category | Fixed shape |
| --- | --- | --- |
| `scheduler-one-shot-timers` | timers | 1024 one-shot timers due at tick 16, run 32 ticks |
| `scheduler-periodic-timers` | periodic | 256 timers, period 4 ticks, run 64 ticks |
| `scheduler-queue-backlog` | queue | 4096 due entries, 1024 per-tick budget, 64 ticks |
| `scheduler-mass-cancellation` | cancellation | 4096 timers cancelled before tick 8 |
| `scheduler-generation-unload` | unload | 1 generation, 512 timers, unload at tick 8 |
| `scheduler-generation-load` | load | 1 generation, 512 timers due at tick 8 |

Inputs also fix seeds, batch size and measured/warmup operations. A change to any fixed value is
a new case ID; it never edits an existing case.

## Harness contract

`--lane nextgen` is now a real standalone-lane measurement path. For each case it creates a
fresh public `DeferredScheduler`, fixed `GameClock` and `PluginGeneration`, then runs complete
fixed-tick scenario cycles. A cycle includes scheduling, the fixed ticks and teardown. The
manifest's timer/work quantity per cycle (`timerCount`, `queueDepth`) defines the operation unit;
`measuredOps = 20480` is realized as whole cycles. Warmup is also run in whole cycles (`0` for
cold; at least one cycle when `warmupOps > 0`). A scheduler batch is one complete fixed-tick
cycle (cycles cannot be split), so each measured cycle is retained as its own per-batch sample and
the envelope's effective `batchOps` equals the cycle's timer/work units. The harness verifies
executed-callback, cancellation and residual-pending counts against the fixed inputs before writing
a `MEASURED` envelope with all retained per-cycle samples. The file records the scenario's `NOT COMPARABLE` pair status
separately and omits a pair comparability marker; it must not be used as a legacy/NextGen
comparison.

`--lane legacy` still delegates to the shared `NotRunHarness` and emits `NOT RUN` with empty
samples. There is no public fixed-clock legacy drain boundary. Invalid suite/domain, unknown
case, missing lane or missing fixed inputs are configuration errors (exit code 2). The manifest
itself remains `NOT RUN` / `NOT COMPARABLE`; a harness run does not mark a comparison.

Commands (queued; not executed in this checkpoint):

```powershell
dotnet build benchmarks/scheduler/SLForge.Benchmarks.Scheduler/SLForge.Benchmarks.Scheduler.csproj -c Release
dotnet run --project benchmarks/scheduler/SLForge.Benchmarks.Scheduler/SLForge.Benchmarks.Scheduler.csproj -c Release --no-build -- --lane nextgen --phase cold --case scheduler-one-shot-timers --config benchmarks/scheduler/scenarios.json --out <private-dir>/scheduler/nextgen-cold.json
dotnet run --project benchmarks/scheduler/SLForge.Benchmarks.Scheduler/SLForge.Benchmarks.Scheduler.csproj -c Release --no-build -- --lane legacy --phase cold --case scheduler-one-shot-timers --config benchmarks/scheduler/scenarios.json --out <private-dir>/scheduler/legacy-cold.json
```

No such build or run was performed. Scheduler cases stay `NOT RUN` until an authorized heavy
slot; a public legacy fixed-clock boundary is still required before any pair can be comparable.

## Limitations

- The harness source is **not compiled or runtime-tested** yet; it is statically checked only.
- Scheduler warmup is quantized to whole scenario cycles; cold phase has zero warmup.
- Only the NextGen lane has a real measurement path. No isolated NextGen number may be
  presented as a comparison.
- This verdict is limited to the current public surface on this branch.
