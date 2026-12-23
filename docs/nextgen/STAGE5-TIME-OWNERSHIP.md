# Stage 5 — Time, Cancellation and State-Ownership Matrix

- **Status:** PLANNED / DESIGN ONLY. Not implemented, not built, not runtime
  tested.
- **Task:** `task-71` (A1). Cross-cutting design for the Stage 5 contracts.
- **Baseline:** branch `feature/slforge-nextgen`, tree `772509c1`. WP-1 design
  is `e2fcde81`; the inventory payload proposal is `bde085e8`.
- **Gate:** Stage 4 S4-01..S4-04 runtime evidence remains **NOT RUN** and is not
  `ACCEPTED`; the Sem slot is still on HOLD. Every runtime statement below is
  **NOT RUN** until the Lead records both a Sem release and Stage 4 runtime
  acceptance. Nothing here changes a source contract, implements an event,
  allocates a route, or enables a kind.
- **Anchors:** [WP-1 generic dispatch](STAGE5-WP1-GENERIC-DISPATCH.md) and the
  Stage 5 domain maps A2 (player/roles/effects/damage), A3
  (inventory/items/weapons) and A4 (world/round/services).
- **Scope:** the 682-target catalog, including the 59 MVP allocated event kinds
  and the 19 P3.1 allocated kinds. The rules apply to any target that becomes
  enabled through WP-1; this document allocates no kind or route.
- **Meaning of "NOT RUN":** no build, test, native witness, game launch or
  benchmark is claimed by this document. `STATIC` means the cited source or
  design text was read at the baseline; it is not a runtime result.

This document fixes the cross-cutting rules that the per-domain maps and WP-1
leave implicit. Where a rule depends on a native fact that is not yet proved,
it is stated as a requirement or an open question rather than as implemented
behaviour.

---

## 1. Decision summary

1. **Native is the only writer.** Rust/native owns every authoritative game
   value and performs the one commit. C# handlers can only return a staged
   proposal or a veto; C# never stores authoritative health, inventory, role,
   round, world or warhead state.
2. **Separate identity from clocks.** Server tick orders simulation; a shared
   NextGen game clock drives deferred work; `RoundEpoch = (session, round)` is
   an identity, not a time value; real/UTC time is audit-only. No deterministic
   path reads the wall clock.
3. **One deferred queue per session.** Deferred work runs in ascending
   `(due tick, scheduling sequence)` order under the existing per-tick budget.
   Its semantics are already defined by `DeferredScheduler`; the host has not
   wired it yet.
4. **No implicit commit from timers.** A scheduled plugin callback is not a
   native write channel. It may read snapshots and schedule further work; any
   game action it requests must still pass through a native-owned command or
   ingress path with its own validation and commit.
5. **Cancellation is a decision, not a failure.** A cancellable pre handler
   vetoes through the sticky flag. At the **action** layer this is
   `OperationStatus.Cancelled` and no native state changes; at the **dispatch**
   layer the bus still completed and reports `Cancelled = true`. The two layers
   must not be conflated.
6. **Rollback is limited to staged arguments.** A faulting handler's private
   args are discarded. Accepted native or plugin side effects, logs, external
   calls and already-scheduled work are not rolled back by the bus.
7. **Generation owns everything it creates.** Subscriptions, handles, timers,
   snapshot-backed operations and registration lifetimes are bound to a
   generation; unload revokes them. Round-scoped work additionally captures
   the epoch.
8. **Keep the native death → spectator exception.** The existing native path
   skips `BeforeRoleChange` for that non-cancellable transition. It must not be
   made cancellable through a managed subscription.
9. **Epoch at the boundary.** A transition's pre event runs under the epoch in
   which it is decided; a veto installs no new epoch; a committed transition is
   announced after commit. `RoundEnded` belongs to the closing epoch and is
   followed by `EndRound()`. The remaining boundary cuts are open (section 7).
10. **A domain matrix decides by value, not by event count.** Section 6 names
    the native authority and the allowed C# role for each domain; A2/A3/A4
    supply the event-level detail.

---

## 2. Time model

### 2.1 Four distinct things

| Name | Owner | Purpose | Available today | Rule |
|---|---|---|---|---|
| Native server tick | Native simulation loop | Authoritative order of simulation, damage, item use, effects and round transitions | Assumed native; **not wired into the host's NextGen path** (A4) | The ordering authority for game facts. Do not infer it from a C# clock. |
| `IGameClock` tick | Host game-loop owner; currently created by `DeferredScheduler` when omitted | Due-time arithmetic for NextGen deferred work | `GameClock` exists; host does not reference it (A4) | Monotonic, injectable, never reads the wall clock. One shared instance per session, advanced only by the host. |
| Round epoch | Host/session owner through `RoundEpochSource` | Round identity, stale-work rejection, lifecycle binding | `RoundEpochSource` exists; host does not reference it (A4) | Identity `(session, round)`, monotonic. Not elapsed time and not a timer. |
| Real / UTC time | Native, logs, operator diagnostics | Audit, human-readable history, external I/O | Outside the deterministic runtime | Never used for handler order, due time, freshness, veto or commit. No wall-clock read in a deterministic path. |

**Round clock.** "Round time" is a derived value: the difference between the
current authoritative server tick and the tick at which the round was
committed, identified by the current epoch. It is not a fourth mutable clock.
A round-time snapshot service, if added, must report the native tick (or an
explicitly scaled native elapsed value) and the epoch; it must not create an
independent C# counter that can run ahead of the native round. **PLANNED.**

