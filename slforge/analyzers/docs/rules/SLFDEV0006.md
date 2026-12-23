# SLFDEV0006 — Risky side-effecting operation inside an event handler

- **Id:** `SLFDEV0006`
- **Severity:** Warning
- **Category:** Safety
- **Classification:** PROVEN
- **Help link:** <https://github.com/klo344343/SLRusted/blob/feature/slforge-dx/slforge/analyzers/docs/rules/SLFDEV0006.md>
- **Fixture:** [RiskyOperationInEventHandler.cs](../../SLForge.Analyzers.Tests/Fixtures/RiskyOperationInEventHandler.cs)

## What it reports

A synchronous side effect invoked directly inside an SLForge **event subscription handler**:

- `Process.Start`
- `Environment.Exit`, `Environment.FailFast`
- `File.Delete`, `WriteAll*`, `AppendAll*`, `Move`, `Copy`, `Replace`, `Create*`, `Open*`
- `Directory.Delete`, `CreateDirectory`, `Move`

```csharp
Events.Player.Joined(e =>
{
    File.Delete("cache.txt");        // SLFDEV0006
    Process.Start("cmd.exe", "/c rem"); // SLFDEV0006
    Environment.Exit(0);             // SLFDEV0006
});
```

## Why it matters

Event handlers run on the owner thread. Synchronous disk, process and exit work in a
handler can block the game loop, and `Environment.Exit`/`FailFast` terminate the host. A
plugin should queue file or process work to an explicit background task and keep the
handler short; output should go through plugin logging rather than direct process exits.

## What PROVEN means here

The analyzer proves that a listed API is called inside an event-subscription lambda in the
same compilation unit. It does not prove that the operation will stall a particular host
or that it is unsafe in every environment (for example a tiny in-memory file). Review the
call site and move the work off the owner thread.

## Limits

- Only event subscription handlers are covered. The same operation inside a command
  handler, owner-work callback, patch handler or lifecycle method is not reported by this
  rule.
- Operations performed through `FileInfo`, `DirectoryInfo`, `FileStream`, `StreamWriter`,
  async `*Async` variants, helper methods or wrappers are not detected.
- `Process.Kill`, registry access, network calls, and `Environment.SetEnvironmentVariable`
  are not in the list.
- A call inside a nested `Task.Run` lambda is not reported, since it is offloaded (it may
  still be risky for other reasons).
