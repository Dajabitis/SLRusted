# RESERVE-02 — Independent Documentation, Snippet, and Dependency/License Audit

- **Task:** `task-26` — RESERVE-02 (independent reserve audit)
- **Agent:** Reserve Agent R2 (`commands-revision`)
- **Worktree:** `D:/SLRusted-Coordination/SLForge-DX`, branch `feature/slforge-dx`, HEAD `27a03f93`
- **Owned write scope:** this file only. No docs, SDK, analyzer, test, or runtime files were edited.
- **Method:** read-only source inspection, Python 3 standard-library checks, and the document/analyzer/inspector Python entry points. **No build, `dotnet`, `cargo`, test-run of C#, network access, or commit was performed.**
- **Overall result:** **PASS (static only).** All seven findings (F1–F7) were resolved by task-27 and independently re-verified. No invented SDK API name and no broken relative Markdown link was found. Runtime behavior and runtime acceptance were not assessed.

## Re-verification after task-27

All seven findings below are **RESOLVED**; remaining findings: **0**. Follow-up inspection of the current worktree confirmed the corrected wording at each stated location, with no remaining duplicate copy of the erroneous wording in the non-status DX docs. During re-verification:

- `tools/dx-acceptance/check_dx.py` passed **538 checks, 0 failed**, exit 0.
- The relative-link scan passed: **22 Markdown files, 120 relative targets, 0 missing**.
- `docs/dx/Scheduling.md` and `docs/dx/Thread-Safety.md` now agree that only a full-queue rejection is logged; `docs/dx/Configuration.md` now agrees with the SDK's missing-directory/silent-fallback behavior.

## Summary

| Area | Result | Basis |
|---|---|---|
| C#/shell snippets and API names | **PASS** | Every referenced SDK/manifest/CLI entry point exists. Corrections F1, F3, F5, F6 applied and re-verified. |
| Install layout, reload/unload, thread rules, manifest strictness, `.sfpkg`, PROPOSED gate | **PASS** | Host, loader, SDK, and CLI behavior match the documents. Corrections F2, F4, F7 applied and re-verified. |
| Relative Markdown links | **PASS** | 120 relative links across 22 Markdown files under `docs/dx/`; 0 unresolved. |
| Analyzer dependency/license inventory | **PASS (direct packages)** | Declared versions and licenses match the notices and checker (183 passed, 0 failed). Transitives were not audited. |
| `SLForge.Testing` additions | **PASS** | Additions are confined to test-support code, are unreferenced elsewhere, and use existing NextGen contracts. |
| Runtime verification | **NOT PERFORMED** | Static inspection only. The DX documents themselves claim static, not runtime, verification. |
| Inspector documentation | **PASS** | 64 Python tests pass; inspected/report claims match the implementation. |

## Findings (all RESOLVED)

All findings below were originally FAIL. Each is now **RESOLVED** after task-27; the original finding record is retained and the verified fix is cited per finding.

| ID | Severity | Original location | Result |
|---|---|---|---|
| F1 | Medium | `docs/dx/Configuration.md:64-67`, `docs/dx/Migration-EXILED.md:20` | **RESOLVED** |
| F2 | Medium | `docs/dx/Packaging.md:43,175` | **RESOLVED** |
| F3 | Low | `docs/dx/Configuration.md:58-62` (also mirrored by `Plugin.cs:303-304`) | **RESOLVED** |
| F4 | Low | `docs/dx/Scheduling.md:98-100`, `docs/dx/Thread-Safety.md:71-74` | **RESOLVED** |
| F5 | Low | `docs/dx/Plugin-Lifecycle.md:39` | **RESOLVED** |
| F6 | Low | `docs/dx/Commands.md:53` | **RESOLVED** |
| F7 | Low / advisory | `docs/dx/Packaging.md:173` | **RESOLVED** |

### F1 — RESOLVED (Medium): Missing JSON members do not use "deserializer defaults"

