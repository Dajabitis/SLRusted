# Scheduling and deferred owner work

> **Evidence.** IMPLEMENTED API read from
> [`Plugin.cs`](../../slforge/SLForge.SDK/Plugin/Plugin.cs) and
> [`OwnerSchedule.cs`](../../slforge/SLForge.SDK/Plugin/OwnerSchedule.cs).
> The scheduling timings are owned by the host runtime and are not RUNTIME
> VERIFIED by this guide.

Plugin callbacks run on the server owner thread. Use the SDK helpers below rather
than `Thread.Sleep`, `Task.Delay(...).Wait()`, `.Result` or your own thread. The
SDK's owner queue has capacity **64** per plugin generation; admission failures
are reported as described below, never as silent loss.

## Choose the helper

| Helper | Use for | Result |
|---|---|---|
| `OnServerReady(Action)` | Run setup at the next safe owner phase after enable (for example, register content before granting it). | `void`; admission failures throw. |
| `RunOnce(TimeSpan delay, Action)` | One delayed owner callback. | `IDisposable` that cancels it. |
| `RunEvery(TimeSpan period, Action)` | Repeating owner callback. | `IDisposable` that cancels it. |
| `TryPostToOwner(Action, CancellationToken = default)` | Fire-and-forget owner callback from any thread. | `true` if admitted; `false` when stopped/full/cancelled. |
| `RunOnServerAsync(Action, CancellationToken = default)` | Awaitable owner callback (for code that needs completion). | `Task`. |
| `RunOnServerAsync(Func<Task>, CancellationToken = default)` | Asynchronous work whose first segment is owner-bound. | `Task`; continuations after an incomplete await are on the thread pool and must post back before touching live game state. |

All of these are tied to the plugin generation. Unload stops the owner queue and
cancels the lifetime, so queued work for that generation does not run. A callback
that has already started may finish.

## Timer semantics

- `RunOnce` accepts a non-negative delay. It runs once after the delay, on the
  owner thread.
- `RunEvery` requires a positive period. It runs after the first period, then
  waits a full period **after each callback completes** — it does not accumulate
  catch-up callbacks when owner drains are slow.
- Positive periods shorter than 1 ms are treated as 1 ms.
- Disposing the returned token cancels a timer that has not started; unloading the
  plugin also cancels it. Neither can interrupt a callback that has already begun.
- Timer delays use real time. There is no public injectable clock for plugin
  timers, so do not write tests that assume exact tick alignment.

## Example

From the pattern in
[`examples/HelloPlugin`](../../slforge/examples/HelloPlugin/HelloPlugin.cs):

```csharp
public sealed class HelloPlugin : Plugin<HelloConfig>
{
    protected override void OnPluginEnabled()
    {
        RunEvery(TimeSpan.FromSeconds(Config.IntervalSeconds), () =>
        {
            // Runs on the owner thread.
            Log.Info("Periodic hello.");
        });
    }
}
```

For a one-off warm-up, store or dispose the handle yourself:

```csharp
IDisposable? tick = null;

protected override void OnPluginEnabled()
{
    tick = RunEvery(TimeSpan.FromSeconds(30), () => { /* owner work */ });
}

public override void OnDisabled()
{
    tick?.Dispose();
    tick = null;
}
```

You do not have to dispose timers in `OnDisabled` for correctness — unload cancels
them — but explicit disposal makes intent clear and supports early shutdown.

## Queueing from background code

Background work may use `TryPostToOwner`, but only **immutable captured data**
should cross the thread boundary. Resolve live objects and identities inside the
owner callback:

```csharp
// Worker thread:
if (!TryPostToOwner(() =>
    {
        // Owner thread: re-check the player and live state here.
    }))
{
    // Queue was full or the generation stopped. Do not spin or retry tightly.
}
```

`TryPostToOwner` returns `false` when the generation has stopped, the queue is
full, or the supplied cancellation token is already cancelled. A full queue
produces a faulted task and the host logs the rejection; stopped-generation and
already-cancelled-token rejections return a canceled task and `false` silently.
The action's exceptions are caught and logged by the host. Queue admission is
not a delivery guarantee and does not mean a permission or sender check was
repeated.

`RunOnServerAsync(Action)` returns a task that completes after the callback; it
is useful when background code needs to await completion and handle exceptions.
The `Func<Task>` overload starts on the owner thread but any continuation after
an incomplete await runs on the thread pool; post back (or avoid live access) in
those continuations. Never wait for either overload synchronously from the owner
thread: the owner has to drain the queue for the task to finish. Unload cancels
the returned task even if the work never finishes.

## Cancellation with `LifetimeToken`

`LifetimeToken` is cancelled before `OnDisabled`. Link your own async waits and
timers to it:

```csharp
private async Task PumpAsync()
{
    using var timer = new PeriodicTimer(TimeSpan.FromSeconds(1));
    try
    {
        while (await timer.WaitForNextTickAsync(LifetimeToken))
        {
            // Continuation on the thread pool: post back before touching
            // live game state.
            TryPostToOwner(() => { /* owner-thread work */ });
        }
    }
    catch (OperationCanceledException)
    {
        // Unload/reload cancellation.
    }
}

protected override void OnPluginEnabled()
{
    _ = PumpAsync(); // In production code, observe/log the returned task too.
}
```

The enable hooks (`OnPluginEnabled`/`OnEnabled`) are synchronous. If you start
async work from them, observe the returned task and link it to `LifetimeToken`.
Do not let exceptions escape unobserved.

## Relationship to NextGen's deferred scheduler

`SLForge.NextGen.Runtime.Scheduling.DeferredScheduler` and its `GameClock` /
`RoundEpochSource` are a separate runtime contract, tested through
`SLForge.Testing.SchedulerHarness` and `VirtualGameClock`. They are **not** the
plugin `RunOnce`/`RunEvery` API and do not control plugin timers. Do not use
`VirtualGameClock` to claim deterministic plugin scheduling.

## Related

- [Events](Events.md) — each event handler is already an owner callback.
- [Thread Safety](Thread-Safety.md) — captured data, posting and shutdown rules.
- [Plugin Lifecycle](Plugin-Lifecycle.md) — when unload cancels work.
