# SLForge NextGen — Acceptance Record (Agent 6)

Status: **ACCEPTED — bounded Stage 3 scope; Q-01..Q-05 executed on 2026-12-23.**

Reviewer: `review-integration` (Agent 6), independent of the implementation agents.
Companion evidence: `docs/nextgen/reviews/INDEPENDENT-REVIEW.md` (Stage 1 §1–§6,
Stage 2 addendum §7, Stage 3 addendum §8),
`docs/nextgen/reviews/baseline.sha256.txt` (Stage 1),
`docs/nextgen/reviews/stage2-baseline.sha256` (Stage 2 ABI/dependency baseline) and
`docs/nextgen/reviews/stage3-baseline.sha256` plus
`docs/nextgen/reviews/stage3-contract-identity-baseline.json` (Stage 3).
Execution procedure: `docs/nextgen/BUILD-SEQUENCE.md` (Stage 3, authoritative for
the commands and stop conditions). Stage 1/2 counts and requirements are
historical; where a later row says so it is superseded.

> **Acceptance is bounded to the Stage 3 slice and carries the limits recorded
> below.** Q-02..Q-04 were built and tested on Windows and Linux; Q-05 ran on
> Windows only and is **witness-only** (test-harness reflection registration in the
> live owner, not a supported production plugin-registration path). Q-01..Q-05
> evidence is in the external acceptance archive
> `D:\SLRusted-Coordination\SLForge-Acceptance-2026-12-23\stage3-windows\`.
> No production activation, public release, Linux native Q-05, multi-plugin native
> ON, full-workspace suite, game-client launch or Benchmark result is claimed.

## Decision

| Gate | Result |
|---|---|
| Static contract identity (Q-01) | **PASS** — 336 checks, 0 failures, 0 warnings; strict identity self-test PASS 16/16; generator `--check` clean; additive SDK `AfterDamage=78` check passes with 1..77 preserved |
| Static code validation (`validate.ps1`) | **PASS** — 29 passed, 0 warnings, 0 failed; inventory 141 `[Test]` in 22 test-bearing files (26 `.cs` files in the tests project), 2 Rust runtime test files |
| C# build (Q-02) | **PASS — RUNTIME VERIFIED (Windows + Linux)** — solution and Host.Game build with 0 warnings and 0 errors. Windows Q-02 also covers the tests closure. |
| C# tests (Q-03) | **PASS — RUNTIME VERIFIED (Windows + Linux)** — 141/141 tests; accounting discovered=141 executed=141 skipped=0; discovery and PASS label sets match exactly. |
| Rust build/tests (Q-04) | **PASS — RUNTIME VERIFIED (Windows + Linux)** — 15 runtime tests (12 `damage_slice` + 3 `differential`, 0 ignored); focused native `sl-plugin-api` 1/1 and `custom_items` 1/1 on both OSes; Windows strict run records its data root and strict flag. |
| Native host bridge witness (Q-05) | **PASS — WITNESS-ONLY (Windows)** — native health 100→95, before 10→8, legacy 8→5, one correlated post; 688-byte ON offer; Linux NOT RUN. |
| Independent review | **COMPLETE — Q-06 PASS for bounded scope** — final tree reviewed by Agent 6; findings in `reviews/INDEPENDENT-REVIEW.md` (this record holds the execution result). |
| Open HIGH/CRITICAL findings | **NONE** — remaining items are documentation/provenance closures and explicitly out-of-scope features. |
| **Overall acceptance** | **ACCEPTED — bounded Stage 3 scope (Q-01..Q-05); Q-05 witness-only.** Not accepted for production/public activation, Linux native Q-05, multi-plugin ON or Benchmark. |

## Execution record — 2026-12-23

Evidence directory: `D:\SLRusted-Coordination\SLForge-Acceptance-2026-12-23\stage3-windows\`.
Environment: Windows 11 Pro build 26300, .NET SDK 10.0.405, cargo/rustc 1.99.1;
Ubuntu 26.04.1 LTS (WSL2), .NET SDK 8.0.428, cargo/rustc 1.99.1
(`environment-windows.log`, `environment-linux.log`). No game client was launched.
The server stayed loopback-only and Central was disabled; no push, merge, tag or
public release was performed.

- **Q-01 (refreshed 22:32 MSK, final tree)** — `q01-contracts-final.log`,
  `q01-identity-final.log`, `q01-generator-final.log`, `q01-validate-final.log`:
  contracts 336 checks / 0 failures / 0 warnings; identity self-test 16/16;
  generator up-to-date; `validate.ps1` 29 passed, 0 warnings, 0 failed. The
  stale pre-Q-05 logs were replaced after the final tests and witness landed. A
  docs-only recheck after the status reports were synchronized (`q01-*-postdocs.log`)
  again produced 336/0/0, 16/16, generator clean, and 29 passed / 0 warnings /
  0 failed.
- **Q-02** — `q02-solution-build.log`, `q02-host-build.log`,
  `q02-linux-solution-build.log`, `q02-linux-host-build.log`: solution and
  Host.Game builds 0 warnings / 0 errors on both OSes.
- **Q-03** — `q03-tests.log`, `q03-linux-tests.log`, `q03-discovery-list.log`:
  both runs report `ACCOUNTING: discovered=141 executed=141 passed=141 failed=0
  skipped=0 (accounting: OK)` and `TOTAL: 141 ... PASSED: 141 ... FAILED: 0`
  with exit 0. The 141 discovery labels equal the 141 PASS labels; there were no
  skip/fail markers.
- **Q-04** — `q04-runtime.log`, `q04-linux-runtime.log`,
  `q04-plugin-api.log`, `q04-linux-plugin-api.log`,
  `q04-custom-items-strict.log`, `q04-linux-custom-items.log`: runtime 12 + 3
  passed, 0 failed, 0 ignored on both OSes; contract crate compiles and runs 0
  tests (expected). Focused native checks pass on both OSes. The Windows strict
  run records `SLRUSTED_TEST_DATA=<ordinary-green data>` and
  `SLRUSTED_STRICT_FIXTURES=1` and ran a real fixture-backed case,
  `damage_patch::after_damage_is_emitted_once_for_accepted_commits_with_the_pre_id`.
  Linux used its recorded strict wrapper. `q04-lockprobe.log` is metadata, not a
  test receipt; `--locked` test runs carry the lock evidence.
- **Q-05 (Windows only, witness-only)** — `q05-verify.log`, `q05-run-1\summary.json`,
  `q05-run-1\q05\stdout.log`: verifier PASS with exit 0. `offer_bytes=688`;
  managed markers `ready`, `pre` (10→8), `legacy` (8→5), `post` (original 10,
  applied 5); native health 100→95; one commit, one correlated AfterDamage id.
  The fixture registers through the reflection seam exposed by the witness and is
  **not** a supported production plugin-registration path. Linux Q-05 is NOT RUN.
- **Q-06** — independent Agent 6 final audit returned PASS for the bounded
  Q-01..Q-05 scope; no code or test defect blocked acceptance. The independent
  reviewer re-ran Q-01 on the current tree and confirmed 336/0/0, 16/16,
  generator clean and `validate.ps1` 29/0/0/141. Follow-ups were documentation
  and provenance only and are closed by the refreshed Q-01 logs, the strict
  Windows custom-items run and the environment logs above.

## Requirement mapping — Stage 1 contract, pipeline, lifecycle (R1–R24)

Legend: **Static** = reviewer's static verdict. **Runtime** = execution verdict at
the 2026-12-23 gate run; ACCEPTED is bounded by the Decision and Execution record
above. Rows that still describe a non-runtime artifact say so explicitly.

| # | Requirement | Static | Runtime | Evidence / notes |
|---|---|---|---|---|
| R1 | One contract source drives C# and Rust | ACCEPTED | RUNTIME VERIFIED (Q-01/Q-03/Q-04) | `events.v3.json` single source; both generated artifacts reproduce from it; generator `--check` clean |
| R2 | 682 target identities preserved against the research catalog | ACCEPTED | RUNTIME VERIFIED (Q-01/Q-03/Q-04) | 682 events, 682 unique targetIds, identical set **and order** to vendored Phase 3 catalog; 78 kinds 1..78 |
| R3 | Existing SDK `EventKind` 1..77 and public methods preserved; aliases | ACCEPTED | RUNTIME VERIFIED (Q-01/Q-02/Q-03/Q-04) | SDK `EventKind.cs` preserves frozen 1..77 in order and adds exactly `AfterDamage = 78` (D-017 additive authorization); the old byte-identical-hash check was replaced by this structural rule (`validate_contracts.py:196-240`), not silently waived. Generated enum, routes, public methods and aliases preserved. The dry-fire catalog-only publicName/payload change was lead-approved (stage2-01; neutral naming D-016) |
| R4 | Pipeline order BeforeDamage → Validate → Commit → AfterDamage | ACCEPTED | RUNTIME VERIFIED (Q-03/Q-04) | Code phases at `DamagePipeline.cs:119,138,218,278-297,299-310,343-364`; Rust mirror |
| R5 | Deterministic handler order | ACCEPTED | RUNTIME VERIFIED (Q-03/Q-04) | priority desc / plugin ordinal / generation / sequence; `EventBus.cs:21-22,445`; tests both languages |
| R6 | Cancellation causes no state change and no post | ACCEPTED | RUNTIME VERIFIED (Q-03/Q-04) | sticky cancel + staged copies; C# and Rust tests |
| R7 | Immutable post / post reflects committed state | ACCEPTED | RUNTIME VERIFIED (Q-03/Q-04) | frozen outcome before dispatch (`DamagePipeline.cs:334`); Rust shared read-only view test |
| R8 | Exception isolation and rollback | ACCEPTED | RUNTIME VERIFIED (Q-03/Q-04) | pre-handler rollback + post-handler isolation tests in both languages; scheduler callback faults isolated |
| R9 | Stale object / revision preconditions | ACCEPTED | RUNTIME VERIFIED (Q-03/Q-04) | generation/revision compare-and-swap; typed Stale/Expired; `DamageRevisionTests` (9), Rust stale tests |
| R10 | Unload lifecycle for subscriptions and timers | ACCEPTED | RUNTIME VERIFIED (Q-03/Q-04) | `IEventRevocationBinding` auto-bind (`EventBus.cs:183-187`); generation lease on scheduled work; unload tests |
| R11 | Owner-thread enforcement | ACCEPTED | RUNTIME VERIFIED (Q-03) | pipeline/event guard + typed `OwnerThreadViolation`; `OwnerThreadTests` (4) |
| R12 | Generation-owned subscriptions and timers; round/session epoch | ACCEPTED | RUNTIME VERIFIED (Q-03/Q-04) | generation active + epoch + token checks; monotonic session+round; scheduler tests incl. Stage 2 edge cases |
| R13 | Typed results; no stubs/TODO/NotImplementedException on critical path | ACCEPTED | RUNTIME VERIFIED (Q-03/Q-04) | `OperationOutcome`/`OperationResult` typed; scan found only intentional typed `NotSupportedException` for unimplemented catalog kinds (`EventBus.cs:141`) |
| R14 | C#/Rust API parity | **PARTIAL** | RUNTIME VERIFIED within PARTIAL parity (Q-03/Q-04; see notes) | identities and damage-pipeline semantics mirrored, and both sides have tests. Full parity explicitly out of scope per D-011: no FFI/ABI, commands are C#-only, revision-overflow and cancelled-outcome representations differ. Do **not** claim full API parity. |
| R15 | Tests: real assertions, positive/negative/regression, no fake PASS/skips | ACCEPTED (static inventory) | RUNTIME VERIFIED (Q-03/Q-04) | **Stage 3 inventory: 141 C# `[Test]` methods in 22 test-bearing files (26 `.cs` files total), 15 Rust tests, 26 fixtures**; all 16 required scenario markers present; no constant assertions/skip/sleep found by `validate.ps1`; **none executed** |
| R16 | Tests executed from exact commands; output recorded | ACCEPTED | RUNTIME VERIFIED (Q-01..Q-05) | Commands in `BUILD-SEQUENCE.md`; execution evidence in the Execution record above and the external archive. |
| R17 | Trusted in-process CoreCLR limitations documented | ACCEPTED | N/A | D-008 + type docs; D-011 FFI deferred; TESTING.md known gaps |
| R18 | No changes to existing Rust Core/Greenfield/CoreCLR mechanisms; worktree isolation | ACCEPTED | N/A | Stage 1 protected hashes unchanged; Stage 2 ABI/wire git-identical to `f826636f`; Stage 3 adds only the lead-authorized additive ABI/wire surface and the host ingress/bridge changes (D-017); Stage 3 baseline code/contract files otherwise unchanged; reviewer made no commits/push |
| R19 | Research acceptance criteria mapped | ACCEPTED (static) | PARTIAL — mapped ACs covered by Q-03/Q-04/Q-05; non-damage ACs not runtime-verified | AC-PRE-01..07, AC-POST-01..05, AC-STATE/LIFE (catalog scope), AC-REVIEW-01/02 in INDEPENDENT-REVIEW.md §3. AC-PRE-03 is enforced by compile-time immutability rather than runtime allowlist rejection (interpretation recorded) |
| R20 | Deliverable: independent review | ACCEPTED | N/A | `docs/nextgen/reviews/INDEPENDENT-REVIEW.md` |
| R21 | Deliverable: acceptance record | ACCEPTED (static) | N/A | this file |
| R22 | Deliverable: testing guide | ACCEPTED | N/A | `docs/nextgen/TESTING.md` updated for Stage 2; README links resolve |
| R23 | Command fault wording correctness (review finding LOW-01) | **RESOLVED** | N/A | `CommandProcessor.cs:292` now states the outcome is unknown and side effects may have occurred, and the command is not retried under the same id; class docs and `ErrorCode.HandlerFault` aligned |
| R24 | Regression test for throwing `TokenValidator` | **RESOLVED** | RUNTIME VERIFIED (Q-03) | code fix verified; tests landed at `DeferredSchedulerTests.cs:196` and `:224`. Still unexecuted |

## Requirement mapping — Stage 2 host bridge, scheduler, differential, tooling

| # | Requirement | Static | Runtime | Evidence / notes |
|---|---|---|---|---|
| R25 | Opt-in NextGen before-damage bridge: default OFF, exact flag value, legacy path unchanged when OFF | ACCEPTED (static) | RUNTIME VERIFIED (Q-03 managed; Q-05 witness-only native ON) | `SLFORGE_NEXTGEN_BEFORE_DAMAGE` captured once per `GameHost` (`GameHost.cs:28`), only `"1"` enables (`:110-113`); ON branch `PlayerNotifications.cs:35-65`; OFF branch identical legacy loop. Tests `HostBridge_Off_*`, `HostBridge_On_*`. Executed in Q-03; Q-05 witness-only run observed the ON path natively. |
| R26 | Single managed pre-dispatch when ON: NextGen XOR legacy, never both | **SUPERSEDED (Stage 3, see R38)** | RUNTIME VERIFIED (Q-03 managed; Q-05 witness-only) | Historical Stage 2 claim only. D-017 changed ON to run NextGen and then the authentic legacy-compat row exactly once; it is no longer XOR. |
| R27 | Proposal-only bridge: no HP read/write, no commit, no fabricated AfterDamage | ACCEPTED (static) | RUNTIME VERIFIED (Q-03 managed; Q-05 witness-only) | `ProposalOnlyBeforeDamageBridge` takes no world; host has no `IDamageWorld`/`DamagePipeline`/`FakeDamageWorld` reference; bridge emits only BeforeDamage through a private bus. Static only. |
| R28 | Bridge failure maps to native `HostError`; native keeps proposal and applies once | **SUPERSEDED (Stage 3, see R38)** | RUNTIME VERIFIED (Q-03 bridge faults; Q-05 witness-only) | Historical Stage 2 claim only. In Stage 3 a bridge fault is isolated, the seed amount is kept, and the legacy-compat row still runs once; it is not converted into a native HostError or a skipped legacy pass. |
| R29 | Host identity mapping uses durable fields, incarnation-sensitive, absent attacker = `EntityId.None` | ACCEPTED (static) | RUNTIME VERIFIED (Q-03) | `HostCombatantIdentity.FromHost` FNV-1a over durable playerId/incarnation/netId; connection fallback only when all durable fields 0; `HostBridge_IdentityMapping_*` test passed in Q-03. |
| R30 | Scheduler closed-handle reentrancy fix (DEFECT-1) and nested-run no-op | ACCEPTED (static) | RUNTIME VERIFIED (Q-03) | `DeferredScheduler.cs:271-325` now classifies closed-queued entries by close reason and never executes them; `_running` guard. Six scheduler edge tests executed in Q-03. |
| R31 | C#↔Rust differential parity over language-neutral fixtures | **SUPERSEDED (Stage 3, see R46)** | RUNTIME VERIFIED (Q-03/Q-04) | Historical 19-fixture count. Stage 3 has 26 fixtures (seven post-commit cases) consumed by one C# test and Rust 3 tests; both runners must pass the same 26. Static only. |
| R32 | New `SLForge.Testing` project, dependency graph and solution membership | ACCEPTED (static) | RUNTIME VERIFIED (Q-02) | `SLForge.Testing` in `SLForge.NextGen.sln` (GUID `{A1B2C3D4-0004-4A04-9004-000000000004}`); Tests references Testing/Runtime/Contracts/Host.Game; graph acyclic; Build-order consequence: Tests builds Host.Game → Loader/Packages/SDK. |
| R33 | No ABI/wire change in Stage 2 | ACCEPTED (static) | RUNTIME VERIFIED (Q-02/Q-04) | ABI/wire files SHA-identical to `f826636f`; baseline correction recorded in `stage2-baseline.sha256`. Compiled in Q-02; full ABI/wire parity remains a Stage 2 outcome. |
| R34 | Documentation: state ownership, testing guide, build sequence, differential README | **SUPERSEDED (Stage 3, see R47)** | N/A | Historical Stage 2 documentation state; Stage 3 docs reconciliation tracked in R47. |
| R35 | Guard against static `[Test]` methods/classes in `validate.ps1` | **CLOSED (Stage 3, see R45)** | N/A | Stage 3 D-019 added `test-discovery-guard.ps1`, its self-test and runner accounting; no longer just a follow-up. |
| R36 | Native ON end-to-end evidence (single apply with a real NextGen handler) | **WITNESS-ONLY** | WITNESS-ONLY — Q-05 Windows; production registration NOT AVAILABLE | Q-05 observed one native health application (100→95) with a real NextGen pre handler and authentic legacy subscriber. Registration used a test-only reflection seam; this is not production plugin registration (R48). |

## Requirement mapping — Stage 3 native AfterDamage, activation, scheduler, identity, tooling

Legend as above: **Static** is the reviewer's static verdict; **Runtime** is
execution evidence and remains PENDING for every Stage 3 row. Rows that say
"SUPERSEDED" above are retained only for history.

| # | Requirement | Static | Runtime | Evidence / notes |
|---|---|---|---|---|
| R37 | D-016 neutral dry-fire naming without changing 682 identities, event kinds or routes | ACCEPTED (static) | STATIC VERIFIED (Q-01); no runtime-only claim | Validator 336 checks covers 682 identities/unique targets and 78 kinds; canonical public event name and routes unchanged; generator `--check` clean. No execution. |
| R38 | D-017 safe activation: ON runs NextGen then the authentic legacy loop exactly once; zero-handler ON reaches legacy; failed registration is fail-closed and the dual registration is logged, not silent | ACCEPTED (static) | RUNTIME VERIFIED (Q-03 managed; Q-05 witness-only native ON) | `GameHost` activation and production `legacy-compat` registration; `PlayerNotifications` ON branch runs the bridge and then the legacy loop once with sticky cancellation; bridge faults preserve seed and still reach legacy; `RegistrationLog` records both rows; zero-handler ON test. Host E2E and HostBridge tests passed in Q-03; Q-05 witness-only native ON confirmed the pre→legacy→post sequence once. |
| R39 | D-017 default OFF; routes and NextGen offers closed unless ON; only exact flag value activates; post needs BOTH private routes and AFTER flag | ACCEPTED (static) | RUNTIME VERIFIED (Q-03) | `SLFORGE_NEXTGEN_BEFORE_DAMAGE` default OFF, only `"1"` enables; `GetGameEvents` clears the generated `AfterDamage` default and offers v2/post only when NextGen ON, the corresponding route is on and the dispatcher exists; OFF exposes the old v1 table. Native startup fails closed if AFTER is requested without the 688-byte table and both callbacks. Host E2E route-off tests passed in Q-03. |
| R40 | D-017 additive ABI/wire only: Events 672→688, v2 pre ingress, appended post callback and structs; no existing field/callback reorder or semantic change; version convention respected | ACCEPTED (static) | RUNTIME VERIFIED (Q-02/Q-04; Q-05 witness-only) | `Events` 688 bytes, `before_damage_with_id`@672, `after_damage`@680; `BeforeDamageInputV2` 72 bytes, `AfterDamagePostV1` 96 bytes; all appended; `wire.rs` `MAJOR` stays 1 because negotiation is size-based; shorter tables never receive the new callbacks; baseline diff confines changes to additive surface plus D-017 host logic. Old field/callback order and semantics statically preserved. |
| R41 | D-017 native post: unique non-zero ID per admission; AfterDamage only once after real committed Damage/Death and after side effects; authoritative applied/revision/killed; no post on cancel/validation failure; no rollback/duplicate; C# never synthesizes | ACCEPTED (native static) | RUNTIME VERIFIED (Q-05 witness-only, Windows); Linux NOT RUN | `session.rs:10122-10123` ID; emission gated on `accepted` at `:10393-10418` after commit; `DamageAndKill` accepts kill and revision only after real commit (`:10371-10386`); field population at `:10397-10413`; host ingress validates and forwards the exact native ID (`AfterDamageNotifications.cs`), no code path in the proposal bridge emits the post event. Q-05 witness observed one committed health application and one correlated post; production registration and Linux Q-05 remain out of scope. |
| R42 | Host post ingress read-only, validates IDs/fields, dedups exactly once (4096), isolates handler faults, never retries/rolls back; post route only when configured | ACCEPTED (static) | RUNTIME VERIFIED (Q-03; Q-05 native ingress) | `AfterDamageIngress.cs` validation; `AfterDamageNotifications.cs` no synthesis; `NextGenAfterDamageDispatcher.cs` 4096-ID history, typed failure; bounds/catch in native probe. `AfterDamageIngressTests` (5) + `HostAfterDamageE2ETests` (7) passed in Q-03; Q-05 exercised the native post ingress. C# cannot commit; native commit is final. |
| R43 | D-018 bounded scheduler: default 1024/tick shared budget, no loss, nested/second `RunDue` Empty, non-positive rejected, `RunNextDue` shares budget | ACCEPTED (static) | RUNTIME VERIFIED (Q-03) | `SchedulerBudgetTests` (8) + `SchedulerLoadTests` (4); no contention/loss test execution yet. |
| R44 | D-021 identity reuse and generation scoping: durable fields preferred, explicit fallback limit, global unscoped work not revoked | ACCEPTED (static) | RUNTIME VERIFIED (Q-03) | `LifecycleIdentityReuseTests` (7) + `LifecycleGlobalTaskTests` (4) passed in Q-03. ADR recorded (D-021). |
| R45 | D-019/D-020 integrity: static discovery guard + self-test; runner accounting fails on skip/mismatch; legacy witness scrubs NextGen/post flags | ACCEPTED (static) | RUNTIME VERIFIED (Q-03) | `test-discovery-guard.ps1` self-test 11 bad/1 good PASS; `Program.cs` accounting invariant; `RunnerAccountingTests` (5); witness scrub at `verify_before_damage_optin_586.py`; `validate.ps1` 29/0/0 includes both guards; accounting and guard behavior executed in Q-01/Q-03. |
| R46 | Stage 3 inventory and shared parity fixtures | ACCEPTED (static counts) | RUNTIME VERIFIED (Q-03/Q-04) | **141 C# `[Test]` in 22 test-bearing files (26 `.cs` files total), 15 Rust tests (12+3), 26 fixtures**; one C# and three Rust differential tests consume the same 26; Stage 2 baseline was 100/19. Counts measured and all listed tests executed in Q-03/Q-04. |
| R47 | Documentation reflects Stage 3 (testing guide, state ownership, progress, project state, build queue, build sequence, decisions) | ACCEPTED | N/A | Verified after the lead refresh: `TESTING.md` (141/22 inventory; host E2E; post path), `STATE-OWNERSHIP.md`, `PROGRESS.md` (Stage 3 status, 141/22/26, 15 Rust + prepared native checks, findings), `PROJECT-STATE.md`, and `BUILD-QUEUE.md` (Stage 3 counts; Q-05 = native witness; execution results and evidence limits). This acceptance record and `BUILD-SEQUENCE.md` were updated with the Q-01..Q-06 execution results. Evidence and labels are bounded as stated in the Decision table. |
| R48 | D-017 native ON end-to-end witness (one native health application with real NextGen + legacy subscribers) | **WITNESS-ONLY** | WITNESS-ONLY — Q-05 Windows; production registration unavailable; Linux NOT RUN | Q-05 passed: 100→95 health, one pre application (10→8), authentic legacy loop (8→5), one correlated post id. The fixture registered through a reflection seam; no supported production plugin-facing NextGen registration exists, and Linux Q-05 was not run. The legacy witness remains scrubbed and is not ON evidence. |
| R49 | Reviewer independence and record integrity | ACCEPTED (static) | N/A | Reviewer ran no build, test, game, server or network; no push/merge/commit; no Sem-tree edits; writes limited to `docs/nextgen/reviews/**`, this file, `BUILD-SEQUENCE.md` and the approved witness scrub. Q-01 was executed statically and all counts above re-measured. |

## Stage 3 findings summary

| ID | Severity | Status |
|---|---|---|
| stage3-01 | MEDIUM | **CLOSED** — `AfterDamage` was still advertised from the generated provider default when NextGen was OFF, and v2/pre offers were not route-gated; fixed in `GetGameEvents.cs:74-91` (clear default, gate all offers) and verified statically. Host E2E tests now include route-off/ON cases. |
| stage3-02 | LOW | **CLOSED** — damage revision and `killed` could be bumped before a refused death `kill()`; now computed only after accepted commit (`session.rs:10371-10386`). The post event carries the committed revision/killed. |
| stage3-03 | LOW (gate) | **CLOSED** — Q-01 rejected the lead-authorized additive `AfterDamage=78` because it compared the whole SDK `EventKind.cs` to a frozen hash; validator now separately requires 1..77 in order and exactly 78 appended, with provenance updated. Q-01 is 336/0/0. |
| stage3-04 | LOW (coverage) | **CLOSED** — host route gating and the real unmanaged v2/post ingress had no host-level test; `HostAfterDamageE2ETests.cs` (7 tests) added and audited. Does not create native evidence. |
| stage3-05 | LOW (docs) | **CLOSED** — lead refreshed `PROGRESS.md`, `PROJECT-STATE.md` and `BUILD-QUEUE.md` for Stage 3 (141/22/26; 15 Rust + 2 prepared native checks; Q-05 native-witness convention; Q-02..Q-04 pending; Q-05 NOT RUN/NOT AVAILABLE); `TESTING.md` and `STATE-OWNERSHIP.md` were already reconciled. Re-read and verified; no stale Stage 2 counts or "no native post hook" wording remains. `BUILD-SEQUENCE.md` now lists the two focused native checks with the vacuous-pass caveat. |
| stage3-06 | INFO | **ACCEPTED AS DESIGN** — generated `EventProvider` keeps a default `AfterDamage` pointer; the host must explicitly clear it before gating. That is now done; future host wiring must not rely on the default. |

No open HIGH or CRITICAL finding. No open Stage 3 code or documentation finding at
sign-off; all Stage 3 findings are closed. Detail and file:line evidence are in
`INDEPENDENT-REVIEW.md` §8; the Stage 2 findings below are historical.

## Historical — Stage 2 findings summary

| ID | Severity | Status |
|---|---|---|
| stage2-01 | HIGH | CLOSED — lead-approved catalog-only dry-fire publicName rename; gates green 334/0/0, identity 13/13 |
| stage2-02 | MEDIUM | CLOSED — `SLForge.Testing` added to solution (verified) |
| stage2-03 | HIGH | CLOSED — 10 bridge tests moved from static to instance classes; now discoverable (100 instance tests) |
| stage2-04 | HIGH | CLOSED — `HostCombatantIdentity` ulong→long casts fixed; compile proof pending Q-02 |
| stage2-05 | LOW (operational) | **CLOSED (Stage 3)** — `SLFORGE_NEXTGEN_BEFORE_DAMAGE` added to the witness child-env scrub at `verify_before_damage_optin_586.py:76` |
| stage2-06 | LOW (docs) | **CLOSED (Stage 3)** — `BUILD-QUEUE.md` refreshed by the lead for Stage 3; uses the Q-05 native-witness convention, 141/22/26 inventory, 15 Rust tests + 2 focused native checks, Q-02..Q-04 pending, Q-05 NOT RUN/NOT AVAILABLE |
| stage2-07 | LOW (tooling) | **CLOSED (Stage 3)** — D-019 added the static `[Test]` discovery guard, its self-test and runner accounting; see R45 |

No open HIGH or CRITICAL finding. See `INDEPENDENT-REVIEW.md` §7.4.

## Closure of the pre-acceptance checklist

1. **Q-01 final tree** — re-run after the Q-05 source/test/witness files landed;
   contracts 336/0/0; identity 16/16; generator clean; `validate.ps1` 29/0/0;
   inventory 141 C# tests in 22 test-bearing of 26 `.cs` files, 15 Rust tests,
   26 fixtures. Fresh logs are named `q01-*-final.log`.
2. **Q-02** — solution and Host.Game built with 0 errors/0 warnings on Windows and
   Linux. The restore/assets issue caused by the Linux restore was resolved before
   the final Windows build.
3. **Q-03** — 141/141 C# tests passed on both OSes; the accounting invariant and
   discovery/PASS label equality were checked. No test was skipped or failed.
4. **Q-04** — 15 runtime tests (12 + 3) and both focused native checks passed on
   both OSes. The Windows `custom_items` case was rerun under the strict fixture
   environment with the data root recorded. The contract crate runs 0 tests as
   expected.
5. **Q-05** — the lead commissioned and executed a Windows-only native ON witness;
   it PASSED at witness-only scope. It is not a production plugin-registration
   path, and Linux Q-05 is NOT RUN.
6. **Q-06** — Agent 6 independently audited the frozen diff, logs and
   provenance, re-ran the static Q-01 gates, and returned PASS for the bounded
   Q-01..Q-05 scope with no blocking code or test defect. The remaining actions
   were documentation/provenance updates and are closed here.

## Remaining exclusions and limits

- No game/server integration, no new FFI/ABI beyond the additive D-017 wire
  surface, and no full C#/Rust API parity (D-011).
- Only `BeforeDamage` and `AfterDamage` are executable; 680 identities are
  catalog-only and must not be described as implemented behavior.
- Q-05 is a **witness-only** native ON observation on Windows. The fixture
  registers a NextGen handler through a test-only reflection seam; there is still
  no supported production plugin-facing NextGen registration path. Q-05 does not
  observe a `.sfpkg` load, plugin instantiation or game-client behavior.
- Linux Q-05 is NOT RUN; no Linux DX gate is claimed. The multi-plugin native ON
  case, full workspace suite and Benchmark Suite are NOT RUN.
- The C# host E2E tests use the real unmanaged ingress functions but simulate the
  commit boundary by calling the post callback. They prove the managed boundary,
  not that native ECS health was applied once.
- The C#↔Rust differential double is a test witness, not native-game evidence.
- AC-STATE-*, AC-LIFE-* and other non-damage ACs are not execution-verified.
  Static validators do not prove compilation or test execution.
- The flag must remain OFF in production/public release. Acceptance does not
  authorize push, merge, tag, release or a live game client launch.

## Reviewer attestation

Agent 6 (independent reviewer) audited the final diff and execution logs, re-ran
the Python/PowerShell **Q-01 static gates** on the current tree, and checked the
Q-02..Q-05 evidence provenance. Agent 6 did not run the heavy `dotnet`/`cargo`
builds or tests, did not launch the game or server, did not use the network for
those gates, and made no repository or evidence edits in the final audit. The
heavy gates were executed by the lead and implementation agents under the
lead's single-heavy-slot rule. Q-01 runs created no tracked changes. At the final
snapshot HEAD was `27a03f93` on `feature/slforge-nextgen`; the Stage 3 fixes and
witness work remained in the working tree and uncommitted. They were later
saved as local commit `6a608dae` on the same branch; the audit snapshot itself is
unchanged. No claim is made for any gate, OS or feature outside the bounded
scope above.
