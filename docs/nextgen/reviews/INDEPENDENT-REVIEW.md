# SLForge NextGen — Independent Review (Agent 6)

Status: **Stage 1 FINAL + Stage 2 ADDENDUM — static review only; runtime
correctness NOT ACCEPTED / NOT VERIFIED.** (§7 is the Stage 2 addendum; Stage 1
counts and findings in §1–§6 remain historical.)
Reviewer: `review-integration` (Agent 6), independent of all implementation agents.
Scope of this file: falsification of every NextGen claim by static inspection only.
No `dotnet`, `cargo`, game/server, network, build or test execution was performed by
this reviewer at any point.

> Standing rule: this review is **not an acceptance**. Static review can reject, but
> it can never accept runtime correctness. Every requirement whose evidence would
> require executing code remains **PENDING** until the queued build + test execution
> (BUILD-QUEUE Q-02..Q-04) succeeds and its output is attached.

## 1. Baseline snapshot (before any NextGen code)

Worktree: `D:\SLRusted-Coordination\SLForge-NextGen`, branch
`feature/slforge-nextgen`, HEAD `21c7007893e9b33ed832d0405c1264f962757b06` (unchanged
throughout the review; no agent commit and no push observed). Baseline working tree
was clean and no `slforge/nextgen`, `crates/slforge-nextgen-*`,
`tools/slforge-nextgen`, or `docs/nextgen` existed. The independent baseline hashes
are in `docs/nextgen/reviews/baseline.sha256.txt`.

Existing mechanisms that NextGen must not change:

| Mechanism | Baseline location |
|---|---|
| Public `EventKind` 1..77 | `slforge/SLForge.SDK/Events/EventKind.cs` (BeforeDamage=5, CustomEffectTicked=77) |
| Rust `EventKind` mirror | `crates/sl-plugin-api/src/lib.rs` |
| Existing damage decision | `slforge/greenfield/SLForge.Host.Game/Events/Player/PlayerNotifications.cs` |
| Staged rollback + validation | `slforge/SLForge.SDK/Events/Internal/EventChannel.cs` |
| `BeforeDamageEvent` contract | `slforge/SLForge.SDK/Events/Player/PlayerEvents.cs` |
| Native FFI ingress | `slforge/greenfield/SLForge.Host.Game/Events/Player/BeforeDamageIngress.cs` |
| Route advertisement | `slforge/greenfield/SLForge.Host.Game/Hosting/GetGameEvents.cs`, `GameRouteOptions.cs` |
| Existing subscription registry | `slforge/SLForge.SDK/Events/Internal/PluginEventSubscriptions.cs` |

The research catalog (682 rows) is vendored in the worktree at
`slforge/nextgen/contracts/source/target-catalog.json` for direct comparison, and the
acceptance criteria were read from the Phase 3 research file
`_Output/Phase-3/03-Target-Catalog/acceptance-criteria.md`.

## 2. Falsification criteria (drafted before implementation review)

### C1. Single source of truth
One catalog drives C# and Rust; generated files are reproducible; **682** identities;
existing `EventKind` 1..77 unchanged; `AfterDamage=78`; append-only; aliases resolve
without duplicate discriminants; C# and Rust agree on all identities.

### C2. Damage pipeline
Phase order `BeforeDamage -> Validate -> Commit -> AfterDamage`; deterministic
handler order; sticky cancel with rollback and no commit/post; immutable post;
handler exception isolation; stale entity/revision preconditions; unload lifecycle;
owner-thread enforcement; generation-owned subscriptions/timers; round epoch.

### C3. Typed results and API parity
Typed results and error codes; no stubs/TODO/NotImplementedException on the critical
path; C#/Rust represent the same operations and semantics; unsupported behavior
explicit.

### C4. Tests
Real assertions; positive/negative/regression/unload/exception/immutability/ordering/
revision cases; no fake PASS, constant assertions, skips or swallowed exceptions.
Tests are **prepared but UNRUN**; any pass claim without execution output is rejected.

### C5. Documented limitations
Trusted in-process CoreCLR limitations documented honestly; build-queue commands and
unrun status stated.

### C6. Non-regression / isolation
No changes to existing Rust Core, Greenfield or CoreCLR mechanisms; work limited to
new NextGen paths and allowed docs/tools; worktree isolation only; no commits/push.

## 3. Evidence log (all independently re-observed by Agent 6)

| Check | Evidence | Result |
|---|---|---|
| Contract identity count | `events.v3.json` → 682 events, 682 unique targetIds; same set **and order** as `source/target-catalog.json` 682 events | PASS (static) |
| EventKind allocation | 78 distinct kinds 1..78; `SLF3.PLAYER.DAMAGE.POST` → 78, `implemented=true`; `SLF3.PLAYER.DAMAGE.PRE` → 5, implemented | PASS (static) |
| Existing enum preservation | `EventKind.cs` unchanged (baseline hash) and generated enum carries 1..77 unchanged + `AfterDamage = 78` (`GeneratedEventContracts.g.cs:101`) | PASS (static) |
| Routes/methods/aliases | 83 routes, 84 public methods, 806 aliases; 6 legacy kind=null preserved | PASS (static) |
| Generator freshness | `python tools/slforge-nextgen/generate_contracts.py --check` → "Generated contract files are up-to-date." | PASS (static) |
| Contract validator | `python tools/slforge-nextgen/validate_contracts.py` → 327 checks, 0 failures, 1 documented WARN (D-012 case-insensitive name collision) | PASS (static) |
| Static code checks | `validate.ps1` → 27 PASS, 0 warning, 0 failed; 72 `[Test]` methods across 13 files; 16 required scenario markers; no constant assertions/skip/sleep | PASS (static) |
| Test inventory | C#: 72 tests / 13 files; Rust: 12 tests / 1 file (`crates/slforge-nextgen-runtime/tests/damage_slice.rs`) | PASS (static) |
| Protected baseline | 9/9 files in `baseline.sha256.txt` re-hashed identical, including `EventKind.cs`, `sl-plugin-api/src/lib.rs`, `PlayerNotifications.cs`, `PlayerEvents.cs`, `EventChannel.cs`, `BeforeDamageIngress.cs`, `GetGameEvents.cs`, `GameRouteOptions.cs`, `PluginEventSubscriptions.cs` | PASS (static) |
| Scope/isolation | `git status`: only untracked `crates/slforge-nextgen-*`, `slforge/nextgen/`, `tools/slforge-nextgen/`, `docs/nextgen/`, `docs/NEXTGEN-CONTRACTS.md`; HEAD unchanged; no commits by this reviewer | PASS (static) |
| Critical-path stubs | Search for `NotImplementedException`/`todo!`/`unimplemented!`/`TODO`/`FIXME`: only the intentional typed `NotSupportedException` for unimplemented event kinds (`EventBus.cs:141`) | PASS (static) |

