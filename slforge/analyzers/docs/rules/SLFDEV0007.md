# SLFDEV0007 — Async void callback used as a game handler

- **Id:** `SLFDEV0007`
- **Severity:** Warning
- **Category:** Reliability
- **Classification:** PROVEN
- **Help link:** <https://github.com/klo344343/SLRusted/blob/feature/slforge-dx/slforge/analyzers/docs/rules/SLFDEV0007.md>
- **Fixture:** [AsyncVoidCallback.cs](../../SLForge.Analyzers.Tests/Fixtures/AsyncVoidCallback.cs)

## What it reports

An `async` lambda passed to an SLForge callback registration whose parameter type is
`System.Action` or `System.Action<T>`. Such a lambda is converted to `async void`.

```csharp
Events.Player.Joined(async e => // SLFDEV0007
{
    await Task.Delay(1);
});

RunEvery(TimeSpan.FromSeconds(1), async () => // SLFDEV0007
{
    await Task.Delay(1);
});
```

`RunOnServerAsync` has a `Func<Task>` overload and is not reported when overload resolution
selects it.

## Why it matters

An `async void` handler looks asynchronous but is not awaitable by the host. After the
first incomplete `await`, the rest of the body runs on a continuation thread rather than
the owner callback; live SDK access there is unsafe. An exception thrown after an `await`
is not observable by the caller and may tear down the process. Use
`RunOnServerAsync(Func<Task>)`, queue each job with `RunOnServerAsync`, or keep the handler
synchronous and post follow-up work explicitly.

## What PROVEN means here

The analyzer proves that an async lambda is converted to a void-returning action delegate
in a recognised SLForge registration. It does not prove the callback will actually
suspend; if every await completes synchronously, no continuation thread is used.

## Limits

- `async void` methods passed by method group, async local functions, and async lambdas
  stored in variables before being passed are not reported.
- Custom delegate types and `Expression<...>` conversions are not considered.
- Lambdas passed to non-SLForge APIs (even with `Action` parameters) are ignored.
- The analyzer does not flag a callback lambda that calls a synchronous helper with an
  internal `await`; that helper needs its own review.
