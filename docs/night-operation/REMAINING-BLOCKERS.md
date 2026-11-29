# Remaining blockers — night operation

Updated 2026-11-30T01:00 MSK.

1. **No agent commits yet.** All eight branches still point to the `103520a` baseline. Their
   source edits are uncommitted; merging is deferred until each branch is clean and has a
   report.
2. **Agent reports missing.** `docs/night-operation/<agent>-REPORT.md` has not appeared in
   any agent worktree. Exact SHAs, test results and skipped data-dependent tests are unknown.
3. **Benchmark exclusion window.** Concurrent agent builds/tests are active. Timed A/B runs
   are postponed until all other build/test processes have stopped; workloads must be matched.
4. **Client acceptance impossible here.** The official Unity client must not be launched by
   this operation. Network-visible, visual and audio effects require owner QA.
5. **Extracted data unavailable in supervisor checks.** Data-dependent tests must use the
   existing `if !path.exists() { return; }` pattern and report skips explicitly.
6. **Known baseline gaps, unchanged at this checkpoint:** adaptive Spawn budgeting,
   variable simulation cadence, 20-player/full-dirty tail regressions, exact mixed-workload
   parity, reliable queue bounds, SCP-079/3114 and several SCP item effects.
7. **Build contention.** One agent-owned `cargo fmt --all -- --check` was running at the
   snapshot. The supervisor must use `tools/run-locked.ps1` for every compile-related command.
