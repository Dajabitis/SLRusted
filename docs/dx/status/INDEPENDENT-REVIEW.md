# Independent Review — SLForge Developer Experience (DX)

Reviewer: Agent 6 (`review-integration`), independent of the DX implementation
agents. Ownership: this file only (`docs/dx/status/INDEPENDENT-REVIEW.md`).
This is the final DX-06 audit at the point recorded below.

Status: **FINAL INDEPENDENT REVIEW — PASS, no open findings.** Reserve R2's six
documentation accuracy findings and its advisory item were corrected and
re-verified; documentation is accepted at the declared static level. A later
independent audit of the executed heavy gates Q-DX-03..Q-DX-06 also returned
**PASS at the claimed evidence level** and is recorded in §7. Sections 1–6 are the
initial review snapshot and remain historical.

The reviewer made no code changes, ran no builds, tests, game/server or network
calls, and committed nothing. Owner-run test evidence is used where noted; the
reviewer independently checked the source, tests, documents and repository state
by read-only inspection. Reserve R1 (PASS) and R2 (CONDITIONAL PASS, subsequently
resolved) both landed after the initial snapshot; R2's findings are folded into
§3 and §5 and all are now closed.

Labels: **IMPLEMENTED** (artifact exists) · **STATIC VERIFIED** (lightweight
static identity/structure/security review) · **RUNTIME VERIFIED** (actually
executed; for the Python DX tools this means their own Python tests) ·
**ACCEPTED** (independent review plus required evidence at the declared level).
This initial review did not upgrade Stage 3 or the managed plugin/game runtime.
Stage 3 acceptance is recorded separately in the NextGen worktree; the DX window
proves only the compile/validation scope of §7.

## 1. Baseline and worktree isolation

| Check | Evidence | Result |
|---|---|---|
| Worktree / branch | `D:\SLRusted-Coordination\SLForge-DX`; `git branch --show-current` → `feature/slforge-dx` | PASS |
| Stage 3 base | HEAD `27a03f9344a3e44c0af7ec8b900eff2ea3d4777e`; `git rev-parse 'refs/tags/stage3-checkpoint-27a03f93^{commit}'` → same hash | PINNED |
| No committed DX changes | `git diff 27a03f93..HEAD` empty; `git diff --name-only` only lists the tracked `SLForge.Testing/README.md` working modification | PASS |
| Source boundary | No tracked production file was modified by the DX work; the only tracked change is the additive `SLForge.Testing` README. All other DX content is untracked additions in the allowed tooling/doc/template paths | PASS |
| Worktree hygiene | `__pycache__/` is ignored; no `.scratch-run` remains; no build outputs from this direction | PASS |
| Scope isolation | Reviewer edited only this file; no commit/push/merge performed | PASS |

The baseline tag and base commit are intact in this worktree. Final acceptance
may add a commit on `feature/slforge-dx`; this review's baseline check is the
pre-commit snapshot above.

## 2. Audit result by area