### C1 detail
- One source (`slforge/nextgen/contracts/events.v3.json`, 682 events) with vendored
  provenance inputs (`source/target-catalog.json`, `source/EventKind.cs`).
- Generated C# (`Generated/GeneratedEventContracts.g.cs`) and Rust
  (`crates/slforge-nextgen-contracts/src/generated.rs`) both regenerate cleanly and
  the validator's cross-language parity section reports no failures.
- Only `BeforeDamage` and `AfterDamage` are executable; 680 identities are
  catalog-only. This is a declared scope, not a stub: dispatch of unimplemented kinds
  throws the typed `NotSupportedException` (`EventBus.cs:141`).
- D-012 collision (`SLF3.INVENTORY.DRY_FIRE_WEAPON.PRE` vs
  `SLF3.INVENTORY.DRYFIR_WEAPON.PRE`) is preserved exactly and reported as the single
  validator warning; no generated stable type is exposed for either. Treated as correct
  per AC-REVIEW-02, not a defect.
- Acceptance criteria mapping: AC-REVIEW-01/02 satisfied by the documented conflict
  and catalog-only status.

### C2 detail
- Phase order is code-evident in `Events/DamagePipeline.cs`:
  owner-thread admission at `:119`; admission read/pre-check at `:138`; BeforeDamage
  dispatch at `:218`; fresh-read Validate at `:278-297`; single Commit at `:299-310`;
  AfterDamage dispatch at `:343-364`; typed result at `:363`.
- Deterministic order: `EventBus.cs` sorts with priority descending, plugin id
  ordinal, generation, sequence (`CompareEntries`, sort at `:445`; contract stated at
  `:21-22`). Covered by C# dispatch tests and Rust
  `pre_handlers_run_once_in_deterministic_total_order`.
- Cancellation/rollback: per-handler staged copies; sticky cancel tested in
  `DamagePipelineTests` and Rust `pre_cancel_is_sticky_and_prevents_commit_and_post`;
  panicking pre-handler rollback in Rust
  `panicking_pre_handler_rolls_back_and_later_handlers_see_baseline`.
- Immutable post: `DamageOutcome`/args frozen before dispatch (`DamagePipeline.cs:334`),
  Rust `post_payload_is_shared_read_only_view`.
- Exception isolation + rollback: Rust post panic `post_handler_panic_is_isolated_and_commit_stands`;
  C# equivalent tests present.
- Depth bound: `EventBus.MaxDispatchDepth = 32` (`:50`), enforced at `:278-296`
  (pre) and `:351-368` (post); typed `CallbackDepthExceeded`; post truncation surfaces
  as `PostDispatchTruncated`. Documented D-013.
- Revision/incarnation: validator compares expected revision and generation;
  commit CAS is the authority (`DamagePlan` step 4/5); typed Stale/Expired; covered by
  `DamageRevisionTests` (9) and Rust stale tests.
- Round epoch: admission epoch is now pinned when the caller omits
  `ExpectedRoundEpoch` (`DamagePipeline.cs:158`), validated against a fresh read
  (`:284-296`), and forwarded to commit (`:307`); Rust mirrors at `pipeline.rs:292`
  and `:162-167`. Regression tests: C#
  `RoundEpoch_AdvancedByPreHandler_WithNoCallerEpoch_IsRejectedAsStale_NoCommitNoPost`
  (`DamagePipelineTests.cs:525`) and Rust
  `round_advanced_by_pre_handler_rejects_without_commit_or_post`
  (`damage_slice.rs:542`).
- Lifecycle: `PluginGeneration` implements `IEventRevocationBinding` and the event bus
  auto-binds every subscription (`EventBus.cs:183-187`); generation unload revokes
  subscriptions and scheduler leases; `DeferredScheduler` registers a generation
  lease before publishing (`:612-616`); unload callback closes pending work without
  running it (C# `Unload_Generation_RevokesPendingSchedulerWork_CallbackNeverRuns`,
  `Unload_Generation_AutoRevokesBusSubscription_NoHandlerAfterUnload`).
- Scheduler: `RunDue` validates active generation, round epoch (unless explicitly
  global) and token before running; stale work is closed, never executed, and reported
  (`DeferredScheduler.cs:307-356`); repeating work re-arms from now, no catch-up burst
  (`:357-368`); nested calls are no-ops (`:264-272`); callback faults are isolated and
  reported (`:388-397`); a throwing host `TokenValidator` is caught and treated as a
  typed rejection with the handle closed and a fault reported (`:324-356`).
  Seven new scheduler tests cover ordering, single-shot, unload, round/global, cancel,
  repeating and fault isolation.
- Deadlock check (static): scheduler `_gate` → generation `_sync`/lease registry read,
  while unload's revoke callbacks and `CompleteUnload` run outside generation `_sync`
  (`PluginGeneration.cs:463-477`, `:510-545`) and `GenerationLeaseRegistry.RevokeAll`
  runs callbacks outside its lock (`GenerationLeaseRegistry.cs:116-156`). No lock-order
  cycle found.
- `RoundEpochSource` rejects going backwards (test
  `RoundEpoch_StaleEpochCanNeverBecomeCurrentAgain`) and session change invalidates
  old epochs even at the same round number.
- Owner-thread: `ThreadGuard`/pipeline owner check; off-thread calls return a typed
  `OwnerThreadViolation` without commit (owner-thread tests). This is a guard, not
  thread affinity enforcement for arbitrary plugin code (documented).
