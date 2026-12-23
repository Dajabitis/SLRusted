# WP-0 activation checklist — reserve EventKinds 79..358

Status: **STATIC PREPARATION ONLY — RESERVATION NOT APPLIED.**
Prepared for task-79 by `contracts-codegen`. This file is the only output of the
task; `events.v3.json`, generated C#/Rust/golden files, validators, tests,
runtime code, routes and handlers are unchanged.

Source of record for the proposed reservation:

- Proposal JSON: `docs/nextgen/stage5/wp0-event-batch.json` at `198491b1`.
- Narrative and acceptance argument: `docs/nextgen/STAGE5-WP0-EVENT-BATCH.md` at `436efe6b`.
- Accepted decisions: `docs/nextgen/adr/ADR-WP0-DECISIONS.md` at `75cc2859`.
- Applying this checklist still requires the Lead's build-slot release. No
  build, test or runtime result is claimed here.

## 1. Current state and activation target

| Measure | Current | After WP-0 | Changes? |
| --- | ---: | ---: | --- |
| Catalog events | 682 | 682 | no |
| Allocated EventKinds | 78 | **358** | +280 (79..358) |
| Next free EventKind | 79 | **359** | yes |
| Routes | **83** | **83** | **no** |
| Public methods | 84 | 84 | no |
| Aliases | 806 | 806 | no |
| Implemented events | 2 | 2 | no |
| Catalog-only events (`eventKind=null`) | 604 | 324 | yes |
| Route+kind+method+alias events | 78 | 81 | +3 |
| Kind-only events (kind, no route/method) | 0 | 277 | +277 |
| Routed events with `eventKind=null` | 5 | 2 | -3 |

The 280 target IDs map one-to-one to 79..358 as listed in
`proposedEventKind` in the proposal JSON. The mapping is by `targetId`, not by
assuming the batch file is in catalog order. The three batch events that
already have a route are `AudioLogPlaybackStarted` (120),
`FirearmAdsChanged` (275) and `WaitingForPlayersEntered` (335); each keeps its
existing route and public method. The other 277 gain only `eventKind`. All 280
keep `implemented=false`, and none gains a route, public method or handler.

Existing requirements that must not move: 682 target IDs and order, 806
aliases, 83 routes, 84 public methods, the frozen allocations 1..78, the two
implemented damage events, and the SDK `EventKind.cs` 1..77 + `AfterDamage=78`.
The SDK enum is **not** extended by WP-0.

## 2. Files to change and generated outputs

### 2.1 Source and validation

1. `slforge/nextgen/contracts/events.v3.json`
   - Set `eventKind` to the proposed 79..358 value on each of the 280 target
     IDs. No other event field changes.
   - Set `allocationPolicy.nextEventKind` to `359`; extend the
     `eventKindAllocation` text with "79..358 are reserved by accepted WP-0".
   - Add an explicit kind-only rule: an allocated EventKind may exist before a
     route/public method; such a record must have `route=null`,
     `publicMethod=null` and `implemented=false`. Without this, the existing
     blanket `eventKind>0 ⇒ route` assumption is ambiguous.
   - Keep `provenance.stage2IdentityBaseline` intact as the f826636f
     snapshot (including its 78-kind count). Add a new, separate
     `provenance.stage5Wp0Allocation` block recording the 280 target IDs,
     79..358, next free 359, and the proposal/ADR commit references.
   - Do not edit `publicName`, `aliases`, `route`, `publicMethod`, `payloadType`,
     `cancellable`, `domain`, `phase`, `source`, `implemented`, or the
     Stage 2 baseline hashes. Do not add a `routePolicy` exception that would
     let kind allocation create a route.

