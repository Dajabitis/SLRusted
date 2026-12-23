# SLForge NextGen — Build & Test Queue (PENDING)

Stage 3 status (2026-12-23, final static tree): Q-01 static checks have been re-run and pass. Q-02..Q-04 and the final Q-06 acceptance remain **PENDING / NOT RUN**; Q-05 is the native host-bridge witness and **no native ON scenario exists in the current harness** (NOT RUN / NOT AVAILABLE). Run these only after Sem's PB2 stabilization work allows resource use. Do not run them automatically. Before running, re-check D: free space (must stay ≥ 50 GiB) and avoid concurrent `cargo`/`dotnet` workloads belonging to others. Static results are not build or runtime evidence.

Authoritative Stage 3 commands, expected output, gate labels and stop conditions: `BUILD-SEQUENCE.md`. The gate-label note there is authoritative: Q-05 means the native host-bridge witness. This file was refreshed by the lead from the reviewer convention; it no longer uses the older Stage 2 "Q-05 = static" label.

## Q-01 — Static identity and hygiene (executed, lightweight)

```powershell
python tools/slforge-nextgen/validate_contracts.py
python tools/slforge-nextgen/contract_identity_gate.py --self-test
python tools/slforge-nextgen/generate_contracts.py --check
powershell -NoProfile -ExecutionPolicy Bypass -File tools/slforge-nextgen/validate.ps1
```