- AC-PRE-03 interpretation: the immutable request/args types make non-allowlist fields
  non-writable at compile time; the pipeline validates the whole final proposal
  atomically. There is no runtime "field not in allowlist" rejection path because no
  such mutable field is exposed. Recorded as an interpretation, not a defect.
- AC-PRE-04: BeforeDamage receives a detached working copy; handlers can retain a
  reference and read it after the callback, but cannot mutate world state through it.
  This is consistent with the trusted in-process model (D-008), not a sandbox.
- AC-POST-05: stale delivery rejected by generation (`IsActive`), round epoch
  (`entry.Epoch != _epochs.Current`), or token. Tested.
- AC-LIFE-02..04 and AC-STATE-* apply mainly to catalog-only identities in this
  increment; only the state carried by the damage commit/post snapshot is exercised.
  Those mappings remain out of executable scope for this increment.

### C3 detail
- Typed `OperationResult`/`OperationOutcome` with `OperationStatus` and `ErrorCode`;
  no hard-coded success on the critical path.
- No stubs/TODO on the critical path (scan above).
- Parity scope: both languages implement the damage pipeline with matching observable
  semantics and generated identities. Declared differences (D-011): full FFI/ABI is
  deferred/not implemented; the command/idempotency layer exists only in C#; the Rust
  crate is a native mirror, not wired to the game. C# `Revision.Next` throws at
  `long.MaxValue`, while Rust saturates `u64::MAX`; the cancelled outcome is represented
  as `OperationOutcome` detail in C# and as a distinct completion accessor in Rust.
  These are parity caveats, not defects, but "full C#/Rust API parity" must not be
  claimed.
- `ContractParityTests` check canonical tokens/names across generated artifacts and is
  a static scan, not a compile-time or behavioral cross-language proof. The Rust
  `contract_parity_canonical_damage_decisions` test is the stronger behavioral guard.

### C4 detail
- 72 C# tests in 13 files (`DamagePipelineTests` 16, `EventDispatchTests` 12,
  `LifecycleTests` 9, `DamageRevisionTests` 9, `DeferredSchedulerTests` 9,
  `CommandIdempotencyTests` 6, `ContractParityTests` 5, `OwnerThreadTests` 4,
  `DamageImmutabilityTests` 2) and 12 Rust tests.
- The validator and `validate.ps1` confirm presence of all 16 required scenario
  markers and the absence of constant assertions, skip markers, and sleep-based timing.
  These are **static inventory checks only**.
- No tests were run by anyone in this review; the BUILD-QUEUE entries remain PENDING.
  No "PASS" claim for runtime behavior is made here. The only PASSes above are static
  checks actually executed by this reviewer.

### C5 detail
- Trusted in-process CoreCLR limitation documented in D-008 and reflected in type
  docs: exception isolation is a reliability guarantee, not a security boundary;
  readonly snapshots are an API/consistency mechanism, not an adversarial sandbox.
- D-011 states FFI/ABI deferral; D-010 states no builds in this phase; BUILD-QUEUE
  lists exact commands and marks Q-02..Q-06 PENDING/NOT RUN.
- `docs/NEXTGEN-CONTRACTS.md` documents the catalog, decisions, provenance, and
  known gaps.

### C6 detail
- Existing protected files are hash-identical to baseline (9/9).
- `git status` shows only new untracked NextGen paths and docs; no tracked file was
  modified (`git status --porcelain` has no ` M` entries).
- HEAD is still `21c7007893e9b33ed832d0405c1264f962757b06` on `feature/slforge-nextgen`.
- No worktree switch, no build/test, no game/server, no network, no push/merge by this
  reviewer. Writes were limited to `docs/nextgen/reviews/**` and
  `docs/nextgen/ACCEPTANCE.md`.

## 4. Findings

### Open findings
None at finalization. All findings raised during the review were fixed by the owners
and re-verified statically by the reviewer.

### Closed during the review (verified fixed statically)
- **Fault message overstates certainty (was LOW-01):** `CommandProcessor.cs` now says
  the outcome is unknown and side effects may have occurred, and that the command is
  not retried under the same id (`:292`); class docs and `ErrorCode.HandlerFault` were
  aligned (`:38-40`). Re-read after the fix; closed.
- **Round epoch pinning (was Medium):** admission epoch is now pinned when the caller
  omits `ExpectedRoundEpoch`; fixed in C# and Rust, with regression tests on both sides
  (references in §3 C2).
- **Subscription generation binding:** the event bus now binds subscriptions to the
  owning generation via `IEventRevocationBinding` (`EventBus.cs:183-187`), so unload
  revokes them even without explicit disposal.
- **Round epoch monotonicity:** `RoundEpochSource.Set` now rejects a smaller
  (session, round), and session change invalidates old epochs at the same round number.
- **Generated hand drift / zero-amount inconsistency:** generator `--check` is clean and
  the fake world now accepts a zero amount consistently with the validator.
- **Reentrant dispatch bound:** depth guard of 32 with typed errors and a post-truncation
  flag is present and tested.
- **Throwing `TokenValidator` (LOW-02 at first observation):** after the reviewer
  reported that a throwing host validator orphaned the dequeued handle,
  `lifecycle-scheduler` changed `DeferredScheduler.RunDue` to catch the validator
  exception, close the handle as `InvalidToken`, release the lease, and report a
  `DeferredFault` (`DeferredScheduler.cs:324-356`); `IDeferredTokenValidator` now
  documents the exception-isolation contract. The reviewer re-read the code and
  confirmed the fix. The requested regression tests landed:
  `Scheduler_ThrowingTokenValidator_IsIsolated_AsInvalidTokenFault_AndLeaseIsReleased`
  and `Scheduler_FalseTokenValidator_RejectsWithoutFault_AndReleasesLease`
  (`DeferredSchedulerTests.cs:196`, `:224`). Closed.
- **`docs/nextgen/TESTING.md` (DOC-01 at first observation):** initially missing while
  the README linked to it; `testing-dx` landed the file during finalization. The
  reviewer read it and confirmed it carries the prepared/not-executed status, harness
  description, exact Q-01..Q-04 commands, and inventory. Static link check now resolves.

