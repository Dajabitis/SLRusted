# SLForge NextGen — Project State

**Observed at:** 2026-12-23 (Europe/Moscow)
**Source commit:** `21c7007893e9b33ed832d0405c1264f962757b06` (`integration/15.0-pb2`, clean at worktree creation)
**Worktree / branch:** `D:\SLRusted-Coordination\SLForge-NextGen` / `feature/slforge-nextgen`
**Status:** FOUNDATION IMPLEMENTED, STATICALLY REVIEWED — **RUNTIME ACCEPTANCE PENDING**. Nothing here is runtime-accepted until the build queue runs and tests execute.

## Scope of this increment

Build the foundation for SLForge NextGen without rewriting the existing Rust Core, Greenfield Host or CoreCLR boundary:

1. one machine-readable event contract, generated C# and Rust views and a static identity gate;
2. typed operation results and revision preconditions;
3. immutable pre/post event model with deterministic, exception-isolated handlers;
4. a complete damage vertical slice: game action → `BeforeDamage` → validate → commit → `AfterDamage` → typed result;
5. game clock, `RoundEpoch`, generation-owned subscriptions and timers, unload cleanup;
6. tests prepared for the queue (positive, negative, regression), plus independent review.

The full 682-event catalog is carried as an identity-preserving target catalog. Only the damage slice is executable in this increment; no claim is made that the remaining events are implemented.

## Baseline facts

- Research base: `0ec0ca93e071311803cf750ba1f230bd3febbe85`.
- The new worktree is **2 commits newer**: `0d0daeb5` and `21c70078`. Both touch `crates/sl-game/tests/lockers.rs` and `tools/core-ci/source-candidates.json` only. No SDK, event-contract, host or CoreCLR source changed between the research base and the implementation base.
- Therefore Phase 1, Phase 2 and Phase 3 Addendum v3 remain applicable to this baseline. The exact source drift is recorded in `DECISIONS.md` (D-001).
- Research statements that are still *proposals* (682 event names, review/P4 events, post/state mutation cases) are not treated as published ABI. The 682 event IDs are preserved; unallocated events have no `EventKind` number and are not implemented.
- Disk free at start: > 300 GiB on D: (requirement: keep ≥ 50 GiB free).

## Non-goals for this increment

- No mass implementation of 682 events.
- No cargo/dotnet build, game launch, server start, or stopping other processes.
- No push, merge to `integration/15.0-pb2`, or switching any other worktree.
- No changes to the existing SDK/Rust Core/Greenfield Host/CoreCLR code; NextGen is additive.
- No NuGet publication, SourceLink or analyzers (recorded in the secondary backlog).

## Trusted in-process limitation

Plugins execute on the owner thread inside the same CoreCLR process as the host, with the same .NET trust boundary. Exception isolation and readonly snapshots protect consistency and availability; they are **not** a security sandbox. A malicious in-process plugin can still call arbitrary .NET APIs, block the owner thread, or corrupt shared state. Full isolation would require a separate process/collectible ALC boundary with a narrow ABI and is explicitly out of scope for this trusted in-process model.

## Evidence status

Source inspection and static validation have run; build and test results are **PENDING** in `BUILD-QUEUE.md`.

- Contract identity validator: 327 checks, 0 failures, 1 documented warning.
- Generator check: up to date.
- `validate.ps1`: 27 passed, 0 warnings, 0 failed; 72 C# tests across 13 files, 16/16 required scenario markers.
- Independent review: design/static evidence accepted; runtime correctness **NOT ACCEPTED / NOT VERIFIED**.
- Existing tracked files untouched; worktree contains only additive NextGen paths. Implementation commit: `0acc4198` on `feature/slforge-nextgen`; the review/acceptance closeout is committed directly after it. No push, merge, or branch switch was performed.
- Build and test execution: Q-02..Q-04 **PENDING** (never run).

See `AGENT-STATUS.md`, `TASK-BACKLOG.md`, `DECISIONS.md`, `INTEGRATION-PLAN.md`, `ACCEPTANCE.md` and `reviews/INDEPENDENT-REVIEW.md`.

## Deliberate boundary of this increment

The damage slice is a package-level vertical slice (real pipeline over an `IDamageWorld`, plus tests). It is **not wired into the live PB2 host ingress**. Bridging it requires a build/test window plus a revision sidecar and a single-dispatch decision; the concrete plan and its acceptance criteria are in `INTEGRATION-PLAN.md`. No game server was started and no existing dispatch mechanism was replaced.