2. `tools/slforge-nextgen/validate_contracts.py` — **must be revised before the
   validator can pass at 358.** Current hardcoded expectations are at:
   - `STAGE2_BASELINE` lines 53-64 and baseline checks lines 414-430: retain the
     historical baseline. Do not overwrite `eventKindAllocationSha256` with the
     new full hash. Instead, keep the other four hashes unchanged and add:
     - the subset of allocated events with `eventKind<=78` hashes to the old
       `ba2fa11f...` value;
     - the 79..358 mapping equals the proposal JSON's targetId→kind mapping;
     - route and public-method hashes equal the unchanged Stage 2 values.
   - EventKind section lines 196-244: change "exactly 1..78" to exactly
     `1..358`, contiguous and unique; keep the exact `AfterDamage=78` and SDK
     1..77 + 78 suffix checks.
   - Counts lines 418-420: `allocatedEventKindCount` becomes 358; eventCount
     stays 682, aliasCount stays 806.
   - Structural checks lines 254-256 and 462-482: two rules are now false.
     - Replace "every eventKind>0 event has a route/publicMethod" with:
       every allocated event has an alias; every allocated event with a route
       also has a public method; every allocated event without a route has no
       public method and is not implemented; only 3 of the six formerly
       kindless legacy methods receive kinds (120, 275, 335), and
       `JoinedSnapshot`, `Scp049ResurrectionCompleted`, `Scp914ItemOutcome`
       remain `eventKind=null`.
     - Add fixed checks: 83 routes / 83 unique routes; 84 public methods;
       81 allocated events with all four terms; 277 allocated kind-only events;
       2 implemented; 2 routed kindless events.
   - Line 512 "all 78 allocated events carry route + EventKind + ..." becomes
     81 complete records plus the separate 277 kind-only check above. A blanket
     "all 358 allocated events have all four terms" is **wrong**.
   - Line 523 `nextEventKind is 79` becomes 359.
   - Keep the existing 83 legacy subscription-method cross-check (line 447) and
     the six-method legacy guard, revised as above. No new methods are added.

3. `tools/slforge-nextgen/generate_contracts.py` — comment-only change:
   lines 144-145 and 696-697 currently say only "78 is the additive NextGen
   AfterDamage allocation". Describe the 79..358 WP-0 reservation there while
   retaining the frozen 1..77 and `AfterDamage=78` wording. The generator logic
   is data-driven; no other change is required. `AfterDamage=78` remains the
   only canonical damage enum constant.

4. `tools/slforge-nextgen/seed_contracts.py` — **do not run for WP-0.** It is a
   bootstrap/provenance script with 78 hardcoded at lines 36, 61, 140, 259-260
   and 281. It would reject or recreate the 78-kind state. If it must remain
   runnable, update those checks to the WP-0 state (or make it fail loudly with
   a "events.v3.json is now hand-maintained" message). Running it to apply the
   reservation would also risk rewriting the Stage 2 baseline and aliases.

5. `tools/slforge-nextgen/contract_identity_gate.py` — no change expected. Its
   only 78 literal is the negative-drift mutation at line 656
   (`AfterDamage = 78` → `79`); the gate otherwise derives counts from the
   contract. Confirm this remains true when the gate runs; do not hand-edit it.
   `tools/slforge-nextgen/validate.ps1` has no kind-count literal and needs no
   change.

### 2.2 Generator commands and outputs

Run from the repository root with the project Python, after the Lead releases
the build slot:

```text
python tools/slforge-nextgen/generate_contracts.py
python tools/slforge-nextgen/generate_contracts.py --check
python tools/slforge-nextgen/validate_contracts.py
python tools/slforge-nextgen/contract_identity_gate.py
pwsh -NoProfile -File tools/slforge-nextgen/validate.ps1
```

These commands modify/produce only the following tracked outputs:

| Command | Output | Expected at 358 |
| --- | --- | --- |
| `generate_contracts.py` | `slforge/nextgen/SLForge.NextGen.Contracts/Generated/GeneratedEventContracts.g.cs` | `EventKind` enum 1..358; 682 descriptors; ByRoute still 83 |
| `generate_contracts.py` | `crates/slforge-nextgen-contracts/src/generated.rs` | enum 1..358; `EventKind::ALL` length 358 |
| `generate_contracts.py` | `crates/slforge-nextgen-contracts/src/lib.rs` | regenerated unchanged-in-identity Rust view |
| `generate_contracts.py` | `slforge/nextgen/contracts/event-identity.golden.json` | counts: events 682, allocatedEventKinds 358, routes 83, publicMethods 84, implemented 2; `catalogOnlyCount` 324 |

Do not hand-edit any of the four generated outputs. The validator's
generator-equality check (lines 534-548) is the drift guard. The generated
files remain the only executable contract surface; the mandatory C#/Rust
identity gate covers all 682 descriptors.

### 2.3 Tests and docs that need additive updates

- `slforge/nextgen/SLForge.NextGen.Tests/ContractParityTests.cs`: the current
  tests **do not fail at 358** — they assert 682 events, 2 implemented, damage
  kinds 5 and 78, the frozen 1..77 range, and the golden implemented set. They
  do not assert a 78-kind total. Add coverage for:
  - generated `EventKind` has 358 defined values and enum 1..78 is unchanged;
  - 358 descriptors have an EventKind;
  - 83 descriptors have a route (and 81 allocated descriptors have route +
    method + aliases);
  - 277 allocated descriptors have no route and are not implemented;
  - exactly 3 new kind-bearing descriptors were previously routed.
  Do not change the 682, 2-implemented or frozen-Kind assertions.
