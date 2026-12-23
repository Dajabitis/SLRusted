# Stage 3 — Damage Contract Completeness Audit

Status: **IMPLEMENTED + STATIC VERIFIED** for the contract surface (no build or
runtime test was run). This audit covers only the two executable identities:
`SLF3.PLAYER.DAMAGE.PRE` (`BeforeDamage`, EventKind 5) and
`SLF3.PLAYER.DAMAGE.POST` (`AfterDamage`, EventKind 78).

## Scope and outcome

The Stage 3 vertical slice requires a `BeforeDamage` proposal, an authoritative
native commit, and exactly one post-commit `AfterDamage`. The payload classes
already cover every required field, so **no additive field was added** and no
EventKind, route, public method, alias, ID or count changed. Passing data to the
native post-commit hook requires no additional **event-contract payload** field;
the native ingress and post-callback wire extension (D-017, additive ABI) is a
separate task-14 work item and does not change these C# contract payloads.

## Field audit

| Requirement | BeforeDamage (`BeforeDamageArgs`) | AfterDamage (`AfterDamageArgs`) | Verdict |
| --- | --- | --- | --- |
| `damageId` correlation | `DamageId` (constructor requires non-null) | `DamageId` (same string, passed by pipeline) | Present both sides |
| Victim | `Victim` (`EntityId`) | `Victim` (`EntityId`) | Present both sides |
| Attacker | `Attacker` (`EntityId`, may be `EntityId.None`) | `Attacker` (`EntityId`) | Present both sides |
| Original amount | `OriginalAmount` (immutable) | `OriginalAmount` (immutable) | Present both sides |
| Proposed amount | `Amount` (mutable plan; starts at original) | Not a separate field; the post event reports the authoritative applied amount | Present where needed |
| Applied amount | Not applicable before commit | `AppliedAmount` (authoritative committed amount) | Present post-commit |
| Damage type | `DamageType` (mutable) | `DamageType` (committed value) | Present both sides |
| Victim revision | Not applicable before commit; validation uses the expected revision in the request | `VictimRevision` (revision after commit) | Present post-commit |
| Killed | Not applicable before commit | `Killed` (true only when the commit killed the victim) | Present post-commit |
| Cancel semantics | `IsCancelled`, `CancelReason`, `Cancel(reason)`, sticky `IsAllowed`; first non-empty reason wins | No cancel surface; post event is immutable | Present where applicable |
| Failure semantics | Validation/commit failure produces a typed result and no post event | No post event on cancel/rejection/failure | Enforced by pipeline, not a payload field |

Source: generated payload types in
`slforge/nextgen/SLForge.NextGen.Contracts/Generated/GeneratedEventContracts.g.cs`.
The payload types are emitted by `tools/slforge-nextgen/generate_contracts.py`;
they are not duplicated in the Rust contract view, which carries event identity
metadata only.

### Why the post payload does not carry a second "proposed" field

`BeforeDamageArgs.Amount` is the proposal after handlers have run.
`AfterDamageArgs` intentionally reports `OriginalAmount` plus the authoritative
`AppliedAmount` (and the committed revision/killed state). A native commit may
clamp, absorb or otherwise alter the final proposal; once it commits, the
authoritative value is the applied amount, not the earlier proposal. Adding a
second proposal field to the immutable post payload would duplicate a value the
native commit already owns and would not be populated by the current pipeline
without an ABI/implementation change. No such field is required for the Stage 3
vertical slice.

## Pipeline semantics evidence

`slforge/nextgen/SLForge.NextGen.Runtime/Events/DamagePipeline.cs`:

- `BeforeDamageArgs` is constructed from the request with the generated
  `damageId` and original amount: `:219-224`.
- A sticky veto is returned as `OperationStatus.Cancelled` before any commit, and
  the post phase is skipped: `:261-276`.
- Commit rejection — including validation failure and `TryApplyDamage` failure —
  returns without raising `AfterDamage`: `:284-297`, `:312-335`.
- Only after a successful commit are `AppliedAmount`, revision and `Killed`
  taken from the commit result: `:337-341`.
- The immutable `AfterDamageArgs` is built from that committed state and
  dispatched exactly once: `:343-352`.
- A callback-depth failure on the pre phase returns before commit: `:245-259`.

`AfterDamage` dispatch is therefore a post-commit notification only; failure,
cancellation and rejection never synthesize it. This is the structural basis for
the "one accepted action = one commit = one AfterDamage" invariant in Stage 3.

## Native post-commit hook mapping

The D-017 native hook needs authoritative values only after a real commit. The
existing post payload provides all required inputs without a contract change:

| Native report (D-017) | `AfterDamageArgs` member |
| --- | --- |
| `damageId` | `DamageId` |
| applied amount | `AppliedAmount` |
| victim revision | `VictimRevision` |
| killed | `Killed` |
| victim/attacker | `Victim` / `Attacker` |
| original amount and type | `OriginalAmount` / `DamageType` |

C# must dispatch this payload and must not commit or manufacture it. Runtime
wiring remains Agent 2's scope and was not changed by this audit.

## Static test lock

`ContractParityTests.ContractParity_DamagePayloadsCoverTheStage3VerticalSlice`
in `slforge/nextgen/SLForge.NextGen.Tests/ContractParityTests.cs` constructs both
payload classes, checks the full field set, checks the pre-side mutable proposal
and cancellation state, and checks the post-side immutable committed fields.
The test is **IMPLEMENTED**, not executed in Stage 3 (no build/test permitted).

## Non-goals and carried-forward items

- No mass implementation of the other 680 identities.
- No new non-damage executable event.
- No EventKind, route, public-method, alias, ID, order or count change.
- No event-contract field change to the native ABI or Rust game-state ownership. The
  additive native callback wire for D-017 is owned separately by task-14 and is
  append-only; this audit does not approve or perform it.
- Runtime verification of the pre→commit→post sequence remains **NOT RUN** and
  **NOT ACCEPTED** until a separate build/test window produces attached output.

## Static evidence

- `python tools/slforge-nextgen/generate_contracts.py --check` — up-to-date.
- `python tools/slforge-nextgen/validate_contracts.py` — PASS (336 checks,
  0 failures, 0 warnings); strict identity gate and 16/16 negative drift
  mutations PASS.
- `powershell -NoProfile -ExecutionPolicy Bypass -File tools/slforge-nextgen/validate.ps1`
  — static PASS.
- No build, runtime test, game/server or network check was run.
