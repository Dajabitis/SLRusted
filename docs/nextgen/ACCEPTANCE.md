# SLForge NextGen — Acceptance Record (Agent 6)

Status: **NOT ACCEPTED — Stage 2 static review complete; build and tests NOT RUN.**

Reviewer: `review-integration` (Agent 6), independent of the implementation agents.
Companion evidence: `docs/nextgen/reviews/INDEPENDENT-REVIEW.md` (Stage 1 §1–§6,
Stage 2 addendum §7), `docs/nextgen/reviews/baseline.sha256.txt` (Stage 1) and
`docs/nextgen/reviews/stage2-baseline.sha256` (Stage 2 ABI/dependency baseline).
Execution procedure: `docs/nextgen/BUILD-SEQUENCE.md` (Stage 2, authoritative for
the commands and stop conditions). Stage 1 counts in the historical requirements
below are superseded where the Stage 2 rows say so.

> **No requirement in this file is accepted for delivery yet.** "ACCEPTED" in the
> Static column means only that the reviewer inspected the code/document and found
> the claim supported by static evidence. Runtime behavior is unverified because no
> `dotnet` or `cargo` build/test has been run. **Acceptance is not granted until
> build + tests + final review are complete and their actual output is attached.**
> Q-02, Q-03, Q-04 and Q-05 are NOT RUN; no execution evidence exists. The Stage 2
> native ON scenario (Q-05) is not available at all (§Stage 2 gates).

## Decision

| Gate | Result |
|---|---|
| Static contract identity (Q-01) | **PASS** — 334 checks, 0 failures, 0 warnings; strict identity self-test PASS 13/13; generator `--check` clean |
| Static code validation (`validate.ps1`) | **PASS** — 27 checks, 0 warnings, 0 failed; inventory 100 `[Test]` / 19 files, 2 Rust runtime test files |
| C# build (Q-02) | **NOT RUN** — solution + Host.Game; Tests transitively builds Host.Game → Loader/Packages/SDK |
| C# tests (Q-03) | **NOT RUN** — 100 tests prepared (Stage 1: 72; Stage 2 added 28) |
| Rust build/tests (Q-04) | **NOT RUN** — 14 tests prepared (12 `damage_slice` + 2 `differential`) |
| Native host bridge witness (Q-05) | **NOT RUN / NOT AVAILABLE** — no ON scenario; Windows-only; Linux unsupported |
| Independent review | **COMPLETE (static)** — Stage 1 final + Stage 2 addendum; findings in `reviews/INDEPENDENT-REVIEW.md` |
| Open HIGH/CRITICAL findings | **NONE** — LOW follow-ups stage2-05/06/07 only |
| **Overall acceptance** | **NOT ACCEPTED — PENDING build + tests (Q-02..Q-05)** |

## Requirement mapping — Stage 1 contract, pipeline, lifecycle (R1–R24)

Legend: **Static** = reviewer's static verdict. **Runtime** = execution verdict
(always PENDING here). ACCEPTED is never final without the Runtime gate.

