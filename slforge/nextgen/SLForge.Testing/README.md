# SLForge.Testing

Test-support library for NextGen scenarios. It is a **scaffold**, not a runtime
component and not a test runner. All code here is static-reviewed only; the tests
that use it are **UNRUN** until the build queue executes.

## Purpose

Make deterministic scenarios read as scenario steps while keeping production
semantics in the runtime:

- `VirtualGameClock` (in `SLForge.Testing`) wraps the production
  `SLForge.NextGen.Runtime.Scheduling.GameClock` and adds "advance to absolute
  tick" plus move counters for assertions. Tick and monotonicity rules remain
  owned by the runtime clock; this type does not reimplement them.
- `SchedulerHarness` (in `SLForge.Testing`) owns one clock, one
  `RoundEpochSource` and one `DeferredScheduler`, and exposes:
  - `Pulse()` — run whatever is due at the current tick;
  - `AdvanceFrame(delta)` — advance, then run one pass (no catch-up bursts);
  - `RunNextDue()` — jump to the next pending due tick and run one pass, or
    return `null` when idle;
  - `HasPending` — queue is non-empty.

The harness never computes due ticks, order, staleness or cancellation itself. It
only moves the injected clock and calls the production scheduler, so a harness
test exercises real scheduling policy.

## Non-goals and ownership

- No production runtime code, clock, epoch or scheduler policy lives here.
  `slforge/nextgen/SLForge.NextGen.Runtime/**` remains owned by its module owner.
- No third-party packages: only the .NET 8 base class library and the runtime
  project reference.
- No wall clock, `Thread.Sleep`, `Task.Delay` or background threads. If a
  scenario needs concurrency it must use the runtime owner-thread guard and an
  explicit test thread; none is scaffolded yet.
- This library does not replace the zero-dependency console test harness in
  `SLForge.NextGen.Tests`. It has no `[Test]` methods and no entry point.

## Project wiring

- `SLForge.NextGen.Tests.csproj` references this project (additive, test-only).
- This project is **not yet added to `SLForge.NextGen.sln`** because solution
  membership is outside the Stage 2 testing write scope. `dotnet build` of the
  solution still builds it transitively through the Tests project. Add it to the
  solution during integration so the build report names it explicitly.

## Current coverage

`SLForgeTestingHarnessTests.cs` in the tests project drives:

- frame stepping (not due / due boundary, tick accounting);
- next-due stepping (`RunNextDue` order and idle `null`);
- repeating work that re-arms without a catch-up burst.

## Planned (not implemented)

- Fixture loader for the cross-language differential set once its schema is
  final; the C# differential test currently parses the fixture format directly
  so the format stays visible in the test.
- A host-bridge scenario harness only if the bridge exposes a deterministic
  "tick and dispatch" seam. The present integration tests call the real bridge
  entry point directly and mark native prerequisites explicitly.
- Additional world behaviors (armor, multipliers, teams) are out of scope until
  the runtime slice defines them; tests must not invent a second damage model.

## Status

**SCAFFOLD / UNBUILT / UNRUN.** No `dotnet` command has been executed against
this project. If Q-02 surfaces a compile issue, fix the test-support code rather
than weakening production APIs.
