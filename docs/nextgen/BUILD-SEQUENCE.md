# SLForge NextGen — Build, Test and Acceptance Sequence (Stage 2)

Status: **PREPARED — NOT RUN** for every build and test gate. Only the static
Q-01 checks were executed by the independent reviewer at the final Stage 2 tree
(evidence in §2). No `dotnet`, `cargo`, game or server command listed here was
executed by Agent 6. No Stage 2 item may be quoted as PASS from this document;
every run must have its real output, counts and exit codes attached to the
acceptance record.

Owner of acceptance: the lead; independent verification: Agent 6
(`review-integration`). This file is descriptive, not an authorization to build.

> Gate-label note: the older `BUILD-QUEUE.md` uses "Q-05" for a static re-check.
> This sequence uses the Stage 1 reviewer convention: Q-05 is the native
> out-of-process host-bridge witness. Use this file for Stage 2; do not merge the
> two Q-05 meanings.

## 0. Preconditions and safety rules

Run from the repository root.

- Worktree `D:\SLRusted-Coordination\SLForge-NextGen`, branch
  `feature/slforge-nextgen`, at the reviewed Stage 2 commit. The Linux sequence
  assumes the same commit checked out on Linux; no worktree switching is needed.
- Confirm the tree is the reviewed commit: `git rev-parse HEAD` and
  `git status --porcelain=v1`. Record both. Do not run the sequence on a dirty
  implementation tree; any post-review change invalidates the static evidence.
- Free disk: keep at least 50 GiB free on the build volume.
- No game, server, socket, loopback Oracle or network is used. Restores must come
  from an existing offline cache; if a restore needs the network, **STOP** and
  report it as a blocked check rather than fetching.
- Toolchain: .NET SDK 8.x (`dotnet --version`), Rust with edition 2024 support
  (`rustc --version`, `cargo --version`; `Cargo.lock` is present so `--locked` is
  valid), Python 3 for the contract tools, and PowerShell for `validate.ps1`
  (Windows PowerShell 5.1+ on Windows, `pwsh` 7+ on Linux).
- Only these tools are expected to write outside ignored build directories:
  `validate.ps1` (writes the ignored `tools/slforge-nextgen/validation-report.txt`).
  Do **not** run `generate_contracts.py` in write mode during verification.
  A verification run must not leave tracked-source modifications; check
  `git status` afterwards.
- When a command fails, stop at that gate, record the exact output, and do not run
  or claim later gates. A failed gate is a blocking finding.

Legend: **RUN** = executed with output attached; **NOT RUN** = no execution
evidence. At the time of writing Q-02..Q-05 are **NOT RUN**.

## 1. Gate map

| Gate | What it proves | Windows | Linux | Stage 2 status |
|---|---|---|---|---|
| Q-01 | contract identity, generated-file freshness, static source rules, test inventory | yes | yes (Python; `validate.ps1` needs `pwsh`) | **RUN — static only** (reviewer, final snapshot; §2) |
| Q-02 | C# solution, `SLForge.Testing`, host bridge and test harness compile | yes | yes | **NOT RUN** |
| Q-03 | 100 C# tests (runtime, host bridge, scheduler, differential, `SLForge.Testing`) | yes | yes | **NOT RUN** |
| Q-04 | Rust contract + runtime tests (mirror semantics, 19 differential fixtures) | yes | yes | **NOT RUN** |
| Q-05 | native host bridge witness (real Greenfield ingress) | Windows only | **not supported by current harness** | **NOT RUN / no ON scenario supplied** (§7) |
| Q-06 | acceptance review and sign-off | n/a | n/a | **NOT ACCEPTED** |

Steps must run in order. Q-03 follows Q-02; Q-04 is independent of the C# build
and may run before or after it, but run the two toolchains one at a time to limit
resource use.

## 2. Q-01 — static gates (no compile, no test)

Windows (Windows PowerShell 5.1+):

