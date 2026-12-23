# SLForge NextGen — Independent Review (Agent 6)

Status: **FINAL STATIC REVIEW — runtime correctness NOT ACCEPTED / NOT VERIFIED.**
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