**Tick rate and duration conversion.** This document does not assume a tick
rate. A duration in real seconds is not safely convertible to ticks by a
plugin. If a public API accepts a duration, it must state whether the unit is
native ticks or real time and the native step that performs the conversion.
Until then, only tick-based scheduling is defined. **Open (U8).**

### 2.2 What the host must do per tick (proposed, not wired)

The host is the only caller allowed to advance the shared clock and the only
caller of `RunDue()`. A deterministic tick needs one documented phase order.
The proposed order is:

1. The host observes the native server tick `T` and advances the shared game
   clock to `T` (once; never backwards).
2. At the agreed phase of that tick, the host calls `RunDue()` for work due at
   or before `T`, respecting the scheduler budget.
3. The native simulation performs its work for `T`. Native ingress may dispatch
   pre events; committed facts dispatch post and lifecycle events.

The exact position of step 2 relative to native simulation and event ingress is
an open host decision (U1). It must be fixed once and stated in the host
contract, because moving it changes whether a deferred callback observes the
state before or after a native action at the same tick. Until that decision is
made, the order is **DESIGN**, not a guarantee.

A deferred callback is never a native commit. It runs synchronously on the
`RunDue()` thread. If it needs a game change, that change must go through a
native-owned action which can validate and commit it; the scheduler itself has
no world write path.

### 2.3 Ordering rules

- **Within an event kind:** handlers run by priority (descending), plugin id
  (ordinal ascending), generation and registration sequence. This is the
  WP-1/Stage 4 model; post events are read-only and cannot change the order of
  the native cause.
- **Between event kinds:** only native cause order is authoritative. No global
  cross-kind sequence is promised. A test must assert the native-relative
  order of lifecycle and state events, not a made-up C# order.
- **Deferred work:** ascending `(due tick, scheduling sequence)`. Entries that
  are rejected because they are cancelled, stale or invalid still consume the
  work budget. Repeating work re-arms from the tick observed on its run, with
  no catch-up burst after a clock jump.
- **Per-tick budget:** default 1024 dequeued entries per game-clock tick,
  shared by every `RunDue()` call at the same tick. It resets only when the
  shared clock advances. Remaining due work stays queued and runs later in the
  same order; the budget is a cost bound, not a queue-growth bound.
- **Depth:** the event bus shares a dispatch depth limit of 32 across kinds.
  A scheduled callback is not an event dispatch; it has its own generation
  checks. There is no corresponding per-callback reentrancy depth guarantee
  beyond the scheduler's nested-`RunDue` no-op.
- **Nested or concurrent work:** a nested `RunDue()` from a callback is a
  no-op. No plugin callback may start a second scheduling pass or a second
  dispatch loop.

### 2.4 Timestamps in payloads

This document does not invent a timestamp field. If a generated payload
declares one, the contract must state **which clock** it uses and **which
instant** it describes. The allowed meanings are:

| Field meaning | Value source | Rule |
|---|---|---|
| Event tick | Native server tick at the event's decision or commit instant | Serializable as an integer; comparison is by this tick plus native order, not by wall time. |
| Pre decision tick | Native tick at which the pre proposal was evaluated | Not proof that the action committed. |
| Post/commit tick | Native tick at which the authoritative change was committed | Must be captured from the committed native action, not from a C# callback's `now`. |
| Round identity | Current `RoundEpoch` at the relevant instant | A separate field from any tick; a raw numeric round is not enough. |
| Real/UTC time | Native or host audit source | Informational only. It never grants freshness, orders handlers, or extends a lease. |

Corollaries:

- A C# handler must not fill a payload timestamp from the wall clock. If native
  does not supply a tick, the field is absent rather than fabricated.
- A value used for freshness or stale rejection must be checked against
  generation, epoch and revision, not against a timestamp. Clocks are not
  capability tokens.
- For a pre/post pair, the post payload must come from a fresh committed
  snapshot; it must not reuse or patch the pre proposal object.
- Tick fields are treated as exactly as trustworthy as the native producer.
  Timestamps are not input to the dispatch ordering or the scheduler.

### 2.5 What a plugin may do, and what must be deferred

A handler is synchronous and runs on the owner thread inside the native action
or event dispatch.

**May do:**

- read the typed args and permitted read-only snapshots;
- change only contract-mutable fields on its private staged copy;
- request cancellation on a cancellable pre event;
- return promptly, exposing a veto reason through the contract control surface;
- schedule generation-bound follow-up work through a provided scheduling
  service, if and when that surface exists (**none exists publicly today**);
- emit plugin-local logs or local state, subject to section 4.4 (not part of
  transactional state).

**Must not do:**

- sleep, block, wait on a real-time timer, start a thread or use a raw
  `System.Timers`/`CancellationToken` wait as game logic;
- use `Task`/`async` continuations to resume a handler after unload. Dispatch is
  not async and has no awaitable completion point;
- hold a native entity, object or engine reference after the callback returns;
- read or mutate native memory, dispatch the NextGen bus, emit a native event or
  apply a game change directly;
- use a wall-clock deadline as the sole protection against a slow handler. A
  handler that overruns stalls the tick; that is an incident, not a cancellation
  mechanism.

If a plugin needs action after a delay, the supported model is: schedule a
generation/epoch-bound callback, then on that callback reread a native snapshot
and go through the normal native action path. Under the current static design,
the plugin timer surface and the native action path are **not yet exposed**.