```powershell
python -I -B tools\slforge-nextgen\validate_contracts.py
python -I -B tools\slforge-nextgen\generate_contracts.py --check
python -I -B tools\slforge-nextgen\contract_identity_gate.py --self-test
powershell -NoProfile -ExecutionPolicy Bypass -File tools\slforge-nextgen\validate.ps1
```

Linux:

```bash
python3 -I -B tools/slforge-nextgen/validate_contracts.py
python3 -I -B tools/slforge-nextgen/generate_contracts.py --check
python3 -I -B tools/slforge-nextgen/contract_identity_gate.py --self-test
pwsh -NoProfile -File tools/slforge-nextgen/validate.ps1   # if pwsh exists; otherwise record "NOT RUN" for this one line and rely on Python + reviewer checks
```

Expected results (reviewer snapshot; any drift must be explained and recorded,
not ignored):

- Contract validator: `checks: 334, failures: 0, warnings: 0`, `RESULT: PASS`,
  exit 0. The previous D-012 warning is gone; the resolved dry-fire duplicate and
  the Stage 2 baseline allowlist are now checked explicitly.
- Strict C#↔Rust identity gate: `strict generated identity: PASS` and
  `negative drift self-test: PASS (13/13 mutations rejected)`, exit 0.
- Generator: `Generated contract files are up-to-date.`, exit 0. If drift is
  reported, **STOP** — do not regenerate during verification.
- `validate.ps1`: final line `**Summary:** 27 passed, 0 warning(s), 0 failed.`
  It also prints the static `[Test]` inventory: **100 tests across 19 files**,
  and 2 Rust runtime test files. A count that does not match the final
  `TESTING.md` inventory is a finding.
- A Python run may create `tools/slforge-nextgen/__pycache__`; remove it
  afterwards (untracked, but keep the tree clean).

Reviewer evidence at the final snapshot (static only, not build/test evidence):
`validate_contracts.py` exit 0 (334/0/0); identity self-test exit 0 (13/13);
generator `--check` exit 0; `validate.ps1` exit 0 (27 passed, 0 warnings,
0 failed, 100 tests/19 files).

Stop conditions: non-zero exit from any command; "out of date"/drift; any validator
failure; a test-inventory mismatch; a modified tracked file appearing.

## 3. Q-02 — C# build (Windows and Linux)

The NextGen solution contains Contracts, Runtime, Testing and Tests. The Tests
project now has a `ProjectReference` to the Greenfield host (`Host.Game`), so a
solution build **also builds Host.Game and transitively** Host.Loader,
Host.Packages and SLForge.SDK. `Host.Game` and `SLForge.Testing` are not
solution members by themselves; `SLForge.Testing` was added to the solution in
Stage 2 and is built as part of the solution. There is no project-reference
cycle: Contracts ← Runtime ← Testing ← Tests; Runtime ← Host.Game; Tests ←
Host.Game; Host.Game → SDK/Loader/Packages.

The host is still built explicitly as a second confirmation. Build the NextGen
solution first, then the host project:

Windows:

```powershell
dotnet build slforge\nextgen\SLForge.NextGen.sln -c Release --no-restore
dotnet build slforge\greenfield\SLForge.Host.Game\SLForge.Host.Game.csproj -c Release --no-restore
```

Linux (`/` separators):

```bash
dotnet build slforge/nextgen/SLForge.NextGen.sln -c Release --no-restore
dotnet build slforge/greenfield/SLForge.Host.Game/SLForge.Host.Game.csproj -c Release --no-restore
```

Expected for each build: `Build succeeded.`, `0 Warning(s)`, `0 Error(s)`, exit 0.
The NextGen runtime projects set `TreatWarningsAsErrors`; any warning there is a
stop. The host must resolve `SLForge.NextGen.Runtime` through its new
`ProjectReference` and produce `SLForge.NextGen.Runtime.dll` in its output.

Build-order consequence: because the test project now references `Host.Game`,
Q-03 cannot be run without the host dependency graph building first. If a Q-02
failure is in Host.Loader/Host.Packages/SDK, Q-03 is blocked even though the
round-owned code did not change.

