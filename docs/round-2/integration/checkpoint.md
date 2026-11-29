# Round 2 checkpoint

Phase A inventory complete. Source work starts from `8543b9b3852277b30321ed0a0b20803c8413e80c`
on `integration/round-2`. The source SHAs and their eligibility are recorded in the
[inventory](integration-matrix.md). No source branch has been modified.

Keep one authoritative owner and commit only on that thread. Start with independent immutable
preparations. Preserve the legacy tick and synchronous plugin order. Use a bounded shared pool
only for admitted work with an owner-thread fallback. Hold Adaptive Physics while its audit is dirty.

Checks so far: all ten source refs resolve, descend from the baseline and have the expected heads.
Worktrees 01–08 and 10–11 were clean at inventory. Worktree 09 has active uncommitted edits.
Schema/world data exist on the matching baseline checkout. Managed .NET 8.0.25 is installed.

Next: import pinned source histories, resolve overlap without losing gameplay/resource hooks,
then wire and verify a bounded runtime path and reliable transport admission.
