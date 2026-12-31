# SLForge Developer-Experience Analyzers (DX-02)

Read-only static checks for SLForge plugin source. The analyzer is a **separate source
project** under `slforge/analyzers/`; it is not part of
`slforge/nextgen/SLForge.NextGen.sln` and no production project references it.

- Main project: `SLForge.Analyzers/SLForge.Analyzers.csproj` (Roslyn analyzer, `netstandard2.0`)
- Test project: `SLForge.Analyzers.Tests/SLForge.Analyzers.Tests.csproj` (`net10.0`, xUnit)
- Rule reference: [RULE-CATALOG.md](RULE-CATALOG.md), one page per rule in
  [docs/rules/](docs/rules/README.md)
- Dependency notices: [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md)

**Build/test status:** compiled and tested locally on Windows under `Q-DX-03` on
2026-12-23: **17/17 analyzer tests passed** (recorded in `docs/dx/status/BUILD-QUEUE.md` and
`docs/dx/status/ACCEPTANCE.md`). The same suite runs in `.github/workflows/ci.yml`
(`slforge_analyzers`) on Ubuntu 24.04 and Windows 2022; the CI step was added after that
local run and **has not executed yet**, so Linux execution remains pending. The static
contract check passes; see "Static contract check".

## Rules

| Id | Rule | Severity | Category | Classification | Fixture |
|----|------|----------|----------|----------------|---------|
| `SLFDEV0001` | Blocking operation inside a game callback | Warning | Reliability | **PROVEN** | [BlockingInGameCallback.cs](SLForge.Analyzers.Tests/Fixtures/BlockingInGameCallback.cs) |
| `SLFDEV0002` | Live SDK state access from a worker context | Warning | Threading | **HEURISTIC** | [OwnerThreadAccess.cs](SLForge.Analyzers.Tests/Fixtures/OwnerThreadAccess.cs) |
| `SLFDEV0003` | Handle-backed SDK value stored in static state | Warning | Lifetime | **PROVEN** | [StaleHandleStorage.cs](SLForge.Analyzers.Tests/Fixtures/StaleHandleStorage.cs) |
| `SLFDEV0004` | Event subscription registered repeatedly or inside a handler | Warning | Lifetime | **PROVEN** | [SubscriptionLifetime.cs](SLForge.Analyzers.Tests/Fixtures/SubscriptionLifetime.cs) |
| `SLFDEV0005` | Unsupported or proposed SDK capability referenced | Warning | Compatibility | **HEURISTIC** | [UnsupportedSdkCapability.cs](SLForge.Analyzers.Tests/Fixtures/UnsupportedSdkCapability.cs) |
| `SLFDEV0006` | Risky side-effecting operation inside an event handler | Warning | Safety | **PROVEN** | [RiskyOperationInEventHandler.cs](SLForge.Analyzers.Tests/Fixtures/RiskyOperationInEventHandler.cs) |
| `SLFDEV0007` | Async void callback used as a game handler | Warning | Reliability | **PROVEN** | [AsyncVoidCallback.cs](SLForge.Analyzers.Tests/Fixtures/AsyncVoidCallback.cs) |

Every descriptor has a stable `SLFDEV` id, title, severity, category, help-link URI and
exactly one classification tag in `CustomTags` (`PROVEN` or `HEURISTIC`).

### PROVEN vs HEURISTIC

- **PROVEN** — the reported pattern itself is established from syntax and/or the semantic
  model in the same compilation unit (an API call inside a visible callback, a `static`
  field of a handle-backed type, an async lambda converted to `Action`). It is **not** a
  claim that the runtime fault will occur.
- **HEURISTIC** — the rule is name-based or relies on an execution-context assumption that
  the compiler cannot check (threading context, missing SDK capability). Treat it as a
  review nudge.

No rule claims full detection. Per-rule limits are documented in the rule pages and
summarized below.

## Recognised callback surfaces

The callback-context helper (`SdkFacts.cs`) uses the real SDK symbols, not a project-local
list of plugin classes. It recognises:

- event subscriptions declared as `IDisposable <Event>(Action<...>, int priority = 0)` on
  `SLForge.SDK.Events.*Subscriptions` (83 methods exist in SDK 2.0.0);
- plugin lifecycle methods `OnEnabled`, `OnDisabled`, `OnPluginEnabled`, `OnRegister`,
  `OnUnregister` on types deriving from `SLForge.SDK.Plugin.Plugin`;
- `RunOnServerAsync`, `RunOnce`, `RunEvery`, `OnServerReady`, `TryPostToOwner`,
  `OnItemUsed`;
