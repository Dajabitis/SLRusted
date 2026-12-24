# Event Benchmarks — Work-in-Progress Note

Status: **IN PROGRESS (task-28 not complete). No scenario or harness files land
from this note. Nothing was built or executed.**

Written on the Lead's priority pause: the heavy slot opened for NextGen Stage 3
acceptance first, then DX, with benchmarks later. `scenarios.json`, the harness
project and the domain README were not yet written when work stopped.

## Verified targets (read-only inspection)

- **NextGen public target**: `SLForge.NextGen.Runtime.Events.EventBus` in
  `slforge/nextgen/SLForge.NextGen.Runtime/Events/EventBus.cs`.
  - Subscription and revocation: `SubscribeBeforeDamage`, `SubscribeAfterDamage`,
    `RevokeOwner`, `RevokeAll` (public).
  - Dispatch: `EventBus.BeforeDamage.Dispatch(BeforeDamageArgs)` and
    `EventBus.AfterDamage.Dispatch(AfterDamageArgs)` (public).
  - Args construction: `BeforeDamageArgs` / `AfterDamageArgs` constructors are
    public in `SLForge.NextGen.Contracts`.
- **Legacy target**: the managed SDK event path in `slforge/SLForge.SDK/`.
  - Public subscription surface: `Plugin.Events.Player.Hurting(handler, priority)`
    in `Events/Subscriptions/PlayerSubscriptions.cs`.
  - The dispatch/staging boundary is internal: `Plugin.EventChannels` property
    (internal) and `PluginEventSubscriptions.DispatchDamage(...)` (internal) in
    `Events/Internal/PluginEventSubscriptions.cs`. It runs the real managed event
    loop through `EventChannel<BeforeDamageEvent>.DispatchStaged`.
  - The event args type `SLForge.SDK.Events.BeforeDamageEvent` has an internal
    constructor; the host path uses its internal `FromHost` factory.
  - No public legacy dispatch entry point was found that runs without the
    game/host boundary.

## Intended benchmark-only adapter (not yet implemented or reviewed)

- Legacy subscriptions use the public `Plugin` subscription API; legacy dispatch
  would be bound once to the internal `DispatchDamage` through a compiled
  delegate, and args built through the internal constructor. This runs the real
  legacy path without changing access modifiers or copying production logic.
  Reflection is an adapter only and must be disclosed in the README.
- NextGen uses its public bus/dispatch API directly.
- Potential risk: the compiled delegate adds no per-call reflection overhead, but
  setup/args construction occurs outside the timed region. This must be stated.
- If the adapter is judged an illegitimate boundary, the affected pairs would be
  `NOT COMPARABLE` rather than replaced with a surrogate.

## Planned cases (not written to disk)

Dispatch, cancellation, and subscribe/revoke across several handler counts with
matched priorities/payload and 1/8/64/256 handlers. No performance values were
produced.

## Constraints still enforced

- No `dotnet`, `cargo`, benchmark or load-test run; no rebuild.
- All intended scenarios would stay `NOT RUN` until an authorized run.
- No production source or access-modifier changes; only `benchmarks/event/**`
  was to be written.