If MSBuild reports a missing/stale `project.assets.json` (NETSDK1004 / assets
error): the project graph changed after the last restore. Restore **offline** from
the existing cache, record the command, and if the restore would need the
network, STOP (blocked). Do not pass a remote source. Note that the test project
now pulls host dependencies into the restore graph.

Stop conditions: any error or warning; restore touching the network; a project
reference cycle; `SLForge.NextGen.Runtime.dll` (or Contracts DLL) missing from the
host output; `SLForge.Testing` absent from the solution build.

## 4. Q-03 — C# tests

The test project is a self-contained console test runner (no xUnit/NUnit/MSTest
or mocking package directly), but it is no longer a zero-dependency build: it
transitively builds the Greenfield host graph (see §3). It also requires the
source tree because `DifferentialFixtureTests` reads
`tools/slforge-nextgen/differential/fixtures`; do not copy the test binary out of
the tree or omit the fixture directory.

After a successful Q-02, run the already-built runner:

Windows:

```powershell
dotnet run --no-build --project slforge\nextgen\SLForge.NextGen.Tests\SLForge.NextGen.Tests.csproj -c Release
```

Linux:

```bash
dotnet run --no-build --project slforge/nextgen/SLForge.NextGen.Tests/SLForge.NextGen.Tests.csproj -c Release
```

Primary acceptance is the full run. `-- --list` may be used first as a
pre-check; `-- --filter <substring>` is a diagnostic only and never substitutes
for the full run. The runner discovers only **public instance** `[Test]` methods
on non-abstract classes (see §6d); a zero count or a count below 100 is a finding.

Expected: one `PASS  <display name>` line per test, no `FAIL` lines, and a final
summary of the form:

```
TOTAL: 100   PASSED: 100   FAILED: 0   (status: PASS)
```

with exit code 0. `<N>` must equal the final `TESTING.md` inventory (Stage 1
baseline 72; Stage 2 adds 28; total **100 tests in 19 files**, plus 2 new Rust
tests). Any `FAIL`, non-zero exit, zero discovered tests, or a count different
from 100 stops the sequence and is a finding.

Environment: run with `SLFORGE_PRIVATE_BEFORE_DAMAGE` and
`SLFORGE_NEXTGEN_BEFORE_DAMAGE` **unset** (the host-bridge tests set the NextGen
flag themselves and restore the previous value in `finally`). Do not run two test
processes concurrently against this project; the host-bridge tests mutate process
environment variables. The runner is sequential.

Expected new Stage 2 test groups (all must appear in the run, see §6b):
`Bridge_*` (6), `HostBridge_*` (6), `Scheduler_*` edge cases (6), post-dispatch
(3), `Testing_Harness_*` (3), world-authority (2), dry-fire/ContractParity (1),
`Differential_CSharpPipeline_MatchesEveryLanguageNeutralFixture` (1).

Stop conditions: any failure, count mismatch, or a test that does not run because
it was silently excluded by reflection (static classes are skipped). A green run
that reports fewer than 100 tests does not satisfy this gate.

## 5. Q-04 — Rust tests (Windows and Linux)

```bash
cargo test --locked -p slforge-nextgen-contracts
cargo test --locked -p slforge-nextgen-runtime
```

Windows: the same commands from PowerShell. Expected:

- `slforge-nextgen-contracts`: compiles under the workspace; its test binary runs
  (0 unit/integration tests is expected — no `#[test]` exists in that crate).
- `slforge-nextgen-runtime`: **14 integration tests** (12 in
  `tests/damage_slice.rs` + 2 in `tests/differential.rs`), `test result: ok.`
  with `0 failed; 0 ignored`.
- The runtime differential test enumerates **19 fixtures** by name under
  `tools/slforge-nextgen/differential/fixtures`; missing or extra fixtures fail
  the test.

Do not run the full workspace suite as part of this gate unless the lead
explicitly widens scope; that is a much larger build and is not needed to verify
the NextGen crates. Running the workspace later must be reported separately.