- command handlers registered through `IPluginCommands` / `AdminCommandExtensions` and
  damage patch handlers registered through `Patches.Damage.Prefix/Replace/Postfix`.

Method-group callbacks, delegates stored in variables and helper methods called from a
callback are not traced; this is an intraprocedural, source-level analyzer.

## Layout

```
slforge/analyzers/
  README.md, RULE-CATALOG.md, THIRD-PARTY-NOTICES.md
  SLForge.Analyzers/            analyzer assembly (netstandard2.0)
    DiagnosticIds.cs            stable IDs + help-link builder
    SlfDevRules.cs              descriptor catalog (id/title/severity/category/help/classification)
    SdkFacts.cs                 SDK-name-based callback/thread/type facts
    Rules/                      one analyzer per SLFDEV rule
    AnalyzerReleases.*.md       Roslyn release tracking (all rules are Unshipped)
  SLForge.Analyzers.Tests/      xUnit tests and real-SDK fixtures (net10.0)
  docs/rules/                   one page per rule; limits and examples
  tools/check_analyzers.py      Python 3 stdlib static contract check
```

## Dependencies and licenses

These packages were restored from NuGet for the local `Q-DX-03` build on Windows. License
details and upstream links are in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

| Project | Package | Version | License | Purpose |
|---------|---------|---------|---------|---------|
| Analyzer | `Microsoft.CodeAnalysis.CSharp` | 4.8.0 | MIT | Roslyn APIs; `PrivateAssets="all"` |
| Analyzer | `Microsoft.CodeAnalysis.Analyzers` | 3.3.4 | MIT | analyzer authoring/release-tracking rules; `PrivateAssets="all"` |
| Tests | `Microsoft.CodeAnalysis.CSharp` | 4.8.0 | MIT | compile fixtures and host analyzers in-process |
| Tests | `Microsoft.NET.Test.Sdk` | 17.11.1 | MIT | test host |
| Tests | `xunit` | 2.9.2 | Apache-2.0 | test framework |
| Tests | `xunit.runner.visualstudio` | 2.8.2 | Apache-2.0 | test adapter; `PrivateAssets="all"` |
| Tests (in-repo) | `SLForge.Analyzers` | 2.0.0 | repository | analyzer under test |
| Tests (in-repo) | `SLForge.SDK` | 2.0.0 | repository | real SDK project reference; metadata reference for fixtures only |

The analyzer project has **no** `SLForge.SDK` dependency. SDK names (`SLForge.SDK.*`,
`EntityHandle`, facade type names) are matched from symbols provided by whatever
compilation is being analyzed. Only the test project references the local SDK project, so
fixtures compile against the actual 2.0.0 surface.

The analyzer is not signed or published. It carries analyzer-package metadata (package id
`SLForge.Analyzers`, version `2.0.0` matching the SDK, output under `analyzers/dotnet/cs`,
no `lib/` assembly) and can be packed locally with
`dotnet pack slforge/analyzers/SLForge.Analyzers/SLForge.Analyzers.csproj -c Release -o artifacts`.
No package is checked in, and no feed is configured. The analyzer is
under the [license of the server](../../LICENSE); `THIRD-PARTY-NOTICES.md` records the third-party package terms
without changing repository licensing.

## Build and test — local Q-DX-03 passed; CI pending

Per `docs/dx/status/BUILD-QUEUE.md` (`Q-DX-03`), restore/build/test were executed on
Windows on 2026-12-23: **17/17 tests passed**. Commands:

```powershell
# from the repository root
dotnet build slforge/analyzers/SLForge.Analyzers/SLForge.Analyzers.csproj -c Release
dotnet test slforge/analyzers/SLForge.Analyzers.Tests/SLForge.Analyzers.Tests.csproj -c Release
```

The first build requires NuGet restore of the packages listed above. The tests do not
require the analyzer to be installed in the game: `AnalyzerTestHarness` builds an in-memory
compilation from each fixture plus a real `SLForge.SDK` metadata reference and runs the
seven analyzers via `CompilationWithAnalyzers`.

The same `dotnet test` command is wired into CI as the `slforge_analyzers` step in
`.github/workflows/ci.yml` (job matrix `ubuntu-24.04`, `windows-2022`), and the static
contract checker runs as the `slforge_analyzer_contract` step. Both outcomes are written to
`target/ci/checks.json`. At the time of this audit these steps have not run; the first
Ubuntu run will be the first Linux execution.

## Opt-in plugin wiring — templates carry an inert block

