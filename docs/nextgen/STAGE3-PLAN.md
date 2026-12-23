# SLForge NextGen — Stage 3 Plan

Status: **COMPLETE — IMPLEMENTED + STATIC VERIFIED; RUNTIME NOT VERIFIED / NOT ACCEPTED** (started 2026-12-23 ~21:15 Europe/Moscow). All six Stage 3 workstreams and the independent audit are complete; Q-02..Q-04 are unrun and Q-05 (native ON witness) is unavailable. Stage 2 checkpoint `74de9019` / tag `stage2-checkpoint-74de9019`; Stage 1 checkpoint `f826636f` / tag `stage1-checkpoint-f826636f`.

Stage 2 is accepted as a **completed implementation and static audit**. Runtime remains **NOT ACCEPTED**. Stage 3 completes the vertical slice and prepares the project for full acceptance. Heavy builds and runtime tests remain forbidden until a separate permission/window; every execution-requiring check is **NOT RUN**.

## Status vocabulary (use exactly)

| Label | Meaning |
|---|---|
| **IMPLEMENTED** | Code/document exists in the worktree; not independently verified. |
| **STATIC VERIFIED** | Static gates or independent source audit passed; no build/test executed. |
| **RUNTIME VERIFIED** | Real build/test/game execution produced attached output. None in Stage 3 without permission. |
| **ACCEPTED** | Lead acceptance after required evidence. Stage 3 target is at most static acceptance; runtime acceptance remains NOT ACCEPTED. |

## Control point and constraints

- Branch/worktree: `feature/slforge-nextgen` in `D:\SLRusted-Coordination\SLForge-NextGen`, starting at `74de9019` plus its new Stage 3 commits.
- No push, merge, release, worktree switch, or edits in Sem's tree.
- Do not stop other processes; keep at least 50 GiB free on D: (observed 315 GiB at start).
- No mass implementation of the 682 events. No new non-damage executable events.
- Free resources only. No heavy build/test in this stage.
- Every agent reports to the lead every 10–15 minutes while working, and sends a final DONE with files/evidence; when primary work is done, continue with safe independent static audit/test preparation in the assigned scope.
- Existing tracked files may be changed only in this worktree, only with a documented need; the independent reviewer verifies each change.

## Workstreams and task board

| Task | Agent | Mission | Primary write scope |
|---|---|---|---|
| task-13 | Agent 1 `contracts-codegen` | Neutral public name for the duplicate dry-fire target; identity preservation; BeforeDamage/AfterDamage contract completeness | contracts/generated views/contract tools/ContractParityTests/docs |
| task-14 | Agent 2 `event-runtime` | Production NextGen handler registration; safe activation without silent legacy loss; native AfterDamage hook after confirmed commit; no double apply/delivery | NextGen Runtime Hosting/Events, Greenfield Host, native integration paths |
| task-15 | Agent 3 `commands-revision` | Close remaining Rust parity partials; expand differential fixtures for Stage 3 semantics; preserve sole game-state ownership | crates/slforge-nextgen-runtime, differential fixtures, STATE-OWNERSHIP |
| task-16 | Agent 4 `lifecycle-scheduler` | Zero-delay starvation audit; bounded work per tick; global task release on generation unload; entity-id reuse audit | Runtime Scheduling/Lifecycle/Threading and owned tests/docs |
| task-17 | Agent 5 `testing-dx` | stage2-07 static-test guard; discovered-vs-executed accounting; SLForge.Testing expansion; BeforeDamage→commit→AfterDamage E2E scenarios; scheduler load tests | tests except carved-out files, SLForge.Testing, validate.ps1, TESTING/README |
| task-18 | Agent 6 `review-integration` | Independent audit; double-event/double-commit/lost-subscriber checks; Windows/Linux build sequence; close stage2-05 | review docs, ACCEPTANCE, BUILD-SEQUENCE, single witness env fix |
| — | Lead | Board/dependencies/scopes, ADR decisions, integration, static gates, final acceptance verdict and report | stage docs, DECISIONS, solution glue |

