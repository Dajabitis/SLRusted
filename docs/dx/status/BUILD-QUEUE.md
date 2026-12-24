# SLForge DX — Build and Verification Queue

Updated 2026-12-23. Q-DX-03..Q-DX-06 were executed on Windows and PASS at the
recorded evidence level. Q-DX-07 (game/host runtime behavior) is **NOT RUN**
and is carried into Stage 4 — Production Integration; the heavy slot is
released to Sem, so Stage 4 is static-only until the next permission.
No Linux DX gate was executed. Stage 4 adds a future Linux gate runner, also
unexecuted; see [LINUX-GATE-PREPARATION.md](LINUX-GATE-PREPARATION.md). Evidence:
`D:\SLRusted-Coordination\SLForge-Acceptance-2026-12-23\dx\`.

## Heavy / .NET gates

| Gate | Work | Entry criteria | Status |
|---|---|---|---|
| Q-DX-03 | Build `slforge/analyzers/SLForge.Analyzers` and run analyzer tests. | NuGet/Roslyn packages available; approved build slot; no game/server. | **PASS — RUNTIME VERIFIED** — 17/17 analyzer tests pass (`qdx03-analyzers.log`). |
| Q-DX-04 | Generate, build and validate every `ready` template against the local `SLForge.SDK`. | Approved SDK/tooling layout; generation first. | **PASS — RUNTIME VERIFIED (compile)** — 8/8 ready templates generated and built with 0 warnings / 0 errors (`qdx04-gen-*.log`, `qdx04-build-*.log`). `custom-roles` is PROPOSED, not built. |
| Q-DX-05 | Build `SLForge.Testing` with its project consumers. | Existing NextGen solution state accepted separately. | **PASS — BUILD ONLY** — 8 projects (library + seven consumers) built 0 warnings / 0 errors (`qdx05-testing-build.log`). No NextGen tests were executed in DX. |
| Q-DX-06 | Build a sample generated plugin, validate the manifest/package with host tooling, and load the resulting entry type. | Q-DX-04 passes; no game launch. | **PASS** — `validate` clean, package SHA matches, real `SidecarPackages.CaptureStandalone` + `ResolveEntry` path resolved the generated entry type as assignable to `Plugin` (`qdx06-*.log`). Resolved the extracted directory, not the `.sfpkg`; no plugin instantiation or execution. |
| Q-DX-07 | Host/game runtime behavior of plugins, managed reload, native AfterDamage witness. | Separate runtime acceptance process; **out of scope for this direction**. | **NOT RUN** — Stage 4 host witness source prepared under `slforge/tests/GeneratedPluginHostWitness`; not built, not run. See [QDX07-PREPARATION.md](QDX07-PREPARATION.md). |
| Linux DX (future) | Linux parity gate: CLI/Inspector/static tests, analyzer tests, ready templates and the Q-DX-07 generated-plugin host witness. | Approved Linux runtime slot; no game/server. | **NOT RUN / PENDING** — runner prepared at `slforge/tests/DxLinuxGate/run-linux-dx-gate.sh`; not executed. See [LINUX-GATE-PREPARATION.md](LINUX-GATE-PREPARATION.md). |

## Lightweight verification gates (local Python only)

| Gate | Work | Status |
|---|---|---|
| Q-DX-01 | Branch/worktree isolation and Stage 3 immutability; D: free-space check. | **PASS** — base checkpoint `27a03f93`; the heavy runs kept one build at a time. |
| Q-DX-02 | CLI stdlib tests (`new`, manifest validation, pack safety/reproducibility, doctor/info). | **PASS** — **58 tests, 2 Windows symlink skips → 56 passed**, exit 0; skips confirmed independently (`qdx-cli-tests.log`). |
| Q-DX-11 | Inspector stdlib tests and deterministic report fixtures. | **PASS** — **64/64 tests**, exit 0 (`qdx-inspector-tests.log`); synthetic data only. |
| Q-DX-08 | Static contract checks for templates, docs, analyzer IDs and shared placeholders. | **PASS** — DX static gate **538 passed, 0 failed**; analyzer static checker 183/183; R2 link scan 120/120. |
| Q-DX-09 | CLI generation of all ready templates and refusal of proposed Custom Roles. | **PASS** — all nine generated twice, 9/9 byte-identical and 9/9 valid; `custom-roles` refused without opt-in and allowed with it. |
| Q-DX-12 | Reserve R1: independent CLI/template reproducibility and hostile-`.sfpkg` checks. | **PASS** — R1 report: 9/9 reproducibility, deterministic pack, 8/8 hostile archives refused, hardlink refused, non-PE payload accepted, no assembly-load APIs. |
| Q-DX-13 | Reserve R2: independent documentation-snippet and dependency/license audit. | **PASS (static, after correction)** — R2 report: no invented APIs, 120/120 links, direct licenses match, `SLForge.Testing` inert; F1–F7 corrected and re-verified. |
| Q-DX-10 | Independent final audit and verdict. | **PASS** — original final verdict PASS; independent DX audit for Q-DX-03..06 returned **PASS, no blocker**, labels/limits confirmed. |

## Rules

- Only one heavy build ran at a time; the game client was not launched.
- Python tests used only the stdlib and temporary directories; no network downloads.
- A green build is not runtime behavior. Q-DX-07 and template runtime remain NOT RUN.
- Results are recorded in `ACCEPTANCE.md` and `INDEPENDENT-REVIEW.md` with exact
  commands, counts and labels; labels must not be broadened.
- This work does not authorize push, merge, tag or release.