| Area | Label | Evidence and limits |
|---|---|---|
| CLI (`tools/slforge-cli/`) | **IMPLEMENTED + RUNTIME VERIFIED (Python tests)** | `new`, `build`, `pack`, `validate`, `doctor`, `info` implemented. Python stdlib only (import scan). Manifest validator mirrors the host API 2 six-field `plugin.json`. Pack has flat-entry, link, hardlink, traversal/absolute/drive/nested/duplicate/case-collision and unsafe-name checks; deterministic fixed-timestamp/fixed-mode ZIP; read-back verification. 58 tests, 2 Windows symlink skips, exit 0. Real `dotnet build` **NOT RUN**; only dry-run/missing-tool/bad-project paths and a non-PE payload acceptance are tested. |
| Templates (`templates/plugins/`) | **IMPLEMENTED + STATIC VERIFIED; generation RUNTIME VERIFIED** | Nine templates: eight `ready`, `custom-roles` PROPOSED and gated. Placeholder contract matches the CLI (`PLUGIN_ID`, `PLUGIN_NAME`, `ROOT_NAMESPACE`, `ENTRY_TYPE`, `SDK_PROJECT`). Real SDK members are used; the custom-roles scaffold does not claim a role-registration API. All nine generated and `validate --manifest-only`'d in the owner smoke; refused without opt-in and accepted with `--allow-proposed`. `.NET` compilation **NOT RUN** (Q-DX-04). |
| Analyzers (`slforge/analyzers/`) | **IMPLEMENTED + STATIC VERIFIED** | Seven stable `SLFDEV` diagnostics, each documented with PROVEN/HEURISTIC classification and limits. Roslyn source and xUnit tests are outside `SLForge.NextGen.sln`; no production project references them. Tests compile fixtures against the real SDK surface and assert expected marker lines; they are prepared but **NOT RUN** (Q-DX-03). Static contract checker: 183 passed, 0 failed. No invented SDK API found. |
| Inspector (`tools/slforge-inspector/`) | **IMPLEMENTED + RUNTIME VERIFIED (Python tests)** | Offline, independent models/views for plugins, generations, subscriptions, calls/durations, exceptions, command queues, timers, stale handles, failures and unload/reload state. Nearest-rank p50/p95/p99 with explicit `null`/unavailable for missing data. Deterministic JSON/Markdown, no wall clock/absolute paths. Stdlib only; no network, assembly load or production telemetry. 64 tests pass, including two separate launcher processes for byte-identical output. |
| Developer docs (`docs/dx/`) | **IMPLEMENTED + STATIC VERIFIED** | Index plus ten guides (Getting Started, Lifecycle, Events, Commands, Scheduling, Thread Safety, Configuration, Packaging, Migration from EXILED, Migration from LabAPI), plus the Inspector README/schema. All API-bearing examples reviewed against the SDK; migration guides state gaps, PROPOSED custom roles, no compatibility layer and no invented pre-event veto. 120 relative documentation links all resolve (reviewer re-scan after the R2 fixes). R2's F1–F6 corrections and F7 precision fix are applied and independently re-verified (DX-F-007..012, DX-OBS-04 closed). |
| `SLForge.Testing` additions | **IMPLEMENTED + STATIC VERIFIED** | Additive helpers (`PluginGenerationHarness`, `HandlerRecorder`, `IndependentDamageFixtures`, `VirtualClockTimeline`) target the NextGen `EventBus`/damage channels and are test-only. They do not register a managed plugin or alter runtime; they are not referenced by existing product code. Project build **NOT RUN** (Q-DX-05). |

## 3. Findings register