| # | Requirement | Static | Runtime | Evidence / notes |
|---|---|---|---|---|
| R1 | One contract source drives C# and Rust | ACCEPTED | PENDING | `events.v3.json` single source; both generated artifacts reproduce from it; generator `--check` clean |
| R2 | 682 target identities preserved against the research catalog | ACCEPTED | PENDING | 682 events, 682 unique targetIds, identical set **and order** to vendored Phase 3 catalog; 78 kinds 1..78 |
| R3 | Existing SDK `EventKind` 1..77 and public methods preserved; aliases | ACCEPTED | PENDING | SDK `EventKind.cs` hash unchanged; generated enum keeps 1..77 + `AfterDamage=78`; routes/methods/aliases preserved. The one Stage 2 catalog-only publicName/payload change for the dry-fire pair was lead-approved (stage2-01) |
| R4 | Pipeline order BeforeDamage → Validate → Commit → AfterDamage | ACCEPTED | PENDING | Code phases at `DamagePipeline.cs:119,138,218,278-297,299-310,343-364`; Rust mirror |
| R5 | Deterministic handler order | ACCEPTED | PENDING | priority desc / plugin ordinal / generation / sequence; `EventBus.cs:21-22,445`; tests both languages |
| R6 | Cancellation causes no state change and no post | ACCEPTED | PENDING | sticky cancel + staged copies; C# and Rust tests |
| R7 | Immutable post / post reflects committed state | ACCEPTED | PENDING | frozen outcome before dispatch (`DamagePipeline.cs:334`); Rust shared read-only view test |
| R8 | Exception isolation and rollback | ACCEPTED | PENDING | pre-handler rollback + post-handler isolation tests in both languages; scheduler callback faults isolated |
| R9 | Stale object / revision preconditions | ACCEPTED | PENDING | generation/revision compare-and-swap; typed Stale/Expired; `DamageRevisionTests` (9), Rust stale tests |
| R10 | Unload lifecycle for subscriptions and timers | ACCEPTED | PENDING | `IEventRevocationBinding` auto-bind (`EventBus.cs:183-187`); generation lease on scheduled work; unload tests |
| R11 | Owner-thread enforcement | ACCEPTED | PENDING | pipeline/event guard + typed `OwnerThreadViolation`; `OwnerThreadTests` (4) |
| R12 | Generation-owned subscriptions and timers; round/session epoch | ACCEPTED | PENDING | generation active + epoch + token checks; monotonic session+round; scheduler tests incl. Stage 2 edge cases |
| R13 | Typed results; no stubs/TODO/NotImplementedException on critical path | ACCEPTED | PENDING | `OperationOutcome`/`OperationResult` typed; scan found only intentional typed `NotSupportedException` for unimplemented catalog kinds (`EventBus.cs:141`) |
| R14 | C#/Rust API parity | **PARTIAL** | PENDING | identities and damage-pipeline semantics mirrored, and both sides have tests. Full parity explicitly out of scope per D-011: no FFI/ABI, commands are C#-only, revision-overflow and cancelled-outcome representations differ. Do **not** claim full API parity. |
| R15 | Tests: real assertions, positive/negative/regression, no fake PASS/skips | ACCEPTED (static inventory) | **PENDING** | **Stage 2 inventory: 100 C# tests / 19 files, 14 Rust tests**; all 16 required scenario markers present; no constant assertions/skip/sleep found by `validate.ps1`; **none executed** |
| R16 | Tests prepared but UNRUN; exact commands listed | ACCEPTED | PENDING | Stage 2 commands in `BUILD-SEQUENCE.md`; `TESTING.md` states PREPARED/NOT EXECUTED; no execution output exists |
| R17 | Trusted in-process CoreCLR limitations documented | ACCEPTED | N/A | D-008 + type docs; D-011 FFI deferred; TESTING.md known gaps |
| R18 | No changes to existing Rust Core/Greenfield/CoreCLR mechanisms; worktree isolation | ACCEPTED | N/A | Stage 1 protected hashes unchanged; Stage 2 ABI/wire files git-identical to `f826636f`; only intended host dispatch/bridge changes; HEAD unchanged at `f826636f`; no commits/push by reviewer |
| R19 | Research acceptance criteria mapped | ACCEPTED (static) | PENDING | AC-PRE-01..07, AC-POST-01..05, AC-STATE/LIFE (catalog scope), AC-REVIEW-01/02 in INDEPENDENT-REVIEW.md §3. AC-PRE-03 is enforced by compile-time immutability rather than runtime allowlist rejection (interpretation recorded) |
| R20 | Deliverable: independent review | ACCEPTED | N/A | `docs/nextgen/reviews/INDEPENDENT-REVIEW.md` |
| R21 | Deliverable: acceptance record | ACCEPTED (static) | N/A | this file |
| R22 | Deliverable: testing guide | ACCEPTED | N/A | `docs/nextgen/TESTING.md` updated for Stage 2; README links resolve |
| R23 | Command fault wording correctness (review finding LOW-01) | **RESOLVED** | N/A | `CommandProcessor.cs:292` now states the outcome is unknown and side effects may have occurred, and the command is not retried under the same id; class docs and `ErrorCode.HandlerFault` aligned |
| R24 | Regression test for throwing `TokenValidator` | **RESOLVED** | PENDING | code fix verified; tests landed at `DeferredSchedulerTests.cs:196` and `:224`. Still unexecuted |

