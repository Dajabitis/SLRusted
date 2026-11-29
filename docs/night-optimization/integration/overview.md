# Night optimization round 1: integration in progress

The nine source branches are merged in history. The dirty-tracking and SLForge
safety implementations are deferred and their active source changes restored;
the remaining changes require the review and validation described below. This
branch is not yet a release or a claim of production safety.

The worktree and all nine source worktrees were clean before integration. Their
full HEADs, merge commits and the one textual conflict are in `merge-report.md`.
The audit branch already matched its remote. No worktree, backup or game data
was removed. Initial checks found no cargo, rustc, dotnet, slrusted or sl-bot
processes. The machine has an Intel i5-11400F (6 cores, 12 logical processors),
approximately 32 GiB RAM, Windows x64, Rust 1.99.1 and .NET SDK 8.0.419 among
installed SDKs. Initially C: had approximately 61.8 GiB free and D: 449.7 GiB.
Local schema and world data, hostfxr and nethost are present.

Independent reviews found material correctness and measurement issues, recorded
in `source-review.md` and `semantic-conflicts.md`. The replication benchmark
does not currently exercise observers, so no server speedup can be inferred from
its night results. Profiling records remain unbounded and several fields are not
yet trustworthy. The Rapier feature is experimental and is disabled by default.
The original client has not been run; use `client-qa-checklist.md` for owner QA.

Workspace tests, Release, selected CLR fixtures and two smoke scenarios passed;
see `test-results.md` and `slforge-validation.md` for scope and skips. Isolated
synthetic session and common owned-replication comparisons are in
`benchmark-comparison.md`; they include a clean-replication regression and a
non-identical 40-player workload. Sequential physics measurements are in
`physics-comparison.md`, including a separate Rapier pool experiment. Full
SLForge safety and official-client QA remain open.