---

## 3. Cancellation, rollback and commit

### 3.1 Kinds of "cancel" that must not be mixed

| Term | Meaning | State/commit effect |
|---|---|---|
| Pre veto | A cancellable pre handler sets the sticky cancel control. | No native commit for that action. Sticky; first non-empty reason wins. |
| Native cancellation of an action | The game itself decides not to perform an item use, reload, etc. | Observed as its own facts (for example `ItemUseCancelled`), not as a C# veto. Whether a pre wrapper exists is a route decision. |
| Handler fault | A handler throws. | Its staged copy is discarded; the dispatch records a fault. It is not a veto unless it also returned a committed staged veto. |
| Stale / expired | The generation, entity, world or epoch is no longer current. | The action is rejected before commit; no handler or no final proposal is accepted. |
| Generation unload | The plugin generation is being revoked. | No new callbacks; accepted managed proposals must not be replayed; state is native. |
| Timeout | A wall-clock deadline expiring. | **Not a defined cancellation mechanism.** The runtime has no dispatch timeout or deadline field. |

No timeout path may be added later without a host-level contract: a timer that
tries to cancel a running handler would race a native state change and cannot
undo side effects.

### 3.2 Pre → validate → commit → post

For a cancellable pre event:

1. **Ingress.** The native action provides an authoritative pre snapshot and a
   typed pre payload from its own point in the tick. It does not expose a raw
   mutable native reference.
2. **Dispatch.** The bus takes a committed baseline and gives each active,
   ordered handler a private staged copy. Handlers run to completion even after
   a veto; the cancellation is visible and sticky.
3. **Per-handler outcome.** A handler that returns normally has its staged copy
   merged. A handler that throws loses only its own staged copy: a veto or
   mutation it requested before throwing is discarded. Already-accepted changes
   of earlier successful handlers remain in the baseline.
4. **Veto.** If the baseline is cancelled, the action's managed outcome is
   `Cancelled`; native performs **no commit**. There is no post event, no state
   event, no lifecycle announcement and no epoch advance for the vetoed
   transition. The recorded reason is immutable.
5. **Final validation.** Without a veto, the host validates the final proposal
   and the native commit path repeats all handle, revision, epoch and value
   checks atomically at the point of commit. Passing dispatch validation is not
   itself a commit.
6. **Commit once.** The native owner applies the final values exactly once and
   produces the committed value/revision. A concurrent change, a failed
   precondition or a duplicate must return a typed non-success and must not
   trigger a post event.
7. **Post.** Only after that commit does native build an immutable committed
   payload and dispatch post/state events. Post handlers have no cancel or
   mutate surface. A dispatch depth failure or handler fault after the commit
   cannot roll the native fact back.

The Stage 4 damage pipeline is the reference: it checks a sticky cancel before
commit, reads the native snapshot again, calls the world commit once, and
returns `OperationStatus.Cancelled`/`ErrorCode.Cancelled` on a veto. Its post
phase is built from the committed result.

**Side effects are outside the rollback boundary.** The bus cannot roll back a
file write, a network call, a plugin field change, a log, or work already
scheduled inside a handler. Pre handlers should be pure with respect to
reversible proposal data; irreversible actions belong after a known commit (in
practice, a post handler or a separately authorized native command). A plugin
must not rely on the bus to undo its own effects.

### 3.3 Typed statuses: dispatch completion vs action outcome

There are two layers, and the same word must not be used for both:

- **Dispatch completion (host dispatcher):** did the bus finish and what did it
  decide? WP-1 defines this as `OperationOutcome<EventDispatchResult<TArgs>>`.
  `Applied` here means "dispatch ran"; it may carry `Cancelled = true`. It never
  means "the game action committed". Depth failure, wrong thread and stale
  epoch are typed non-successes at this layer.
- **Action/operation outcome (native pipeline):** did the action commit? This
  is the layer of `DamagePipeline` and command processing. A veto is
  `OperationStatus.Cancelled` with `ErrorCode.Cancelled`; it is not `Applied`.
  Only `Applied` or `Duplicate` are successes; every other value is a typed
  non-success that leaves state untouched.

The host must not collapse these into one ambiguous status. If an API returns
only one result, it must be the action outcome, and its cancellation must be
`Cancelled`. A dispatch-level `Applied` with `Cancelled = true` must never be
presented to a caller as "applied" or used as evidence that anything committed.

| Action outcome | When | State and event effect |
|---|---|---|
| `Applied` | Native commit succeeded exactly once. | State changes once; committed snapshot is immutable; post/state events may follow. |
| `Duplicate` | The action was already processed and its original result is returned. | No second commit and no second post event. |
| `Cancelled` | A cancellable pre event was vetoed and no later path changed the decision. | No state change; no commit; no post/lifecycle event. Non-success; carries the reason. |
| `Rejected` | An authority, owner-thread or rule check refused the action. | No state change; no commit; typed error. |
| `Stale` | The target handle/entity/world/epoch is invalid or no longer current. | No state change; no commit; do not retry against a reused id. |
| `RevisionMismatch` | The target is valid but the expected revision does not match. | No state change; caller may refetch and decide again; never auto-retry inside the bus. |
| `Expired` | The admitting round or generation is no longer current. | No state change; no commit; late work is not replayed into the next epoch. |
| `ValidationFailed` | Final payload or value validation failed. | No state change; the native seed/current value is retained. |
| `Unsupported` / `NotFound` | The action/kind is not available or the target does not exist. | No state change; no handler advertised a pipeline that does not exist. |
| `CallbackDepthExceeded` | Reentrancy limit was exceeded before dispatch. | Nothing committed, no post event; the already-occurring native fact is not rolled back for a post/state dispatch. |