All nine `templates/plugins/*/Plugin.csproj` projects now contain an inert-by-default
local analyzer reference. The analyzer is **not active by default**: no package feed or
hard package dependency is required, and when the property is unset the conditional
ProjectReference is skipped at evaluation. The block is:

```xml
<PropertyGroup>
  <SLForgeAnalyzersProject Condition="'$(SLForgeAnalyzersProject)' == ''"></SLForgeAnalyzersProject>
</PropertyGroup>
<ItemGroup Condition="'$(SLForgeAnalyzersProject)' != ''">
  <ProjectReference Include="$(SLForgeAnalyzersProject)"
                    ReferenceOutputAssembly="false"
                    OutputItemType="Analyzer" />
</ItemGroup>
```

For a local pre-release review, build a generated plugin with the analyzer project path
(absolute is clearest; from the repository root in PowerShell):

```powershell
$analyzer = (Resolve-Path 'slforge/analyzers/SLForge.Analyzers/SLForge.Analyzers.csproj').Path
dotnet build <generated-plugin-folder> -c Release "-p:SLForgeAnalyzersProject=$analyzer"
```

`slforge build` does not currently forward arbitrary MSBuild properties, so use direct
`dotnet build` for this opt-in. When the property is unset, normal and offline generated-plugin
builds are unchanged. Once the analyzer package is available in a feed, the equivalent
disabled-by-default opt-in is a `SLForge.Analyzers` `PackageReference` (version `2.0.0`,
`PrivateAssets="all"`). This template wiring uses only the local project property; no
`SLForge.Analyzers` feed is assumed. Background is recorded in `ANALYZER-COVERAGE.md` under
the Night-Coordination `Reports/SDK` folder.

**Verification status:** the inert block is covered by the CLI's static tests; compiler
diagnostics from a generated plugin remain **NOT RUN**. No `dotnet build` was performed for
this wiring, and the analyzer's own Q-DX-03 test run did not compile a generated plugin
through this property.

## Static contract check — what was run

`tools/check_analyzers.py` uses only the Python 3 standard library and performs no build,
restore, network access or game access. Run from the repository root:

```powershell
python slforge/analyzers/tools/check_analyzers.py
```

It checks, among other things:

- exactly the seven expected `SLFDEV` ids exist, in the catalog, release-tracking file,
  rules docs and fixtures;
- every descriptor has a title, message, allowed category, `Warning` severity, help link
  built by `DiagnosticIds.HelpLink`, and one PROVEN/HEURISTIC tag matching its rule page;
- each rule id has a fixture with at least one `// EXPECT: <id>` marker, and no fixture
  marks an unknown id;
- each rule page exists at the path used by its help link and links to an existing fixture;
- the analyzer project has no `SLForge.SDK` project/package reference and no production
  project or solution references the analyzers;
- README and third-party notices name every declared dependency/version and license.

Re-run after the 2026-12-23 documentation sync: **183 passed, 0 failed**. The static check
passing is not a substitute for `dotnet test`.

## Help links

Help links use:

`https://github.com/klo344343/SLRusted/blob/feature/slforge-dx/slforge/analyzers/docs/rules/<ID>.md`

The target files exist in this source tree, so the links resolve once the
`feature/slforge-dx` branch is published or the change is merged to the public repository.
If the branch name or repository location changes before publication, update
`DiagnosticIds.HelpLinkBase` and the rule pages together (the static check verifies the
docs paths, not the branch URL).

## What is not covered

- No code fixes, no published NuGet package and no runtime/game integration. Analyzer
  package metadata exists and the package can be packed locally; it is not installed in a
  running server.
- **Opt-in only, not active by default.** The nine templates and `slforge new` output contain
  the inert `SLForgeAnalyzersProject` block but no `SLForge.Analyzers` package reference,
  `AnalysisLevel` or props file. Unless the caller passes the property, SLFDEV diagnostics
  do not appear when building a generated plugin. Compiler diagnostics through this template
  opt-in are **NOT RUN**. See `docs/dx/status/` and the Night-Coordination
  `ANALYZER-COVERAGE.md` audit.
- No interprocedural data-flow analysis and no full threading model. Constructs in the
  per-rule "Limits" sections are intentionally out of scope.
- The analyzer does not add APIs to the SDK. Custom roles remain PROPOSED and are reported
  by `SLFDEV0005`; no code in this folder invents runtime features.

## Suppressing a diagnostic

For a reviewed false positive use the normal C# mechanisms, scoped as narrowly as possible:

```csharp
#pragma warning disable SLFDEV0002
// reviewed: value is a pure snapshot and the worker only reads it
#pragma warning restore SLFDEV0002
```
