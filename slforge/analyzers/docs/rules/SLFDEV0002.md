# SLFDEV0002 — Live SDK state access from a worker context

- **Id:** `SLFDEV0002`
- **Severity:** Warning
- **Category:** Threading
- **Classification:** HEURISTIC
- **Help link:** <https://github.com/klo344343/SLRusted/blob/feature/slforge-dx/slforge/analyzers/docs/rules/SLFDEV0002.md>
- **Fixture:** [OwnerThreadAccess.cs](../../SLForge.Analyzers.Tests/Fixtures/OwnerThreadAccess.cs)

## What it reports

A member of a live SDK feature or world facade is read or called from inside an explicit
worker offload:

- `SLForge.SDK.Features.*` and `SLForge.SDK.World.*` members (for example `Player.Health`,
  `Players.List.Count`, `Player.Get`, `Players.TryGet`);
- inside `Task.Run`, `Task.ContinueWith`, `Task.Factory.StartNew`,
  `ThreadPool.QueueUserWorkItem`, `new Thread(...)`, `new Timer(...)` and
  `Parallel.For/ForEach/Invoke`.

Value snapshots/identities (types whose names end in `Snapshot`, `Identity`, `Entry`,
`Loadout`, `Views` or `Reads`) and enum members are ignored.

```csharp
Events.Player.Joined(e =>
{
    var player = e.Player;
    Task.Run(() =>
    {
        _ = player.Health;   // SLFDEV0002
        _ = Players.List;    // SLFDEV0002
    });

    Task.Run(() =>
    {
        TryPostToOwner(() => _ = player.Health); // safe: returns to the owner thread
    });
});
```

## Why it matters

The SLForge SDK documents that live gameplay state is only safe to touch from owner
callbacks; only immutable captured data should cross threads. Reading a handle-backed
facade or a live collection from a worker is a data race with the game simulation.

## What HEURISTIC means here

The analyzer infers worker context from a known offload API. It cannot see thread context
in general, and it cannot prove that a particular member access actually races. The
diagnostic is a review trigger: route the access through `RunOnServerAsync` or
`TryPostToOwner`, or copy immutable data before offloading.

## Limits

- Only explicit offload lambdas are inspected. A worker created elsewhere and calling a
  method of the plugin, or a callback registered on a custom thread, is not reported.
- Helper methods called from the offload that touch live SDK state are not tracked
  (no interprocedural analysis).
- `async` lambdas that await and then touch live state are not reported; async-offload
  tracking is limited to synchronously nested lambdas.
- `new Timer`/`new Thread` are matched by constructed type name; custom timer wrappers and
  `System.Timers.Timer` event-handler methods passed by group are not covered.
- `IReadOnlyList<Player>` produced by `Players.List` is live; only the `Players.List`
  access itself is reported, not later enumeration on the worker thread.
- A callback registration wrapped in an offload (`Task.Run(() => TryPostToOwner(...))`) is
  treated as safe, because the callback body returns to the owner thread.