### Parity/coverage observations (not defects)
- `ContractParityTests` is a static token scan, not an executable parity proof; the Rust
  behavioral test is the stronger guard.
- C# and Rust revision-overflow and cancelled-outcome representations differ (see C3);
  full API parity and FFI are explicitly deferred in D-011.
- AC-PRE-03 is enforced by compile-time immutability of non-allowlist fields rather than
  a runtime field-allowlist rejection; this is an interpretation that should be
  confirmed by the architecture owner if a stricter runtime rejection is expected.
- AC-STATE-*, AC-LIFE-*, and non-damage ACs are mostly catalog-only in this increment;
  they cannot be verified executable yet.

## 5. PENDING (must not be reported as passed)

1. **Q-02 C# build** — not run; compile correctness of the 72-test harness and runtime
   is unverified.
2. **Q-03 C# tests** — not run; 72 tests are prepared only.
3. **Q-04 Rust build/tests** — not run; 12 tests are prepared only.
4. **Runtime correctness** of the damage slice, lifecycle, scheduler, owner-thread guard
   and command idempotency — unverified until 1..3 execute successfully with output
   attached.
5. **No game/server integration or FFI/ABI** — explicitly out of this increment
   (D-011); must not be claimed as implemented.
6. **Tests named as known gaps in TESTING.md** — ContractParity runtime check is only a
   token scan; nested `RunDue` and token matching lack dedicated tests;
   `PostDispatchTruncated` is not directly tested. Coverage gaps, not correctness
   findings.

## 6. Verdict

- Single-source contract identity, count, allocations, aliases and non-regression:
  **PASS (static only)** — subject to the note that runtime compilation is unverified.
- Pipeline design and static code behavior (order, cancellation, rollback, immutable
  post, exception isolation, stale/epoch checks, depth bound): **PASS (static only)**.
- Lifecycle / scheduler / owner-thread design: **PASS (static only)**.
- Typed results / no critical-path stubs: **PASS (static only)**.
- Tests exist, are real and cover the required categories: **PASS (static inventory
  only); execution PENDING** — 72 C# tests / 13 files, 12 Rust tests.
- Findings: **none open** at finalization; all raised defects were fixed and
  re-verified statically.
- Trusted in-process limitations and build queue documented: **PASS**.
- Non-regression / worktree isolation: **PASS (static)**.
- Documentation (README, `docs/NEXTGEN-CONTRACTS.md`, `docs/nextgen/TESTING.md`):
  **PASS (static)**.
- **Overall runtime correctness and final acceptance: NOT ACCEPTED / PENDING** until
  Q-02..Q-04 execute and their output is attached. See `docs/nextgen/ACCEPTANCE.md`.

---

## 7. Stage 2 addendum — opt-in host bridge, scheduler fix, differential, Test project

Scope: independent static audit of the Stage 2 workstreams landed on top of
`f826636f` — the opt-in Greenfield→NextGen before-damage bridge, host combatant
identity, the new `SLForge.Testing` project, the scheduler `RunDue`
reentrancy/closed-handle fix, the damage-slice boundary/realism tests and the
C#↔Rust differential suite. No implementation file was edited by this reviewer.
No build, test, game/server, network or commit was executed by this reviewer.

### 7.1 Final snapshot and static gates (executed at the final tree)

| Check | Command | Result |
|---|---|---|
| Contract validator | `python -I -B tools/slforge-nextgen/validate_contracts.py` | `checks: 334, failures: 0, warnings: 0`, `RESULT: PASS`, exit 0 |
| Strict identity gate | `python -I -B tools/slforge-nextgen/contract_identity_gate.py --self-test` | `strict generated identity: PASS`; `negative drift self-test: PASS (13/13 mutations rejected)` |
| Generated freshness | `python -I -B tools/slforge-nextgen/generate_contracts.py --check` | up-to-date, exit 0 |
| Static source checks | `tools/slforge-nextgen/validate.ps1` | 27 passed, 0 warnings, 0 failed; inventory **100 `[Test]` / 19 files**, 2 Rust runtime test files |
| C# test inventory | independent scan + runner-gate check | 100 public instance `[Test]` methods, 19 files; no static test class/method remains |
| Rust tests | file scan | 14 tests: 12 `damage_slice.rs` + 2 `differential.rs` |

These results are **static only**. Q-02, Q-03, Q-04 and Q-05 have NOT been run.
The Stage 1 counts in §3–§5 (327 checks, 72 C# tests, 12 Rust tests) are
superseded by this table but remain as the historical Stage 1 evidence.

Stage 1's protected-file conclusion was re-checked for the ABI surface: the
wire/ingress set (`BeforeDamageIngress.cs`, `GetGameEvents.cs`,
`GameRouteOptions.cs`, `BeforeDamageEvent.cs`, `SLForge.SDK.csproj`,
`sl-plugin-api/src/lib.rs`, `sl-game/src/slforge_sdk.rs`, `wire.rs`,
`before_damage_probe.rs`) is git-identical to `f826636f`. The
`PlayerNotifications.cs`, `GameHost.cs`, tests csproj and solution diffs are the
intentional Stage 2 changes. `reviews/stage2-baseline.sha256` line 8 originally
recorded `MISSING` for an incorrect host path; it was corrected with the actual
Runtime `BeforeDamageEvent.cs` hash (unchanged). No ABI change was approved.

### 7.2 Architecture and state-ownership audit (static)

- `docs/nextgen/STATE-OWNERSHIP.md` states the intended rule correctly: native
  Rust session is sole HP owner/applicator; the C# host orchestrates; the Rust
  `slforge-nextgen-runtime` crate is a reference/test mirror that must never be
  a live store. The document also states that native has **no AfterDamage post
  hook yet** and the bridge must not fabricate one.
- Static search found no host reference to `DamagePipeline`, `IDamageWorld` or
  `FakeDamageWorld`; the host references `SLForge.NextGen.Runtime` for the
  proposal-only bridge and identity mapping only. The live path has no second HP
  store, and the bridge takes no world parameter (it cannot commit).
- Single dispatch: `PlayerNotifications.BeforeDamage` has one `if
  (nextGenBeforeDamage is not null)` branch (`PlayerNotifications.cs:35`) that
  maps identities and calls `Propose` (`:49`), then returns; the legacy
  subscriber loop is in the other branch. Both cannot run for one event.
- Flag: captured once per `GameHost` construction (`GameHost.cs:28`), exact
  value `"1"` only; exposed read-only at `:110-113`. The native ingress still
  requires its existing private route; the NextGen flag does not open it.
- Failure path: bridge proposal failures throw from the ON branch (`:65`-side)
  and are isolated by the native ingress (unchanged from baseline), which keeps
  the native proposal and applies once. The bridge never emits AfterDamage.
- Scheduler fix (DEFECT-1): `RunDue` now classifies handles closed earlier in
  the same pass by close reason instead of silently dropping them
  (`DeferredScheduler.cs:300-325`); `_running` makes nested/second-thread calls a
  non-blocking no-op (`:271-279`); closed handles are not executed. The new tests
  cover unload/cancel/reentrancy. Static check found no double count or
  lock-order regression; execution remains pending.
- Boundary: the new `Boundary_PipelinePostDepth...` test is an honest negative
  proof that `PostDispatchTruncated` is unreachable from ordinary single-apply
  depth; the earlier Stage 1 known gap is now covered as a boundary guarantee.

### 7.3 Tests and differential suite (static audit)

- New C# tests: 28 (bridge unit 6, host bridge 6, scheduler 6, post-dispatch 3,
  testing scaffold 3, world authority 2, dry-fire contract parity 1, C#
  differential 1), giving 100 total. The bridge tests now live in instance
  classes (they were static and invisible; see stage2-03). Host-bridge tests use
  a real `GameHost`, real plugin loader and a real legacy `Plugin` subscriber.
