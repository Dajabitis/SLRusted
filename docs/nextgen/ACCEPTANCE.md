# SLForge NextGen — Acceptance Record (Agent 6)

Status: **NOT ACCEPTED — static review complete; build and tests NOT RUN.**

Reviewer: `review-integration` (Agent 6), independent of the implementation agents.
Companion evidence: `docs/nextgen/reviews/INDEPENDENT-REVIEW.md` and
`docs/nextgen/reviews/baseline.sha256.txt`.

> **No requirement in this file is accepted for delivery yet.** "ACCEPTED" in the
> Static column means only that the reviewer inspected the code/document and found
> the claim supported by static evidence. Runtime behavior is unverified because no
> `dotnet` or `cargo` build/test has been run. **Acceptance is not granted until
> build + tests + final review are complete and their actual output is attached.**
> The build queue (Q-02..Q-04) is PENDING and no execution evidence exists.

## Decision

| Gate | Result |
|---|---|
| Static contract identity (Q-01) | **PASS** — 327 checks, 0 failures, 1 documented warning (D-012); generator `--check` clean |
| Static code validation (`validate.ps1`) | **PASS** — 27 checks, 0 warnings, 0 failed |
| C# build (Q-02) | **NOT RUN** |
| C# tests (Q-03) | **NOT RUN** — 72 tests prepared |
| Rust build/tests (Q-04) | **NOT RUN** — 12 tests prepared |
| Independent review | **COMPLETE (static)** — findings in INDEPENDENT-REVIEW.md |
| **Overall acceptance** | **NOT ACCEPTED — PENDING build + tests (Q-02..Q-04)** |

## Requirement mapping

Legend: **Static** = reviewer's static verdict. **Runtime** = execution verdict
(always PENDING here). ACCEPTED is never final without the Runtime gate.