**Veto is not an error path.** `Cancelled` is an expected, fully typed business
decision. It is not an exception, not an infrastructure fault and not a reason
to retry by redispatching. A handler fault is recorded independently in the
dispatch report. By itself it does not make the action `Cancelled`, because its
staged veto was discarded with its private copy. The action can still be
`Cancelled` when an earlier handler's accepted veto remains sticky. Native
cancellation of an action (section 3.1) is its own observed event and must not
be inferred from a bus `Cancelled`.

No `OperationStatus` value represents a timeout. None may be invented without
the host contract in U10.

### 3.4 Cancellation and the exact death → spectator exception

The existing native role-change path deliberately **skips
`BeforeRoleChange` when death transitions the player to spectator**. That
transition is non-cancellable. The catalog's generic "pre/cancellable" label
for `BeforeRoleChange` does not override this special case.

Consequences, all design constraints:

- Registering for `BeforeRoleChange` must not make the death → spectator path
  cancellable or mutable. The managed bridge must not manufacture a pre
  dispatch at that point, even if a subscriber exists.
- No synthetic "cancelled" role event is emitted for the skipped transition;
  there is no post/lifecycle event for a veto that did not happen.
- A plugin that must act before death cannot use `BeforeRoleChange` as its
  hook. The A2 map identifies a separate death pre boundary at the top of the
  death path; that hook is a structural change and is not implemented.
- The exception is a public contract fact. The API documentation for
  `BeforeRoleChange` (or the generated contract note) must say that the event
  is not raised for death → spectator and that the transition cannot be vetoed.
- A plugin may still observe death through the existing death/post observation
  path once that path is implemented. How a plugin observes the *skipped*
  role-change transition is open (U4).

This document does not make death cancellable and does not silently treat the
death path as a normal role change.

### 3.5 Epoch boundary

The epoch is part of every action decision and every round-scoped deferred
work item. The A4 map already fixes the principle: a pre event targeting a
transition runs under the epoch in which the transition is decided; if the
transition commits, the lifecycle event announces the new state; if vetoed, no
new epoch is installed. The following table records the required cuts and the
parts still awaiting one host policy.

| Boundary | Epoch for the pre decision | Epoch for the lifecycle event | Scheduler/epoch action |
|---|---|---|---|
| Round ending | Closing epoch | `RoundEnded` uses the closing epoch | Dispatch `RoundEnded`, then call `EndRound()`; work captured in the closing epoch is stale on the next scheduler pass. |
| Round starting | **Open (U2):** epoch in which starting is decided | New epoch for `RoundStarted` after the committed transition | Install the new epoch before announcing the new round; no old-epoch work carries into it. Proposed in WP-1. |
| Round restart | **Open (U2)** | `RoundRestarted` uses the new epoch | A committed restart advances identity; an old epoch cannot become valid again. |
| Waiting for players | **Open (U2)** | Rule not yet chosen | A4 requires one explicit policy, not a per-event guess. |
| Map generation | **Open (U2)** | `RoundMapGenerated` is the anchor for the new world generation | Publish the new world generation no later than that lifecycle dispatch; reject old map/entity handles. |
| Shutdown | Not a normal cancellation boundary | `RoundShutdown` is terminal for the session | Invalidate round and generation leases; no queued work from that session may follow. |

Rules that hold regardless of the open cuts:

- A vetoed transition installs no new epoch and must not leave a lifecycle
  event, a new world generation or a post event behind.
- `EndRound()` is called only after the closing round's `RoundEnded` fact (and
  its lifecycle dispatch) has been handled. Checking `Current` after `EndRound`
  must reject all round-scoped work captured for the closing epoch.
- A queued callback is stale when its captured epoch differs from the current
  epoch, even if its due tick has not arrived. It is never replayed under the
  new epoch. Only explicitly global work survives a round change.
- Closing a generation is independent of the round: unload revokes work
  immediately; starting a new round revokes round-scoped work even for a still
  active generation.

The exact pre-event epoch at starting/restarting is a host cut, not a managed
dispatch invention: the host knows which native round identity is current at
each native transition. No code in this task selects it.

---

## 4. Mutation and state ownership

### 4.1 Layers

| Layer | Examples | Authority | Lifetime and rule |
|---|---|---|---|
| Native authoritative state | Health, role/death/spectate, effect instances, item/ammo/durability, shot/reload state, world entities, round phase, generators, warhead, admin permissions and audit records | **Only writer** | Persists outside C#; changed only by a native commit. A C# object must not duplicate it. |
| Native commit/apply point | The single `TryApply...`/native transition after validation | **Only commit** | Called exactly once per action; repeat calls must be idempotent or rejected. No C# write path is added. |
| C# proposal stage | Per-handler private copy of pre args, merged into a baseline only on normal return | Transient, advisory | Discarded after dispatch or fault. It is not state, not a cache and not a reservation. It has no authority outside the native call that consumes it. |
| Read snapshot | Typed pre/post payloads, entity/world/round snapshots returned by a service | Read-only, **may be stale** | Bound to the handle generation, epoch and revision where the contract says so. A handle id alone is not proof of currentness. Never mutated or committed. |
| Plugin-local state | Plugin config, counters, UI data, caches, logs | Plugin only | Not game-authoritative. Must be generation-owned or invalidated on unload; must not be used to reconstruct authoritative HP/inventory/round state. |
| Legacy SDK-owned paths | Existing SDK item/custom-item and legacy loop paths | Unchanged for the legacy path | NextGen must not create a second store for the same value. Switching a route must not run both commit paths for one action. |