- No NextGen runtime descriptor test asserts a 78-kind count or iterates all
  kinds. `EventCatalog.Count` and `EventCatalog.Implemented.Count` remain 682
  and 2. Generated lookup by EventKind grows from 78 to 358 entries, but no
  route/handler is derived from that lookup.
- `slforge/tests/SLForge.SDK.Tests/Program.cs` and
  `crates/sl-plugin-api/src/lib.rs` assert the SDK-level EventKind set
  (78 values, 1..77 + `AfterDamage=78`). They must **not** change: WP-0 does not
  modify the SDK or `sl-plugin-api` enums.

## 3. Does adding kinds alone activate a route or handler?

**No. The route count remains 83 and no handler is registered.**

The evidence is structural, not a runtime claim:

- In the contract, `eventKind`, `route`, `publicMethod`, `implemented` and
  route-handler registration are separate fields. The 280-event allocation adds
  only `eventKind`; 277 records keep `route=null` and `publicMethod=null`, and
  all 280 keep `implemented=false`.
- Three records already had routes (`AudioLogPlaybackStarted`,
  `FirearmAdsChanged`, `WaitingForPlayersEntered`). Giving them kinds does not
  create routes; the routed set is unchanged. The other two routed, kindless
  events stay null.
- `EventCatalog` is generated as data over the existing 682 descriptors. Its
  route dictionary is built only from non-null `route` values; the generator
  emits no route registration or handler for a new kind.
- The NextGen `EventBus` only supports BeforeDamage and AfterDamage. It rejects
  any other EventKind with "has no dispatch pipeline" (`EventBus.cs:139-150`);
  its args map has only those two kinds (`EventBus.cs:498-504`). Adding enum
  members does not widen that support.
- No Stage 4 gate or runtime-queue entry is added. S4-01's registered
  Before/After routes and all existing lifecycle/dispatch gates are unchanged.
  The 280 kinds become usable only after a later implementation/generic-dispatch
  increment adds route, method, handler and tests.
- The generated C#/Rust views expose lookup by EventKind, but no producer,
  native bridge, route table or `implemented` flag changes. The in-process
  runtime remains a two-kind surface.

Checks that must therefore pass both before and after the allocation:

1. `validate_contracts.py`: 83 routes; 83 unique routes; route and
   public-method baseline hashes unchanged; 277 kind-only descriptors;
   2 implemented; all route-bearing allocated events still have public methods.
2. `generate_contracts.py --check` + validator generator equality: golden
   `counts.routes == 83` and generated route dictionary is 83.
3. `contract_identity_gate.py`: no drift and no route/handler registration
   implied by kind-only descriptors. Its negative tests must still reject
   mutations.
4. `git diff` review: no new `route` or `publicMethod` value, no changed
   `implemented` flag, and no change to SDK / `sl-plugin-api` enum files.

## 4. Other hardcoded 78 surfaces (static sweep)

These were found with a repository-wide sweep. "Update at activation" means the
statement would be stale; historical review/baseline text may remain as a
point-in-time record.