| # | Requirement | Static | Runtime | Evidence / notes |
|---|---|---|---|---|
| R1 | One contract source drives C# and Rust | ACCEPTED | PENDING | `events.v3.json` single source; both generated artifacts reproduce from it; generator `--check` clean |
| R2 | 682 target identities preserved against the research catalog | ACCEPTED | PENDING | 682 events, 682 unique targetIds, identical set **and order** to vendored Phase 3 catalog; 78 kinds 1..78 |
| R3 | Existing SDK `EventKind` 1..77 and public methods preserved; aliases | ACCEPTED | PENDING | SDK `EventKind.cs` hash unchanged; generated enum keeps 1..77 + `AfterDamage=78`; 84 legacy methods, 806 aliases, 83 routes, 6 legacy kind=null; D-012 conflict preserved |
| R4 | Pipeline order BeforeDamage → Validate → Commit → AfterDamage | ACCEPTED | PENDING | Code phases at `DamagePipeline.cs:119,138,218,278-297,299-310,343-364`; Rust mirror |
| R5 | Deterministic handler order | ACCEPTED | PENDING | priority desc / plugin ordinal / generation / sequence; `EventBus.cs:21-22,445`; tests both languages |
| R6 | Cancellation causes no state change and no post | ACCEPTED | PENDING | sticky cancel + staged copies; C# and Rust tests |
| R7 | Immutable post / post reflects committed state | ACCEPTED | PENDING | frozen outcome before dispatch (`DamagePipeline.cs:334`); Rust shared read-only view test |
| R8 | Exception isolation and rollback | ACCEPTED | PENDING | pre-handler rollback + post-handler isolation tests in both languages; scheduler callback faults isolated |
| R9 | Stale object / revision preconditions | ACCEPTED | PENDING | generation/revision compare-and-swap; typed Stale/Expired; `DamageRevisionTests` (9), Rust stale tests |
| R10 | Unload lifecycle for subscriptions and timers | ACCEPTED | PENDING | `IEventRevocationBinding` auto-bind (`EventBus.cs:183-187`); generation lease on scheduled work (`DeferredScheduler.cs:612-616`); unload tests |
| R11 | Owner-thread enforcement | ACCEPTED | PENDING | pipeline/event guard + typed `OwnerThreadViolation`; `OwnerThreadTests` (4) |
| R12 | Generation-owned subscriptions and timers; round/session epoch | ACCEPTED | PENDING | generation active + epoch + token checks (`DeferredScheduler.cs:307-356`); monotonic session+round; 7 scheduler tests |
| R13 | Typed results; no stubs/TODO/NotImplementedException on critical path | ACCEPTED | PENDING | `OperationOutcome`/`OperationResult` typed; scan found only intentional typed `NotSupportedException` for unimplemented catalog kinds (`EventBus.cs:141`) |
| R14 | C#/Rust API parity | **PARTIAL** | PENDING | identities and damage-pipeline semantics mirrored, and both sides have tests. Full parity explicitly out of scope per D-011: no FFI/ABI, commands are C#-only, revision-overflow and cancelled-outcome representations differ. Do **not** claim full API parity. |
| R15 | Tests: real assertions, positive/negative/regression, no fake PASS/skips | ACCEPTED (static inventory) | **PENDING** | 72 C# tests / 13 files, 12 Rust tests; all 16 required scenario markers present; no constant assertions/skip/sleep found by `validate.ps1`; **none executed** |
| R16 | Tests prepared but UNRUN; exact commands listed | ACCEPTED | PENDING | BUILD-QUEUE Q-02..Q-06 PENDING; TESTING.md states "PREPARED, NOT EXECUTED"; no execution output exists |
| R17 | Trusted in-process CoreCLR limitations documented | ACCEPTED | N/A | D-008 + type docs; D-011 FFI deferred; TESTING.md known gaps |
| R18 | No changes to existing Rust Core/Greenfield/CoreCLR mechanisms; worktree isolation | ACCEPTED | N/A | 9/9 protected baseline hashes unchanged; `git status` only untracked NextGen paths; HEAD unchanged; no commits/push by reviewer |
| R19 | Research acceptance criteria mapped | ACCEPTED (static) | PENDING | AC-PRE-01..07, AC-POST-01..05, AC-STATE/LIFE (catalog scope), AC-REVIEW-01/02 in INDEPENDENT-REVIEW.md §3. AC-PRE-03 is enforced by compile-time immutability rather than runtime allowlist rejection (interpretation recorded) |
| R20 | Deliverable: independent review | ACCEPTED | N/A | `docs/nextgen/reviews/INDEPENDENT-REVIEW.md` |
| R21 | Deliverable: acceptance record | ACCEPTED (static) | N/A | this file |
| R22 | Deliverable: testing guide | ACCEPTED | N/A | `docs/nextgen/TESTING.md` landed; README links resolve |
| R23 | Command fault wording correctness (review finding LOW-01) | **RESOLVED** | N/A | `CommandProcessor.cs:292` now states the outcome is unknown and side effects may have occurred, and the command is not retried under the same id; class docs and `ErrorCode.HandlerFault` aligned |
| R24 | Regression test for throwing `TokenValidator` | **RESOLVED** | PENDING | code fix verified (`DeferredScheduler.cs:324-356`); tests landed at `DeferredSchedulerTests.cs:196` (throwing validator) and `:224` (false validator). Still unexecuted |

## Verification required before this record can become ACCEPTED

1. Run Q-02: `dotnet build slforge/nextgen/SLForge.NextGen.sln -c Release --no-restore`
   (plus documented restore step if needed) → zero errors.
2. Run Q-03: `dotnet run --project slforge/nextgen/SLForge.NextGen.Tests/SLForge.NextGen.Tests.csproj -c Release`
   → exit 0, all 72 tests pass; attach output.
3. Run Q-04: `cargo test -p slforge-nextgen-contracts` and
   `cargo test -p slforge-nextgen-runtime` → all tests pass; attach output.
4. Agent 6 and the lead re-check the final diff, then Agent 6 flips this file to
   ACCEPTED with links to the execution output. Until then the NextGen slice is
   **NOT ACCEPTED**.

## Explicit exclusions

- No game/server integration, no FFI/ABI, no full C#/Rust API parity (D-011).
- Only `BeforeDamage` and `AfterDamage` are executable; 680 identities are
  catalog-only and must not be described as implemented behavior.
- AC-STATE-*, AC-LIFE-* and other non-damage ACs are not execution-verified.
- Static validators do not prove the C# or Rust code compiles or that the tests pass.

## Reviewer attestation

All statements above were verified by static inspection only. This reviewer did not
run `dotnet`, `cargo`, any test, game, or server; did not use the network; did not
push or commit; did not switch worktrees; and wrote only under
`docs/nextgen/reviews/**` and `docs/nextgen/ACCEPTANCE.md`.