### 4.2 No double commit, no duplicate state

- **One value, one owner.** Health exists in native; the post `HealedAmount`
  or damage result is the native effective value. C# must not maintain a second
  HP counter, clamp calculation or "shadow inventory" that handlers read as if
  authoritative.
- **One action, one commit.** The pre pipeline proposes; the native owner
  commits once. The dispatcher must never call a world mutation. A retry or a
  duplicate delivery must be caught by revision/idempotency at the native
  owner, not by a second C# write.
- **One event pair, one commit.** A vetoed or failed action emits no post,
  state or lifecycle announcement. A duplicate callback must not emit the same
  committed fact twice; revisions and operation ids make this testable.
- **Read the world again at commit.** Validate against a fresh native
  snapshot at the commit point. A snapshot read during argument validation can
  be stale by the time the action is applied.
- **Snapshots are not permission.** A map/world, entity, generator, warhead or
  admin object reference must carry a current generation/revision check. An
  object id from a snapshot does not authorize a later commit.
- **No reconstructed authority.** A plugin may keep a cache for user
  experience, but a decision that changes game state must be based on the
  native pre payload or a fresh authoritative snapshot. On unload or epoch
  change, the cache is invalid.
- **Legacy compatibility.** With the NextGen route not active, the existing
  legacy path remains the single owner for that action. Once a route is active
  in the bridge, it must not also run the legacy managed mutation for the same
  action. The bridge's fallback path is a failure fallback, not a second commit
  in a successful action.

### 4.3 Domain ownership summary

The values, not the count of events, determine the owner. A2/A3/A4 contain the
per-event detail. The compact matrix in section 6 records the same split by
domain.

### 4.4 Side effects and generation state are not transactional

The bus's rollback guarantee applies to the staged argument copy only. Native
state is never rolled back by a handler fault after a commit. Plugin state
writes, log lines, network calls and scheduled callbacks performed in a pre
handler are not part of the native transaction and cannot be undone by a later
veto. A handler that needs those effects only after acceptance must derive that
behaviour from native post/commit facts or an explicitly authorized command,
not from a pre handler's own guess about whether the action will commit.

This is a contract constraint, not a security sandbox. The host does not claim
to prevent a plugin from running arbitrary code; it claims that no such side
effect is part of authoritative state or of the rollback guarantee.

---

## 5. Lifecycle, generation and revocation

### 5.1 Binding rules

| Resource | Bound when created | Revoked by | Required stale/freshness check |
|---|---|---|---|
| Event subscription | Registration on a generation | Generation unload/reload; explicit lease release | Owner generation active and subscription not revoked at dispatch; no callback for a dead owner. |
| Deferred callback | Schedule call captures generation, epoch and token | Unload, round end for round-scoped work, token invalidation, cancel or dispose | Pending handle, active generation, current epoch (for round scope), valid token at due time. |
| Snapshot/handle used by a pre proposal or command | At the call that consumes it | World generation change, round end, entity invalidation | Handle generation + current epoch + expected revision at commit; not just the id. |
| Service access | Service registration/binding | Generation unload | Service is unusable from a dead generation; a held object does not outlive its owner. |
| Task/async continuation | Not supported by dispatch | Unload cannot be made safe for an arbitrary continuation | Do not create one. Use only generation-bound scheduling. |
| Native ingress reference | During an active dispatch | End of dispatch/unload | Do not retain managed handlers or callbacks after unload; accepted proposals are not replayed. |

### 5.2 Unload and reload

- Unload prevents any **new** callback to the old generation. A callback already
  executing may finish; it must not revive the generation or register more work
  that outlives it.
- Pending generation-scoped timers are revoked by generation lease even if the
  plugin never cancels its handle. Their tombstones do not execute.
- A native action that was already admitted by a now-unloaded generation must
  not consume a managed proposal as an authority. If unload occurs before the
  native apply point, the proposal must not be replayed or treated as a live
  grant. The native action may continue under its own rules; it must not accept
  stale managed modifications. The exact host handoff is open (U5).
- Reload creates a new generation. A new subscription does not resurrect a
  previous lease, a previous epoch-scoped timer, or a callback captured by the
  old generation.
- A plugin must not explicitly dispose a generation it does not own, or force
  an old handle to resolve in a new generation. The host owns unload and
  reload.

### 5.3 Round and world generations

- `RoundEpoch` is `(session, round)` and is designed to be monotonic by session
  then round. A restart that reuses a numeric round must still carry a new
  identity if any earlier identity was retired; work from an old identity never
  becomes valid again.
- A new map/world generation is published no later than the committed
  `RoundMapGenerated` lifecycle dispatch. Old entity/world handles fail current
  generation checks and are not accepted by a pre commit in the new map.
- A round restart that regenerates the map must not let an entity handle from
  the previous world resolve. Long-lived server objects need their own explicit
  generation rule; an id alone is not proof of currentness.
- `RoundShutdown` is terminal for the session; it must not be followed by
  queued work from that session.

