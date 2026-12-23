# NextGen Host Integration (Stage 3 / D-017)

This document is the operator-facing contract for the Greenfield host's NextGen
`BeforeDamage` and post-commit `AfterDamage` integration. It is additive: the
legacy damage pipeline, legacy subscribers and the old wire prefix are unchanged.

## Activation flags

All flags are opt-in and default OFF. Values must be the exact string `1`.

| Flag | Read by | Effect |
| --- | --- | --- |
| `SLFORGE_NEXTGEN_BEFORE_DAMAGE=1` | Greenfield host | Activates the NextGen bridge and registers the production `legacy-compat` row. |
| `SLFORGE_PRIVATE_BEFORE_DAMAGE=1` | Native bootstrap + host | Captures the before-damage route and advertises the legacy `BeforeDamage` callback (unchanged). |
| `SLFORGE_PRIVATE_AFTER_DAMAGE=1` | Native bootstrap + host | Captures the additive post route and asks the native session to subscribe `AfterDamage`. |

NextGen pre-damage is ON only when the flag is set and activation succeeds. If
construction of the bridge/registry or registration of `legacy-compat` throws, the
host sets `GameHost.NextGenBeforeDamage = null`, reports the failure through the
diagnostic sink, and does not enter the NextGen route. The direct legacy path stays
in charge (fail-closed). In that state the host does not advertise
`BeforeDamageWithId` or `AfterDamage`, even if the private route flags are set.

The post route is ON in production only when all three are true: NextGen
pre-damage activated, `SLFORGE_PRIVATE_AFTER_DAMAGE=1` was captured into the route
set, and the host created its `NextGenAfterDamageDispatcher`. Otherwise
`GameHost.NextGenAfterDamage` is null, the `AfterDamage` callback is not offered,
and no native post report is produced.

