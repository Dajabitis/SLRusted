# SLForge NextGen — Build, Test and Acceptance Sequence (Stage 3)

Status: **EXECUTED — bounded Stage 3 acceptance (2026-12-23).** Q-01..Q-05 ran;
Q-02..Q-04 on Windows and Linux, Q-05 on Windows only. Agent 6 independently
re-ran Q-01 and returned Q-06 PASS for the bounded Q-01..Q-05 scope. The results
are recorded in `ACCEPTANCE.md`; this file remains the command and expected-output
reference. Q-05 was a **witness-only** native ON observation with test-harness
reflection registration, not production plugin registration. No `dotnet`, `cargo`,
game or server command listed here was executed by Agent 6 in the final audit, and
no Stage 3 item is quoted as PASS without the corresponding execution evidence.

Owner of acceptance: the lead; independent verification: Agent 6
(`review-integration`). This file is descriptive, not an authorization to build.

> Gate-label note: the older `BUILD-QUEUE.md` uses "Q-05" for a static re-check.
> This sequence uses the reviewer convention: Q-05 is the native
> out-of-process host-bridge witness. Use this file for Stage 3; do not merge the
> two Q-05 meanings.

## 0. Preconditions and safety rules

Run from the repository root.

- Worktree `D:\SLRusted-Coordination\SLForge-NextGen`, branch
  `feature/slforge-nextgen`, at the reviewed Stage 3 tree. The Linux sequence
  assumes the same tree checked out on Linux; no worktree switching is needed.
- Confirm the tree is the reviewed state: `git rev-parse HEAD` and
  `git status --porcelain=v1`. Record both. The Stage 3 implementation is in the
  working tree on top of `74de9019`; if any file changes after review, re-run Q-01
  and update the acceptance record (a post-review change invalidates the evidence).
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
evidence. As executed on 2026-12-23: Q-01..Q-04 RUN on both OSes, Q-05 RUN on
Windows only, Q-06 executed review.

## 1. Gate map

| Gate | What it proves | Windows | Linux | Stage 3 status |
|---|---|---|---|---|
| Q-01 | contract identity, additive ABI, generated-file freshness, static source rules, test inventory/accounting rules | yes | yes (Python; `validate.ps1` needs `pwsh`) | **RUN — static only** (fresh at final tree; §2) |
| Q-02 | C# solution, `SLForge.Testing`, host bridge/post ingress and test harness compile | yes | yes | **RUN — PASS** (0 warnings / 0 errors) |
| Q-03 | 141 C# tests (runtime, host bridge/post ingress, scheduler, differential, `SLForge.Testing`) | yes | yes | **RUN — PASS** (141/141, 0 skipped, accounting OK) |
| Q-04 | Rust contract + runtime tests (mirror semantics, 26 differential fixtures) | yes | yes | **RUN — PASS** (15 runtime tests, 2 focused native checks) |
| Q-05 | native host bridge witness (real Greenfield ingress, legacy + host-managed scenarios) | Windows only | **not supported by current harness** | **RUN — PASS, WITNESS-ONLY (Windows)** (§7) |
| Q-06 | acceptance review and sign-off | n/a | n/a | **PASS — bounded scope** (Agent 6; `ACCEPTANCE.md`) |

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

Expected results at the reviewed Stage 3 snapshot (any drift must be explained and
recorded, not ignored):

- Contract validator: `checks: 336, failures: 0, warnings: 0`, `RESULT: PASS`,
  exit 0. This includes the additive-SDK check: `EventKind.cs` must preserve the
  frozen 1..77 in order and add exactly `AfterDamage = 78` (D-017). The previous
  `AfterDamage` snapshot failure is fixed; a pre-existing-kind change still fails.
- Strict C#↔Rust identity gate: `strict generated identity: PASS` and
  `negative drift self-test: PASS (16/16 mutations rejected)`, exit 0.
- Generator: `Generated contract files are up-to-date.`, exit 0. If drift is
  reported, **STOP** — do not regenerate during verification.
- `validate.ps1`: final line `**Summary:** 29 passed, 0 warning(s), 0 failed.`
  It also prints the static `[Test]` inventory: **141 tests across 26 C# files**
  (22 of those files contain `[Test]` methods; the other four are helpers) and
  2 Rust runtime test files. A count that does not match the final `TESTING.md`
  inventory is a finding.
- A Python run may create `tools/slforge-nextgen/__pycache__`; remove it
  afterwards (untracked, but keep the tree clean).

