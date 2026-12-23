# SLForge NextGen — Task Backlog

## Active increment (foundation)

| ID | Owner | Task | Status |
|---|---|---|---|
| NG-01 | Agent 1 `contracts-codegen` | 682-event contract source, C#/Rust generation, identity validator, allocation of AfterDamage=78, alias preservation | COMPLETE — static gate green |
| NG-02 | Agent 2 `event-runtime` | Damage vertical slice, pre/post model, deterministic handler dispatch, exception isolation, immutable post, Rust parity | COMPLETE — design reviewed; build/tests pending |
| NG-03 | Agent 3 `commands-revision` | Typed results, revisions, preconditions, command idempotency | COMPLETE — review findings fixed |
| NG-04 | Agent 4 `lifecycle-scheduler` | Generation ownership, unload revoke, owner-thread guard, game clock, RoundEpoch, deferred scheduler | COMPLETE — review findings fixed |
| NG-05 | Agent 5 `testing-dx` | Console test harness, positive/negative/regression tests, quickstart, static validation script | COMPLETE — 72 tests prepared but UNRUN |
| NG-06 | Agent 6 `review-integration` | Independent review, falsification checks, acceptance matrix | COMPLETE — static verdict; runtime acceptance pending |

## Next tasks (after this increment)

1. Wire the NextGen damage pipeline into the existing Greenfield Host ingress without replacing admission/lifecycle mechanisms. Add ABI/host contract tests.
2. Add `AfterDamage` ingress/notification hooks for every damage path and verify host commit ordering with the existing `BeforeDamageIngress`.
3. Export the generated codegen gate as a CI job; add golden-file enforcement.
4. Work package WP-00 remainder: event subscription facade, capability registry, command/permission facade, typed entity identities.
5. Implement the remaining MVP damage events (11 total in `damage_health`) before expanding to other capabilities.
6. Decide provisional target names for the 682 catalog through ADR; unresolved review/P4 events stay non-stable.
7. Package review: SLForge.Testing, SLForge.Inspector, CLI, analyzers, NuGet/XML docs/SourceLink.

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
