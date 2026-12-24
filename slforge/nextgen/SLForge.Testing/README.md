# SLForge.Testing

Test-support library for NextGen scenarios. It is **test-only**, a member of
`SLForge.NextGen.sln`, and not a runtime component or a test runner. All code
here is static-reviewed only; the tests that use it are **UNRUN** until the build
queue executes (Q-02/Q-03).

## Purpose

Make deterministic scenarios read as scenario steps while keeping production
semantics in the runtime:

- `VirtualGameClock` wraps the production
  `SLForge.NextGen.Runtime.Scheduling.GameClock` and adds "advance to absolute
  tick" plus move counters for assertions. Tick and monotonicity rules remain
  owned by the runtime clock; this type does not reimplement them.
- `SchedulerHarness` owns one clock, one `RoundEpochSource` and one
  `DeferredScheduler`, and exposes:
  - `Pulse()` — run whatever is due at the current tick;
  - `AdvanceFrame(delta)` — advance, then run one pass (no catch-up bursts);
  - `RunNextDue()` — jump to the next pending due tick and run one pass, or
    return `null` when idle;
  - `HasPending` — queue is non-empty.
  Its optional `maxEntriesPerTick` constructor argument is passed to the
  production scheduler (D-018); the default is `DeferredScheduler.DefaultMaxEntriesPerTick`.
  **Budget caveat:** after a budget-exhausted pass, `RunNextDue()` sees a due tick
  at or before the current tick, does not advance the clock, and shares that
  tick's already-spent budget, so it reports exhaustion again without progress.
  Carry-over needs `AdvanceFrame(1)`. This is pinned by a test in
  `SchedulerLoadTests.cs`.
- `DeterministicIds` is a monotonic, scenario-scoped id source (`kind-NNNN`). It
  uses no clock, randomness or process state and is not thread-safe.
- `FaultPlan` is invocation-counted fault injection: it names the 1-based calls
  that throw, records calls and faults, can build an `Action` for a subscription,
  and never uses randomness or timers. It is not thread-safe.
- `AfterDamageIngressHarness` wraps the production
  `NextGenAfterDamageDispatcher` over either a fresh or a shared `EventBus`. A
  scenario registers post handlers, then calls `DispatchCommitted` with the
  native post callback's arguments (the already-applied amount, post-commit
  revision and killed flag are inputs, not derived). The harness does not commit,
  read health or synthesize `AfterDamage`: it only drives the production
  ingress, which owns duplicate suppression, dispatch and fault isolation.

The harnesses never compute due ticks, order, staleness or cancellation
themselves. They only move the injected clock and call production primitives, so
harness tests exercise real policy.

### DX-05 additions (static review only, no build)

Added for the developer-experience work without changing the runtime, the
existing tests or this project's references:

- `IndependentDamageFixtures` — synthetic `BeforeDamage`/`AfterDamage` factories
  with fixed ids, entities and amounts. They read no production capture and no
  shared language-neutral fixture, and encode no game rule. Pre-event arguments
  are a fresh mutable copy per call; post-event arguments are immutable.
- `VirtualClockTimeline` — a named-tick observer over `VirtualGameClock`.
  `Mark`, `AdvanceBy` and `AdvanceTo` label ticks; `TickAt`, `TryGetTick` and
  `Elapsed` read the recorded timeline. It rejects duplicate or blank labels
  before moving the clock and leaves scheduling policy to the runtime.
- `HandlerRecorder<TArgs>` — captures event payload references in arrival order
  and exposes a subscription-ready `Handler` delegate. It does not copy, order or
  interpret payloads and is not thread-safe.
- `PluginGenerationHarness` — a thin generation fixture over the production
  `EventBus` and `EventOwner`. It subscribes before/after handlers through the
  production APIs, dispatches through the production channels and `Unload()`
  mirrors retirement by deactivating the owner and revoking its subscriptions.
  It does not model manifest validation, the managed plugin loader, commands,
  configuration or the game.

These helpers target the NextGen event/scheduler boundary, not the managed
`SLForge.SDK` plugin lifecycle; they are not referenced by any existing test
yet. See `docs/dx/README.md` for the developer documentation that describes the
managed plugin API.

## Non-goals and ownership

- No production runtime code, clock, epoch, scheduler policy or event dispatch
  lives here. `slforge/nextgen/SLForge.NextGen.Runtime/**` remains owned by its
  module owner.
- No third-party packages: only the .NET 10 base class library and the runtime
  project reference.
- No wall clock, `Thread.Sleep`, `Task.Delay` or background threads. If a
  scenario needs concurrency it must use the runtime owner-thread guard and an
  explicit test thread; none is scaffolded yet.
- This library does not replace the zero-dependency console test harness in
  `SLForge.NextGen.Tests`. It has no `[Test]` methods and no entry point.

## Project wiring

- `SLForge.NextGen.Tests.csproj` references this project (test-only).
- The project is a member of `SLForge.NextGen.sln`, so a solution build names it
  explicitly.

## Current coverage

Tests in `SLForge.NextGen.Tests` that drive this library:

- `SlForgeTestingHarnessTests.cs` — frame stepping (not due / due boundary, tick
  accounting), next-due stepping, repeating work that re-arms without a catch-up
  burst;
- `SchedulerLoadTests.cs` — breadth scenarios over the per-tick budget:
  many generations and handles with mixed due ticks (ordering, cancellation,
  carry-over), repeating intervals across generations, zero-delay requeue
  chains, and the `RunNextDue` same-tick budget caveat;
- `AfterDamageIngressTests.cs` — one post dispatch per committed callback with
  native snapshot values, duplicate-id suppression, distinct ids, post-handler
  fault isolation, and proof that the proposal-only before-damage bridge does not
  raise `AfterDamage` before a committed callback.

Owned by other test files: exact per-tick budget semantics
(`SchedulerBudgetTests.cs`) and the lifecycle generation/reuse cases
(`Lifecycle*Tests.cs`).

## Planned (not implemented)

- A host-bridge scenario harness only if the bridge exposes a deterministic
  "tick and dispatch" seam. The present integration tests call the real bridge
  entry point directly and mark native prerequisites explicitly.
- Additional world behaviors (armor, multipliers, teams) are out of scope until
  the runtime slice defines them; tests must not invent a second damage model.

## Status

**BUILT ONLY IN THE STATIC SENSE; UNRUN.** No `dotnet` command has been executed
against this project as part of Stage 3. If Q-02 surfaces a compile issue, fix the
test-support code rather than weakening production APIs.