Stop conditions: any failure, any ignored test that should run, `--locked`
reporting that Cargo.lock would change, or a compile error. Record Rust and .NET
versions. The C# runner (§4) and the Rust runner must both pass against the same
fixtures; a one-sided result is not parity evidence.

## 6. Stage 2-specific checks

The final tree snapshot used for this section is the one at which Q-01 ran
(334/0/0, 100 C# tests, 14 Rust tests). Re-run Q-01 before the build gates and
stop on drift.

### 6a. Opt-in host flag and dispatch rule

- Flag: `SLFORGE_NEXTGEN_BEFORE_DAMAGE`, read once per `GameHost` construction.
  Only the exact value `"1"` enables the bridge; unset or any other value keeps
  the legacy path. It is **default OFF**.
- The native ingress still requires the existing
  `SLFORGE_PRIVATE_BEFORE_DAMAGE=1` route. The NextGen flag alone does not open a
  native route.
- ON: `PlayerNotifications.BeforeDamage` dispatches only through the
  proposal-only `ProposalOnlyBeforeDamageBridge`; legacy SDK damage subscribers
  are skipped for that event. The bridge reads/writes no `IDamageWorld`, never
  commits, and never emits `AfterDamage`. Its result is returned to native, which
  applies its own decision exactly once (or keeps its proposal and reports a
  managed `HostError` on bridge failure).
- ON with zero registered NextGen handlers returns the seed amount and seed
  cancellation unchanged while still skipping legacy subscribers. **Deployment
  limitation:** no production NextGen policy host registers handlers on the
  bridge bus yet, so the flag must stay off in production.
- OFF: legacy path unchanged. The OFF/ON single-dispatch split is in
  `slforge/greenfield/SLForge.Host.Game/Events/Player/PlayerNotifications.cs`
  (the `nextGenBeforeDamage is not null` branch); captured configuration lives in
  `Hosting/GameHost.cs`; the bridge is in
  `slforge/nextgen/SLForge.NextGen.Runtime/Hosting/ProposalOnlyBeforeDamageBridge.cs`.

### 6b. New tests and what they do/do not prove

C# (28 new; baseline 72 → 100):

- **Bridge proposal unit tests, 6** (`BeforeDamageBridgeTests.cs`):
  `Bridge_SeedCancelled_ReachesHandlers_AndStaysCancelled_AfterAmountAdjust`,
  `Bridge_UntouchedSeedSentinelsAndZero_PassThrough_Unchanged`,
  `Bridge_HandlerFault_IsIsolated_Counted_WhileAnotherHandlerStillAdjusts`,
  `Bridge_DepthOverflow_ReturnsCallbackDepthExceeded_WithUnchangedSeed`,
  `Bridge_InvalidHandlerAmount_ReturnsValidationFailed_WithUnchangedSeed`,
  `Bridge_RevokedOwner_IsSkipped_AndTheSeedProposalPassesThrough`.
  They use a direct `EventBus`, not the host.
- **Host integration tests, 6** (`HostBridgeTests.cs`):
  `HostBridge_Off_LegacyDamageSubscriberStillRuns_AndNoNextGenBridgeExists`,
  `HostBridge_On_NextGenHandlerRunsOnce_LegacySubscriberSkipped_NoAfterDamage`,
  `HostBridge_On_HandlerVeto_ReturnsCancelled_AndLegacySubscriberStaysSkipped`,
  `HostBridge_On_InvalidHandlerAmount_FailsIngress_SeedUnchanged_AndIsRecorded`,
  `HostBridge_On_ZeroNextGenHandlers_PreservesSeedAndCancellation_WhileLegacySubscriberIsSkipped`,
  `HostBridge_IdentityMapping_UsesDurableFields_IncarnationSeparates_AndAbsentAttackerIsNone`.
  They construct a real `GameHost` with the real SDK plugin loader and a real
  legacy `Plugin` subscriber. They call the **managed notification method
  directly**; they do not cross the native ABI and do not start native damage
  application, so they cannot prove native single-application.
- **Scheduler edge tests, 6 new** (`DeferredSchedulerTests.cs`):
  `Scheduler_NestedRunDue_IsNoOp_AndCallbackScheduledWorkRunsLaterInTheSamePass`,
  `Scheduler_EndRoundDuringCallback_RejectsRemainingRoundWork_NewWorkTargetsNewEpoch`,
  `Scheduler_UnloadDuringCallback_RevokesRemainingDueWork_ReportedAsStaleGeneration`,
  `Scheduler_CancelByToken_SubsetMatches_AndCombiningTokensRequiresAgreement`,
  `Scheduler_Repeating_SelfCancelDuringCallback_StopsFutureOccurrences`,
  `Scheduler_Dispose_IsIdempotent_ClosesPendingWork_AndRejectsNewWork`.
  These cover the Stage 2 `RunDue` classification fix for handles closed earlier
  in the same pass and reentrancy behavior.
- **Post-dispatch depth, 3** (`PostDispatchDepthTests.cs`):
  `AfterDamage_NestedDispatchAtDepth33_IsTruncated_NoHandlerNoFault_AndDepthUnwinds`,
  `AfterDamage_HandlerFaultInsideNestedDispatch_IsIsolated_WhileDepthUnwinds`,
  `Boundary_PipelinePostDepth_AtMostEqualsAdmittedPreDepth_SoFlagIsUnreachableFromOneApply`.
  The third is a deliberate boundary/honesty test: the
  `PostDispatchTruncated` flag is not reachable from a single top-level apply
  because admitted post depth cannot exceed the admitted pre depth.
- **Virtual-clock/Testing scaffold, 3** (`SlForgeTestingHarnessTests.cs`):
  `Testing_Harness_AdvanceFrame_RunsOnlyWorkDueAtTheFrameTick`,
  `Testing_Harness_RunNextDue_FollowsDueOrder_AndReturnsNullWhenIdle`,
  `Testing_Harness_RepeatingWork_ReArmsWithoutCatchUpBurst`.
- **World-authority realism, 2** (`WorldAuthorityTests.cs`):
  `WorldAuthoritative_CommitResult_IsReportedVerbatim_NotRecomputedFromRequest`,
  `LethalOverkill_UsesWorldClamp_AndRaisesPostOnce_ThenDeadVictimCannotBeHitAgain`.
  These use a deliberately independent scripted world so the pipeline reports
  committed values rather than recomputing them; this reduces the
  `FakeDamageWorld` circularity for the reported values.
- **Contract identity, 1 new** (`ContractParity_DryFireCollisionIsResolvedBySourceSemantics`;
  the other five `ContractParity_*` tests are baseline).
- **Differential C# side, 1** (`Differential_CSharpPipeline_MatchesEveryLanguageNeutralFixture`,
  in `Differential/`): runs the real `DamagePipeline` against the test-only
  `FakeDamageWorld` for **all 19 fixtures**, with the shared `beforeApply` hook.

