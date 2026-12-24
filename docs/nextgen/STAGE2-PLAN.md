# SLForge NextGen — Stage 2 Plan

Status: **IMPLEMENTED AND STATICALLY AUDITED — RUNTIME NOT ACCEPTED (2026-12-23)**. Stage 1 runtime acceptance remains **NOT ACCEPTED** until Q-02..Q-04 execute; Stage 2 inherits that gate and adds new NOT RUN checks. No build or test has been run.

## Control point

- Stage 1 control point: `f826636f2fafcb237035905b9840e8243fa89d52` (tag `stage1-checkpoint-f826636f`).
- Branch/worktree: `feature/slforge-nextgen` in `D:\SLRusted-Coordination\SLForge-NextGen`.
- No push, merge, Release, or modification of Sem's worktree.
- Heavy builds/tests remain forbidden; keep at least 50 GiB free on D:. All execution-requiring checks are **NOT RUN**.

## Hard invariants for Stage 2

1. **Single authoritative game state.** The native Rust game session owns entity HP and damage application. The C# Greenfield host layer orchestrates. The Rust `slforge-nextgen-runtime` crate is a reference/test mirror and must never be wired as a second live HP store.
2. **No double application or double dispatch.** With the NextGen host bridge ON, a damage event runs through exactly one pre-dispatch path (NextGen or legacy, never both) and native applies damage once. With the flag OFF the legacy path must be unchanged.
3. **No fake AfterDamage.** Native has no post-commit hook. The C# host bridge exposes only the pre/proposal phase until a real native post hook exists; it must not emit AfterDamage after merely returning a proposal, and must not call a mutating `IDamageWorld` from the bridge.
4. **Additive where possible.** Existing tracked files may change only inside this worktree and only when required for integration; each such change must be identified and reviewed.
5. **No mass event implementation.** Only the damage slice plus catalog/identity work; the 682-event catalog remains mostly non-executable.
6. **Honest evidence.** Static validators prove source identity only; every executed check needs real output, otherwise NOT RUN.

## Workstreams

| Agent | Task | Scope | Key output |
|---|---|---|---|
| 1 `contracts-codegen` | task-7 | contracts, generated C#/Rust, contract tools, ContractParityTests | dry-fire resolved, strict generated C#↔Rust identity gate with negative test |
| 2 `event-runtime` | task-8 | NextGen Events/Hosting bridge, Greenfield ingress, minimal SDK/host changes | opt-in proposal-only host bridge, no double dispatch/apply, off-path preserved |
| 3 `commands-revision` | task-9 | `crates/slforge-nextgen-runtime`, differential fixtures, STATE-OWNERSHIP.md | semantic gap closure + language-neutral differential fixtures |
| 4 `lifecycle-scheduler` | task-10 | Scheduling/Lifecycle/Threading + their tests | nested RunDue/epoch/unload/token/exception regressions |
| 5 `testing-dx` | task-11 | tests (except files owned by 1/2/4), SLForge.Testing, TESTING.md | PostDispatchTruncated test, host integration scenarios, virtual clock design |
| 6 `review-integration` | task-12 | review docs, BUILD-SEQUENCE, ACCEPTANCE | independent audit, dependency/ABI/state-duplication check, Windows/Linux sequences |

## Lead decisions

- Greenfield `BeforeDamage` ingress receives a proposal; native applies it after the callback. Therefore the host bridge may integrate only the pre-phase in this stage. Earlier attempts to "commit" from C# or emit AfterDamage from the bridge would duplicate or lie about the commit.
- The native AfterDamage route does not exist. Adding one is an ABI change outside this stage's approved scope; it is recorded as the next integration prerequisite.
- The Rust NextGen runtime stays out of the live host.
- Cross-language parity is partial by design (earlier D-011); Stage 2 closes semantic gaps that are reachable without FFI and must list anything that stays partial.

## Acceptance gates for Stage 2

- All Stage 1 union gates (Q-02..Q-04) still apply.
- New static gates: strict generated identity check, validate.ps1, no forbidden/foreign modifications.
- New execution requirements: host bridge tests, scheduler reentrancy tests, differential C#/Rust tests, PostDispatchTruncated test, SLForge.Testing scaffold tests — all NOT RUN until explicitly permitted.
- Independent review must verify no second authoritative state store and no double dispatch/apply before any acceptance change.

## Closeout (2026-12-23, static only)

- All six workstreams (task-7..task-12) are complete. Static gates: validator 334 checks / 0 failures / 0 warnings; strict identity gate PASS (13/13 drift mutations rejected); generation current; `validate.ps1` 27/27; 100 C# tests / 19 files and 14 Rust tests prepared.
- stage2-01..04 closed; stage2-06 resolved by refreshing `BUILD-QUEUE.md`. Open LOW stage2-05 (native witness should run with the NextGen flag unset) and follow-up stage2-07 (static guard against static `[Test]` classes).
- No native ABI/wire change; the host bridge is proposal-only and opt-in (default OFF), with no production handler host. Native remains the sole HP/damage owner.
- **NOT RUN**: Q-02 build, Q-03 100 C# tests, Q-04 14 Rust tests, native ON end-to-end, Q-06 final acceptance. Overall acceptance remains **NOT ACCEPTED** until those execute with attached output.