## Requirement mapping — Stage 2 host bridge, scheduler, differential, tooling

| # | Requirement | Static | Runtime | Evidence / notes |
|---|---|---|---|---|
| R25 | Opt-in NextGen before-damage bridge: default OFF, exact flag value, legacy path unchanged when OFF | ACCEPTED (static) | PENDING (Q-03/Q-05) | `SLFORGE_NEXTGEN_BEFORE_DAMAGE` captured once per `GameHost` (`GameHost.cs:28`), only `"1"` enables (`:110-113`); ON branch `PlayerNotifications.cs:35-65`; OFF branch identical legacy loop. Tests `HostBridge_Off_*`, `HostBridge_On_*`. No execution. |
| R26 | Single managed pre-dispatch when ON: NextGen XOR legacy, never both | ACCEPTED (static) | PENDING (Q-03/Q-05) | One `if/else` split in `PlayerNotifications.cs`; ON returns after bridge proposal; no legacy subscriber loop. Code-evident, not executed. |
| R27 | Proposal-only bridge: no HP read/write, no commit, no fabricated AfterDamage | ACCEPTED (static) | PENDING (Q-03) | `ProposalOnlyBeforeDamageBridge` takes no world; host has no `IDamageWorld`/`DamagePipeline`/`FakeDamageWorld` reference; bridge emits only BeforeDamage through a private bus. Static only. |
| R28 | Bridge failure maps to native `HostError`; native keeps proposal and applies once | **PARTIAL (static)** | PENDING (Q-05) | Bridge converts handler fault/depth/invalid amount into typed failure; host ON branch throws; native ingress byte-identical to baseline and retains its own proposal on managed error. Mapping inferred from unchanged native code; no end-to-end ON native scenario exists. |
| R29 | Host identity mapping uses durable fields, incarnation-sensitive, absent attacker = `EntityId.None` | ACCEPTED (static) | PENDING (Q-03) | `HostCombatantIdentity.FromHost` FNV-1a over durable playerId/incarnation/netId; connection fallback only when all durable fields 0; `HostBridge_IdentityMapping_*` test prepared. |
| R30 | Scheduler closed-handle reentrancy fix (DEFECT-1) and nested-run no-op | ACCEPTED (static) | PENDING (Q-03) | `DeferredScheduler.cs:271-325` now classifies closed-queued entries by close reason and never executes them; `_running` guard. Six new scheduler edge tests. No execution. |
| R31 | C#↔Rust differential parity over language-neutral fixtures | ACCEPTED (static structure) | PENDING (Q-03/Q-04) | 19 fixtures; C# test (`Differential_CSharpPipeline_MatchesEveryLanguageNeutralFixture`) and Rust 2 tests enumerate all 19. Both must pass the same fixture set. Static only. |
| R32 | New `SLForge.Testing` project, dependency graph and solution membership | ACCEPTED (static) | PENDING (Q-02) | `SLForge.Testing` in `SLForge.NextGen.sln` (GUID `{A1B2C3D4-0004-4A04-9004-000000000004}`); Tests references Testing/Runtime/Contracts/Host.Game; graph acyclic; Build-order consequence: Tests builds Host.Game → Loader/Packages/SDK. |
| R33 | No ABI/wire change in Stage 2 | ACCEPTED (static) | PENDING (Q-02/Q-04) | ABI/wire files SHA-identical to `f826636f`; baseline correction recorded in `stage2-baseline.sha256`. Not compiled yet. |
| R34 | Documentation: state ownership, testing guide, build sequence, differential README | ACCEPTED (static) | N/A | `STATE-OWNERSHIP.md` landed; `TESTING.md` updated to 100/19 + flag/differential; `BUILD-SEQUENCE.md` Stage 2 exact commands; differential README references both runners. `BUILD-QUEUE.md` refreshed for Stage 2 by the lead (stage2-06 resolved). |
| R35 | Guard against static `[Test]` methods/classes in `validate.ps1` | **NOT IMPLEMENTED (follow-up)** | N/A | Recommended (stage2-07); current tree has 100/100 instance tests; static counts alone cannot detect this class of silent skip. Not a blocker. |
| R36 | Native ON end-to-end evidence (single apply with a real NextGen handler) | **NOT AVAILABLE** | **NOT RUN** | No production NextGen handler host; no ON native scenario in the harness. Must be a new scenario before claiming native ON behavior. |