**Static defect observation — epoch monotonicity (not fixed here).**
`RoundEpochSource.BeginSession(session)` rejects only an id equal to the current
session and installs any other id, including a numerically older one.
`RoundEpochSource.Set` correctly rejects an older `(session, round)` pair, but
`BeginSession` performs no forward check. A host call with an older session id,
or a stale session identity, could therefore move the epoch backwards and make
work captured for the retired session current again. That contradicts the
monotonic premise above. This is a static reading of
`RoundEpochSource.cs`; the relevant passing tests call `BeginSession` only with
a higher id. It must be resolved before the host is wired to the epoch source.
Owner: lifecycle-scheduler/A6; tracked as U12. No code was changed by this task.

### 5.4 Owner-thread and dispatch reentrancy

- Public dispatch is host-only and runs on the owner thread; a wrong-thread
  call is `Rejected`, invokes no handler and does not change the native
  proposal.
- Handlers do not own the bus and cannot trigger a child dispatch. A nested
  dispatch attempt is bounded by the shared depth 32 and fails before handlers
  run past the limit.
- A post/state/lifecycle dispatch that exceeds depth or loses its generation
  has not rolled back the native fact that caused it. It can only report a
  truncated observation.

---

## 6. Domain ownership matrix

The columns are: native authority (values native owns and commits), C# allowed
role, cancellation surface, time/epoch binding and the unresolved questions
that block a route in that domain. Event counts and exact target names remain
in the domain maps; this is a value-ownership view.

### 6.1 Player, roles, effects, damage (A2)

| Aspect | Owner / rule |
|---|---|
| Native authority | Health and current HP, damage application and effective amount, death state, role assignment, spectate state, effect instances and their timers, revive/resurrect state. The native damage path is the single commit for health. |
| C# allowed | Cancellable pre proposals for the fields the contract marks mutable (for example damage amount/type), and pre gates for effect/role actions where the native commit boundary exists. Post/state events are read-only. A post `HealedAmount` is the effective native value, never a C# recomputation. |
| Veto | Cancellable pre veto only on its own action; sticky and no commit. A non-cancellable pre action (`PlayerLeaving`) exposes no veto. `AIM_WEAPON.PRE`-style pure observations in other maps are handled by their own domain. `BeforeRoleChange` cannot veto death → spectator (section 3.4). |
| Time/epoch | Per-effect `CustomEffectTicked` is a per-tick read-only observation and must be interest-gated so tick volume does not become a hot-path regression. Post/state payload ticks come from the native commit, not C#. Any effect timer is native-owned; a plugin cannot restart or suppress it except through a contract-defined pre surface. |
| Generation/world | Player/entity handles carry generation and revision. A stale entity cannot commit; revival must not resolve an old spectate/death handle in a new round. |
| Unresolved | How a plugin observes the skipped death → spectator role change (U4); the `PlayerDying` pre commit boundary (A2); `PlayerHitregApplyingDamage`'s engine object and ownership (A2); exact world-target handle model for shooting targets/windows (A2). |

### 6.2 Inventory, items, weapons (A3)

| Aspect | Owner / rule |
|---|---|
| Native authority | Item instances, stacks, ammo, durability, item use state, reload/aim/throw state, pickup/drop/transfer, weapon fire and hit results. A3 records 24 pre-proposal, 26 cancellable veto-only and 1 non-cancellable pre target; all post/state entries are read-only. |
| C# allowed | Return accepted replacement values for pre-proposal targets; return only veto/allowed for veto-only targets; read committed post/state snapshots. No C# inventory store, ammo mirror or item-lifecycle state machine. |
| Veto | Veto-only and pre-proposal targets veto their own native action and stop its mutation. `SLF3.INVENTORY.AIM_WEAPON.PRE` is non-cancellable and must expose no cancellation surface. Native-initiated cancellations (`ItemUseCancelled`, `ReloadCancelled`) are observations, not managed vetoes. |
| Time/epoch | Item-use/cancel/complete gates use the native pre commit point. Timed reload/use effects are native-owned. Any future tick-based item callback must declare a tick scope and be interest-gated; no new per-tick event is allocated here. |
| Generation/world | Item and owner handles are valid only for their generation/epoch. A drop/pickup/use admitted for a dead owner must not commit; custom-item SDK lifetime remains its own owner until a separate decision. |
| Unresolved | Native pre/commit result channel for the 51 pre targets (A3 F-05/D-04); cross-domain item/weapon hooks and one producer owner (A3 F-08); custom-item NextGen registration question (A3 D-07). |

### 6.3 World, round, services and lifecycle (A4)

| Aspect | Owner / rule |
|---|---|
| Native authority | Round phase and transitions, map and world generation, waiting/start/end/restart/shutdown, connections and player-session order, waves and decontamination, doors/generators, round-time facts. |
| C# allowed | Pre decisions only where the native transition has an inspectable proposal/commit point. Lifecycle and state are post-commit announcements only. C# does not start/stop/restart a round, advance an epoch, or publish a world generation on its own. |
| Veto | Every A4 pre target is cancellable if exposed, but a veto must suppress the complete dependent transition, including its lifecycle announcement. A map/round veto cannot mutate the prior round. |
| Time/epoch | Host feeds round transitions into one `RoundEpochSource`. `RoundEnded` is in the closing epoch; `EndRound()` follows it before old-round work is rejected. Waiting/map-generation and start/restart cuts are open (U2). Round time, if exposed, is derived from native tick/revision and current epoch, never an independent C# clock. |
| Generation/world | Adopt a world generation at map generation and reject old entity/world handles. A still-current service must not survive shutdown. The host must not retain stale managed handlers. |
| Unresolved | Exact epoch cuts (U2/U1); `RoundMapGenerated`/entity/world generation policy (A4 section 7.3); the two route-only event kinds (`AudioLogPlaybackStarted`, `WaitingForPlayersEntered`) (A4 open input 10); the deferred-work host alignment. |

