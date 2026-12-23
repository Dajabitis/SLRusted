# SLForge NextGen — Build & Test Queue (PENDING)

Q-02..Q-04 and the final acceptance part of Q-06 are **PENDING / NOT RUN**; they must be executed only after Sem's PB2 stabilization work allows resource use. Do not run these automatically. Before running, re-check D: free space (must stay ≥ 50 GiB) and avoid concurrent `cargo`/`dotnet` workloads belonging to others. Q-01 and Q-05 (static, stdlib/pwsh only) have run and passed; static results are not build or runtime evidence.

## Q-01 — Static contract identity (allowed now, lightweight)

```powershell
python tools/slforge-nextgen/validate_contracts.py
pwsh -NoProfile -File tools/slforge-nextgen/validate.ps1
```

Status: **PASS — ran 2026-12-23** (lead and Agent 6). `validate_contracts.py`: 327 checks, 0 failures, 1 documented warning; `validate.ps1`: 27 passed, 0 warnings, 0 failed (72 C# tests inventoried, 16/16 markers). Static only, not a build.

## Q-02 — C# build

```powershell
dotnet build slforge/nextgen/SLForge.NextGen.sln -c Release --no-restore
# then, if restore is needed (network/package cache required):
dotnet restore slforge/nextgen/SLForge.NextGen.sln
dotnet build slforge/nextgen/SLForge.NextGen.sln -c Release --no-restore
```

Confirmed projects in `SLForge.NextGen.sln`: `SLForge.NextGen.Contracts`, `SLForge.NextGen.Runtime`, `SLForge.NextGen.Tests`. The runtime and tests projects reference their predecessors, so a normal build restores/builder the dependency order. C# projects target net8.0 with nullable enabled and zero PackageReferences.

Acceptance:
- zero errors, no warnings-as-errors failures;
- tests project compiles against actual runtime APIs (no placeholder APIs);
- owner-thread checks and lifecycle code compile without external dependencies.

## Q-03 — C# vertical-slice tests (positive / negative / regression)

```powershell
dotnet run --project slforge/nextgen/SLForge.NextGen.Tests/SLForge.NextGen.Tests.csproj -c Release
```

Acceptance: runner exits 0, prints pass count and zero failures; every listed scenario has a real assertion. Do not report pass unless the command actually ran and output is attached to the review/acceptance file.

## Q-04 — Rust contract/runtime build and tests

```powershell
cargo test -p slforge-nextgen-contracts
cargo test -p slforge-nextgen-runtime
```

Acceptance: crates compile in the workspace, tests pass, no ignored critical tests. Run these separately from C# to limit resource use.

## Q-05 — Static checks

```powershell
python tools/slforge-nextgen/validate_contracts.py
# CRLF/encoding/forbidden-marker checks via validate.ps1
```

## Q-06 — Review and acceptance

After Q-02..Q-05 have evidence:
- Agent 6 re-runs independent review against actual diff, records PASS/FAIL with command output;
- Lead inspects git diff and confirms no changes outside the worktree or to existing runtime mechanisms;
- only then may `ACCEPTANCE.md` move from PENDING to ACCEPTED.

## Current evidence

- Q-01 and Q-05: **PASS — static only** (see `PROGRESS.md` and `tools/slforge-nextgen/validation-report.txt`); evidence only for identity/source checks, not for runtime correctness.
- Q-02, Q-03, Q-04: **PENDING / NOT RUN**; 72 C# tests and 12 Rust tests are prepared but unexecuted.
- Q-06: static review and acceptance record complete; final acceptance gate remains **NOT ACCEPTED** until Q-02..Q-04 output is attached.
- No game/server has been started; no other process was stopped.