Reviewer evidence at the current snapshot (static only, not build/test evidence):
`validate_contracts.py` exit 0 (336/0/0); identity self-test exit 0 (16/16);
generator `--check` exit 0; `validate.ps1` exit 0 (29 passed, 0 warnings, 0 failed,
141 tests/26 files). These numbers are superseded if the tree changes before the
build gates.

Stop conditions: non-zero exit from any command; "out of date"/drift; any validator
failure; a test-inventory mismatch; a modified tracked file appearing.

## 3. Q-02 — C# build (Windows and Linux)

The NextGen solution contains Contracts, Runtime, Testing and Tests. The Tests
project has a `ProjectReference` to the Greenfield host (`Host.Game`), so a
solution build **also builds Host.Game and transitively** Host.Loader,
Host.Packages and SLForge.SDK. There is no project-reference cycle:
Contracts ← Runtime ← Testing ← Tests; Runtime ← Host.Game; Tests ← Host.Game;
Host.Game → SDK/Loader/Packages.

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
stop. The host must resolve `SLForge.NextGen.Runtime` through its
`ProjectReference` and produce `SLForge.NextGen.Runtime.dll` in its output.

Build-order consequence: because the test project references `Host.Game`, Q-03
cannot be run without the host dependency graph building first. If a Q-02 failure
is in Host.Loader/Host.Packages/SDK, Q-03 is blocked even though the round-owned
code did not change. The additive `AfterDamage = 78` SDK enum value and the v2/post
wire structs are exercised by this build.

If MSBuild reports a missing/stale `project.assets.json` (NETSDK1004 / assets
error): the project graph changed after the last restore. Restore **offline** from
the existing cache, record the command, and if the restore would need the network,
STOP (blocked). Do not pass a remote source.

Stop conditions: any error or warning; restore touching the network; a project
reference cycle; `SLForge.NextGen.Runtime.dll` (or Contracts/Testing DLL) missing
from the host output.

## 4. Q-03 — C# tests

The test project is a self-contained console test runner (no xUnit/NUnit/MSTest
or mocking package), but it builds the Greenfield host graph (see §3). It also
requires the source tree because `DifferentialFixtureTests` reads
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

Primary acceptance is the full run. `-- --list` may be used first as a pre-check;
`-- --filter <substring>` is a diagnostic only and never substitutes for the full
run. The runner discovers only **public instance** `[Test]` methods on
non-abstract classes; a zero count or a count below 141 is a finding. Discovery is
guarded statically by `tools/slforge-nextgen/test-discovery-guard.ps1` (see §6e).

Expected: one `PASS  <display name>` line per test, no `FAIL` lines, an accounting
line, and a final summary of the form:

```
ACCOUNTING: discovered=141 executed=141 passed=141 failed=0 skipped=0 (accounting: OK)
TOTAL: 141   PASSED: 141   FAILED: 0   (status: PASS)
```

with exit code 0. D-019 requires that every discovered test is executed and
recorded; a non-zero `skipped`, an accounting `MISMATCH`, or `Results.Count` not
matching `Executed` is a failure even if all executed tests pass. `<N>` must equal
the final `TESTING.md` inventory (Stage 2 left 100 tests; Stage 3 added 41;
**141 tests**). Any `FAIL`, non-zero exit, count mismatch, or discovery/accounting
mismatch stops the sequence and is a finding.

Environment: run with `SLFORGE_PRIVATE_BEFORE_DAMAGE`,
`SLFORGE_NEXTGEN_BEFORE_DAMAGE` and `SLFORGE_PRIVATE_AFTER_DAMAGE` **unset**. The
host-bridge tests set the NextGen flags themselves and restore previous values;
the route-gating tests pass routes explicitly through `GameHost.ForTests`. Do not
run two test processes concurrently against this project; several tests mutate
process environment variables. The runner is sequential.

Expected Stage 3 test groups (all appear in the full run; see §6b):
- `AfterDamageIngress_*` (5) — production dispatcher duplicate/fault/native-id
  behavior over a harness bus.
- `HostAfterDamageE2E_*` (7) — real unmanaged v2 pre + post ingress through the
  host, route-off refusal, duplicated callback, handler-fault isolation.
- `HostBridge_*` (6) — ON runs NextGen then the authentic legacy loop exactly
  once; OFF keeps legacy; zero NextGen handlers still reach legacy.
- `SchedulerBudget_*` (8), `SchedulerLoad_*` (4) — D-018 per-tick budget fairness
  and no-loss load tests.