The internal `ForTests` seam supplies routes directly instead of capturing the env
flags. Because dispatcher construction only checks "NextGen activated + AfterDamage
route bit" (GameHost.cs:66), `ForTests(BeforeDamage|AfterDamage,
activateNextGen:true)` and `ForTests(AfterDamage, activateNextGen:true)` both have
a live dispatcher and direct `GameNotifications.AfterDamage` dispatch. Only the
first advertises the v2 pre callback; the second offers `AfterDamage` without v2.
Production cannot reach the after-only shape because native startup refuses
`SLFORGE_PRIVATE_AFTER_DAMAGE=1` unless both appended callbacks were offered. The
env capture itself is therefore a review/native-startup concern, not a host-E2E
concern.

### Legacy compatibility

When NextGen is active the host runs, for each incoming damage event:

1. the NextGen proposal dispatch, then
2. the authentic legacy subscriber loop exactly once, using the proposal's amount
   and cancellation state.

The legacy loop runs even if the NextGen phase cancels the event (legacy subscribers
still observe the cancelled state), and even if the bridge fails. A bridge fault is
logged, the failed NextGen result is discarded, the original seed values are kept,
and the legacy loop still runs. A failure in the NextGen phase never skips legacy
subscribers and never adds a second native apply.

The native session remains the sole owner of HP, shields and damage application.
There is no C# health store, no C# commit and no second apply.

### Zero-handler ON

The production bridge always registers the `legacy-compat` adapter row. Therefore
`SLFORGE_NEXTGEN_BEFORE_DAMAGE=1` with zero plugin-registered NextGen handlers is
not a zero-handler host: the NextGen phase runs the adapter, then the legacy loop
runs. No `ON` configuration can silently bypass the legacy subscribers.

### Visible inventory and duplicate-registration caveat

`ProposalOnlyBeforeDamageBridge.HandlerInventory` and `RegistrationLog` expose every
registered NextGen handler and the `legacy-compat` row, including its kind and
registration source. The host logs each registration so duplicate invocation is
diagnosable.

A plugin that registers a NextGen handler **and** also keeps its legacy
`BeforeDamage` subscription will be invoked twice for the same event: once through
the NextGen phase and once through the legacy loop. That is an explicit,
intentional double delivery, not a host bug and not silently deduplicated. Plugin
authors migrating a concern must retire the corresponding legacy subscription.
The same guidance applies to a plugin loaded through both paths by deployment
configuration.

## Additive wire/ABI changes

Changes are strictly append-only in `experiments/greenfield-wire/wire.json` and its
generated outputs (Rust `wire.rs`, `provider.rs`, `notification_routes.rs`; C#
`Wire.g.cs`, `EventProvider.g.cs`). No existing record field or callback order was
moved, removed or reinterpreted.

- New record `BeforeDamageInputV2` (72 bytes) appends the `u64 damage_id` after the
  V1 fields. The pre ingress is exposed as the new callback
  `before_damage_with_id` at offset **672**.
- New record `AfterDamagePostV1` (96 bytes) carries the authoritative post-commit
  snapshot. The new callback `after_damage` is appended at offset **680**.
- The `Events` table grows from 672 to 688 bytes only when this tail is offered.
  Existing offsets (through `custom_effect_ticked` at 664) are unchanged.
- `EventKind::AfterDamage = 78` is appended in both `sl-plugin-api` and the C# SDK.
  It is read-only for handlers; it is emitted only by the native session.

No contract-major bump is required for existing consumers: the old prefix remains
valid and the new tail is capacity-gated. An older host negotiating a shorter
`Events` table simply never receives `BeforeDamageWithId` or `AfterDamage`, and its
existing `BeforeDamage` path remains valid.

### Native negotiation

The native bootstrap requests the new route when `SLFORGE_PRIVATE_AFTER_DAMAGE=1`.
If requested, startup requires a negotiated table of at least 688 bytes with both
`before_damage_with_id` and `after_damage` non-null. If the host cannot provide
that, startup fails explicitly; there is no silent downgrade. The old
`BeforeDamage` subscription remains valid and is preferred only when v2 is absent.
The managed host offers the two appended callbacks only when the table capacity is
at least 688 and NextGen pre-damage activation succeeded; `BeforeDamageWithId` also
needs the before route and `AfterDamage` needs the after route plus its dispatcher.
With NextGen OFF, the offer is cleared even if the private route flags are set.

## AfterDamage semantics

`AfterDamage` is an additive, read-only report. It is not a second application path
and cannot change the committed outcome.

- **Exactly once, after commit.** Native emits one event only after the real health
  write and side effects for an accepted `Outcome::Damaged` or `Outcome::Death`,
  including a fatal commit. It is never emitted for `Outcome::Nothing`, a cancel, a
  rejected/saved attempt, an invalid or zero-handler phase, or a failed application.
- **Never synthesized by C#.** The C# bridge does not emit `AfterDamage`. The host
  dispatches NextGen `AfterDamage` only from the native ingress using the native
  id and fields.
- **Fields.** `damage_id`: the non-zero admission id; `victim`/`attacker` and
  identity tuples captured at admission; `kind_tag`/`translation`;
  `original_amount`: the amount at native admission after native preprocessing and
  **before** any plugin `BeforeDamage` adjustment; `applied_amount`: the
  authoritative health + hume actually removed by the commit; `victim_revision`:
  the per-victim accepted-commit counter, incremented exactly at the accepted
  commit; `killed`: true only when an accepted fatal commit actually killed the
  victim.
- **Damage id.** The native session issues monotonically increasing, non-zero
  `u64` ids at admission. The id is preserved across cancellation and commit. The
  managed pre and post events use the same spelling:
  `native-dmg-` followed by the id as 20 zero-padded decimal digits
  (`GameIngress.NativeDamageIdText`). Direct-v1 hosts have no id; that path is
  unchanged.
- **Rejected kill.** A `Death` outcome whose `kill()` is refused does not advance
  `victim_revision`, does not set `killed`, and emits no post event.
- **Managed failure isolation.** The native commit is final before the managed
  callback runs. The dispatcher catches handler/owner-thread/depth faults and
  never throws into native, never rolls back, never retries and never applies
  again. A repeated damage id is suppressed by a bounded (4096-entry) safety-net
  guard; it is not the primary exactly-once mechanism. A missing route/dispatcher
  is reported as a host configuration fault, not as a failed damage.

`NextGenAfterDamageDispatcher` exposes the dispatch result for diagnostics/tests;
production callers ignore it because the native commit already stands.

## Testing seam

Host-level tests use the internal (IVT-visible) factory
`GameHost.ForTests(GameRouteOptions routes, bool activateNextGen = false)`. It
captures routes without a native services table and, with `activateNextGen: true`,
runs the production bridge and `legacy-compat` registration. Post ingress can be
exercised directly with `game.Notifications.AfterDamage(new AfterDamagePostV1 {...})`
or through `GameIngress.AfterDamage` after attaching an installed owner via
`ManagedEventOwner.BeginStart(token, game, new NativePluginCost())`. The unmanaged
ingress returns `HostError` when the route or dispatcher is off and `InvalidInput`
for a zero id or invalid ranges.

The route matrix exercised by the host E2E and seam tests:

| Seam configuration | NextGen objects | Advertised / dispatched |
| --- | --- | --- |
| OFF, `BeforeDamage|AfterDamage` routes | both null | no appended rows; real post ingress returns `HostError`; legacy pre still commits |
| ON, before route | bridge + dispatcher null | v2 at 672, no after; no dispatcher |
| ON, after route only | bridge + dispatcher | no v2; after-only advertisement; managed post dispatches directly |
| ON, before + after | bridge + dispatcher | both appended rows at 688; real v2 pre and native post work |

The after-only seam shape is reachable only by tests: native startup rejects an
explicit after request unless both appended callbacks were offered, and the env
capture that production uses is reviewed by native startup rather than by host E2E.

## Known gaps in this increment

Builds and tests were not run by the implementation agent under the task's
static-only constraint. The native happy-path/cancel/fatal test lives in
`crates/sl-game/tests/custom_items/damage_patch.rs`; route-off advertisement and
host dispatch tests belong to the testing-dx harness. See the Stage 3 review and
validation report for the exact commands to run when a build is permitted.