| File | Hardcoded surface | At 358 | Action |
| --- | --- | --- | --- |
| `tools/slforge-nextgen/validate_contracts.py` | 1..78 contiguous, 78 allocated count, "all 78" structure, 79 next | fails | update as in §2.1 |
| `tools/slforge-nextgen/seed_contracts.py` | 78 constants and contiguous checks | would reset/reject | do not run; see §2.1 |
| `tools/slforge-nextgen/generate_contracts.py` | comment text "78 is the additive..." | stale comment only | update comments |
| `slforge/nextgen/SLForge.NextGen.Tests/ContractParityTests.cs` | EventKind 78/AfterDamage=78, 682 events, 2 implemented | still valid | add 358/83 additive coverage |
| `slforge/nextgen/SLForge.NextGen.Runtime/Events/EventBus.cs` | only two dispatchable kinds | remains correct | no change; new kinds intentionally unsupported |
| `crates/slforge-nextgen-runtime/tests/differential.rs` | `kind_token` matches Before/After with wildcard | still compiles | no change; only two kinds are in the differential trace |
| `crates/sl-plugin-api/src/lib.rs` | `EventKind::ALL` is `[EventKind; 78]` (SDK domain) | must stay 78 | do not regenerate this SDK enum |
| `slforge/tests/SLForge.SDK.Tests/Program.cs` | SDK enum numbers 1..78 | must stay 78 | do not change |
| `docs/NEXTGEN-CONTRACTS.md` | 78 allocated, enum 1..78, "every allocated event carries route..." | stale | update current-state/acceptance statements |
| `docs/nextgen/ARCHITECTURE.md` | banner "allocated EventKinds 1..78" | stale | update |
| `docs/nextgen/PROGRESS.md` | current counts (78 kinds, 83 routes) | stale | update |
| `docs/nextgen/PROJECT-STATE.md` | only additive 78 member description | incomplete | record 79..358 |
| `docs/nextgen/ACCEPTANCE.md` | R2/R3 current allocation counts and 78 claims | stale as current state | append an activation acceptance row; retain historical rows |
| `docs/nextgen/STAGE5-PLAN.md` | 78 allocated / 59 MVP counts | stale | update plan after activation |
| `docs/nextgen/STAGE5-WP0-EVENT-BATCH.md` | proposal/status and "existing 78" | planning record | append application evidence/status |
| `docs/nextgen/adr/ADR-WP0-DECISIONS.md` | "not applied yet" state | planning record | append applied record |
| `docs/nextgen/STAGE5-WP1-GENERIC-DISPATCH.md` | current 78 allocated baseline | stale baseline | update when that work is prepared |
| `docs/nextgen/STAGE5-PLAYER-ROLES-EFFECTS.md` | "14 of 78" / "other 64 identity-only" | stale if those 64 are in this batch | refresh the affected counts |
| `docs/nextgen/STAGE5-INVENTORY-WEAPONS.md` | "existing EventKind values 1..78" preservation note | still true for its scope | no change unless it is used as a current-state count |
| `docs/nextgen/reviews/INDEPENDENT-REVIEW.md` | historical 78-kind review | historical only | do not rewrite; add a new review artifact if needed |
| `docs/nextgen/AGENT-STATUS.md`, `TASK-BACKLOG.md` | historical status | historical | update status only if the Lead's process requires it |
| `docs/nextgen/DECISIONS.md`, `BUILD-SEQUENCE.md`, `HOST-INTEGRATION.md` | stage-2/stage-3 history and frozen 1..78 statements | historical | do not rewrite; add the WP-0 decision/acceptance elsewhere |

`contract_identity_gate.py`'s 78 is a deliberate negative-test mutation and is
not a current-state count.

## 5. Post-slot verification and rollback

### 5.1 Verification (Lead-owned, after the build slot is released)

Static, in this order:

```text
git diff --check
python tools/slforge-nextgen/generate_contracts.py
python tools/slforge-nextgen/generate_contracts.py --check
python tools/slforge-nextgen/validate_contracts.py
python tools/slforge-nextgen/contract_identity_gate.py
pwsh -NoProfile -File tools/slforge-nextgen/validate.ps1
```

Then, only under the normal heavy-compute rules and one at a time (not run for
this checklist):

```text
dotnet test slforge/nextgen/SLForge.NextGen.Tests/SLForge.NextGen.Tests.csproj
cargo test -p slforge-nextgen-contracts
cargo test -p slforge-nextgen-runtime
```

Acceptance evidence to capture: validator zero failures, generator `--check`
clean, identity gate clean with all negative drift mutations rejected, test
results, and a diff showing only additive `eventKind` values and the required
comments/validators/docs/tests. Expected counts are those in §1. Record the
actual `git rev-parse HEAD` and tool versions; **NOT RUN** is the correct status
for any command not executed.

### 5.2 Rollback

- Before commit: restore only the WP-0 activation paths from the pre-activation
  commit, then rerun `generate_contracts.py --check` and
  `validate_contracts.py`. Never hand-edit generated outputs to revert.
  The paths to restore are `events.v3.json`, the four generated outputs,
  `validate_contracts.py`, `generate_contracts.py` if changes were made, tests
  added for WP-0, and the docs updated for the activation.
- After commit: revert the single WP-0 activation commit (`git revert`). This
  removes the 280 kind allocations and regenerates/restores the 78-kind state;
  no route, handler, native registration or Stage 4 queue item needs unwinding
  because WP-0 creates none.
- The 79..358 numbers are append-only under ADR-WP0-01. Once an allocation is
  merged or published, do not reuse or renumber those values in a rollback
  variant; park the feature before publication or record the withdrawn values.
- `docs/nextgen/stage5/wp0-event-batch.json` and the ADR remain the planning
  record. Rollback must not delete them or rewrite their history.

## 6. Preconditions / escalation

- Reservation may be applied only by the Lead after the build-slot release.
- Validator and contract must be changed in the same change set; updating only
  `events.v3.json` makes validation fail and generator output stale.
- Updating only generated outputs without `events.v3.json` is drift and must be
  rejected.
- No child subagents are used for this task. No build/test/runtime commands were
  run while preparing this checklist.
