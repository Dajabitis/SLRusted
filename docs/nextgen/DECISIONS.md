# SLForge NextGen — Decisions

Decisions are local to the worktree. Contract changes that would alter public names must go through the contract validator and review.

## D-001 — Research baseline vs. implementation baseline

**Status:** Accepted for this increment.

Phase 1/2/3 Addendum v3 were produced at `0ec0ca93e071311803cf750ba1f230bd3febbe85`. The implementation base is `21c7007893e9b33ed832d0405c1264f962757b06`. The diff between them is two commits, touching only:
- `crates/sl-game/tests/lockers.rs`
- `tools/core-ci/source-candidates.json`

No SDK, event route, host, or CoreCLR file changed. The research conclusions and the 682 target catalog are therefore still valid inputs. If later commits diverge, this worktree must be re-checked before build acceptance.

## D-002 — Additive NextGen layer; do not rewrite the runtime

**Status:** Accepted for this increment.

Existing Rust Core, Greenfield Host, event channels, owner-thread admission and generation-safe handles are preserved. NextGen is added under `slforge/nextgen` (and two additive Rust crates). The damage vertical slice is a runtime-layer reference implementation; wiring it to the existing game ingress is a follow-up integration task, not a replacement of `BeforeDamageIngress`/`BeforeDamageEvent`.

## D-003 — One contract source and append-only identifiers

**Status:** Accepted for this increment.

`slforge/nextgen/contracts/events.v3.json` is the only hand-edited contract source. It carries all 682 Phase 3 target IDs and preserves the existing SLForge `EventKind` values 1..77 plus their routes/public methods. Events not yet allocated keep `eventKind: null`. `AfterDamage` receives the next stable value **78**; this is an additive allocation and no existing value is renumbered. Research-proposed names remain provisional. Generator output must match checked-in files; static identity validation is a build gate.

## D-004 — Decision model: canonical `IsAllowed`, pre-only mutation

**Status:** Accepted for this increment.

Only `pre` events may mutate proposals or veto. The canonical veto field is `IsAllowed=false`; `IsCancelled` is a read-only compatibility view. `post` and `state` payloads are read-only snapshots. A cancelled `BeforeDamage` must produce no world mutation and no `AfterDamage`. This matches Phase 3 Addendum v3.

## D-005 — Staged handler semantics

**Status:** Accepted for this increment.

A handler operates on a private staged copy. If it throws, its own staged changes (including a veto) are rolled back, the exception is isolated and reported, and dispatch continues. A successful veto is sticky across later handlers. The committed damage amount must pass validation (finite, non-negative, bounded, valid sentinel handling) and the entity/revision preconditions before commit. Handlers cannot mutate the committed post-event snapshot.

## D-006 — Deterministic handler order

**Status:** Accepted for this increment.

The research architecture (ADR-015) makes cross-plugin ordering **opt-in per event**. The NextGen damage events explicitly opt in to the global mode, so their order is independent of plugin load order: (1) handler priority descending, (2) stable generation/plugin ID ordinal, (3) subscription sequence. Other events keep per-plugin ordering and are not assumed globally order-stable. The existing SDK's ordering remains untouched. This satisfies the damage-slice requirement without introducing a hidden global guarantee for all events.

## D-007 — Revision and entity validity

**Status:** Accepted for this increment.

A damage action is bound to an entity generation token plus an expected entity revision. Commit is compare-and-swap: if the entity was unloaded/reused or the revision changed after validation, the operation fails with a typed `Stale`/`RevisionMismatch` result and no state change. Revisions increment only on a committed mutation. Cancelled or rejected operations do not advance them.

## D-008 — Owner thread and trusted in-process CoreCLR

**Status:** Accepted for this increment.

The owner-thread guard rejects calls from non-owner threads with a typed result instead of queueing or blocking silently. Exception isolation is a reliability guarantee, not a security boundary. Plugins are trusted in-process code; readonly snapshots are an API-contract and consistency mechanism, not an adversarial sandbox. This limitation must be user-visible documentation.

## D-009 — Generation-owned subscriptions and timers

**Status:** Accepted for this increment.

Every subscription and timer carries the owning generation ID and is revoked when that generation is disabled/unloaded, even if the plugin never disposes the handle. In-flight dispatch leases may complete, but no new handler acquisition is permitted after unload. Deferred work checks generation + `RoundEpoch` + explicit token validity before running. Only explicitly global work may outlive a round.

## D-010 — Build discipline during PB2 stabilization

**Status:** Accepted for this increment.