| ID | Severity | Status | Finding and closure evidence |
|---|---|---|---|
| DX-F-001 | LOW (governance) | **CLOSED** | Inspector test gate is Q-DX-11; Q-DX-04 is only the heavy template build/test gate. Verified in current `BUILD-QUEUE.md`. |
| DX-OBS-01 | INFO | **CLOSED** | `ARCHITECTURE.md` §3.6 threat model is present and covers assembly execution, archive paths/links, write escape, template injection, telemetry, supply chain and boundary drift. |
| DX-OBS-02 | INFO (license) | **CLOSED** | Analyzer dependencies, versions, license identifiers and upstream links are now in `slforge/analyzers/THIRD-PARTY-NOTICES.md` and the README; no top-level repository license exists, which is pre-existing and not introduced by DX. |
| DX-F-002 | MEDIUM (docs) | **CLOSED** | `docs/dx/Plugin-Lifecycle.md` now documents the real `public abstract void OnRegister(IModuleContext)` and `public virtual void OnUnregister()` module hooks (lines 37 and 40), matching the SDK. |
| DX-F-003 | LOW (docs) | **CLOSED** | `Thread-Safety.md` now says immediate command handlers may only validate/queue; queued handlers are the owner-safe surface, matching `Commands.md` and the SDK. |
| DX-F-004 | LOW (docs) | **CLOSED** | `Packaging.md` now uses the real derivation for `example.hello`: namespace `Example.Hello`, class `ExampleHelloPlugin`, manifest entry type `Example.Hello.ExampleHelloPlugin`, assembly `ExampleHelloPlugin.dll`. |
| DX-F-005 | LOW (discoverability) | **CLOSED** | The Inspector is now findable from the developer guide index via `docs/dx/inspector/README.md`, with an offline synthetic invocation and the `SCHEMA.md` CLI contract; the telemetry non-promise remains explicit. |
| DX-F-006 | LOW (security wording/coverage) | **CLOSED** | The packer now rejects hardlinked regular files using `os.stat(..., follow_symlinks=False).st_nlink > 1` → `ENTRY_HARDLINK`; test `test_hardlink_file_inside_directory_is_rejected` passes on Windows. This closes the earlier mismatch with `ARCHITECTURE.md:78`. |
| DX-OBS-03 | INFO (status records) | **CLOSED** | The Lead synced the CLI count from 57 to 58 (2 symlink skips) in `PROGRESS.md`, `AGENT-STATUS.md`, `BUILD-QUEUE.md` Q-DX-02 and `ACCEPTANCE.md` A2/A9. The current evidence is 58 tests. |
| DX-F-007 (R2-F1) | MEDIUM (docs) | **CLOSED** | `Configuration.md:67-72` now states that omitted members keep the constructor/property-initializer value while explicit JSON `null` overwrites; `Migration-EXILED.md:20` matches. Re-verified against `Plugin.LoadOrCreateConfig`. |
| DX-F-008 (R2-F2) | MEDIUM (docs) | **CLOSED** | `Packaging.md:43,63-66,178` now says the host searches configured installation dependency roots plus the plugin directory, never an arbitrary plugin folder unless configured, and distinguishes manifest plugin IDs. Re-verified against `SharedContracts.Capture` and its callers. |
| DX-F-009 (R2-F3) | LOW (docs) | **CLOSED** | `Configuration.md:58-65` now states: null `ConfigurationDirectory` is silent; a missing non-null directory is created with defaults; logs occur only on read/create/write/deserialize failure. Re-verified against `Plugin.cs`/`WriteSettingsFile`. |
| DX-F-010 (R2-F4) | LOW (docs) | **CLOSED** | `Scheduling.md:98-104` and `Thread-Safety.md:71-76` now distinguish the logged full-queue fault from the silent `false` for stopped/pre-cancelled tokens. |
| DX-F-011 (R2-F5) | LOW (docs) | **CLOSED** | `Plugin-Lifecycle.md:39-42` now limits the `OnDisabled` override to `Plugin`/`Plugin<TConfig>` and directs `SLForgeModule` to `OnUnregister`. Duplicate old wording was also qualified in `README.md`, `Migration-EXILED.md` and `Migration-LabAPI.md`. |
| DX-F-012 (R2-F6) | LOW (docs) | **CLOSED** | `Commands.md:53-55` now says matching uses invariant lowercasing. |
| DX-OBS-04 (R2-F7) | LOW (advisory) | **CLOSED** | `Packaging.md:176` now lists the actual constructibility conditions (assignability, non-abstract, non-open-generic, public parameterless constructor) and no longer lists "non-public type" as a cause. |

No HIGH or CRITICAL finding and no product, packaging or security blocker was
found. All identified DX-06 findings, the R2 documentation findings and the
administrative count sync are closed. A re-scan after the R2 fixes found no
remaining old claim in the developer docs and 120/120 relative links resolving.

## 4. Independent checks performed by the reviewer

- Read `ARCHITECTURE.md`, the API 2 manifest source, the SDK surface used by
  examples, CLI source/tests, templates, analyzer source/tests, Inspector
  source/tests, all developer docs, and the `SLForge.Testing` additions.