**Original claim (pre-fix).** `docs/dx/Configuration.md:64-67` said fields missing from an existing file use "the normal .NET deserializer defaults, not `TConfig` property initializers"; `docs/dx/Migration-EXILED.md:20` said defaults come from property initializers only when the file is missing.

**Evidence.** `Plugin<TConfig>` requires `new()` and deserializes with the parameterless `JsonSerializer.Deserialize<T>()` overload (`slforge/SLForge.SDK/Plugin/Plugin.cs:176`, `:306`). Under `System.Text.Json`, the parameterless constructor and property initializers run first, and absent members are left at those initialized values; "deserializer defaults" are not reapplied over them. Explicit JSON `null` is the case that overwrites a non-nullable initializer. The sentence therefore misstates the behavior a migration author needs when adding `required` members.

**Recommended fix.** State that an omitted member keeps the value assigned by the `TConfig` property initializer (constructor default), while an explicit JSON `null` sets the member to null. Keep the advice to use `required`/nullable handling when absence must be detected, but do not promise per-field deserializer defaults. Apply the same correction to the migration note.

**Resolution (task-27).** Re-verified: `docs/dx/Configuration.md:66-71` and `docs/dx/Migration-EXILED.md:20` now state that omitted members retain constructor/property-initializer values and that explicit JSON `null` overwrites.

**Limitation.** This is inferred from the BCL contract and the untouched source call; no C# execution was performed.

### F2 — RESOLVED (Medium): Shared assemblies are not looked up in "a dependency plugin's directory"

**Original claim (pre-fix).** `docs/dx/Packaging.md:43` and `:175` described shared-assembly files as living in this plugin's directory or "a dependency plugin's directory." This conflicted with the same document's correct "dependency roots" wording at `:49-50` and with the host.

**Evidence.**
- `slforge/greenfield/SLForge.Host.Packages/SidecarPackages.cs:38-46` passes the supplied `dependencyRoots` to `SharedContracts.Capture`.
- `slforge/greenfield/SLForge.Host.Packages/ManagedPackageBatch.cs:223-224` supplies `storage?.Dependencies` as those roots.
- `slforge/greenfield/SLForge.Host.Packages/SharedContracts.cs:30-38` searches each configured dependency root and then the plugin's own directory (`dependencyRoots.Append(directory)`).
- `slforge/greenfield/SLForge.Host.Packages/InstallationScope.cs:31-37` defines those roots as the explicit `dependencies` array of the installation scope.

The loader has no implicit step that searches each plugin ID's install folder. A DLL placed only in a dependency plugin's directory is not found unless that folder (or a parent/root containing it) is configured as a dependency root.

**Recommended fix.** Replace "a dependency plugin's directory" in both places with "a configured installation dependency root (the installation scope's `dependencies` path)" and keep the distinction between manifest `dependencies` (plugin IDs) and installation-scope dependency roots.

**Resolution (task-27).** Re-verified: `docs/dx/Packaging.md:43` and `:178` now say a configured installation dependency root or the plugin directory, and explicitly warn at `:50-54` that manifest `dependencies` are plugin IDs, not paths. No duplicate "dependency plugin's directory" wording remains in the non-status DX docs.

### F3 — RESOLVED (Low): A missing configuration directory does not log an error

**Original claim (pre-fix).** `docs/dx/Configuration.md:58-62` said a missing configuration directory makes `Plugin<TConfig>` use defaults and log an error.

**Evidence.**
- `slforge/SLForge.SDK/Plugin/Plugin.cs:320-328`: only a null `ConfigurationDirectory` returns fresh defaults with no log; a non-null path calls `LoadOrCreateConfig`.
- `slforge/SLForge.SDK/Plugin/Plugin.cs:168-177`: when `settings.json` is missing, `WriteSettingsFile` is called.
- `slforge/SLForge.SDK/Plugin/Plugin.cs:188-191`: `WriteSettingsFile` calls `Directory.CreateDirectory(directory)`, so a not-yet-existing directory is created and no error is logged.
- A log entry occurs only when reading, creating, writing, or deserializing fails (`Plugin.cs:324-327`).