Rust (2 new; baseline 12 → 14): `tests/differential.rs` contains
`all_differential_fixtures_match` (all 19 fixtures) and
`revision_precondition_reports_expected_and_actual_details`.

Coverage limits that must be stated at acceptance:

- No test (C# or Rust) proves the native out-of-process path with the flag ON;
  Q-05 does not currently have an ON scenario (§7). Host-bridge tests prove the
  managed decision boundary and the absence of a second dispatch/HP store in the
  code under test, not the native apply.
- Host-bridge failure mapping (bridge failure → exception → native `HostError`)
  is inferred from the native ingress code (unchanged from `f826636f`) and is not
  exercised end to end in Q-03.
- The C# differential test is the only test that reads all 19 fixtures from disk;
  both sides must be run and their counts reported.

### 6c. New/changed projects, dependency and ABI checks

- New project `slforge/nextgen/SLForge.Testing/SLForge.Testing.csproj` (net8.0,
  no package references, references Runtime) is in `SLForge.NextGen.sln` with
  GUID `{A1B2C3D4-0004-4A04-9004-000000000004}`. It supplies
  `VirtualGameClock` and `SchedulerHarness`; it owns no production state.
- `SLForge.NextGen.Tests` references Testing, Runtime, Contracts and the
  Greenfield `Host.Game`. `Host.Game` references `SLForge.NextGen.Runtime`, and
  its csproj grants `InternalsVisibleTo` to `SLForge.NextGen.Tests`.
- The ABI/wire baseline in `reviews/stage2-baseline.sha256` (taken at
  `f826636f`) covers the native wire and before-damage ingress files. The
  ABI/wire files (BeforeDamageIngress, GetGameEvents, GameRouteOptions,
  BeforeDamageEvent, SDK csproj, the two Rust ABI crates, `wire.rs`,
  `before_damage_probe.rs`) are unchanged; no `#[repr(C)]`/extern signature or
  C# wire struct was edited. Four dependency/graph files in the baseline
  (PlayerNotifications.cs, GameHost.cs, the Tests csproj and the solution) were
  intentionally changed by the Stage 2 bridge; their diffs are the reviewed ones.
  No ABI change was approved for Stage 2.

### 6d. Test-runner realism caveat

`TestFramework.Discover` skips abstract types and reflects only public instance
methods. Static `[Test]` methods are invisible. During Stage 2 the bridge test
classes were initially static; they were converted to instance classes before
this snapshot (finding stage2-03, closed). At acceptance, confirm
`-- --list` shows 100 and the run summary says 100; the static inventory check in
`validate.ps1` is not execution evidence.

### 6e. Static results vs runtime evidence

Q-01 passing says the contracts, generated views and source rules are consistent
and that 100 test attributes exist. It says nothing about compilation or
execution. The Stage 2 single-dispatch, no-double-apply, scheduler and OFF-parity
claims remain prepared claims until Q-02..Q-05 are run.

Stop conditions for Stage 2: any build/test failure; any run count below 100 C#
or 14 Rust; a fixture count other than 19 on either side; both legacy and NextGen
dispatch for one damage event; a bridge commit/`AfterDamage`; an OFF-mode behavior
difference; or a new ABI change outside the approved baseline.

## 7. Q-05 — native host bridge scenarios (Windows, deferred/unavailable)

These checks are **NOT RUN** and are **not possible on Linux** with the current
harness (`nethost.dll`, Windows x64, PowerShell runners). Requirements not
present in this repository: a Windows x64 build of the native host/test binary,
a prebuilt `nethost.dll`, the offline pinned SCP:SL data tree, and pinned
fixture packages.

No Stage 2 native scenario with `SLFORGE_NEXTGEN_BEFORE_DAMAGE=1` exists. The
pre-existing native BeforeDamage witness (`slforge/greenfield/tests/`,
`docs/slforge-before-damage-optin-586.md`) exercises the **legacy managed**
subscriber path with a pinned product and must not be cited as NextGen ON
evidence. Its environment is inherited except for an explicit legacy-flag
scrub list, so for any legacy run make sure `SLFORGE_NEXTGEN_BEFORE_DAMAGE` is
**unset** in the invoking shell (do not rely on the script to clear it).

Acceptance treatment: if the lead requires a native ON end-to-end witness, it
must be built as a new scenario (managed NextGen handler registration plus
native before-damage route) and must remain NOT RUN/NOT AVAILABLE until supplied.
Until then, acceptance can only cover the managed bridge boundary, not native
single application.

## 8. Q-06 — acceptance record

After all gates run:

1. Attach to `docs/nextgen/ACCEPTANCE.md`: OS, `dotnet --version`,
   `rustc --version`, commit SHA, each command, its full output/counts, exit
   codes and any skipped step.
2. Agent 6 re-checks the final diff, the host wire/ABI surface, the OFF/ON
   dispatch split and the test-run counts; the lead signs off.
3. Only then may the overall status move from **NOT ACCEPTED** to ACCEPTED.
   Until then the Stage 2 slice is **NOT ACCEPTED** regardless of any individual
   gate.

Acceptance is **not** implied by this document. Stage 2's single-owner,
no-double-apply and OFF-parity claims remain statically argued until Q-03/Q-04
execute; native ON application requires a new Q-05 scenario.