- `AC-POST-05 IdentityReuse_*` in `LifecycleIdentityReuseTests` (7) and
  `LifecycleGlobalTaskTests` (4) — D-021 ADR mapping and non-leased global work.
- `RunnerAccountingTests` (5) — discovered/executed/accounting failure behavior.
- `Differential_CSharpPipeline_MatchesEveryLanguageNeutralFixture` (1) — all 26
  fixtures through the C# pipeline.

The full list is authoritative in the run output; the grouping here is for triage.

Stop conditions: any failure, count/accounting mismatch, or a test that does not
run because it was silently excluded by reflection (static classes are skipped).
A green run that reports fewer than 141 tests does not satisfy this gate.

## 5. Q-04 — Rust tests (Windows and Linux)

```bash
cargo test --locked -p slforge-nextgen-contracts
cargo test --locked -p slforge-nextgen-runtime
# D-017 focused native checks executed in Stage 3 (additional to the 15 runtime tests):
cargo test -p sl-plugin-api damage_id_correlates_pre_and_post_commit_events
cargo test -p sl-game --test custom_items after_damage_is_emitted_once_for_accepted_commits_with_the_pre_id
```

Windows: the same commands from PowerShell. Expected:

- `slforge-nextgen-contracts`: compiles under the workspace; its test binary runs
  (0 unit/integration tests is expected — no `#[test]` exists in that crate).
- `slforge-nextgen-runtime`: **15 integration tests** (12 in
  `tests/damage_slice.rs` + 3 in `tests/differential.rs`), `test result: ok.`
  with `0 failed; 0 ignored`.
- The runtime differential test enumerates **26 fixtures** by name under
  `tools/slforge-nextgen/differential/fixtures`; missing or extra fixtures fail
  the test.
- Two focused native checks were executed in Stage 3 and passed (1/1 each on
  Windows and Linux); they are **additional** to the 15 runtime tests. `sl-plugin-api`
  holds the pre/post correlation check
  (`damage_id_correlates_pre_and_post_commit_events`). The `custom_items` case
  (`after_damage_is_emitted_once_for_accepted_commits_with_the_pre_id`, in
  `crates/sl-game/tests/custom_items/damage_patch.rs`) uses `local_fixture()` and
  returns early when local test data is absent; **a pass may therefore be
  vacuous**. The Windows strict run records the data root and
  `SLRUSTED_STRICT_FIXTURES=1` (`q04-custom-items-strict.log`). The checks do not
  create a native ON witness and do not satisfy Q-05; they are not a substitute
  for the 141 C# or 15 Rust counts.

Do not run the full workspace suite as part of this gate unless the lead
explicitly widens scope. The two focused native checks above are the only
additional native tests authorized here; each builds just its own target. Running
the workspace later must be reported separately.

Stop conditions: any failure, any ignored test that should run, `--locked`
reporting that Cargo.lock would change, or a compile error. Record Rust and .NET
versions. The C# runner (§4) and the Rust runner must both pass against the same
26 fixtures; a one-sided result is not parity evidence.

## 6. Stage 3-specific checks

The static snapshot for this section is `validate.ps1` 29/0/0, validator 336/0/0,
identity 16/16, generator clean, 141 C# tests, 15 Rust tests, 26 fixtures. Re-run
Q-01 before the build gates and stop on drift.

### 6a. Activation, dual dispatch and flags (D-017)

- `SLFORGE_NEXTGEN_BEFORE_DAMAGE=1` is read once per host construction and is
  **default OFF**; only the exact value `"1"` activates the bridge. With ON, the
  host registers the production `legacy-compat` row at the same instant
  (`RegisterLegacyCompatibility`) and records it in the registration log. If bridge
  creation or that registration fails, ON is refused and the direct legacy path
  remains; the failure is reported through `recordFailure`.
- With ON the managed pre path runs the NextGen handlers first, then the authentic
  legacy SDK damage loop **exactly once** with the resulting amount and sticky
  cancellation. A zero-handler ON path still reaches legacy. A veto or bridge
  fault never causes a silent legacy skip; the seed is preserved on bridge failure
  and legacy observes the sticky cancellation.
- OFF preserves the legacy path: `GetGameEvents` no longer offers
  `BeforeDamageWithId`/`AfterDamage` when NextGen is not active, so the v1
  BeforeDamage offer and bytes are the old path.