The SDK XML comment at `slforge/SLForge.SDK/Plugin/Plugin.cs:303-304` repeats the same overbroad claim; that is a source-comment issue outside this audit's write scope.

**Recommended fix.** Say that a null configuration directory silently yields defaults; a non-null but not-yet-created directory is created when defaults are written; a logged fallback occurs when the file/directory cannot be read, created, written, or deserialized.

**Resolution (task-27).** Re-verified: `docs/dx/Configuration.md:58-64` now matches the SDK behavior. The SDK XML comment at `slforge/SLForge.SDK/Plugin/Plugin.cs:303-304` was outside this audit's write scope and was not modified.

### F4 — RESOLVED (Low): Not every `TryPostToOwner` rejection is logged

**Original claim (pre-fix).** `docs/dx/Scheduling.md:98-100` said `TryPostToOwner` returns false when stopped/full/pre-canceled and "a rejection is logged"; `docs/dx/Thread-Safety.md:71-74` said the same.

**Evidence.**
- `slforge/SLForge.SDK/Plugin/Plugin.cs:249-258` logs a warning only when the returned task is faulted.
- `slforge/SLForge.SDK/Plugin/OwnerQueue.cs:30-36`: a full queue returns an exception/faulted task (logged); a pre-canceled token returns a canceled task (`:31`) and a stopped generation returns a canceled task (`:35`) — both are returned as `false` without a log.
- Separately, exceptions thrown when a queued callback runs are surfaced through the task/owner handling, not this rejection log.

**Recommended fix.** State that a full queue produces a logged rejection, while returns caused by a stopped generation or an already-canceled token are silent `false` results. Keep the warning not to spin or retry tightly.

**Resolution (task-27).** Re-verified: `docs/dx/Scheduling.md:98-102` and `docs/dx/Thread-Safety.md:71-75` now state that only a full-queue rejection is logged and that stopped/pre-canceled returns are silent. No duplicate claim remains in the non-status docs.

### F5 — RESOLVED (Low): `SLForgeModule` cannot override `OnDisabled`

**Original claim (pre-fix).** `docs/dx/Plugin-Lifecycle.md:39` said "All three can override `OnDisabled`."

**Evidence.** `slforge/SLForge.SDK/Plugin/Plugin.cs:336-341` seals both `SLForgeModule.OnEnabled` and `SLForgeModule.OnDisabled`; the module's cleanup hook is `OnUnregister()` (`:339`, `:341`). The table at `docs/dx/Plugin-Lifecycle.md:37` already states that both hooks are sealed, so line 39 contradicts line 37.

**Recommended fix.** Say "`Plugin` and `Plugin<TConfig>` can override `OnDisabled`; `SLForgeModule` must use `OnUnregister`."

**Resolution (task-27).** Re-verified: `docs/dx/Plugin-Lifecycle.md:39-41` now gives the correct split (`Plugin`/`Plugin<TConfig>` may override; `SLForgeModule` uses `OnUnregister`).

### F6 — RESOLVED (Low): Command-name case matching is not ASCII-only

**Original claim (pre-fix).** `docs/dx/Commands.md:53` said names match "ASCII-case-insensitively."

**Evidence.** `slforge/SLForge.SDK/Plugin/Commands.cs:147-154` normalizes every name with `name.ToLowerInvariant()`, and dispatch looks up `context.Name.ToLowerInvariant()` (`:221`). Command names may contain non-ASCII characters; only permission-name parsing is ASCII-oriented (`slforge/SLForge.SDK/Plugin/AdminCommands.cs:64-71`).

**Recommended fix.** Say "names are matched case-insensitively using invariant lowercasing" (and keep the separate statement that built-in permission names are ASCII-case-insensitive). If the intent is to restrict names to ASCII, that would need a code change, not a doc change.

**Resolution (task-27).** Re-verified: `docs/dx/Commands.md:53-55` now says names are matched case-insensitively using invariant lowercasing.

### F7 — RESOLVED (Low, advisory): A non-public entry type is not rejected by the shown checks