- Confirmed no assembly loading/execution path in CLI or Inspector; imports are
  Python standard library only. CLI's only subprocess is the explicit `dotnet
  build` wrapper (and its tests).
- Confirmed the manifest is still exactly the six API 2 fields and that the
  validator does not accept invented fields, Rust dynamic manifests or custom
  role APIs.
- Confirmed archive/path hardening in source and the corresponding hostile-case
  tests: traversal, absolute/drive paths, nested paths, duplicates, case
  collisions, symlinks, hardlinks and non-regular entries.
- Confirmed deterministic packaging controls: sorted entries, fixed DOS
  timestamp, fixed mode, fixed compression and archive read-back check.
- Confirmed the analyzer projects are not in the production solution and are
  not referenced by production projects; only tests reference them.
- Confirmed the Inspector test suite structure, determinism test and
  offline/no-network imports; reviewed its synthetic-only fixtures.
- Resolved 120 relative Markdown links across the developer docs, including a
  re-scan after the R2 corrections; all 120 exist.
- Rechecked current test/evidence records: CLI 58 tests / 2 symlink skips
  (owner, independently rerun by Lead), Inspector 64 tests, analyzer static
  checker 183/183, Lead static gate 538/538 checks.
- Read the R1 reserve report and verified its pinned CLI SHA-256
  `de5628fd870459fe30576ea4a7d36fecae0993636642992dce3f3be74c472b39` against
  the current `tools/slforge-cli/slforge.py`; it matches. R1 independently
  reports 9/9 template reproducibility, 8/8 hostile-archive rejection, hardlink
  rejection, non-PE payload acceptance and the 58-test suite.
- Read the R2 reserve report and independently checked F1–F6 against the SDK
  and host source: `Plugin.LoadOrCreateConfig`/`WriteSettingsFile` (configuration
  semantics), `SharedContracts.Capture` plus the sidecar dependency roots
  (shared-assembly resolution), `OwnerQueue`/`Plugin.TryPostToOwner` logging,
  `SLForgeModule` sealing, and `Commands` invariant lowercasing. All six were
  real doc defects; F7's evidence was also consistent with the loader checks.
- After the docs owner applied the corrections, re-read all corrected passages
  and re-scanned for the old claims. F1–F7 are closed with the line references
  in §3; the owner's post-fix `check_dx.py` rerun reports 538 passed, 0 failed.
- Rechecked HEAD/tag identity and worktree state as recorded in §1.

The reviewer did not re-run the test suites because DX-06 is constrained to
lightweight read-only inspection; the counts above are owner/Lead evidence, not
an independent execution claim by the reviewer.

## 5. Queued gates at the initial review (historical)

> The gates listed as queued in this section were executed later and are covered
> by the post-execution audit in §7. This section is retained as the initial
> review snapshot.

- **Not run / queued:** analyzer `.NET` compile and xUnit run (Q-DX-03); template
  compilation and real generated plugin build (Q-DX-04/Q-DX-06);
  `SLForge.Testing` build (Q-DX-05); real `dotnet build` CLI path. None is
  claimed as verified.
- Two CLI symlink tests skip on an unprivileged Windows host; the hardlink test
  and Linux/Unix behavior remain environment-dependent.
- The analyzer findings are static source checks; until the Roslyn projects are
  compiled and tests run, their C# compilation is a residual risk.
- `SLForge.Testing` helpers are source-reviewed only; their compile/link
  correctness is not established until the queued build.
- `.sfpkg` remains distribution-only; custom roles remain PROPOSED; no Rust
  dynamic plugin ABI, production telemetry integration or host loader change was
  introduced.
- Game/server/plugin runtime behavior was not exercised or accepted. The Stage
  3 checkpoint is unchanged.
- Reserve R1 (independent CLI/package checks) has landed with **PASS** in
  `RESERVE-CLI-VERIFICATION.md`; it is consistent with this review and the Lead
  recheck, and its pinned CLI SHA-256 matches the current file.
- Reserve R2 (documentation/license audit) has landed in
  `RESERVE-DOCS-AUDIT.md` with no invented API names, 120 relative links
  resolving, analyzer direct dependencies/licenses matching the notices (183/183
  static checks), and the `SLForge.Testing` additions unreferenced and using
  existing contracts. Its F1–F6 documentation corrections and F7 precision fix
  were applied by the docs owner and independently re-verified (closed in §3).
  R2 is static-only and does not change any RUNTIME VERIFIED label.

## 6. Verdict

**DX-06 initial independent verdict: PASS — no open findings; accept the DX
direction at its declared evidence level.** (The later heavy-gate audit is in §7.)

- CLI and Inspector: IMPLEMENTED + RUNTIME VERIFIED for their Python tool paths.
- Templates: IMPLEMENTED + STATIC VERIFIED; generation smoke runtime-verified,
  `.NET` compilation remains queued.
- Analyzers and `SLForge.Testing`: IMPLEMENTED + STATIC VERIFIED; analyzer and
  test-helper builds remain queued.
- Documentation: IMPLEMENTED + STATIC VERIFIED, including the R2 accuracy
  corrections and the post-fix link/static-gate reruns.
- DX direction: **ACCEPTED for the declared tooling/documentation scope**, with
  the queued heavy gates carried explicitly.
- Stage 3 and the managed plugin/game runtime: unchanged by this initial review.

## 7. Addendum — post-execution independent audit of Q-DX-03..Q-DX-06

Audit date: 2026-12-23 (after the heavy gates). Reviewer: Agent 6
(`review-integration`), read-only. It inspected the DX source diff, the execution
logs, artifact hashes and provenance, and independently reran only the two skipped
CLI symlink tests to confirm the skip reason. It did not rerun the heavy builds.

**Verdict: PASS for Q-DX-03..Q-DX-06 at the claimed evidence level. No blocker.
No test weakening or feature misdescription found.**

- **Q-DX-03** — analyzer tests 17/17 pass. The two test edits are API/compile
  repairs only (`CompilationWithAnalyzersOptions` with an empty `AnalyzerOptions`;
  `LocalizableString` checks via `.ToString()`); no assertion removed.
- **Q-DX-04** — all 8 ready templates generated with `templateStatus=ready` and
  each built with 0 warnings / 0 errors. The generated `entryAssembly` warning is
  accurate and resolved by the build.
- **Q-DX-05** — `SLForge.Testing` plus its seven consumers built 0 warnings /
  0 errors. The eight ported test files are SHA-identical to the accepted NextGen
  tree; the two `EventHandler` qualification files and four compile-fix files are
  identical after EOL normalization. **Build only; no NextGen tests run in DX.**
- **Q-DX-06** — real artifacts confirmed: generated DLL/manifest match the
  Q-DX-04 hello-world output; archive SHA matches the pack log; directory and
  package validation are clean. The host-loader check uses the real
  `SidecarPackages.CaptureStandalone` + `ResolveEntry` path and resolves the
  generated entry type as assignable to `Plugin`. It resolves the extracted
  directory, not the `.sfpkg`; no plugin instantiation or game load.
- **CLI** — 58 tests with 2 skips = **56 passed, 2 skipped** (Windows symlink
  tests unavailable on this host), not 58 passed. **Inspector** — 64/64 synthetic
  tests.
- Evidence logs post-date the final source edits; the latest source edit is
  22:31:54, Q-DX-05 build 22:32:12, Q-DX-06 logs 22:32:23/45.

### Labels and limits that must not be broadened

- Ready templates: compiled only; no template runtime behavior.
- Q-DX-07 / game load, host startup, plugin construction/execution, managed
  reload, native witness: **NOT RUN**.
- `custom-roles` (PROPOSED): compile/runtime **NOT RUN**; only gated generation may
  be exercised by the CLI suite.
- Inspector: synthetic data only; no production telemetry.
- DX gate evidence is Windows-only; no Linux DX gate logs.
- Q-DX-05 proves compilation of ported NextGen code, not its test results. NextGen
  runtime acceptance separately rests on the accepted Q-01..Q-05 evidence.
- The host loader resolves and checks assignability; it does not instantiate or
  execute the plugin.

This addendum upgrades the DX documentation and tooling to the evidence level
stated above. It does not upgrade Q-DX-07, template runtime, game/server behavior,
or any production claim.
