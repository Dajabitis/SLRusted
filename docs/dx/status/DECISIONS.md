# SLForge DX — Decisions

| ID | Decision | Rationale / status |
|---|---|---|
| D-DX-001 | Work only on branch `feature/slforge-dx` in worktree `D:\SLRusted-Coordination\SLForge-DX` from Stage 3 checkpoint `27a03f93`. | Preserves Stage 3 and Sem's runtime work; branch isolation. **Applied.** |
| D-DX-002 | CLI and Inspector are Python 3 standard-library tools. | Lightweight execution and tests without heavy builds or package downloads; fits existing `tools/` precedent. **Applied.** |
| D-DX-003 | Reuse the existing `plugin.json` package API 2 schema exactly; no new manifest fields. | Avoid parallel/unverified runtime format. Existing host validates API 2, API 1 is refused. **Applied.** |
| D-DX-004 | `.sfpkg` is a deterministic distribution archive only; current host layout is the extracted entry DLL + `plugin.json` siblings. | No host loader or installer support for `.sfpkg`; must not imply it. **Applied.** |
| D-DX-005 | CLI `pack` never executes plugin code and rejects unsafe archive entries (traversal, absolute paths, symlinks, hardlinks, duplicates, mixed-case collisions). | Package safety and reproducibility. Hardlink detection uses `st_nlink > 1`; **Applied.** |
| D-DX-006 | Templates follow the shared `template.json` + placeholder contract; only real SDK types in `ready` templates. | Keeps CLI/template integration deterministic. **Applied.** |
| D-DX-007 | Custom Roles are **PROPOSED**, not a current managed extension point; template is gated. | No real SDK API exists for registering custom roles. |
| D-DX-008 | Rust plugins stay statically integrated; no dynamic Rust ABI or managed manifest for them. | Current accepted boundary; avoids inventing unsupported features. |
| D-DX-009 | Analyzer source lives in a separate project outside the production solution; external Roslyn packages are not fetched in this window. | No heavy build; source and build queue are provided. **Applied.** |
| D-DX-010 | Analyzer diagnostics are explicitly classified PROVEN or HEURISTIC; no claim of complete static detection. | User requirement and honest tooling. **Applied.** |
| D-DX-011 | Inspector consumes synthetic NDJSON only; it is not connected to the production runtime. | No unverified telemetry claims. **Applied.** |
| D-DX-012 | Lightweight Python tests are allowed and do not count as plugin/game runtime verification. | User prohibited heavy builds, not local Python tests. |
| D-DX-013 | Keep D: free ≥50 GiB and report it at each checkpoint. | User constraint. |
| D-DX-014 | No commit/push/merge/release during agent edits; Lead alone prepares one local commit after review. | User constraint. No push, merge or release; **Applied.** |
| D-DX-015 | Apply R2's documentation corrections rather than carrying known inaccuracies; keep the independent audit separate from the fix. | F1–F7 were resolved by `testing-dx`, then re-verified by R2 and Agent 6; **Applied.** |
| D-DX-016 | Accept DX at achieved evidence levels: analyzers, ready templates and `SLForge.Testing` compiled and tested on Windows under Q-DX-03…06; CLI/Inspector via Python runtime; CI and Linux still pending. | Avoids implying Linux or game-runtime acceptance; supersedes the earlier static-only limit now that the heavy gates executed. **Applied.** |
