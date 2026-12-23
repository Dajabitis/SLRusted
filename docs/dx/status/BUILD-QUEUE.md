# SLForge DX — Build and Verification Queue

No heavy entry in this file has been executed. "QUEUED" means it is waiting for a separately approved, resource-window build. Lightweight Python tests are tracked separately below.

## Heavy / .NET gates (NOT RUN)

| Gate | Work | Entry criteria | Status |
|---|---|---|---|
| Q-DX-03 | Build `slforge/analyzers/SLForge.Analyzers` and run analyzer tests (`dotnet test slforge/analyzers/SLForge.Analyzers.Tests`). | NuGet/Roslyn packages available in an approved feed; approved build slot; no game/server. | QUEUED. Static contract check passed (183/183); no compile or test run yet. |
| Q-DX-04 | Build and test every `ready` template against the local `SLForge.SDK` (`dotnet build`), plus `slforge new` smoke. | Approved SDK/tooling layout; first prove CLI generation from templates. | QUEUED. Agent smoke generated all nine; no compile yet. |
| Q-DX-05 | Build `slforge/nextgen/SLForge.Testing` with its project consumers. | Approved build slot; existing NextGen solution state accepted. | QUEUED. |
| Q-DX-06 | Build a sample generated plugin and validate manifest with host tooling. | Q-DX-04 passes; no game launch. | QUEUED. |
| Q-DX-07 | Host/game runtime behavior of plugins, managed reload, native AfterDamage witness. | Separate runtime acceptance process for Stage 3; **out of scope for this direction**. | NOT RUN / NOT APPLICABLE |

## Lightweight verification gates (local Python only)

| Gate | Work | Status |
|---|---|---|
| Q-DX-01 | Branch/worktree isolation and Stage 3 immutability; D: free-space check. | **PASS final** at 21:54 (`27a03f93` primary and source worktrees clean; 313.7 GiB free). |
| Q-DX-02 | CLI stdlib tests (`new`, manifest validation, pack safety/reproducibility, doctor/info). | **PASS** — 58 tests, 2 Windows symlink skips, exit 0 (`python -B -m unittest discover -s tools/slforge-cli/tests`). `build` is only dry-run/missing-tool tested. |
| Q-DX-11 | Inspector stdlib tests and deterministic report fixtures. | **PASS** — 64 tests, exit 0 (`python -I -m unittest discover -s tools/slforge-inspector/tests -t tools/slforge-inspector`); deterministic fixture smoke. |
| Q-DX-08 | Static contract checks for templates, docs, analyzer IDs and shared placeholders. | **PASS** — Lead `python -B -I tools/dx-acceptance/check_dx.py`: **538 passed, 0 failed**; analyzer static checker 183/183; R2 link scan 120/120. |
| Q-DX-09 | CLI generation of all ready templates and refusal of proposed Custom Roles. | **PASS (independent R1)** — all nine generated twice, 9/9 byte-identical and 9/9 valid; `custom-roles` refused without opt-in and allowed with it. |
| Q-DX-12 | Reserve R1: independent CLI/template reproducibility and hostile-`.sfpkg` checks. | **PASS** — R1 report: 9/9 reproducibility, deterministic pack, 8/8 hostile archives refused, hardlink refused, non-PE payload accepted, no assembly-load APIs; CLI 58 tests. |
| Q-DX-13 | Reserve R2: independent documentation-snippet and dependency/license audit. | **PASS (static, after correction)** — R2 report: no invented APIs, 120/120 links, direct licenses match, `SLForge.Testing` inert; F1–F7 corrected (task-27) and re-verified. |
| Q-DX-10 | Independent final audit and verdict. | **PASS** — Agent 6 final verdict PASS, all findings CLOSED; R1/R2 incorporated. |

## Rules

- No `.NET`, `cargo`, game or server command is run as part of this DX window.
- Python tests may use only the stdlib and temporary directories; no network downloads.
- Any gate that needs a build stays QUEUED until the Lead obtains explicit approval and a heavier resource window; it must not be reported as verified.
- Results go to `ACCEPTANCE.md` and `INDEPENDENT-REVIEW.md` with exact commands, counts and labels.