- Rust added 2 differential tests; the runtime total is 14. Both differential
  runners enumerate the same 19 fixtures under
  `tools/slforge-nextgen/differential/fixtures`. The C# test needs the source
  tree (not a binary-only run).
- Honest gaps: host bridge tests call the managed notification method directly
  and cannot prove native apply; there is no production NextGen handler host;
  ON with zero handlers passes the seed and **skips legacy subscribers** (so the
  flag must stay off in production until handlers are wired); no test exercises
  native ON end to end. The Rust mirror and C# differential use a test double,
  mitigated by the independent scripted-world tests for commit values.

### 7.4 Findings register (Stage 2)

| ID | Severity | Status | Summary / verification |
|---|---|---|---|
| stage2-01 | HIGH | **CLOSED** | Contract publicName/payload collision on dry-fire: lead approved one provisional catalog-only rename, resolved by source semantics and recorded as an explicit validator allowlist. IDs/kinds/routes/methods/aliases frozen; validator 334/0/0, identity self-test 13/13, generator check clean. |
| stage2-02 | MEDIUM | **CLOSED** | `SLForge.Testing` missing from the NextGen solution: lead added it with GUID `{A1B2C3D4-0004-4A04-9004-000000000004}`; verified in `SLForge.NextGen.sln` and built transitively by Tests. (A later testing-dx note saying it is intentionally not in the solution is stale against the final tree.) |
| stage2-03 | HIGH | **CLOSED** | 10 bridge tests were in static classes. The runner discovers only non-abstract types with public instance methods (`TestFramework.cs:227,232,278`), so they would silently not run while the static inventory still looked fine. testing-dx converted `BeforeDamageBridgeTests` and `HostBridgeTests` to sealed instance classes; re-scan confirms 100/100 instance tests. |
| stage2-04 | HIGH | **CLOSED** | Compile blocker at `HostCombatantIdentity.cs:58,65`: `ulong NonZero(...)` passed to `EntityId(long)` (CS0266). event-runtime changed both to `unchecked((long)NonZero(...))`; re-read at the final tree and confirmed both sites (`:58` fallback, `:66` durable-hash return). Q-02 remains the compile proof. |
| stage2-05 | LOW (operational) | **CLOSED (Stage 3)** | The native legacy witness harness did not clear `SLFORGE_NEXTGEN_BEFORE_DAMAGE` from its child environment (`verify_before_damage_optin_586.py` only scrubbed the older flags). Agent 6 added the new flag to the scrub list at `verify_before_damage_optin_586.py:76` (lead-approved, D-020); Python AST syntax check passes. The Rust witness file itself needs no change (it does not read the flag). |
| stage2-06 | LOW (docs) | **OPEN, owner lead** | `docs/nextgen/BUILD-QUEUE.md` still carries Stage 1 counts (72 C#/12 Rust, 327/1 warning, three NextGen solution projects, Q-05=static) and conflicts with the final tree; it is outside this reviewer's write scope. The Stage 2 acceptance record must use `docs/nextgen/BUILD-SEQUENCE.md` and `ACCEPTANCE.md`, or the lead must refresh BUILD-QUEUE. |
| stage2-07 | LOW (tooling, follow-up) | **OPEN, recommended follow-up** | `validate.ps1` counts `[Test]` attributes but does not fail when a test sits in a static class or on a static method; the runner reflects only public instance methods on non-abstract classes, so a static test is silently invisible. The 10 affected tests were converted (stage2-03) and the current tree is clean, but a static source guard would prevent recurrence. Recommended for testing-dx/lead after this acceptance, not a blocker for the current tree. |

No open HIGH or CRITICAL finding remains. stage2-05 is closed in Stage 3;
stage2-06/07 are operational/documentation/tooling follow-ups, not code defects
(stage2-07 is addressed by D-019 in Stage 3).

### 7.5 PENDING and verdict

PENDING (must not be reported as PASS): Q-02 C# build (including transitive
Host.Game → Host.Loader/Packages/SDK and restore of their packages), Q-03 the
100 C# tests, Q-04 the 14 Rust tests, Q-05 native ON host bridge (no scenario
exists; Windows-only; not available on Linux). Static checks cannot accept
runtime correctness. **Stage 2 verdict: NOT ACCEPTED pending Q-02..Q-05**, with
no open high/critical findings and all static gates green at the final snapshot.

## 8. Stage 3 addendum — native AfterDamage, safe activation, scheduler, identity, tooling

### 8.1 Scope, frozen snapshot and method