## Stage 2 findings summary

| ID | Severity | Status |
|---|---|---|
| stage2-01 | HIGH | CLOSED — lead-approved catalog-only dry-fire publicName rename; gates green 334/0/0, identity 13/13 |
| stage2-02 | MEDIUM | CLOSED — `SLForge.Testing` added to solution (verified) |
| stage2-03 | HIGH | CLOSED — 10 bridge tests moved from static to instance classes; now discoverable (100 instance tests) |
| stage2-04 | HIGH | CLOSED — `HostCombatantIdentity` ulong→long casts fixed; compile proof pending Q-02 |
| stage2-05 | LOW (operational) | OPEN with mitigation — native legacy witness does not scrub the new NextGen flag; run it with the flag unset |
| stage2-06 | LOW (docs) | OPEN, owner lead — `BUILD-QUEUE.md` stale vs final tree |
| stage2-07 | LOW (tooling) | OPEN, recommended follow-up — add a static `[Test]` instance guard to `validate.ps1` |

No open HIGH or CRITICAL finding. See `INDEPENDENT-REVIEW.md` §7.4.

## Verification required before this record can become ACCEPTED

1. Run Q-01 again at the accepted tree (334/0/0, 13/13, 27/0/0, 100/19) and confirm
   no drift.
2. Run Q-02: build the NextGen solution and Host.Game as documented in
   `BUILD-SEQUENCE.md` §3 → 0 errors, 0 warnings; record any offline restore.
3. Run Q-03: the 100 C# tests per `BUILD-SEQUENCE.md` §4 → exit 0 and summary
   `TOTAL: 100 ... PASSED: 100 ... FAILED: 0 ... (status: PASS)`; attach output.
4. Run Q-04: `cargo test --locked -p slforge-nextgen-contracts` and
   `cargo test --locked -p slforge-nextgen-runtime` → 14 runtime tests pass; attach
   output.
5. Q-05: record as NOT RUN/NOT AVAILABLE unless the lead commissions a native ON
   scenario; legacy managed-witness results are not ON evidence.
6. Agent 6 and the lead re-check the final diff and execution output, then this
   file may be flipped to ACCEPTED. Until then the Stage 2 slice is
   **NOT ACCEPTED**.

## Explicit exclusions

- No game/server integration, no FFI/ABI, no full C#/Rust API parity (D-011).
- Only `BeforeDamage` and `AfterDamage` are executable; 680 identities are
  catalog-only and must not be described as implemented behavior.
- No production NextGen handler registry exists yet. ON mode with zero NextGen
  handlers returns the native seed unchanged and **skips legacy damage
  subscribers**; the flag must remain OFF in production until handlers are wired.
- The C#↔Rust differential double is a test witness, not native-game evidence.
- AC-STATE-*, AC-LIFE-* and other non-damage ACs are not execution-verified.
- Static validators do not prove the C# or Rust code compiles or that the tests pass.

## Reviewer attestation

All statements above were verified by static inspection only. This reviewer did not
run `dotnet`, `cargo`, any test, game, or server; did not use the network; did not
push or commit; did not switch worktrees. Writes were limited to
`docs/nextgen/reviews/**`, `docs/nextgen/ACCEPTANCE.md` and
`docs/nextgen/BUILD-SEQUENCE.md`. At the final snapshot HEAD was still
`f826636f2fafcb237035905b9840e8243fa89d52` on `feature/slforge-nextgen`; the Stage 2
implementation was in the working tree and is uncommitted.