- The native route still requires `SLFORGE_PRIVATE_BEFORE_DAMAGE=1`; the NextGen
  flag alone opens no native route. The post route additionally requires
  `SLFORGE_PRIVATE_AFTER_DAMAGE=1` **and** a successfully activated NextGen pre
  bridge at host startup. With ON + both private route flags on a 688-byte table
  the host advertises `BeforeDamageWithId` and `AfterDamage`; with either route or
  activation missing, neither post callback is offered.
- Additive negotiation: `Events` grew 672→688 bytes; `before_damage_with_id` is at
  offset 672 and `after_damage` at offset 680; `BeforeDamageInputV2` is 72 bytes
  and `AfterDamagePostV1` is 96 bytes. The old fields/callbacks are unchanged and
  in the same order, and a shorter old table simply never receives the new
  callbacks. `wire.rs` `MAJOR` remains 1; no version bump is required because the
  ABI is size-negotiated and purely additive.
- `GetGameEvents` explicitly clears the generated `AfterDamage` default pointer
  before gating; the generated provider's default must not be advertised as an
  enabled route.

### 6b. Native AfterDamage invariants (D-017)

These are the claims to verify with real output if a native scenario ever becomes
available; the static code is the review evidence today.

- A unique non-zero `damage_id` is issued at native admission (wrapping and
  forcing 1 instead of 0) and passed to both the v2 pre and the post event. The
  `original_amount` is the native pre-processing/admission amount, before plugin
  before-damage adjustments; plugins cannot change it.
- Native emits `AfterDamage` **once**, only when `accepted` is true for a real
  committed Damage or Death, after all native side effects. It is not emitted for
  cancel, save/negation/rejection, spawn protection, validation failure, stale
  revision/generation, missing victim, or a refused kill.
- The event carries authoritative committed values: the actual applied amount,
  the post-commit per-victim revision and `killed`. A death revision is bumped
  only after `kill()` accepts it (the earlier pre-kill bump was fixed).
- The host post ingress is read-only and validates the native id, identity ranges,
  finite amounts and non-negative applied amount. `AfterDamageNotifications`
  forwards the exact native id via `NativeDamageIdText`; it never synthesizes an
  id, never commits, never retries and never rolls back. Duplicate native callbacks
  are suppressed by the dispatcher's 4096-entry id history. A post-handler fault
  is isolated; the native commit remains final. A missing route/dispatcher is
  reported as `HostError` only for diagnosis.
- `BeforeDamagePost` (NextGen) and the native post route are separate: the
  proposal-only bridge never emits `AfterDamage`.
- Tests for this are managed boundary tests unless Q-05 supplies a native
  scenario. They do not prove a real native hit landed; they prove the ingress,
  correlation, duplicate/fault behavior and that no C# code emits the post event
  from a proposal.

### 6c. Scheduler budget (D-018)

- `DeferredScheduler` has a per-tick work budget, default 1024 entries, shared by
  all `RunDue` calls at the same tick. The shared tick state resets on the next
  clock tick; budget-exhausted entries remain pending (no loss). Nested/second
  `RunDue` at the same tick returns `Empty`; `int.MaxValue` restores the legacy
  unbounded pass; non-positive options are rejected. `RunNextDue` shares the tick
  budget with `RunDue`. `SchedulerBudgetTests` (8) and `SchedulerLoadTests` (4)
  cover the contract statically; no execution evidence yet.

### 6d. Identity reuse (D-021) and global work

- `HostCombatantIdentity` prefers durable fields (connection id, player id, net
  id, incarnation) over a bare connection id; all-zero is the empty identity; the
  documented fallback collision limit is explicitly tested. `LifecycleIdentityReuseTests`
  (7) pin this mapping and the host's obligation to capture incarnation.
- Global (unscoped) scheduled work is not leased to any plugin generation; a
  generation unload must not revoke it, while generation-owned work is revoked.
  `LifecycleGlobalTaskTests` (4) encode this. No cross-generation HP or session
  ownership is added.

### 6e. Discovery and accounting integrity (D-019), witness cleanup (D-020)

- `tools/slforge-nextgen/test-discovery-guard.ps1` rejects static/abstract/
  non-public or non-void `[Test]` methods and has a self-test using bad and good
  temporary fixtures (currently 11 bad violations rejected, good accepted, temp
  removed). `validate.ps1` runs it; a passing runner summary must agree with the
  static 141 count.
- The runner now fails unless every discovered test was executed and recorded
  (`Discovered == Executed`, `Skipped == 0`, results count == executed); it prints
  the `ACCOUNTING:` line. `RunnerAccountingTests` cover a missing/skipped result.
  Accounting is metadata enforcement, not execution proof by itself.