This addendum audits the Stage 3 work approved as D-016..D-021 in
`docs/nextgen/STAGE3-PLAN.md` on branch `feature/slforge-nextgen`. The lead froze
code and tests at 21:32 with Agent 2, 3 and 5 done. The Stage 3 work is uncommitted
on top of `74de9019`; HEAD was not moved. The reviewer is independent of the
implementation agents.

Method: static source/document review plus execution of the static Q-01 gates
only. No `dotnet`, `cargo`, test, game, server or network was used; no push, merge,
commit or worktree switch; no Sem-tree edits. The reviewer's only code change is
the lead-approved child-environment scrub extension in
`slforge/greenfield/tests/verify_before_damage_optin_586.py` (also stage2-05).
Execution was not available to the reviewer. "VERIFIED" below means static
inspection plus, where stated, a green Q-01 check; it never means runtime evidence.

Frozen inventory: **141 `[Test]` methods in 22 test-bearing files (26 `.cs` files
in the tests project, including helpers)**, 15 Rust tests (12 `damage_slice` + 3
`differential`), 26 differential fixtures. Stage 1 had 72 tests, Stage 2 added 28,
Stage 3 added 41. This is inventory only; nothing was executed.

### 8.2 Q-01 on the frozen tree

| Check | Result |
|---|---|
| `validate_contracts.py` | **PASS** — 336 checks, 0 failures, 0 warnings, exit 0; includes additive SDK `EventKind` preservation and 682-identity/catalog checks |
| `generate_contracts.py --check` | **PASS** — generated outputs up to date, exit 0 |
| `contract_identity_gate.py --self-test` | **PASS** — strict C#↔Rust identity current; 16/16 negative-drift mutations rejected, exit 0 |
| `validate.ps1` | **PASS** — 29 passed, 0 warnings, 0 failed, exit 0; test discovery guard + self-test pass (11 bad fixtures rejected, good fixture accepted, temp files removed); 141/22 inventory, 2 Rust test files |
| Static only | No compilation, no test execution, no native run; runtime evidence remains absent |

The Q-01 snapshot was taken after the freeze. Any later code/test/doc change
requires a re-run; documentation-only changes here do not alter compiled sources,
but the final tree must still be checked before sign-off.

### 8.3 Decisions audited

| Decision | Reviewer finding |
|---|---|
| D-016 — neutral dry-fire name | PASS (static). The canonical event name and 682 identities/kinds/routes are unchanged; the duplicate dry-fire catalog name is now neutral (`InventoryDryFireWeapon`) with provenance, and both C#/Rust views regenerate from the source. No new identity, kind or route was added. |
| D-017 — safe activation, legacy compatibility, additive native AfterDamage | PASS (static), with the runtime limitation in §8.8. ON keeps exactly one legacy pass, now after the NextGen bridge; failures do not skip legacy; OFF preserves the old v1 path; the new wire surface is appended and size-negotiated. Details in §8.4–§8.5. |
| D-018 — bounded scheduler work | PASS (static). Default 1024/tick is a shared budget; no-loss and nested/second-run empty behavior have prepared tests. |
| D-019 — discovery/accounting integrity | PASS (static). Static guard, self-test and runner accounting are present and wired into `validate.ps1`; a green summary below 141 or with skipped/accounting mismatch is a failure. |
| D-020 — witness env scrub | PASS (static). The legacy witness child environment now clears NextGen pre and post flags as well as the old private flags. Python syntax check passed. This is hygiene only, not ON evidence. |
| D-021 — identity reuse / global work | PASS (static) at the implementation-review level. Durable fields are preferred, the fallback limit is explicit, and generation-owned vs global work is separated with prepared tests. No cross-generation HP/session ownership was introduced. The ADR's follow-up scope is outside this review. |

### 8.4 Native/wire review (D-017)

Native remains the sole HP/damage owner and the only source of the post event. I
re-read the changed and adjacent code at the frozen tree:

- **Correlation ID.** `session.rs:10122-10123` advances `next_damage_id`, wraps and
  excludes 0, and uses that value for the admission and the v2 pre callback. The
  post builds the same `damage_id`. The host and SDK share the text form
  `"native-dmg-" + D20` (`BeforeDamageIngress.NativeDamageIdText`), so a pre ID
  and post ID compare as the same string; the post side never invents one.
- **Admission amount.** `session.rs:10126` snapshots `original_amount` before
  plugin adjustment. The `AfterDamage.original_amount` doc in
  `crates/sl-plugin-api/src/lib.rs` now agrees (admission/pre-plugin value). It is
  not changed by a v2 proposal.
- **Commit-only emission.** The post is inside `if accepted` at
  `session.rs:10393-10418`, after the native application and after the accepted
  death/revision handling. `accepted` is the outcome of the real native path
  (`session.rs:10273`). A veto/cancel, validation failure, missing victim, refused
  kill or other non-commit path does not reach the emission. The death revision and
  `killed` are set only after `kill()` accepts the death
  (`session.rs:10371-10386`), so a rejected death can no longer advance the
  revision without a post event.
- **Authoritative payload.** The event is filled from the committed values at
  `session.rs:10397-10413` (applied amount, post-commit revision, killed, resolved
  identities, kind/translation, original amount). It is dispatched read-only
  through the native plugin event bus only when an `AfterDamage` subscriber exists
  (`:10414-10417`). No handler can alter the commit or trigger another apply.
- **Wire shape.** `wire.rs:1671-1675` appends `before_damage_with_id` at byte 672
  and `after_damage` at byte 680 of a 688-byte `Events`; `BeforeDamageInputV2`
  (`wire.rs:178`) is 72 bytes and `AfterDamagePostV1` (`wire.rs:60`) is 96 bytes.
  The old fields and callback order are unchanged. `wire.rs:4` keeps `MAJOR = 1`;
  negotiation is size-based, so old tables get the old surface and no version bump
  is required. This is the approved additive scope.
- **Downstream native probe.** `before_damage_probe.rs:203-262` subscribes once,
  sends `AfterDamagePostV1` with the native ID and values, logs a managed refusal
  code, and never retries. `startup.rs:371-381` requires a 688-byte table and both
  new callbacks when the private AFTER route is requested, otherwise startup fails
  closed; it subscribes only when the route was requested and the roster is not
  sealed empty (existing pattern). The host cap check is therefore not just
  advisory: a valid native AFTER request cannot run on the shorter table.
