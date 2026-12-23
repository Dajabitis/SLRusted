# Scheduler benchmarks — investigation notes (paused)

Status: **PAUSED before implementation** (task-30 released on 2026-12-23 after the
Lead changed priority to NextGen Stage 3 acceptance first). No harness,
scenarios, results or measurements exist. This file only preserves the entry-point
survey so a later owner does not repeat it.

No dotnet/cargo command was run; no build, benchmark or result file was produced.

## Callable NextGen entry points (read from source, not executed)

- `SLForge.NextGen.Runtime.Scheduling.DeferredScheduler`
  (`slforge/nextgen/SLForge.NextGen.Runtime/Scheduling/DeferredScheduler.cs`):
  public `Schedule`, `ScheduleAt`, `ScheduleRepeating`, `ScheduleGlobal`,
  `ScheduleGlobalAt`, `RunDue`, `Cancel`, `CancelByToken`, `CancelGeneration`,
  `CancelAll`, `Dispose`. Injectable `IGameClock` and `RoundEpochSource`.
- `SLForge.NextGen.Runtime.Scheduling.GameClock`: in-memory monotonic tick
  counter; deterministic, no wall clock.
- `SLForge.NextGen.Runtime.Lifecycle.PluginGeneration` +
  `GenerationId.FromValue`/`New`: `Enable`, `TryUnload`, `Dispose`; unloading a
  generation revokes its scheduler leases. `GenerationId.FromValue` would make
  ids deterministic across lanes/runs if used.
- Per-tick work budget: `DeferredScheduler.MaxEntriesPerTick` (default 1024);
  carry-over is reported by `DeferredRunResult.CarriedOver`/`BudgetExhausted`.

These are real public APIs and can be driven by a standalone net8.0 console
project referencing `slforge/nextgen/SLForge.NextGen.Runtime/SLForge.NextGen.Runtime.csproj`.

## Legacy entry points and why the lane is blocked (source evidence)

- `slforge/SLForge.SDK/Plugin/OwnerSchedule.cs:4`: `internal sealed class OwnerSchedule`.
- `slforge/SLForge.SDK/Plugin/OwnerQueue.cs:5`: `internal sealed class OwnerQueue`;
  `DrainOne`/`Stop` are internal (owner thread drain is host-only).
- `slforge/SLForge.SDK/Plugin/Plugin.cs:269,281`: `RunEvery`/`RunOnce` are
  `protected`; they need a loaded plugin generation and the host's owner drain.
  No public drain/admission API exists.
- `OwnerSchedule` waits with `Task.Delay` by default (wall clock; injectable
  `wait` seam is internal only). The legacy path cannot be tied to a fixed tick
  clock without changing production code or using internals.
- `slforge/SLForge.SDK` exposes internals only to `SLForge.SDK.Tests` and
  `SLForge.Host.Game` (`InternalsVisibleTo`). A benchmark project cannot use
  them without a production change, forbidden by `docs/bench/DECISIONS.md`
  D-B-003.
- The standalone `SLForge.SDK.Tests` executable is an existing regression
  harness using those internals; it is not a supported public boundary for a
  benchmark and does not supply a fixed clock.

Conclusion if work resumes: legacy scheduler lane = **NOT COMPARABLE**; nextgen
lane is callable. This was not yet encoded in a scenario manifest or harness.

## Planned scenario coverage (not implemented)

One-shot timers, periodic timers, queued work, backlog/queue pressure, mass
cancellation, plugin generation unload and load. Fixed tick inputs, identical
inputs per lane, all scenarios `NOT RUN`; per-lane comparability to be written
into `scenarios.json` and the raw-result envelope.

## Open coordination

Asked `dx-cli` whether the reporting schema constrains field names, digest
algorithm (`inputsDigest`) and environment keys. No reply was recorded before
the pause.