**Original claim (pre-fix).** `docs/dx/Packaging.md:173` listed "non-public type" as a likely cause of "Entry type not found / not a plugin."

**Evidence.** The entry binding checks assignability, abstractness, open generics, and a public parameterless constructor (`slforge/greenfield/SLForge.Host.Game/Runtime/ManagedNotificationSession.cs:45-52`), and resolves the type by name through `Assembly.GetType` (`slforge/greenfield/SLForge.Host.Packages/PinnedPluginImage.cs:12-16`). There is no check that the type itself is public in these paths. The listed failure causes are therefore too broad: a missing public parameterless constructor is the documented, directly checked condition.

**Recommended fix.** Drop "non-public type" from the cause list or describe the actual checked conditions (type name resolution, `Plugin` assignability, non-abstract, non-generic, public parameterless constructor). This is advisory because runtime entry binding was not executed and the reflection construction path was not exercised.

**Resolution (task-27).** Re-verified: `docs/dx/Packaging.md:176` now lists the actual checked conditions and no longer lists "non-public type" as a failure cause.

## Verified PASS areas

### Relative links — PASS

A Python checker resolved every Markdown link and image target in `docs/dx/**/*.md` (relative to the source file, excluding `http(s):`, `mailto:`, and in-page `#` anchors). Result: **22 files, 120 relative targets, 0 missing, 0 targets outside the repository.** Fragment anchors and external URLs were not checked.

### Snippets, API names, and signatures — PASS apart from F1/F3/F5/F6

- `Commands.md:28-37` and `:101-107` reference `Register`, `RegisterQueued`, `RegisterAdmin`, `RegisterQueuedAdmin`, `RegisterPublic`, and `RegisterPublicQueued`. They exist with the stated shapes in `slforge/SLForge.SDK/Plugin/Commands.cs:111-131`, `:168-178`, and `slforge/SLForge.SDK/Plugin/AdminCommands.cs:121,135,147,158`. The correct queued admin helper is `RegisterQueuedAdmin`, and that is what the docs use.
- The `Events.md:16-25` callback snippet uses `Events.Player.Joined`, `Events.Server.RoundStarted`, `Events.Player.Hurting`, `ev.IsInstantKill`, and `ev.SetDamage`; these exist in `slforge/SLForge.SDK/Events/Player/PlayerEvents.cs:305-315,368`.
- `Events.md:97-130` contains 83 subscription names across 8 domains, matching the independently counted inventory and the claim in `slforge/analyzers/README.md:51`.
- Lifecycle order is accurately described: enable/config assignment at `ManagedNotificationSession.cs:75-86`, typed config loading in `Plugin.cs:311-315`, and retirement ordering at `ManagedNotificationSession.cs:113-127` (owner queue stopped and lifetime canceled before `OnDisabled`, generation subscriptions and commands cleared at `:119-126` and `:150-166`). The docs consistently avoid claiming runtime acceptance and label most behavior STATIC VERIFIED.
- Entry loading and manifest strictness otherwise match: the loader resolves the `entryType` CLR name and applies the constructibility checks cited in F7; API 1 manifests are refused and API 2 fields are the six named in the docs. Host and CLI differences (CLI rejecting unknown fields/self-dependencies/SDK shared assembly) are explicitly disclosed at `Packaging.md:45-50`.
- `.sfpkg` is correctly described as distribution-only: `validate` treats it as an archive, while the host does not load it (`tools/slforge-cli/slforge.py:12,776,1261,1323,1400`). The 64 KiB manifest limit mirrors `PackageManifest` and the CLI constant (`slforge.py:47`); the CLI also enforces the archive-entry limit at `slforge.py:87,534-535`.
- The PROPOSED custom-roles gate is accurately documented: generation of a `proposed` template requires `--allow-proposed`, otherwise it fails with the gated-template message (`tools/slforge-cli/slforge.py:985-989`, status validation at `:834`).
- Inspector behavior documented in `docs/dx/inspector/README.md` and `SCHEMA.md` matches the implementation: the offline stdlib tool, its report/schema versioning, deterministic output, no plugin execution, and CLI exit codes. A fixture set of four files produced the documented top-level keys and counts. The Python suite passed **64 tests** (`OK`, exit 0).

