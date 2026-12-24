# SLForge NextGen — Task Backlog

## Stage 2 (complete — static only; 2026-12-23)

| ID | Owner | Task | Status |
|---|---|---|---|
| task-7 | Agent 1 `contracts-codegen` | Stable identity, dry-fire resolution, strict generated C#↔Rust identity gate | COMPLETE — strict gate PASS, 13/13 drift mutations; validator 334/0/0 |
| task-8 | Agent 2 `event-runtime` | Opt-in proposal-only Greenfield BeforeDamage bridge | COMPLETE — OFF/ON single path, no commit/AfterDamage; stage2-04 fixed |
| task-9 | Agent 3 `commands-revision` | Rust/C# semantic parity, differential fixtures, state ownership | COMPLETE — 5 gaps closed, 19 fixtures, 7 partials documented |
| task-10 | Agent 4 `lifecycle-scheduler` | Scheduler/epoch/unload/token reentrancy and exception regressions | COMPLETE — closed-tombstone fix + 6 tests |
| task-11 | Agent 5 `testing-dx` | PostDispatchTruncated, host bridge tests, SLForge.Testing virtual clock | COMPLETE — 100 C# tests / 19 files prepared, unrun |
| task-12 | Agent 6 `review-integration` | Independent audit, dependency/ABI/state duplication, build sequence | COMPLETE — no open HIGH/CRITICAL; runtime NOT ACCEPTED |

Runtime execution (Q-02..Q-04, native ON, Q-06) remains pending. See `STAGE2-PLAN.md`, `BUILD-SEQUENCE.md`, `ACCEPTANCE.md` and `reviews/INDEPENDENT-REVIEW.md` §7.

## Stage 1 increments (foundation)

| ID | Owner | Task | Status |
|---|---|---|---|
| NG-01 | Agent 1 `contracts-codegen` | 682-event contract source, C#/Rust generation, identity validator, allocation of AfterDamage=78, alias preservation | COMPLETE — static gate green |
| NG-02 | Agent 2 `event-runtime` | Damage vertical slice, pre/post model, deterministic handler dispatch, exception isolation, immutable post, Rust parity | COMPLETE — design reviewed; build/tests pending |
| NG-03 | Agent 3 `commands-revision` | Typed results, revisions, preconditions, command idempotency | COMPLETE — review findings fixed |
| NG-04 | Agent 4 `lifecycle-scheduler` | Generation ownership, unload revoke, owner-thread guard, game clock, RoundEpoch, deferred scheduler | COMPLETE — review findings fixed |
| NG-05 | Agent 5 `testing-dx` | Console test harness, positive/negative/regression tests, quickstart, static validation script | COMPLETE — 72 tests prepared but UNRUN |
| NG-06 | Agent 6 `review-integration` | Independent review, falsification checks, acceptance matrix | COMPLETE — static verdict; runtime acceptance pending |

## Next tasks (after this increment)

1. Register a production NextGen handler host (Stage 2 exposes only the opt-in pre-phase; no handlers are registered), then decide whether to enable `SLFORGE_NEXTGEN_BEFORE_DAMAGE` outside tests. Add ABI/host contract tests.
2. Add native `AfterDamage` ingress/notification hooks for every damage path and verify host commit ordering with the existing `BeforeDamageIngress` (requires an ABI decision; no native post hook exists in Stage 2).
3. Export the generated codegen gate as a CI job; add golden-file enforcement.
4. Work package WP-00 remainder: event subscription facade, capability registry, command/permission facade, typed entity identities.
5. Implement the remaining MVP damage events (11 total in `damage_health`) before expanding to other capabilities.
6. Decide provisional target names for the 682 catalog through ADR; unresolved review/P4 events stay non-stable.
7. Package review: SLForge.Testing, SLForge.Inspector, CLI, analyzers, NuGet/XML docs/SourceLink.
8. Add a static guard in `validate.ps1` rejecting static `[Test]` classes/methods (stage2-07); scrub `SLFORGE_NEXTGEN_BEFORE_DAMAGE` in the native legacy witness (stage2-05).

## Secondary backlog (explicitly not on the critical path)

- **SLForge.Testing** — standalone test kit, fixtures, fault injection, hot-reload test harness.
- **SLForge.Inspector** — runtime event/handler ownership and scheduler inspection endpoints/UI.
- **SLForge CLI** — project templates, manifest validation, codegen, compatibility checks.
- **SLForge.Analyzers** — Roslyn analyzers for owner-thread misuse, stale handles, blocking calls, lifecycle violations.
- **Batch API** — bulk entity/state operations with one revision and typed per-item results.
- **Event Recorder & Replay** — determinism-friendly recorded event traces and replay validation (must respect readonly post and generation IDs).
- **Plugin templates** — minimal and advanced templates targeting C# (and eventually Rust).
- **NuGet, XML documentation, SourceLink** — package metadata, symbol packages, documentation build.

## Deferred/blocked

- All build/test execution — pending resource window and PB2 stabilization.
- Full host integration — requires a build/test window and coordination with Sem's worktree; not attempted here.
- Names/lifecycle ADRs for review/P4 events from Phase 3 — researcher-proposed; out of scope.
