# Test inventory reconciliation — REV-0602

**Date:** 2026-12-23 (UTC)
**Repository:** `SLForge-NextGen`, branch `feature/slforge-nextgen`
**Scan HEAD:** `f0cd8f5226fb9f250dc9a105a9f9f97b8741cafc`
**Accepted Stage 3 baseline:** `6a608dae` (audit snapshot `27a03f93`)
**Scope:** static inventory and source review only. No build, test execution,
game launch or network access was performed for this note.

## Result

At the scan HEAD, the `SLForge.NextGen.Tests` project contains **159 `[Test]`
methods across 26 test-bearing files** (30 C# files in the project, including
runner and support code). The accepted Stage 3 baseline is **141 tests across
22 test-bearing files** at `6a608dae`; the difference is **+18 tests, with no
test removals**.

REV-0602 reported 153 tests against 141 accepted and did not record a SHA. The
153 count is consistent with 141 plus the 12 Stage 4 tests added in
`05d7cf6b`; without a review-tree SHA it cannot be pinned more tightly. Two
later commits moved the count to 159:

| Commit | Inventory change | Total | Test-bearing files |
|---|---|---|---|
| `6a608dae` | Accepted Stage 3 baseline | 141 | 22 |
| `05d7cf6b` | Add supported NextGen registration and multi-owner tests | 153 | 25 |
| `91ed024b` | Add round-epoch `BeginSession` regression | 154 | 25 |
| `3b232da1` | Add ADR-WP0-05 cancellation regressions (A1) | 159 | 26 |

The count differs from the accepted 141 because four files were added and one
existing file gained a test; all other files have the same `[Test]` count as
the accepted baseline. No `[Test]` method was removed between `6a608dae` and
the scan HEAD.

### Per-file additions beyond the 141 accepted tests

| File | Baseline | Scan HEAD | Added | Contract area |
|---|---:|---:|---:|---|
| `LifecycleTests.cs` | 9 | 10 | +1 | Round-epoch monotonicity |
| `BeforeDamageCancellationTests.cs` (new) | 0 | 5 | +5 | ADR-WP0-05 cancellation |
| `MultiPluginDispatchTests.cs` (new) | 0 | 4 | +4 | S4-02 synthetic-owner supplement |
| `NextGenPluginRegistrationTests.cs` (new) | 0 | 3 | +3 | S4-01 supported registration |
| `TwoRealPluginRegistrationTests.cs` (new) | 0 | 5 | +5 | S4-02 real-owner acceptance basis |
| **Total** | **141** | **159** | **+18** | |

## Per-test account

“Accepted contract” is used strictly: the contract was accepted in its own
decision or acceptance record (for example ADR-WP0-05 at `75cc2859` or Stage 3
AC-POST-05). The Stage 4 S4-01/S4-02 requirements are real, defined requirements,
but the Stage 4 gates remain **NOT ACCEPTED** and **NOT RUN** at this HEAD. Their
tests must not be reported as accepted runtime evidence.

### Round-epoch regression (1)

| Added test | Why it exists | Contract / status |
|---|---|---|
| `RoundEpoch_BeginSession_RejectsOlderAndEqualSessionWithoutChangingCurrent` | Closes `STAGE5-TIME-OWNERSHIP` item U12: `BeginSession` accepted a numerically older session and could make a retired epoch current again. The test exercises older and equal session rejection and confirms the current epoch is unchanged. | Targets accepted **AC-POST-05** stale-epoch semantics. Static regression only; no run recorded. |

### ADR-WP0-05 cancellation regressions (5)

These are the five tests added by A1 in `3b232da1` for the existing
`BeforeDamage` pre-event. They target **ADR-WP0-05**, accepted at `75cc2859`
(sticky cancellation; first non-empty `CancelReason` wins; `IsAllowed = true`
never un-cancels).

| Added test | Why it exists | Contract / status |
|---|---|---|
| `Cancel_NullThenReason_KeepsCancellationAndFillsReason` | Pins that `Cancel(null)`/empty still cancels, stores no reason, and a later non-empty reason fills the empty slot. | ADR-WP0-05 accepted; static regression only. |
| `Cancel_ReasonThenNull_KeepsFirstReason` | Pins that a later null reason cannot clear an already stored reason. | ADR-WP0-05 accepted; static regression only. |
| `Cancel_ReasonThenOtherReason_KeepsFirstNonEmptyReason` | Pins the first-non-empty-wins rule when a later handler supplies a different reason. | ADR-WP0-05 accepted; static regression only. |
| `IsAllowedTrueAfterCancel_DoesNotUncancel` | Pins that assigning the allowed view exposes no un-cancel path and preserves both the sticky veto and its reason. | ADR-WP0-05 accepted; static regression only. |
| `StagedCloneAndCopyFrom_PreserveCancelReason` | Pins that staged clone and copy paths carry the cancellation flag and reason across handler staging/commit. | ADR-WP0-05 accepted; static regression only. |

