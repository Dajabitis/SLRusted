# SLForge NextGen — Build & Test Queue (PENDING)

Stage 2 status (2026-12-23): Q-01 and Q-05 static checks have been re-run and pass. Q-02..Q-04 and the final Q-06 acceptance remain **PENDING / NOT RUN**; run them only after Sem's PB2 stabilization work allows resource use. Do not run these automatically. Before running, re-check D: free space (must stay ≥ 50 GiB) and avoid concurrent `cargo`/`dotnet` workloads belonging to others. Static results are not build or runtime evidence.

Authoritative Stage 2 commands, expected output and stop conditions: `BUILD-SEQUENCE.md`.

## Q-01 — Static contract identity (allowed now, lightweight)

```powershell
python tools/slforge-nextgen/validate_contracts.py
python tools/slforge-nextgen/contract_identity_gate.py --self-test
python tools/slforge-nextgen/generate_contracts.py --check
powershell -NoProfile -ExecutionPolicy Bypass -File tools/slforge-nextgen/validate.ps1
```

Status: **PASS — re-run 2026-12-23 at the Stage 2 final tree**. `validate_contracts.py`: 334 checks, 0 failures, 0 warnings; strict identity gate: PASS, 13/13 negative drift mutations rejected; generator `--check`: up-to-date; `validate.ps1`: 27 passed, 0 failed, 100 C# tests in 19 files inventoried. Static only, not a build.

## Q-02 — C# build

```powershell
dotnet build slforge/nextgen/SLForge.NextGen.sln -c Release --no-restore
# if restore is needed (offline package cache/network required):
dotnet restore slforge/nextgen/SLForge.NextGen.sln
dotnet build slforge/nextgen/SLForge.NextGen.sln -c Release --no-restore
```

`SLForge.NextGen.sln` contains four projects: Contracts, Runtime, Tests, Testing. The Tests project now references `SLForge.Host.Game` for the in-process bridge tests, so the build transitively compiles Host.Game → Host.Loader, Host.Packages and the SDK. These are local project references, no new NuGet packages are introduced by NextGen. This is a heavier build than Stage 1; agent 6 reports `Host.Game` may require an offline restore. No build has been run.

Acceptance:
- zero errors, no warnings-as-errors failures;
- tests project compiles against actual runtime and Host.Game APIs (no placeholder APIs);
- owner-thread checks and lifecycle code compile without external dependencies.

## Q-03 — C# tests (positive / negative / regression)

```powershell
dotnet run --project slforge/nextgen/SLForge.NextGen.Tests/SLForge.NextGen.Tests.csproj -c Release
```

Expected at the final Stage 2 tree: exit 0, **100 tests / 19 files**, zero failures. The reflection runner must discover all 100; static review confirmed all `[Test]` methods are public instance methods on non-static classes. A `--list` count (or the runner's inventory line) must equal 100 before the count is accepted.

Acceptance: runner exits 0 with zero failures; every scenario has a real assertion; output is attached to the review/acceptance file. Do not report pass unless the command actually ran. Host bridge tests use `InternalsVisibleTo` and a collectible ALC probe; those assumptions are unproven until this runs. Native HP application and live game behavior are outside Q-03.

## Q-04 — Rust contract/runtime build and tests

```powershell
cargo test -p slforge-nextgen-contracts
cargo test -p slforge-nextgen-runtime
```

Expected: contracts compile; runtime crate runs 12 damage-slice tests + 2 differential-runner tests (19 fixtures). C# differential parity has a separate counterpart in Q-03.

Acceptance: crates compile in the workspace, all 14 runtime tests pass, no ignored critical tests. Run separately from C# to limit resource use. No Rust test has been run.

## Q-05 — Static checks

```powershell
python tools/slforge-nextgen/validate_contracts.py
# CRLF/encoding/forbidden-marker checks via validate.ps1
```

Status: **PASS — static only**. This is not runtime or native integration evidence. The native Q-05 host-on scenario is not available in Stage 2 (no native AfterDamage post hook and the live native integration is not wired; flag ON + zero handlers is preview-only). Linux support for the game/host is not claimed.

## Q-06 — Review and acceptance

After Q-02..Q-04 have evidence:
- Agent 6 re-runs independent review against the actual diff, records PASS/FAIL with command output;
- Lead inspects `git diff` and confirms no changes outside the worktree or to existing runtime mechanisms;
- only then may `ACCEPTANCE.md` move from PENDING to ACCEPTED.

## Current evidence

- Q-01 and Q-05: **PASS — static only** at the Stage 2 final tree (see `PROGRESS.md`, `reviews/INDEPENDENT-REVIEW.md`, `tools/slforge-nextgen/validation-report.txt`); evidence only for identity/source checks, not for runtime correctness.
- Q-02, Q-03, Q-04: **PENDING / NOT RUN**; 100 C# tests and 14 Rust tests are prepared but unexecuted.
- Q-06: static audit of all five Stage 2 workstreams complete (`reviews/INDEPENDENT-REVIEW.md` §7); final acceptance gate remains **NOT ACCEPTED** until Q-02..Q-04 output is attached.
- No game/server has been started; no other process was stopped. Push, merge and release were not performed.

## Stage 2 follow-ups (outside this gate)

- Enable `SLFORGE_NEXTGEN_BEFORE_DAMAGE=1` in a live host only after a production NextGen handler host is wired; with zero handlers it skips legacy damage subscribers.
- Native AfterDamage integration requires a native post-apply hook (ABI decision separately).
- Optional static guard so `[Test]` methods/classes that the runner cannot discover fail validation (stage2-07; current tree is clean).
- Native legacy witness should explicitly scrub `SLFORGE_NEXTGEN_BEFORE_DAMAGE` (stage2-05; run with it unset).