No `dotnet build/test`, `cargo build/test`, game/server start or resource-heavy operation is run now. Everything that needs compilation or execution is listed in `BUILD-QUEUE.md` with exact commands and acceptance criteria. Static Python/PowerShell validation is allowed. A "PASS" may only be reported for checks that really ran.

## D-011 — Rust/C# parity scope

**Status:** Accepted for this increment.

Both languages consume generated contract names and identifiers for all implemented events. The Rust crate mirrors the damage pipeline's observable semantics (validate, veto, immutable post, typed result, revision precondition) with its own tests. Full FFI/ABI integration is explicitly deferred; it must not be described as implemented.

## D-012 — Catalog name conflict is preserved, not smoothed

**Status:** Accepted for this increment (documented source conflict).

The Phase 3 catalog contains two distinct target IDs with names that collide case-insensitively: `SLF3.INVENTORY.DRY_FIRE_WEAPON.PRE` (`InventoryDryFiringWeapon`) and `SLF3.INVENTORY.DRYFIR_WEAPON.PRE` (`InventoryDryfiringWeapon`). Both are catalog-only and unimplemented. Per AC-REVIEW-02, the contract keeps both target records and their source names and records the collision as a documented source conflict. No stable public type is generated for either in this increment, so the collision cannot affect the C#/Rust API surface. Release naming must resolve the conflict in research before allocation.

## D-013 — Reentrant dispatch is bounded, not unlimited

**Status:** Accepted for this increment.

The C# event bus allows synthetic handlers and game formulas to call the damage pipeline reentrantly, but caps nested pre/post dispatch at **32** per bus. A pre dispatch that would exceed the cap invokes no handler, returns a typed failure (`OperationStatus.CallbackDepthExceeded`, `ErrorCode.CallbackDepthExceeded = 18`) and performs no commit/no post. A post dispatch that exceeds the cap happens after the commit; the committed result stands, the truncation is recorded on `DamageOutcome.PostDispatchTruncated`, and a diagnostic is emitted. This trade-off is deliberate: rollback of an already-committed native state is not attempted. `ErrorCode.OwnerThreadViolation = 19` is the separate off-owner code. Rust has no reentrant bus path by construction. The limit is a reliability bound against accidental recursion, not a security control under the trusted in-process model (D-008).

## D-014 — Dry-fire duplicate: preserve IDs, rename one provisional public name

**Status:** Accepted in Stage 2 (supersedes the "resolve in research" part of D-012).

The two target IDs remain: `SLF3.INVENTORY.DRY_FIRE_WEAPON.PRE` and `SLF3.INVENTORY.DRYFIR_WEAPON.PRE`. Source semantics identify the LabAPI operation as canonical: the first target keeps the public name `InventoryDryFiringWeapon`; the EXILED duplicate keeps its id and gets the source-qualified provisional public name `ExiledInventoryDryFiringWeapon`. This is the only publicName change in Stage 2 and applies to an unimplemented catalog-only event; every target id, EventKind, route, publicMethod, alias and implemented flag is unchanged. The old research name cannot be kept as an alias because aliases are compared case-insensitively and it folds onto the canonical name. The validator enforces the Stage 1 baseline for all no-drift fields plus an explicit allowlist for this one change, and the strict generated C#↔Rust identity gate covers the new name. File record: `slforge/nextgen/contracts/events.v3.json`, `tools/slforge-nextgen/contract_identity_gate.py`, `docs/NEXTGEN-CONTRACTS.md`.

## D-015 — Stage 2 host bridge is proposal-only and opt-in

**Status:** Accepted for this increment (runtime NOT ACCEPTED pending builds/tests).

`SLFORGE_NEXTGEN_BEFORE_DAMAGE=1` makes the Greenfield `BeforeDamage` ingress dispatch the NextGen pre-phase through `ProposalOnlyBeforeDamageBridge` instead of legacy SDK damage subscribers. The bridge returns a proposal; native applies damage once. It does not own an HP store, does not call a mutating `IDamageWorld`, and never emits `AfterDamage`, because the native side has no post-apply callback that could supply authoritative post state. With the flag unset the legacy path is unchanged. With the flag set but no NextGen handlers registered, the native seed is returned unchanged and legacy damage handlers are skipped; production enablement is not authorized until a NextGen plugin-handler host is wired. This only partially supersedes D-002: the pre-phase seam now exists, while actual commit/post integration and Rust FFI remain follow-up work requiring a native post hook and a separate ABI decision. File record: `slforge/nextgen/SLForge.NextGen.Runtime/Hosting/ProposalOnlyBeforeDamageBridge.cs`, host `Events/Player/PlayerNotifications.cs`, `Hosting/GameHost.cs`.