### 6.4 Admin, warhead and cross-cutting authority (A4)

| Aspect | Owner / rule |
|---|---|
| Native authority | Admin permission checks, actor authority, admin operation state and audit records; warhead state, arming/detonation/timer and its effects; any game state an admin command changes. |
| C# allowed | Read-only admin/warhead observation and a pre proposal only if a native pre boundary carries an explicit authority check and audit point. There is no legacy fallback for these admin routes. No C# admin authority and no direct admin action dispatch from a plugin. |
| Veto | **Open (U7).** Whether a plugin may veto an admin operation is not decided. If allowed, the veto must be checked against actor authority and the audit ordering requirement before state changes. A veto must not leave an audit record claiming a commit. |
| Time/epoch | Admin audit timestamps are real-time audit data only; they do not order native dispatch. Warhead timers are native state; their epoch/round survival rule must be explicit. A round-end or shutdown action must not leave a pending warhead callback from the old epoch. |
| Generation/world | An admin operation admitted by a generation must not be committed by a stale managed handler. Permissions are rechecked at the native commit point, not cached in C#. |
| Unresolved | Admin authority/veto and audit ordering (U7); warhead object handle/generation lifetime; which admin targets are exposed at all. These remain blocked by A4's admin-authority input. |

---

## 7. Unresolved questions and owners

Each item is a decision, not a defect to be silently settled by code. Runtime
implementation stays blocked until the preceding Stage 4 gate is clear.

| ID | Question | Owner | Effect if unsettled |
|---|---|---|---|
| U1 | What is the exact shared `IGameClock` ↔ native server tick mapping, and at which phase of a tick does the host call `RunDue()` relative to native events? | lifecycle-scheduler (A4) with Lead/host | Deferred callbacks have no defined position relative to native facts; no timer acceptance is possible. |
| U2 | What are the exact epoch cuts for waiting, round start/restart and map generation? `RoundEnded` (closing epoch) and "pre uses deciding epoch" are fixed; the others need one policy. | lifecycle-scheduler (A4) and Lead | Wrong epoch can revoke valid work or admit old-period callbacks; lifecycle order cannot be tested. |
| U3 | Which payload fields need timestamps, what clock/instant do they represent, and does native supply them? | contracts-codegen (A2/A3 payload owners) with A1 | A C# timestamp would become a non-deterministic, non-authoritative field. |
| U4 | How does a plugin observe the skipped death → spectator `BeforeRoleChange`? Confirm the public contract note and the observation path. | contracts-codegen (A2) with A1 | A subscriber may assume it can veto death or miss the transition entirely. |
| U5 | If a generation unloads between a pre dispatch and native apply, does native continue with its seed or discard the action? The rule must rule out replay of managed proposals. | Lead/host with A1 | An unloaded generation could leave an accepted managed grant live. |
| U6 | Is the public timer/service surface for plugin follow-up work in Stage 5, and which native action path may a deferred callback invoke? | Lead/A1/host | Plugins have no supported in-game timer; no safe deferred action path exists. |
| U7 | May plugins veto/alter admin operations, and how is admin actor authority plus audit ordering enforced for all 23 admin targets with no legacy fallback? | lifecycle-scheduler (A4) and Lead | Admin routes cannot be exposed safely; audit may disagree with state. |
| U8 | Are public durations specified in native ticks or real time, and who converts them? What tick rate/round-time snapshot is authoritative? | lifecycle-scheduler (A4)/contracts-codegen with Lead | A plugin may schedule at the wrong rate, and time-based effects become non-deterministic. |
| U9 | Who owns engine-object handles (hitreg results, breakable world objects, custom items) and their generation rules? | contracts-codegen (A2/A3) | Raw engine references cannot cross the managed boundary safely. |
| U10 | Confirm there is no timeout-cancel operation; if a future host adds deadlines, which observable status and cleanup path applies? | Lead/A6 | A wall-clock race could abandon a handler while its native action continues. |
| U11 | Confirm how the two-layer veto result is exposed: action outcome `Cancelled`, dispatch report `Applied + Cancelled=true`, never one ambiguous public "applied" for a veto. | Lead/A6 with A1 | A caller could treat a vetoed action as committed based on the dispatch report. |
| U12 | `RoundEpochSource.BeginSession` accepts an older session id, allowing a retired epoch to become current again; confirm and fix the forward-monotonicity check. | lifecycle-scheduler with A6 | Stale round work could be admitted into a retired session; stale-work rejection cannot be guaranteed. |

The WP-1 design and this document agree on the underlying rule: a dispatch can
complete validly and still be a veto; the native action then does not commit.
The two layers exist to keep that distinction visible. A public surface must
identify which layer it reports.

---

## 8. Test requirements for future evidence

All tests below are **NOT RUN** at this design point. They become runnable only
after the Stage 4 gate and Sem slot release, and they require real host/native
wiring for the integration rows. The existing runtime scheduler tests are
evidence for the scheduler primitives only, not for Stage 5 integration.

