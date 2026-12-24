# Event benchmarks

Status: **NOT RUN**. Evidence state: **STATIC VERIFIED (not built)**. Pair verdict: **NOT COMPARABLE**.

This package prepares the B-01 event cells (dispatch, subscribe/revoke, cancellation, handler-count
scaling). No benchmark number has been produced, and none may be inferred from this directory.
The earlier survey is preserved in [`STATUS.md`](STATUS.md); this README supersedes its
"not delivered" state.

## Files

| File | Purpose |
| --- | --- |
| `scenarios.json` | Six fixed event cases. Every case is `NOT RUN` and `NOT COMPARABLE`. |
| `SLForge.Benchmarks.Event/` | Standalone .NET 10 console harness. No NuGet packages and no benchmark framework. |
| `SLForge.Benchmarks.Event/Program.cs` | Domain entry point; routes the NextGen lane to measurement and the legacy lane to the shared NOT RUN guard. |
| `SLForge.Benchmarks.Event/EventMeasurement.cs` | Real NextGen measurement path over the public event bridge. |
| `SLForge.Benchmarks.Event/Targets.cs` | Compile-time identities of the real event production types. |
| `../../shared/BenchmarkSupport.cs` | Shared invocation validation, canonical digest, sampling protocol and MEASURED envelope writer. |

The result envelope and canonical inputs digest are shared with the other domains; see
[`../../docs/bench/REPORTING.md`](../../docs/bench/REPORTING.md).

## Why every pair is NOT COMPARABLE

The two lanes expose different event surfaces.

| Operation | Legacy lane | NextGen lane | Gap |
| --- | --- | --- | --- |
| subscribe | public `Plugin.Events.Player.Hurting(handler, priority)` | public `EventBus.SubscribeBeforeDamage` | Both can register, but the callable boundaries differ. |
| dispatch | internal `PluginEventSubscriptions.DispatchDamage` behind a live host/plugin composition | public `EventBus.SubscribeBeforeDamage` plus public `ProposalOnlyBeforeDamageBridge.Propose` | No public standalone legacy dispatch entry point exists; the NextGen path can be measured in isolation. |
| revoke | handled by the internal plugin event loop / owner generation | public `EventBus.RevokeOwner` / `RevokeAll` | Legacy revocation is not independently callable from a benchmark process. |
| cancellation | inside the internal legacy dispatch loop | public sticky cancellation on the bus | Depends on the blocked legacy dispatch path. |

The previously sketched benchmark-only reflection adapter (binding the internal legacy dispatch
and args construction through compiled delegates) was **never implemented or reviewed** on this
branch, and no build or test was permitted in this checkpoint. It is therefore not relied on:
the pair is recorded as NOT COMPARABLE rather than approximated with a surrogate dispatch loop.
A future run requires a reviewed adapter that invokes the real legacy path without changing
production access modifiers or copying production logic.

Evidence locations:

- `slforge/nextgen/SLForge.NextGen.Runtime/Events/EventBus.cs:43-131,205-238,522-547` —
  public bus, subscribe, revoke and subscription entries.
- `slforge/nextgen/SLForge.NextGen.Runtime/Events/BeforeDamageEvent.cs` — public dispatch surface.
- `slforge/nextgen/SLForge.NextGen.Contracts/Generated/GeneratedEventContracts.g.cs:141-203` —
  public `BeforeDamageArgs` constructor and cancellation state.
- `slforge/SLForge.SDK/Events/Subscriptions/PlayerSubscriptions.cs:7-49` — public subscription helper.
- `slforge/SLForge.SDK/Events/Internal/PluginEventSubscriptions.cs:3,224` — internal dispatch loop.
- `slforge/SLForge.SDK/Plugin/Plugin.cs:102` — `Plugin.Events` exposes subscriptions only.

## Scenario set

`scenarios.json` contains six fixed cases, all with `measuredOps = 20480` (80 batches of 256,
above the 20000 minimum), `repetitions = 9`, cold `warmupOps = 0` and warm `warmupOps = 2000`:

| Case ID | Category | Fixed shape |
| --- | --- | --- |
| `event-dispatch-1-handler` | dispatch | 1 handler, priority mix `all-0` |
| `event-dispatch-8-handlers` | dispatch | 8 handlers, priorities 0..7 |
| `event-dispatch-64-handlers` | dispatch | 64 handlers, priorities 0..7 |
| `event-dispatch-256-handlers` | dispatch | 256 handlers, priorities 0..7 |
| `event-subscribe-revoke` | subscribe-revoke | 1 handler, one subscribe/revoke cycle per operation |
| `event-cancel-before-damage` | cancellation | 8 handlers, first cancels, sticky cancellation observed |

Inputs also fix payload bytes (64), seed, batch size and measured/warmup operations. A change to
any fixed value is a new case ID; it never edits an existing case.

## Harness contract

`--lane nextgen` is now a real standalone-lane measurement path. It validates the config, case
and fixed inputs, constructs the production `EventBus` and registers the fixed handler mix
through public `SubscribeBeforeDamage`. Dispatch runs through public
`ProposalOnlyBeforeDamageBridge.Propose`. For the subscribe/revoke case it subscribes, dispatches
and revokes the owner for each operation. It measures `measuredOps = 20480` operations per
repetition in 256-operation batches and retains every measured batch as its own sample
(9 repetitions × 80 batches = 720 per-batch samples with 184,320 retained ops), and verifies handler
invocation, cancellation and subscription counts against the fixed inputs before writing a
`MEASURED` envelope. Cold and warm phases follow the fixed `warmupOps` values. The file records
the scenario's `NOT COMPARABLE` pair status separately; it omits a pair comparability marker, so
it must not be used as a legacy/NextGen comparison.

`--lane legacy` still delegates to the shared `NotRunHarness` and emits `NOT RUN` with empty
samples. The legacy managed dispatch loop has no supported public standalone boundary; reflection
and host internals are not used. Invalid suite/domain, unknown case, missing lane or missing fixed
inputs are configuration errors (exit code 2). The manifest itself remains `NOT RUN` /
`NOT COMPARABLE`; a harness run does not mark a comparison.

Commands (queued; not executed in this checkpoint):

```powershell
dotnet build benchmarks/event/SLForge.Benchmarks.Event/SLForge.Benchmarks.Event.csproj -c Release
dotnet run --project benchmarks/event/SLForge.Benchmarks.Event/SLForge.Benchmarks.Event.csproj -c Release --no-build -- --lane nextgen --phase cold --case event-dispatch-1-handler --config benchmarks/event/scenarios.json --out <private-dir>/event/nextgen-cold.json
dotnet run --project benchmarks/event/SLForge.Benchmarks.Event/SLForge.Benchmarks.Event.csproj -c Release --no-build -- --lane legacy --phase cold --case event-dispatch-1-handler --config benchmarks/event/scenarios.json --out <private-dir>/event/legacy-cold.json
```

No such build or run was performed. Event cases stay `NOT RUN` until an authorized heavy slot;
the legacy lane needs a reviewed real boundary before any pair can become comparable.

## Limitations

- The harness source is **not compiled or runtime-tested** yet; it is statically checked only.
- Only the NextGen lane has a real measurement path; the legacy lane has no supported public
  standalone dispatch boundary.
- The benchmark-only legacy adapter is not present; cases and targets are documented for review.
- This verdict is limited to the current public surface on this branch; it does not claim that no
  internal NextGen event host exists, only that the legacy public dispatch boundary is missing.