### Analyzer dependencies and licenses — PASS for direct dependencies

- `slforge/analyzers/SLForge.Analyzers/SLForge.Analyzers.csproj:10,23-26` targets `netstandard2.0` and declares `Microsoft.CodeAnalysis.CSharp` 4.8.0 and `Microsoft.CodeAnalysis.Analyzers` 3.3.4 with `PrivateAssets="all"`.
- `slforge/analyzers/SLForge.Analyzers.Tests/SLForge.Analyzers.Tests.csproj:10,20-30` adds `Microsoft.NET.Test.Sdk` 17.11.1, `xunit` 2.9.2, and `xunit.runner.visualstudio` 2.8.2, and references the analyzer and local SDK projects by project reference.
- Every declared package version and license matches `slforge/analyzers/THIRD-PARTY-NOTICES.md:10-16`; the private-asset and not-shipped claims in that notice and `slforge/analyzers/README.md` also match the project files. No analyzer package references `SLForge.SDK`; only the test project references the SDK project.
- `slforge/analyzers/RULE-CATALOG.md` is consistent with the seven `SLFDEV` descriptors in the analyzer sources and with the checker run: **183 passed, 0 failed**. The checker path in the catalog is the analyzers-local `tools/check_analyzers.py`, which resolves from that docs folder.
- The notice explicitly records that this repository carries no top-level license file and no package lock/source/checksum file; that is disclosed, not a mismatch. The audit did not attempt a legal review.

### `SLForge.Testing` additions — PASS

- Changes are limited to four new files under `slforge/nextgen/SLForge.Testing/` (`PluginGenerationHarness.cs`, `HandlerRecorder.cs`, `IndependentDamageFixtures.cs`, `VirtualClockTimeline.cs`) plus that project's README. No runtime or product project was touched.
- A repository text search (excluding `obj`/`bin` and the reserve docs) found the new type names only in their own definitions and the Testing README. Nothing in runtime, product, or existing test code references them.
- The helpers use existing production contracts: `PluginGenerationHarness` subscribes and dispatches through the NextGen `EventBus` and retires through `EventOwner`/`EventBus.RevokeOwner`; the scheduler helper wraps the existing `VirtualGameClock` and `DeferredScheduler`. The README's own limitation (it described as a NextGen event/generation fixture, not a managed-plugin loader) is accurate (`slforge/nextgen/SLForge.Testing/README.md:71-74`).
- The README accurately says the baseline harnesses are referenced by existing tests while these DX additions are not yet referenced (`README.md:48-74`, `:95-109`).

## Limitations

- No C# build, analyzer test run, SDK test run, `dotnet`, `cargo`, or runtime load was performed. All C# behavior claims here are static source inspection; F1 rests on documented `System.Text.Json` semantics and was not executed.
- Analyzer packages and licenses were compared at the direct-PackageReference level only. Transitive NuGet packages, their licenses, and any package-lock/source-pin state were not restored or audited.
- Relative-link checking verified destination existence only; it did not validate in-page fragments or external URLs. No network access was used.
- The `docs/dx/` tree and the four Testing helpers are untracked in this worktree, so the audit reviewed current file contents rather than a commit diff against the Stage 3 baseline.
- Findings F2, F4, F5, F6, and F7 were not runtime-reproduced; they follow directly from the cited host/loader/SDK source. The audit did not edit any file other than this report.

## Recommended disposition

1. Fix F1–F6 documentation claims at the listed locations before treating the DX documentation as fully accurate; F7 is an optional precision fix.
2. Re-run the link checker and the analyzer contract checker after any doc edits.
3. Keep the static-only language: nothing in this reserve audit converts any DX claim to RUNTIME VERIFIED.

*End of RESERVE-02 audit.*