These overlap with the older pipeline-level
`DamagePipelineTests.StickyCancel_FirstReasonWins_EvenWhenALaterHandlerRequestedAnother`,
but they add direct argument-level coverage for null/empty sequences, the
no-op `IsAllowed` writer and staged clone/copy. They are not duplicate tests.

### S4-01 supported registration (3)

Added by `05d7cf6b`. These exercise the new plugin-facing registration service
and the flag-off fail-closed path. **Stage 4 S4-01 is IMPLEMENTED but BUILD NOT
RUN / RUNTIME NOT RUN / NOT ACCEPTED.**

| Added test | Why it exists | Contract / status |
|---|---|---|
| `On_PluginUsesSupportedService_AndUnloadRemovesRegistration` | Registers the NextGen pre path through the supported service and proves unload removes it. | S4-01 requirement; stage gate NOT ACCEPTED (not run). |
| `On_PluginUsesAfterDamageService_AndUnloadRemovesPostHandler` | Registers the post path through the supported service and proves unload removes the post handler. | S4-01 requirement; stage gate NOT ACCEPTED (not run). |
| `Off_ServiceAbsent_PluginRegistrationFailsClosed` | Pins the flag-off contract: no service is exposed and plugin registration fails closed rather than silently succeeding. | S4-01 / D-017 flag-off contract; stage gate NOT ACCEPTED (not run). |

### S4-02 real-owner tests (5)

Added by `05d7cf6b`. These are the **only** tests the Stage 4 documents name as
the S4-02 acceptance basis: each loads two distinct real SDK plugins through
`GameHost` and registers NextGen handlers only through the supported service.
**Stage 4 S4-02 remains BUILD NOT RUN / RUNTIME NOT RUN / NOT ACCEPTED.**

| Added test | Why it exists | Contract / status |
|---|---|---|
| `TwoRealPluginsBefore_EqualPriorityUsesPluginIdOrder` | Pins deterministic owner order when two real plugins have equal priority. | S4-02 acceptance-basis requirement; NOT ACCEPTED (not run). |
| `TwoRealPluginsBefore_VetoFromHigherPriorityOwnerReachesTheLowerOwner` | Pins sticky veto propagation across two real owners. | S4-02 acceptance-basis requirement; NOT ACCEPTED (not run). |
| `TwoRealPluginsBefore_FaultingOwnerRollsBackAndLaterOwnerSurvives` | Pins rollback of only the faulting owner's staged changes while the later owner and legacy path continue. | S4-02 acceptance-basis requirement; NOT ACCEPTED (not run). |
| `TwoRealPluginsBefore_UnloadAndReloadRemoveOnlyTheRetiredOwner` | Pins unload/reload lifecycle isolation between real owners and generations. | S4-02 acceptance-basis requirement; NOT ACCEPTED (not run). |
| `TwoRealPluginsAfter_FaultIsolationAndUnloadReloadIsolation` | Pins post-route fault isolation and unload/reload isolation for real owners. | S4-02 acceptance-basis requirement; NOT ACCEPTED (not run). |

### S4-02 synthetic-owner supplement (4)

`MultiPluginDispatchTests` uses synthetic `EventOwner` instances. The Stage 4
documents explicitly say these tests are supplementary and are **not the S4-02
acceptance basis** (`STAGE4-RUNTIME-QUEUE.md`, `STAGE4-REVIEW.md`).

| Added test | Why it exists | Contract / status |
|---|---|---|
| `MultiPluginBefore_OrderVetoAndLegacy` | Focused unit coverage of canonical order, veto and single legacy entry using synthetic owners. | S4-02-area supplement; not acceptance evidence. |
| `MultiPluginBefore_FaultIsolation` | Isolates one synthetic owner's fault and proves that owner's changes roll back while others proceed. | S4-02-area supplement; not acceptance evidence. |
| `MultiPluginBefore_UnloadAndGenerationSafety` | Checks generation-scoped unload for synthetic owners. | S4-02-area supplement; not acceptance evidence. |
| `MultiPluginAfter_OrderFaultAndUnload` | Checks post-route order, fault isolation and unload for synthetic owners. | S4-02-area supplement; not acceptance evidence. |

