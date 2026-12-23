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
| `SLForge.Benchmarks.Scheduler/` | Standalone .NET 8 console harness. No NuGet packages and no benchmark framework. |
| `SLForge.Benchmarks.Scheduler/Program.cs` | Domain entry point; delegates to the shared NOT RUN harness. |
| `SLForge.Benchmarks.Scheduler/Targets.cs` | Compile-time identities of the real scheduler production types. |

The shared envelope, canonical inputs digest and NOT RUN guards are documented in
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

The harness validates the manifest and refuses to emit anything except a NOT RUN envelope:
wrong suite/domain, a case whose status is not `NOT RUN`, or a case that is not `NOT COMPARABLE`
is a configuration error (exit code 2). The envelope has `status: NOT RUN`, `samples: []`,
`notRunReason`, `comparability`, fixed `inputs` and their canonical digest, the environment
snapshot, and the recorded production type identities. It never invokes the APIs named above.

Future command (queued; not executed in this checkpoint):

```powershell
dotnet build benchmarks/scheduler/SLForge.Benchmarks.Scheduler/SLForge.Benchmarks.Scheduler.csproj -c Release
dotnet run --project benchmarks/scheduler/SLForge.Benchmarks.Scheduler/SLForge.Benchmarks.Scheduler.csproj -c Release --no-build -- --lane nextgen --phase cold --case scheduler-one-shot-timers --config benchmarks/scheduler/scenarios.json --out <private-dir>/<name>.json
```

No such build or run was performed. Scheduler cases stay `NOT RUN` until an authorized heavy
slot and a public legacy fixed-clock boundary are accepted.

## Limitations

- The harness is **not compiled or runtime-tested**; it is statically checked only.
- The NextGen lane is public and could be measured in isolation later, but no isolated number
  may be presented as a comparison.
- This verdict is limited to the current public surface on this branch.
