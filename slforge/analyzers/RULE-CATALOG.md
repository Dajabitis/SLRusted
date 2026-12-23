# SLFDEV rule catalog

This is the human-readable index for the `SLForge.Analyzers` diagnostics. The executable
catalog is [`SlfDevRules.cs`](SLForge.Analyzers/SlfDevRules.cs); per-rule pages with
examples and limits are in [`docs/rules/`](docs/rules/README.md).

## Classification policy

Every rule carries exactly one classification tag, both on its `DiagnosticDescriptor`
(`CustomTags`) and in its rule page:

- **PROVEN** — the *pattern* is established from syntax and the semantic model:
  - a listed blocking API is invoked inside a callback whose registration is visible in the
    same compilation unit;
  - a `static` field/property has a handle-backed SDK type;
  - a subscription call is inside a loop or an SLForge callback;
  - a listed risky API is invoked directly inside an event-subscription handler;
  - an async lambda is converted to `Action`/`Action<T>` for a callback registration.
- **HEURISTIC** — the rule relies on an assumption the compiler cannot check:
  - thread context is inferred from a known offload API (`Task.Run`, etc.);
  - a capability name is inferred to be unsupported from the current SDK contract.

**PROVEN does not mean "this will fail at runtime."** It means the source pattern the rule
is about is not a guess; whether it causes a deadlock, race, stale-use or unload defect
depends on runtime execution and the host environment. No rule claims to detect every
runtime error.

## Rules

| Id | Title | Severity | Category | Classification | Help |
|----|-------|----------|----------|----------------|------|
| `SLFDEV0001` | Blocking operation inside a game callback | Warning | Reliability | PROVEN | [page](docs/rules/SLFDEV0001.md) |
| `SLFDEV0002` | Live SDK state access from a worker context | Warning | Threading | HEURISTIC | [page](docs/rules/SLFDEV0002.md) |
| `SLFDEV0003` | Handle-backed SDK value stored in static state | Warning | Lifetime | PROVEN | [page](docs/rules/SLFDEV0003.md) |
| `SLFDEV0004` | Event subscription registered repeatedly or inside a handler | Warning | Lifetime | PROVEN | [page](docs/rules/SLFDEV0004.md) |
| `SLFDEV0005` | Unsupported or proposed SDK capability referenced | Warning | Compatibility | HEURISTIC | [page](docs/rules/SLFDEV0005.md) |
| `SLFDEV0006` | Risky side-effecting operation inside an event handler | Warning | Safety | PROVEN | [page](docs/rules/SLFDEV0006.md) |
| `SLFDEV0007` | Async void callback used as a game handler | Warning | Reliability | PROVEN | [page](docs/rules/SLFDEV0007.md) |

All rules are enabled by default and report at `Warning`. There are no code fixes and no
NuGet packaging in this change.

## Coverage mapping to DX-02

| Required coverage | Rule(s) |
|-------------------|---------|
| Blocking operations inside game callbacks | `SLFDEV0001` |
| Owner-thread state access | `SLFDEV0002` |
| Stale handles | `SLFDEV0003` |
| Subscription lifetime | `SLFDEV0004` |
| Unsupported SDK capabilities | `SLFDEV0005` |
| Risky operations in event handlers | `SLFDEV0006` |
| Additional reliability guard (async void registration) | `SLFDEV0007` |

## Cross-cutting limits

- Analysis is **intraprocedural and callback-registration-based**. A helper method called
  from a callback is not analysed; method-group callbacks and callbacks stored in variables
  are not recognised as callback contexts.
- Callback, thread and subscription detection is by SDK **metadata names** (namespace,
  type and method), so the analyzer has no compile-time dependency on `SLForge.SDK` and
  works against any host compilation using the documented SDK 2.0 surface. Renaming an SDK
  type or adding a new callback surface requires updating `SdkFacts.cs`.
- Generated code is excluded (`GeneratedCodeAnalysisFlags.None`).
- The analyzer cannot see `dynamic`, reflection, IL weaving or source outside the
  compilation.
- The analyzers never modify code, never touch the runtime, and never require the analyzer
  to be loaded into the game.

## Evidence

- Source rules: `SLForge.Analyzers/Rules/`.
- Catalog: `SLForge.Analyzers/SlfDevRules.cs`.
- Fixtures with `// EXPECT: SLFDEVxxxx` markers: `SLForge.Analyzers.Tests/Fixtures/`.
- Tests: `SLForge.Analyzers.Tests/DiagnosticContractTests.cs` and
  `DiagnosticBehaviorTests.cs`.
- Static contract check: `tools/check_analyzers.py` (run in this window).
- Analyzer build/test: **local Q-DX-03 PASS** — Windows, 17/17 tests; CI step added but
  not yet executed, Linux pending.