## Duplicates and opaque tests

- No exact duplicate test method or `[Test]` display name was found.
- The four `MultiPluginDispatchTests` intentionally overlap the real-owner tests
  on order, veto, fault isolation and unload. Their names and source comments
  make the synthetic scope explicit; the documents already exclude them from
  S4-02 acceptance. This is supplementary coverage, not a duplicate that should
  be deleted.
- The five ADR-WP0-05 tests overlap `DamagePipelineTests` at the pipeline level
  but cover distinct argument-level transitions; see above.
- No added test has an opaque purpose. Each name states the scenario, and each
  maps to a named contract or acceptance criterion above.

## Discovery verification

`BeforeDamageCancellationTests.cs` is discoverable by the reflection runner:

- it is an ordinary source file included by the SDK-style test project (no
  explicit compile removal);
- it declares a non-static, non-abstract `public sealed class` in the
  `SLForge.NextGen.Tests` namespace;
- all five methods are `public void`, parameterless, non-async instance methods
  with `[Test("...")]` labels;
- the static inventory scan counts the file as **5 tests**, and the project total
  as **159 tests across 26 test-bearing files**.

Static checks run at the scan HEAD:

```text
test-discovery-guard.ps1                 PASS (exit 0)
test-discovery-guard.ps1 -SelfTest       PASS (11 bad-fixture violations
                                                rejected; good fixture accepted)
validate.ps1                             PASS: 29 passed, 0 warnings, 0 failed
                                           (exit 0)
  tests inventory                        Found 159 [Test] method(s) across
                                         26 test-bearing file(s) (30 C# files)
```

`validate.ps1` also passed its discovery guard and guard self-test on the same
tree. Static source checks do not prove compilation or execution.

## Reporting boundary

- **Executed evidence remains the Stage 3 baseline:** 141/141 C# tests in Q-03
  at `6a608dae`, on Windows and Linux. The 18 added tests are **NOT RUN**.
- Stage 4 acceptance gates S4-01 and S4-02 remain **NOT ACCEPTED**; this note
  does not change that status.
- No test source, test behavior or assertion was changed by this reconciliation.
  No test was deleted or weakened.

## Follow-up for the Lead

`docs/nextgen/TESTING.md` is updated with the current 159 / 26 count and the
scan SHA. `docs/nextgen/STAGE4-RUNTIME-QUEUE.md` (Sections 2 and 5) still shows
the historical 153 / 25 count; it is outside this task's write scope and should
be refreshed by its owner if the Stage 4 document is used for a later run.
`tools/slforge-nextgen/validation-report.txt` was regenerated at the scan HEAD
and reports 159 / 26 / 30; it is a static generated snapshot and has no SHA of
its own, so use the scan SHA above when citing it.

## Amendment — 2026-12-24 — scan at `19fc3457`

The sections above remain the historical record for `f0cd8f52`. Task-90
(`19fc3457`, "Scope command idempotency cache to the current round") added three
tests to `slforge/nextgen/SLForge.NextGen.Tests/CommandIdempotencyTests.cs`:

- `CommandIdempotency_AdvanceRound_SameCommandIdExecutesAgainInNewRound`
- `CommandIdempotency_BeginGenerationSameGenerationNewRound_SameCommandIdExecutesAgain`
- `CommandIdempotency_BeginGenerationSameGenerationAndRound_PreservesCache`

Current static inventory at `19fc3457`: **162 `[Test]` methods across 26
test-bearing files** (30 C# files in the tests project), with no test removals.
That is **+3** over the `f0cd8f52` scan and **+21** over the accepted Stage 3
baseline of 141 at `6a608dae`. `validate.ps1` reports 29 passed, 0 warnings,
0 failed and a 162 / 26 / 30 test inventory; the contract validator reports
336 checks, 0 failures, 0 warnings. `tools/slforge-nextgen/validation-report.txt`
has been regenerated at this state.

Executed evidence is unchanged: 141/141 C# tests at `6a608dae`, Windows and
Linux; the 21 newer tests, including the three round-scope regressions, are
**NOT RUN**. Stage 4 remains NOT ACCEPTED. `TESTING.md` and
`STAGE4-RUNTIME-QUEUE.md` now carry the 162 count and the `19fc3457` scan SHA.
