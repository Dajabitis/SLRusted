# SLFDEV0004 — Event subscription registered repeatedly or inside a handler

- **Id:** `SLFDEV0004`
- **Severity:** Warning
- **Category:** Lifetime
- **Classification:** PROVEN
- **Help link:** <https://github.com/klo344343/SLRusted/blob/feature/slforge-dx/slforge/analyzers/docs/rules/SLFDEV0004.md>
- **Fixture:** [SubscriptionLifetime.cs](../../SLForge.Analyzers.Tests/Fixtures/SubscriptionLifetime.cs)

## What it reports

An event subscription invocation under `SLForge.SDK.Events.*Subscriptions` (for example
`Events.Player.Joined(...)`, `Events.Server.RoundStarted(...)`) that is executed:

- inside a `for`, `foreach`, `while` or `do` loop, or
- inside another SLForge callback (event handler, owner work, command handler, patch
  handler).

```csharp
Events.Player.Joined(e =>
{
    Events.Server.RoundStarted(ev => { }); // SLFDEV0004: every join subscribes again
});

for (var i = 0; i < 2; i++)
{
    Events.Server.RoundEnded(ev => { }); // SLFDEV0004
}
```

## Why it matters

Subscriptions live for the current plugin generation and are released when the plugin
unloads. Repeated registration in the same generation accumulates duplicate callbacks, so a
handler may run more times than intended and hold objects alive longer than intended.

Discarding the returned `IDisposable` is **not** by itself a leak: the SDK clears generation
subscriptions on unload. This rule is about accumulation, not about ignoring the token.

## What PROVEN means here

The subscription call, its callback context, and the enclosing loop are proven from syntax
and symbols. Whether the loop body actually executes more than once at runtime is not
proven.

## Limits

- Registration in a helper method that is called repeatedly from a callback is not
  reported (no interprocedural analysis).
- Registration through a method group that wraps the subscription call, or through a
  conditional that is effectively a loop, is not reported.
- Registration inside a plugin lifecycle method is allowed unless it is inside a loop.
- A subscription established once per plugin unload and never repeated is not reported.
