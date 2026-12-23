# SLFDEV0001 — Blocking operation inside a game callback

- **Id:** `SLFDEV0001`
- **Severity:** Warning
- **Category:** Reliability
- **Classification:** PROVEN
- **Help link:** <https://github.com/klo344343/SLRusted/blob/feature/slforge-dx/slforge/analyzers/docs/rules/SLFDEV0001.md>
- **Fixture:** [BlockingInGameCallback.cs](../../SLForge.Analyzers.Tests/Fixtures/BlockingInGameCallback.cs)

## What it reports

A synchronous blocking wait is invoked where **the same compilation unit shows**
that the current code runs inside an SLForge callback:

- `Task.Wait`, `Task<T>.Wait`, `Task.WaitAll`, `Task.WaitAny`, `Task<T>.Result`
- `.GetAwaiter().GetResult()` on task awaiters
- `Thread.Sleep`, `SpinWait.SpinUntil`
- `Wait` / `WaitOne` on `System.Threading` types such as `SemaphoreSlim` and wait handles

Callback registers recognised by the analyzer:

- event subscriptions under `SLForge.SDK.Events.*` (`Events.Player.Joined(...)`, etc.);
- plugin lifecycle methods `OnEnabled`, `OnDisabled`, `OnPluginEnabled`, `OnRegister`, `OnUnregister`;
- owner-work helpers `RunOnServerAsync`, `RunOnce`, `RunEvery`, `OnServerReady`, `TryPostToOwner`, `OnItemUsed`;
- command handlers registered through the plugin command API;
- damage patch handlers registered through `Patches.Damage.Prefix/Replace/Postfix`.

## Why it matters

Those callbacks run on the host owner thread. Blocking that thread stalls the game; for
example, `RunOnServerAsync(...).Wait()` inside an event handler waits for work that can
only be drained by the very owner queue the handler is occupying. The SDK guidance is to do
live work inside synchronous owner callbacks and to move blocking work to a worker thread.

```csharp
// Flagged: the join/await is performed on the owner thread.
Events.Player.Joined(e =>
{
    RunOnServerAsync(() => { }).Wait(); // SLFDEV0001
});
```

## What PROVEN means here

The analyzer proves that a documented blocking API is used inside a syntactically visible
SLForge callback. It does **not** prove that the block actually stalls this build of the
host or that it deadlocks; both depend on runtime state. Treat the diagnostic as a review
trigger, not as a crash report.

## Limits

- Callbacks passed by method group, stored in delegates, or invoked through helper methods
  are not recognised.
- Calls inside a helper method that is itself called from a callback are not tracked
  (no interprocedural analysis).
- Blocking primitives outside the list above (for example `Thread.Join`, `Monitor.Enter`,
  `ManualResetEventSlim.Wait` on a custom type, `Task.Delay(...).WaitAsync()`) are not
  reported.
- A call inside an explicit `Task.Run`-style offload lambda is not reported: the wait is
  then on a worker thread. An `async` handler that awaits an incomplete task and later
  blocks on the continuation thread is not this rule's target (see `SLFDEV0007`).
