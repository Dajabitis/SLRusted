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
| `SLForge.Benchmarks.Event/` | Standalone .NET 8 console harness. No NuGet packages and no benchmark framework. |
| `SLForge.Benchmarks.Event/Program.cs` | Domain entry point; delegates to the shared NOT RUN harness. |
| `SLForge.Benchmarks.Event/Targets.cs` | Compile-time identities of the real event production types. |

The result envelope, canonical inputs digest and NOT RUN guards are shared with the other
domains; see [`../../docs/bench/REPORTING.md`](../../docs/bench/REPORTING.md).

## Why every pair is NOT COMPARABLE

The two lanes expose different event surfaces.

| Operation | Legacy lane | NextGen lane | Gap |
| --- | --- | --- | --- |
| subscribe | public `Plugin.Events.Player.Hurting(handler, priority)` | public `EventBus.SubscribeBeforeDamage` | Both can register, but the callable boundaries differ. |
| dispatch | internal `PluginEventSubscriptions.DispatchDamage` behind a live host/plugin composition | public `EventBus.BeforeDamage.Dispatch(BeforeDamageArgs)` | No public standalone legacy dispatch entry point exists. |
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

The harness validates the manifest and refuses to emit anything except a NOT RUN envelope:
wrong suite/domain, a case whose status is not `NOT RUN`, or a case that is not `NOT COMPARABLE`
is a configuration error (exit code 2). The envelope has `status: NOT RUN`, `samples: []`,
`notRunReason`, `comparability`, the fixed `inputs` and their canonical digest, the environment
snapshot, and the recorded production type identities. It never invokes the APIs named above.

Future command (queued; not executed in this checkpoint):

```powershell
dotnet build benchmarks/event/SLForge.Benchmarks.Event/SLForge.Benchmarks.Event.csproj -c Release
dotnet run --project benchmarks/event/SLForge.Benchmarks.Event/SLForge.Benchmarks.Event.csproj -c Release --no-build -- --lane legacy --phase cold --case event-dispatch-1-handler --config benchmarks/event/scenarios.json --out <private-dir>/<name>.json
```

No such build or run was performed. Event cases stay `NOT RUN` until an authorized heavy slot,
a reviewed legacy adapter, and acceptance of the lane pair.

## Limitations

- The harness is **not compiled or runtime-tested**; it is statically checked only.
- The benchmark-only legacy adapter is not present; cases and targets are documented for review.
- This verdict is limited to the current public surface on this branch; it does not claim that no
  internal NextGen event host exists, only that the legacy public dispatch boundary is missing.