| ID | Level | Required evidence |
|---|---|---|
| T1 | Static | Source/API audit confirms: only native commit paths exist; no C# world write; no wall-clock read in deterministic scheduling; handlers have no dispatch entry; interface additions are per WP-1. |
| T2 | Unit | A pre veto yields an action outcome `Cancelled`, no native commit, no post/lifecycle, and sticky reason; a dispatch report may still say `Applied` only at the dispatch layer. |
| T3 | Unit | Per-handler fault discards only its staged copy; a faulting veto does not stick; already accepted changes of earlier handlers remain; post has no rollback. |
| T4 | Unit | Cancellation does not prevent later ordered handlers from running; they observe the sticky state and cannot clear it. |
| T5 | Unit | Deferred ordering, budget and stale checks: due tick/sequence, carried-over work is not overtaken, stale epoch and generation never execute, repeating work does not catch up. |
| T6 | Unit | Generation unload between pre and commit: no new callback, no replay of the accepted managed proposal, and the native action's own outcome is explicit. |
| T7 | Integration | Real native action: veto leaves authoritative state unchanged; a post event exists only after a successful commit; duplicate delivery produces no second commit/post. |
| T8 | Integration | One tick with shared clock: a deferred callback at tick T, native facts at tick T and an event handler observe the documented order; no wall-clock dependence. |
| T9 | Integration | Death → spectator emits no `BeforeRoleChange`; a registered subscriber cannot veto death and receives no synthetic event; the supported observation path is recorded. |
| T10 | Integration | Round boundary: `RoundEnded` closes the epoch, `EndRound()` invalidates captured work, the next epoch’s events are correct, and a veto does not install a new epoch or announce a lifecycle change. |
| T11 | Integration | State ownership: one native HP/inventory/round value, no C# mirror; post values match the committed native value; maps/worlds reject old generations. |
| T12 | Integration | Fault/slow handler: one handler stalls or throws without corrupting other handlers, native state or the scheduler budget; no timeout-cancel occurs. |
| T13 | Manual/audit | A real plugin run records process logs, OS, command, SHAs, event counts and order; no synthetic or estimated measurement is reported as runtime evidence. |

Evidence labels remain: `PLANNED`, `IMPLEMENTED`, `STATIC VERIFIED`,
`BUILD VERIFIED`, `RUNTIME VERIFIED`, `ACCEPTED`, `FAIL`, `BLOCKED`, `NOT RUN`.
No row in T1..T13 is runtime-verified by this document.

---

## 9. Source anchors checked for this design

Static reading only; no build or run.

- `slforge/nextgen/SLForge.NextGen.Runtime/Scheduling/IGameClock.cs:3-19` and
  `GameClock.cs:6-20` — monotonic, injectable, no wall-clock read.
- `slforge/nextgen/SLForge.NextGen.Runtime/Scheduling/DeferredScheduler.cs:8-88`
  and `:360-` — ordering, validity, budget, catch-up and fault semantics;
  default budget 1024 at `:92`.
- `slforge/nextgen/SLForge.NextGen.Runtime/Scheduling/RoundEpoch.cs:8-38` and
  `RoundEpochSource.cs:6-97` — identity `(session, round)`, update methods,
  `EndRound()`/`BeginSession()`; `BeginSession` at `:63-75` is the U12 finding.
- `slforge/nextgen/SLForge.NextGen.Runtime/Events/EventBus.cs:50` — shared
  `MaxDispatchDepth = 32`; `:300-344` — staged dispatch and per-handler
  rollback; `:343-365` — post dispatch and depth truncation.
- `slforge/nextgen/SLForge.NextGen.Runtime/Results/OperationStatus.cs` —
  success is only `Applied`/`Duplicate`; `Cancelled` is a non-success with a
  typed error; no timeout status exists.
- `slforge/nextgen/SLForge.NextGen.Runtime/Events/DamagePipeline.cs:245-335` —
  veto returns `OperationStatus.Cancelled`, no so-far commit; the native commit
  is a separate single call; post is built only from that commit.
- `docs/nextgen/STAGE5-WP1-GENERIC-DISPATCH.md` — dispatch vs action result,
  handler order, availability, lifecycle, epoch proposal and native-adapter
  classification.
- `docs/nextgen/STAGE5-PLAYER-ROLES-EFFECTS.md:168-217` — single native health
  owner, death/spectator exception, death pre boundary, object-target and
  hitreg ownership.
- `docs/nextgen/STAGE5-INVENTORY-WEAPONS.md:77-78`, `:134-148`, `:210-230` —
  inventory pre/post split, native pre-commit channel, one producer per
  action, non-cancellable observation.
- `docs/nextgen/STAGE5-WORLD-ROUND-SERVICES.md:200-247` — gate, round epoch and
  world-generation rules, lifecycle emission and open cut decisions.
- `docs/nextgen/stage5/INVENTORY-PAYLOAD-PROPOSALS.md:40-54` — sticky
  cancellation and per-handler staged-copy semantics in the payload proposal.

## 10. Non-goals

- No implementation, source edit, contract edit, new event kind, new route or
  runtime change.
- No wall-clock timer, timeout-cancel, async handler model or new scheduler.
- No C# authoritative store, no duplicate HP/inventory/round state and no
  second commit path.
- No new epoch policy for the open cuts; this document only records the fixed
  rules and the owners for the open ones.
- No claim that Stage 4 or Stage 5 is accepted, verified at runtime, or ready
  for activation.