- **Host representation.** `AfterDamageIngress.cs` validates the native ID
  (non-zero), identity ranges, attacker flags, kind/translation range, killed 0/1,
  finite/non-negative applied values and the route, and is read-only.
  `AfterDamageNotifications.cs` forwards the exact native ID through the shared
  text formatter and returns success without committing or synthesizing values.
  `NextGenAfterDamageDispatcher.cs:51-82` suppresses duplicate IDs with a bounded
  4096-entry history (the retained set matches the queue), calls only the bus
  channel, maps owner-thread/depth failures to typed results, and never retries;
  individual handler faults are isolated by the bus. A failed/dropped post cannot
  roll back or duplicate the native commit. C# never turns a pre proposal into an
  `AfterDamage`.
- **No post on cancel.** The proposal-only bridge does not emit a post event; the
  contract tests and seven post fixtures (capture/no-post) exercise that at the
  managed boundary. This is not native proof until Q-05 exists.

Remaining native limitation: no test runs this code path in process. The static
invariants above and the managed ingress tests are the complete evidence today.
An actual native ON witness is required before accepting native single application,
native post correlation, or the real committed payload.

### 8.5 Host activation, dual dispatch and route gating

- `GameHost.cs:27-29` has an internal `ForTests(routes, activateNextGen)` seam used
  by the host tests. Production activation remains default OFF and reads the exact
  flag value. With activation, the host builds the bridge and registers the
  production `legacy-compat` row; both rows are recorded in `RegistrationLog`
  (`ProposalOnlyBeforeDamageBridge.cs:140,152-166,195-201`), so the dual
  registration is visible, not silent. If bridge construction or registration
  fails, ON is refused (fail-closed) and the failure is recorded; the direct legacy
  path remains.
- `PlayerNotifications.cs:29-131` is the ON path. It runs the NextGen proposal
  first, catch-isolates bridge/diagnostic faults without dropping legacy, keeps the
  seed on failure, then always runs the authentic legacy SDK damage loop exactly
  once with the resulting amount and sticky cancellation. A NextGen veto is still
  observed by legacy; zero NextGen handlers still reach legacy. This fixes the
  Stage 2 "ON skips legacy" gap and removes any zero-handler bypass. The legacy
  loop is not run twice: NextGen runs once, legacy once. The C# host E2E tests use
  the real unmanaged v2 ingress + real legacy loop, so this is tested wiring.
- **Route advertisement bug (stage3-01, fixed).** `GetGameEvents.cs` now clears the
  generated default `AfterDamage` pointer and offers the v2 pre callback and the
  post callback only when NextGen is active, the matching route is enabled, the
  capacity is at least 688 and the relevant bridge/dispatcher exists
  (`GetGameEvents.cs:74-91`). With OFF, the old v1 BeforeDamage surface is what is
  offered. Before the fix, the generated default pointer was advertised even with
  NextGen OFF; the current gate closes that path.
- **Flag combination.** Valid use requires `SLFORGE_NEXTGEN_BEFORE_DAMAGE=1` and
  the private BEFORE route for v2/pre; the post offers only with the AFTER route
  too. The native side (`startup.rs:274,371-381`) reads the AFTER flag and fails
  closed if the 688-byte table lacks either callback. The `validate.ps1` inventory
  confirms these env names and their scrub/gating are present. The shipped
  configuration therefore cannot turn on the post path with NextGen OFF, and a
  mismatch between the flags fails at startup rather than silently using the wrong
  table.
- The host E2E tests use `ForTests` route flags, not the environment reader; the
  seam can construct a dispatch with only the AFTER route bit and activation, but
  the table advertises nothing in that case and valid native startup rejects it.
  This edge is documented in `TESTING.md`; it is not reachable through a valid
  handshake and is not an acceptance gap.

### 8.6 Scheduler, identity and integrity checks

- D-018 (`SchedulerBudgetTests` 8, `SchedulerLoadTests` 4) covers shared budget,
  exhaustion/no-loss, nested/second-run empty, legacy unlimited, invalid options
  and `RunNextDue` sharing. Static inspection found the default budget and per-tick
  state consistent with the implementation; execution is pending.
- D-021 (`LifecycleIdentityReuseTests` 7, `LifecycleGlobalTaskTests` 4) covers
  durable identity preference, absence and the fallback; global unscoped work is
  not revoked by a generation unload. These are test definitions only today.
- D-019: the static discovery guard rejects non-public/static/abstract test
  placements and has a self-test; the runner's accounting now makes skipped,
  undiscovered or unrecorded tests a failure instead of a cosmetic count. The
  reviewer checked `Program.cs`/`TestFramework.cs` and `RunnerAccountingTests`
  (5) and found the invariant consistent with the frozen inventory.
- D-020: the witness scrub was re-read in
  `verify_before_damage_optin_586.py:74-77`; both `SLFORGE_NEXTGEN_BEFORE_DAMAGE`
  and `SLFORGE_PRIVATE_AFTER_DAMAGE` are cleared for the child, alongside the old
  flags. No native witness behavior was added by this change.

### 8.7 Findings register (Stage 3)