Write-scope carve-outs to avoid collisions: Agent 1 owns `ContractParityTests.cs`; Agent 4 owns `SchedulerBudgetTests.cs` and new lifecycle test files; Agent 5 owns all other test files; only Agent 3 owns differential fixtures; only Agent 2 owns production host/native integration; only the lead edits `DECISIONS.md`, `STAGE3-PLAN.md` and top-level status docs.

## Lead decisions for Stage 3

- **D-016 (accepted, applied).** The duplicate dry-fire target keeps ID `SLF3.INVENTORY.DRYFIR_WEAPON.PRE` and all aliases, and its public name becomes **`InventoryDryFireWeapon`** / `InventoryDryFireWeaponArgs`. D-014 remains historical. Static gates: 335 checks, 16/16 drift mutations, validate.ps1 29 passed.
- **D-017 (accepted; additive ABI/wire authorized).** ON uses a production `legacy-compat` adapter as the lowest-priority single handler so legacy subscribers are never dropped; every legacy subscription runs once, including when NextGen cancels. Registration failure fails closed to the direct legacy path. Native Rust remains sole HP/damage owner and emits exactly one native AfterDamage after a real committed Damaged/Death, with a native-issued unique non-zero `damage_id`, authoritative applied/revision/killed. C# only dispatches it, never synthesizes it; the post path cannot roll back or duplicate the commit. The additive wire change (BeforeDamageInputV2/before_damage_id and optional after_damage appended to Events) preserves older tables, existing fields and OFF semantics. Dual NextGen+legacy registration is documented/logged as two deliveries, not silent.
- **D-018 (accepted; ADR implemented).** Scheduler budget default **1024** dequeued entries per game-clock tick, shared across RunDue calls in the same tick, with untouched `(dueTick, sequence)` carry-over, repeat re-arm before callback, appended `CarriedOver`/`BudgetExhausted` telemetry, and `int.MaxValue` as an explicit opt-out. Cost bound, not queue-growth bound.
- **D-019 (accepted; implemented).** Close stage2-07 via an automatic static test-discovery guard plus discovered-vs-executed accounting in the runner; self-test fixture is temporary and removed.
- **D-020 (closed).** The native legacy witness harness scrubs `SLFORGE_NEXTGEN_BEFORE_DAMAGE`; no Rust witness change was needed.
- **D-021 (audited; no change).** Entity-identifier reuse audit found no identity-semantics defect. Durable identity fields win over the connection id; incarnation separates sessions only if the host advances it; the digest is a deterministic 64-bit FNV-1a hash with documented collision/fallback limits and `EntityId.None` behavior. Collision-free/authorization-grade identity needs a future ADR. Tests: `LifecycleIdentityReuseTests`.

## Invariants

1. Native Rust remains the sole HP and damage-state owner; no C# HP copy, no commit from C#, no second authoritative store.
2. One accepted action = one commit and exactly one `AfterDamage` (only after the real commit); cancel/failure/rejection emits none.
3. With the NextGen bridge active, at most one managed pre-dispatch path owns the event; legacy subscribers must never be silently lost or double-invoked.
4. OFF path legacy behavior is preserved.
5. Contracts preserve all existing IDs/EventKinds/routes/methods/aliases; only the approved neutral dry-fire public name changes.
6. No mass 682-event implementation.
7. Evidence honesty: static checks never become RUNTIME VERIFIED; a build or test claim requires attached real output.

## Acceptance gates for Stage 3

- Stage 2 checkpoint and Stage 1 checkpoint remain intact; no push/merge.
- Contract validator, strict identity gate + drift self-test, generator check, validate.ps1, test-discovery guard, and test accounting all static PASS at the final tree.
- Each workstream reviewed by Agent 6; no open HIGH/CRITICAL. Runtime execution (Q-02..Q-04, native AfterDamage E2E) remains **NOT RUN**.
- Stage 3 verdict: **IMPLEMENTED + STATIC VERIFIED** for reviewed work; **RUNTIME NOT VERIFIED / NOT ACCEPTED** until build/test evidence is attached.