Status: **PASS — re-run 2026-12-23 at the Stage 3 final tree**. `validate_contracts.py`: 336 checks, 0 failures, 0 warnings; strict identity gate: PASS, 16/16 negative drift mutations rejected; generator `--check`: up-to-date; `validate.ps1`: 29 passed, 0 warnings, 0 failed, **141 `[Test]` in 22 test-bearing files (26 C# files total)**, 15 Rust tests, 26 fixtures, discovery guard scanned/self-tested. Static only, not a build. The additive D-017 `AfterDamage = 78` member is allowed while the frozen 1..77 EventKinds remain order- and value-preserving.

## Q-02 — C# build

```powershell
dotnet build slforge/nextgen/SLForge.NextGen.sln -c Release --no-restore
# if restore is needed (offline package cache/network required):
dotnet restore slforge/nextgen/SLForge.NextGen.sln
dotnet build slforge/nextgen/SLForge.NextGen.sln -c Release --no-restore
```

`SLForge.NextGen.sln` contains four projects: Contracts, Runtime, Tests, Testing. The Tests project references `SLForge.Host.Game` for the in-process bridge and host E2E tests, so the build transitively compiles Host.Game → Host.Loader, Host.Packages and the SDK. These are local project references; no new NuGet packages are introduced by NextGen. This is a heavier build than Stage 1; an offline restore may be required. No build has been run.

Acceptance:
- zero errors, no warnings-as-errors failures;
- tests project compiles against actual runtime and Host.Game APIs (no placeholder APIs);
- owner-thread checks and lifecycle code compile without external dependencies.

## Q-03 — C# tests (positive / negative / regression / host E2E)

```powershell
dotnet run --project slforge/nextgen/SLForge.NextGen.Tests/SLForge.NextGen.Tests.csproj -c Release
```

Expected at the Stage 3 final tree: exit 0, **141 tests** in **22 test-bearing files** (26 C# files total), zero failures. The reflection runner must discover all 141; a `--list` count (or the runner's inventory line) must equal 141 before the count is accepted. The discovery guard must reject static `[Test]` classes and undiscoverable methods. No test has been executed.

Acceptance: runner exits 0 with zero failures; every scenario has a real assertion; output is attached to the review/acceptance file. Do not report pass unless the command actually ran. Host bridge and host E2E tests use `InternalsVisibleTo`, a collectible ALC probe and the real unmanaged `GameIngress.BeforeDamageWithId` / `AfterDamage` entry points; those assumptions are unproven until this runs. The seven `HostE2E_*` tests drive the managed boundary with an explicit simulated native commit (there is no native ON harness); they are **not** native game-state evidence and do not replace Q-05. Native HP application and live game behavior remain outside Q-03.

## Q-04 — Rust contract/runtime build and tests

```powershell
cargo test --locked -p slforge-nextgen-contracts
cargo test --locked -p slforge-nextgen-runtime
# D-017 native AfterDamage checks prepared in Stage 3 (additional to the 15 runtime tests):
cargo test -p sl-plugin-api damage_id_correlates_pre_and_post_commit_events
cargo test -p sl-game --test custom_items after_damage_is_emitted_once_for_accepted_commits_with_the_pre_id
```

Expected:
- `slforge-nextgen-contracts` compiles under the workspace; its test binary runs (0 tests is expected).
- `slforge-nextgen-runtime` runs **15 integration tests** (12 damage-slice + 3 differential), with `0 failed; 0 ignored`; the differential test enumerates **26 fixtures**.
- The two D-017 native checks are expected to pass once the native game/plugin crates build. `custom_items` uses `local_fixture()` and returns early when local test data is absent, so a pass may be vacuous; it must be inspected for a real fixture-backed run before it can serve as native evidence. These commands are additional to the 15 runtime tests and were not run in Stage 3.
- No Rust test has been run. Node: no native ON witness is created by these unit/integration checks; Q-05 remains separate.

Acceptance: crates compile in the workspace, all 15 runtime tests plus the native checks pass, no ignored critical tests, no vacuous fixture skip. Run separately from C# to limit resource use.

## Q-05 — Native host-bridge witness (Windows only)

No native ON scenario currently exists in the harness. Stage 2's legacy witness runs with NextGen flags scrubbed (D-020). The Stage 3 host E2E tests simulate the native commit boundary and are not native evidence. The native AfterDamage emission is present statically in `sl-game`, routed through `sl-plugin-api` and the slrusted probe, with focused native tests prepared (above), but a real native health application plus managed handlers has **not** been executed. This gate is **NOT RUN / NOT AVAILABLE**; Linux support for the game/host is not claimed.

## Q-06 — Review and acceptance

After Q-02..Q-04 have evidence:
- Agent 6 re-runs independent review against the actual diff, records PASS/FAIL with command output;
- Lead inspects `git diff` and confirms no changes outside the worktree or to existing runtime mechanisms;
- only then may `ACCEPTANCE.md` move from PENDING to ACCEPTED.

If Q-05 remains unavailable, the native ON claim must stay out of the accepted scope or a new scenario must be commissioned.

## Current evidence

- Q-01: **PASS — static only** at the Stage 3 final tree (`PROGRESS.md`, `reviews/INDEPENDENT-REVIEW.md` §8, `tools/slforge-nextgen/validation-report.txt`); evidence only for identity/source checks, not runtime correctness.
- Q-02, Q-03, Q-04: **PENDING / NOT RUN**; 141 C# tests, 15 Rust runtime tests and 2 focused native AfterDamage checks are prepared but unexecuted.
- Q-05: **NOT RUN / NOT AVAILABLE** — no native ON scenario.
- Q-06: static audit of Stage 3 complete; final acceptance gate remains **NOT ACCEPTED** until Q-02..Q-04 output is attached.
- No game/server has been started; no other process was stopped. Push, merge and release were not performed.

## Stage 3 follow-ups (outside this gate)

- Provide or commission a native ON host witness (Q-05) before claiming unmanaged end-to-end behavior.
- Enable `SLFORGE_NEXTGEN_BEFORE_DAMAGE=1` in a live host only with a production NextGen handler host and the additive AfterDamage route negotiated; the safe ON path now always runs legacy once through the production legacy-compat row.
- Close the residual static gap: exact `GetGameEvents` advertisement for the after-only route shape is not asserted; this shape is unreachable through valid native startup.
- Run the native fixture-backed `custom_items` check and inspect that it is not vacuous.
