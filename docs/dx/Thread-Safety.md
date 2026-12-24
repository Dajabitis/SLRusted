# Thread safety

> **Evidence.** This guide describes the contract documented and enforced by
> [`Plugin.cs`](../../slforge/SLForge.SDK/Plugin/Plugin.cs),
> [`OwnerQueue.cs`](../../slforge/SLForge.SDK/Plugin/OwnerQueue.cs) and the
> command/event contracts. It is STATIC VERIFIED only; concurrency behaviour was
> not exercised at runtime by this DX work.

## The model

SLForge is an owner-thread plugin system. The server owns the live game world,
and the host drains each plugin's work on the **server owner thread**. Plugin
lifecycle transitions are serial. The practical rules:

1. **Live SDK/game access happens on the owner thread.** Event handlers, queued
   command handlers, timers and posted actions are the owner-safe surfaces.
   Immediate command handlers run during command processing and may only
   validate arguments and admit work with `TryPostToOwner`/`RunOnServerAsync`;
   they must not use the live gameplay API (see [Commands](Commands.md)).
2. **Background threads may compute, but must not touch live game objects.**
   Capture immutable data, do the work, and post the result back.
3. **Never block the owner thread** waiting for work that itself needs the owner
   to drain — for example `.Wait()` or `.Result` on `RunOnServerAsync`, or a
   synchronous wait on a task that posts back.
4. **Do not create threads or timers that outlive the generation.** Link them to
   `LifetimeToken` or dispose them in `OnDisabled`. The lifetime is cancelled
   before `OnDisabled`; pending owner work and timer admissions are dropped at
   retirement.

This is a cooperative, in-process contract, not a sandbox. Plugins run with the
host process's privileges; a buggy or hostile plugin can still block a thread,
allocate heavily or call arbitrary code. The runtime's generation checks prevent
stale callbacks and stale registrations, not malicious plugins.

## Do and do not

| Do | Do not |
|---|---|
| Register handlers and commands during enable, or from owner callbacks. | Register from an arbitrary background thread after the plugin may have unloaded. |
| Capture connection/player identity and re-resolve it when the callback runs. | Store a `Player` object or raw connection ID across a boundary and reuse it later. |
| Use `TryPostToOwner` / `RunOnServerAsync` for background results. | Call live APIs directly from a worker thread. |
| Validate arguments in an immediate command handler; queue only owner work. | Block an immediate handler waiting on `RunOnServerAsync`. |
| Keep handlers short; log failures with `Log`. | Sleep, spin, do synchronous I/O or wait on other plugins inside an owner callback. |
| Make your own shared state safe if you use background threads. | Assume `Events`, `Commands`, `Config` or a `Player` are thread-safe. |
| Dispose your own resources in `OnDisabled`. | Start new SDK work from `OnDisabled` (the lifetime is cancelled and the queue is stopping). |

The SDK's collections (`Args`, staged event args, retrieved lists) are not a
general synchronization layer. If you hand data to a background thread, copy the
immutable values you need.

## Background-to-owner pattern

```csharp
// Called from an owner callback or enable hook.
_ = Task.Run(async () =>
{
    // Background: no live game object here.
    var result = await ComputeSomethingAsync(LifetimeToken).ConfigureAwait(false);

    // Post the value back; resolve live objects on the owner thread.
    TryPostToOwner(() =>
    {
        if (!LifetimeToken.IsCancellationRequested)
        {
            Log.Info($"Computed: {result}");
        }
    });
});
```

- `TryPostToOwner` returns `false` when the queue is full (64 entries per
  generation), the generation stopped or the supplied token is already cancelled.
  Only a full-queue rejection is logged (its task faults); a stopped generation
  or pre-cancelled token returns `false` silently. It is not a reliability
  guarantee. Avoid tight retry loops.
- `RunOnServerAsync(Action)` returns a `Task` that completes when the callback
  completes; it may fault. `RunOnServerAsync(Func<Task>)` runs the first segment
  on the owner thread; continuations after an incomplete `await` run on the
  thread pool. Any live access after such an await must post back (or the
  callback must avoid live access).
- Unload cancels the returned task even if the underlying work never completes.
  Do not wait on such a task from the owner thread.

## Sender and player identity

Identity is copied into callbacks so a later reuse of a connection or player slot
does not silently redirect an action:

- Events carry `PlayerIncarnationIdentity` (or copied ID fields). Deferred work
  should re-resolve the incarnation rather than trust the raw connection ID.
- Command contexts expose `TryGetPlayer` (a live lookup supported by the Named
  host) and `TryGetScopedSenderIdentity` (a copied identity supported by the
  Greenfield host). Both re-check the sender's incarnation. A queued callback can
  use only what its active host offers; see [Commands](Commands.md).
- A failed resolve means "do nothing"; it is not an invitation to guess another
  player.

## Shutdown races

At retirement the host stops the generation's owner queue and cancels the
lifetime before calling `OnDisabled`. Consequences:

- A queued action may be discarded; if it already started, it may finish.
- Timers may not fire after unload, but a callback that already started is not
  forcibly aborted.
- New subscriptions/registrations for the stopped generation are rejected.
- Exceptions thrown by callbacks are logged; they do not cancel the host's
  cleanup.

Structure your code so a late callback checks `LifetimeToken` before touching
state, and avoid side effects that must happen exactly once after unload.

## Testing implications

There is no public injectable clock or test scheduler for the plugin
`RunOnce`/`RunEvery` timers. Tests that depend on exact delivery timing should
not rely on plugin timers. `SLForge.Testing.VirtualGameClock` and
`SchedulerHarness` belong to the separate NextGen deferred scheduler and must not
be presented as deterministic plugin-timer coverage.

For handler wiring, `SLForge.Testing.PluginGenerationHarness` and
`HandlerRecorder<TArgs>` drive the NextGen `EventBus`; they do not create a
managed plugin host and are not a substitute for the runtime acceptance listed
outside these guides.

## Related

- [Scheduling](Scheduling.md) — queue admission and timer APIs.
- [Events](Events.md) — staged mutation and per-handler exception isolation.
- [Plugin Lifecycle](Plugin-Lifecycle.md) — retirement order.