| ID | Severity | Status | Summary / independent verification |
|---|---|---|---|
| stage3-01 | MEDIUM | **CLOSED** | `AfterDamage` was still advertised from the generated/default provider when NextGen was OFF, and offers were not route-gated. Fixed by clearing the default and gating v2/post on activation, route and dispatcher/capacity (`GetGameEvents.cs:74-91`). Re-read on the frozen tree; host E2E route-off tests are prepared. |
| stage3-02 | LOW | **CLOSED** | The death revision/`killed` could advance before a refused `kill()`, risking revision without a post. Now the death-accepted value is captured first and revision/`killed` are updated only for accepted deaths (`session.rs:10371-10386`); the emitted values come from that commit. Re-read. |
| stage3-03 | LOW (gate) | **CLOSED** | The Q-01 frozen-hash check rejected the D-017-approved additive `AfterDamage=78` in the SDK enum. The validator now checks that 1..77 remain in order and exactly 78 is appended (`validate_contracts.py:196-240`), and the provenance note was updated. Result 336/0/0. No old enum value was renumbered. |
| stage3-04 | LOW (coverage) | **CLOSED** | Host-level coverage for route gating and the real unmanaged v2/post ingress was missing. `HostAfterDamageE2ETests.cs` adds seven tests for committed hit, veto/no-commit, duplicate ID, handler fault, route-off and OFF legacy. Audited; they remain unrun and are not native evidence. |
| stage3-05 | LOW (docs) | **CLOSED** | `TESTING.md` and `STATE-OWNERSHIP.md` were reconciled at the freeze, and the lead then refreshed `PROGRESS.md`, `PROJECT-STATE.md` and `BUILD-QUEUE.md` for Stage 3 (141/22/26; 15 Rust runtime tests + 2 prepared focused native checks; Q-05 = native host-witness; Q-02..Q-04 pending; Q-05 NOT RUN/NOT AVAILABLE). Re-read and verified: no stale Stage 2 count or "no native post hook" wording remains in the refreshed files; `BUILD-SEQUENCE.md` now lists the focused native checks with the vacuous-pass caveat. |
| stage3-06 | INFO | **ACCEPTED AS DESIGN** | The generated `EventProvider` retains a default `AfterDamage` delegate; `GetGameEvents` must clear it before route gating. That is now explicit and tested at the host boundary; future wiring must not assume the default is an offer. |

No open HIGH or CRITICAL finding. No open Stage 3 code, test or documentation
finding at sign-off. stage3-05 and historical stage2-06 are now closed after the
lead's refresh of `PROGRESS.md`, `PROJECT-STATE.md` and `BUILD-QUEUE.md`;
stage2-07 was closed by D-019. The generated provider pointer caveat (stage3-06) is
recorded so a later host refactor does not recreate stage3-01.

### 8.8 PENDING, limitations and initial Stage 3 verdict (historical)

> This subsection is the initial **static** review snapshot. The gates listed as
> pending were later executed and the independent Q-06 re-audit returned PASS for
> the bounded scope; see §8.9. The static verdict below is not the current final
> verdict.

PENDING and not evidence of PASS:

1. **Q-02 C# build** — solution + Host.Game, transitive graph; 0 warnings/errors.
2. **Q-03 C# tests** — 141 tests, accounting 141/141/0, exit 0.
3. **Q-04 Rust tests** — 15 runtime tests across 12+3, all 26 fixtures, exit 0,
   plus the two focused native D-017 checks now listed in `BUILD-SEQUENCE.md`
   (`cargo test -p sl-plugin-api damage_id_correlates_pre_and_post_commit_events`;
   `cargo test -p sl-game --test custom_items after_damage_is_emitted_once_for_accepted_commits_with_the_pre_id`).
   The `custom_items` case uses `local_fixture()` and returns early when local
   test data is absent, so its pass may be vacuous; it is not native game evidence
   without a real fixture-backed run, and neither check is a native ON witness.
4. **Q-05 native ON witness** — not available; no native ON scenario exists, and
   this reviewer did not run the Windows-only harness. The scrubbed legacy witness,
   the focused native checks and the managed host E2E are explicitly not native ON
   evidence.
5. **Runtime/native behavior** — no commit-boundary acceptance is possible from
   static review; the native post path and native single-application claim remain
   unexecuted.

Honest coverage limits: the C# host E2E tests call the real unmanaged ingress
functions but simulate the native commit by invoking the post callback; they do not
apply ECS damage. Native pre+post wiring with a real NextGen handler needs a new
Q-05 scenario. The differential suite is a mirror, not the game. The scheduler,
identity and runner-accounting tests are prepared but unexecuted. None of these
may be reported as "runtime verified".

**Initial Stage 3 verdict (static snapshot): IMPLEMENTED and STATICALLY VERIFIED;
NOT ACCEPTED.** All statically checkable Stage 3 requirements were supported and
Q-01 was green, with no open HIGH/CRITICAL or code-blocking findings and no open
documentation finding. Acceptance was then blocked on Q-02..Q-04 execution and the
native ON witness. The final acceptance decision belongs to the lead.

### 8.9 Final Q-06 post-execution audit (2026-12-23)

After the lead executed the heavy gates, the independent reviewer
(`review-integration`) audited the final tree, diff, logs and provenance and
re-ran the four Q-01 static checks. The reviewer's verdict, recorded here by the
lead:

**PASS / ACCEPT for the bounded Stage 3 Q-01..Q-05 scope. No blocking code or
test defect.**

- Q-01 on the current tree: contracts 336/0/0; identity 16/16; generator clean;
  `validate.ps1` 29/0/0 with 141 tests. The reviewer noted the earlier Q-01 logs
  were stale; the lead refreshed them after the Q-05 files landed (`q01-*-final.log`).
- Q-02: solution + Host.Game builds 0 warnings / 0 errors on Windows and Linux.
- Q-03: 141/141 tests on both OSes, accounting OK, no hidden skips; PASS label set
  equals the discovery set.
- Q-04: 15 runtime tests plus focused native checks pass on both OSes. The Windows
  strict custom-items run records the data root and strict flag; the reviewer
  accepted that provenance. `q04-lockprobe.log` is metadata and is not cited as a
  test receipt.
- Q-05: Windows-only native ON witness, witness-only registration; native health
  100→95, pre 10→8, legacy 8→5, one correlated post. **Linux Q-05 is NOT RUN**;
  there is no supported production plugin-facing NextGen registration path, no
  multi-plugin ON and no game-client launch.
- Review follow-ups were documentation/provenance only: refresh Q-01 evidence,
  record Windows strict fixture provenance, avoid citing `q04-lockprobe.log`,
  state witness-only boundaries, and update `ACCEPTANCE.md`, `BUILD-QUEUE.md` and
  `BUILD-SEQUENCE.md`. All are closed in the current files.

The current bounded acceptance is recorded in `ACCEPTANCE.md`. This addendum does
not broaden Q-05 into production-registration or Linux evidence and does not
authorize push, merge, tag, release or live game activation.