- The native legacy witness script now scrubs `SLFORGE_NEXTGEN_BEFORE_DAMAGE` and
  `SLFORGE_PRIVATE_AFTER_DAMAGE` (in addition to the older private flags) before
  spawning its child. This is a child-environment hygiene fix only; it does not
  add a NextGen ON native scenario.

### 6f. Contract/codegen (D-016)

- Dry-fire pair is neutrally named; the canonical `SLF3.INVENTORY.DRY_FIRE_WEAPON.PRE`
  keeps its public name. `events.v3.json` and generated C#/Rust views are
  byte-reproducible; output checks fail on drift. The `AfterDamage=78` enum was
  added without renumbering 1..77; the identity validator checks that explicitly.
- The Stage 3 baseline files are `reviews/stage3-baseline.sha256` and
  `reviews/stage3-contract-identity-baseline.json`; the Stage 2 baseline remains
  historical. Do not treat those hashes as runtime evidence.

### 6g. Coverage limits that must be stated at acceptance

- Q-05 now provides a **witness-only** native ON observation on Windows (§7); it
  is not proof of production registration or a real game session. The host E2E
  tests use the real unmanaged ingress functions but simulate the native commit
  boundary by calling the post callback directly; they prove the managed boundary,
  not native health application.
- No test proves a native legacy subscriber and a native NextGen handler in the
  same real game session end to end; Q-05 observed one native commit with one
  NextGen pre handler and the authentic legacy subscriber, using reflection
  registration.
- The C#↔Rust differential tests are a test mirror, not native game evidence.
- Static validators do not prove compilation or test passage. The 141/15 counts
  are backed here by the Q-02..Q-04 execution logs, not by the inventory alone.
- Post-dispatch, dispatch-order, cancellation and revision claims in the managed
  mirror are covered by the Stage 2 and Stage 3 tests executed in Q-03; the
  differential fixtures exercise a subset of capture/post-handler cases. The
  suite ran on both OSes before POST-01..POST-05 acceptance.

## 7. Q-05 — native host bridge witness (Windows; executed, witness-only)

**Executed 2026-12-23: PASS at witness-only scope.** The lead commissioned a new
Windows-only native ON scenario and its verifier. It remains impossible on Linux
with the current harness (`nethost.dll`, Windows x64 PowerShell runners). Evidence:
`q05-verify.log`, `q05-run-1/summary.json`, `q05-run-1/q05/stdout.log` under
`D:\SLRusted-Coordination\SLForge-Acceptance-2026-12-23\stage3-windows\`.

Observed result: a real native commit applied 100→95 health with the NextGen pre
handler (10→8), the authentic legacy subscriber loop (8→5), and exactly one
correlated AfterDamage post (original 10, applied 5, revision 1); the managed
markers were `ready`→`pre`→`legacy`→`post`, with one commit. The OFF native
legacy witness remains scrubbed and is deliberately **not** ON evidence. The new
fixture registers its NextGen handler through a test-only reflection seam; there
is no supported production plugin-facing NextGen registration path. The witness
does not establish `.sfpkg` loading, production deployment, multi-plugin ON, a
game client or Linux native behavior. `SLFORGE_NEXTGEN_BEFORE_DAMAGE` stays OFF
outside controlled tests.

## 8. Q-06 — acceptance record

Executed for the bounded scope:

1. `ACCEPTANCE.md` records OS and toolchain versions, commands, counts, exit
   codes, evidence file names and explicit exclusions. The C# runner's
   `ACCOUNTING:` line is `discovered=141 executed=141 passed=141 failed=0
   skipped=0 (accounting: OK)` on both OSes.
2. Agent 6 independently re-checked the final diff, additive ABI surface, OFF/ON
   dispatch, both private route gates, native emission invariants and test-run
   evidence, re-ran the Q-01 static gates, and returned **PASS for bounded Stage 3
   scope**. The lead signs off with the limitations recorded in `ACCEPTANCE.md`.
3. The status moved from NOT ACCEPTED to **ACCEPTED — bounded Stage 3 scope**
   only after the output above was attached. Q-05 remains witness-only, Linux
   Q-05 is NOT RUN, production plugin registration is unavailable, and multi-plugin
   ON, game-client launch, full workspace suite and Benchmark remain NOT RUN.

This acceptance does not authorize push, merge, tag, release, production
activation or a live game client launch.
