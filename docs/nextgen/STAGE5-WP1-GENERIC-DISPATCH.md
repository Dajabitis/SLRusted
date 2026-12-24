# Stage 5 WP-1 — Generic Typed Dispatch and Public Registration (Design)

- **Status:** PLANNED / DESIGN ONLY. Not implemented, not built, not runtime tested.
- **Task:** task-66 (design only). No source, wire, Sem or DX changes are made by this document.
- **Anchor:** `SLForge-NextGen` branch `feature/slforge-nextgen`, commit
  `aca9ece0f24f8b376fd8485a719dc1dc12684498` (checked 2026-12-23).
- **Runtime gate:** Stage 4 S4-01..S4-04 runtime evidence is NOT RUN and not
  ACCEPTED; Sem has not released the slot. Every runtime execution described
  below is **NOT RUN** until the Lead records both. This document makes no
  Stage 4 or Stage 5 acceptance claim.
- **Scope:** WP-1 of `STAGE5-PLAN.md`: "W0 Core dispatch" plus the public
  registration API it needs. Per-event payload ownership and per-route native
  ingress belong to the individual event waves and their owners.

## 1. Decision summary

1. Extend the existing `EventBus` generic subscription path into the one typed
   dispatch mechanism for every enabled kind. There is no second bus and no
   second handler registry.
2. Keep the two supported registration methods
   (`RegisterBeforeDamage` / `RegisterAfterDamage`) and their behavior. Add a
   typed `Register<TArgs>(EventKind, handler, priority, handlerName)` on
   `INextGenPluginRegistration`; the damage methods become compatibility
   forwarders over the same path.
3. Preserve all damage invariants for the generic path: deterministic handler
   order, private staged pre-payloads, per-handler rollback, sticky cancellation,
   immutable post/state snapshots, isolated faults, the shared dispatch-depth
   limit, generation-bound subscriptions and unload revocation.
4. Separate the two audiences. Plugins get the registration service only.
   Native ingress is triggered by a host-owned dispatcher that plugins cannot
   obtain; no public plugin API can forge a native event.
5. Enable nothing by default. An allocated kind is still `CatalogOnly` until it
   has all of: a generated payload contract, an args-kind registry entry, a
   real host ingress adapter and a host activation decision. This prevents the
   enum and catalog from pretending to be a working pipeline.
6. For the 59 allocated MVP kinds, reuse the existing event identities and
   routes. No new event kind or route is proposed by WP-1. Four pre kinds need
   a host proposal/decision adapter; three of those need a per-route
   decision-channel audit before activation. A failed audit moves that kind to
   the new-wire/ADR queue rather than silently extending a wire message.
7. Do not implement all 59 payload schemas in WP-1. WP-1 builds and proves the
   mechanism with a synthetic typed contract and with the existing damage
   kinds; each later wave adds its contract and ingress with its own evidence.
8. Native Rust remains the sole authority for game state. C# returns proposals,
   decisions and observations. A handler being invoked is never proof that an
   action was committed.

## 2. Current state this design builds on

| Fact | Evidence in the tree |
|---|---|
| Supported public service is obtained with `Context.Services.Get<INextGenPluginRegistration>()` and exposes only damage registration methods. | `SLForge.NextGen.Runtime/Hosting/NextGenPluginRegistration.cs:22-46` |
| `EventBus` already has a generic `Subscribe<TArgs>(IEventOwner, EventKind, handler, priority, handlerName)` and a type check. | `.../Events/EventBus.cs:128-197` |
| The generic path currently recognizes only `BeforeDamageArgs` and `AfterDamageArgs`. | `.../Events/EventBus.cs:498-504` |
| The damage pipeline performs staged clones, rollback of a faulting handler, sticky cancellation and immutable post args. | `.../Events/EventBus.cs:300-400`; `BeforeDamageEvent.cs`; `AfterDamageEvent.cs` |
| Dispatch entry points are bus-internal and owner-thread guarded when a guard is supplied. | `.../Events/EventBus.cs:274-298,347-370` |
| Each subscription is bound to a plugin generation and revoked on unload/reload. | `EventSubscription.cs`, `IEventOwner.cs`, `IEventRevocationBinding.cs`, `PluginGeneration.cs` |
| The host publishes the NextGen service only for an active NextGen route; absent service is the OFF behavior. | `ManagedNotificationSession.cs:31-59`; `GameHost.cs:40-67` |
| One host instance never switches NextGen/legacy pre handling while alive; the mode is captured at startup. | `GameHost.cs:36-67` |
| Runtime gates remain held. | `Night-Coordination/Locks/SLOT-STATUS.md`; `STAGE4-RUNTIME-QUEUE.md` |

This design changes the labels on the scaffold, not its guarantees. The current
generic `Subscribe<TArgs>` must keep its current damage behavior and exceptions.
Its "only Before/AfterDamage" error is replaced by availability-driven behavior
for enabled kinds, while a kind with no pipeline still fails closed.

## 3. Availability and contract model

### 3.1 States

`EventAvailability` is a public read-only query result, not an evidence label
and not a mutable switch:

| Value | Meaning |
|---|---|
| `Enabled` | The host has activated this kind's route, the generated payload matches the event kind, and registration/dispatch is available in this host instance. |
| `CatalogOnly` | The kind is allocated in the frozen `EventKind` enum (and normally in the catalog), but this runtime has no active typed pipeline or route. Registering throws. |
| `Unavailable` | No valid descriptor or no supported pipeline exists for the requested value. For undefined enum values the API also rejects the argument. |

`GetAvailability(kind)` must return `CatalogOnly` for the 76 allocated kinds
that do not yet have a pipeline; `BeforeDamage` and `AfterDamage` report
`Enabled` only when their host routes are active, matching the existing
`BeforeDamageAvailable` / `AfterDamageAvailable` properties.

The public `EventDescriptor.Implemented` flag and the evidence label
`RUNTIME VERIFIED` are not the same thing as `Enabled`. A descriptor may say
`implemented: true` while this host has the route off; a stage evidence label
never flips the runtime switch.

### 3.2 What enables a kind

A kind can become `Enabled` only when all of the following exist for the same
event kind:

1. A frozen `EventKind` value and `EventDescriptor` entry.
2. A generated public payload type with the contract's exact fields,
   mutability and phase capability.
3. An args-kind registry entry that maps the payload type to the kind and
   carries the generated clone/commit/cancel/immutability operations. This is
   the single place where a mismatch is detected.
4. A real host ingress adapter and a captured activation decision. The adapter
   must be reachable with NextGen enabled and must not synthesize state it does
   not have.
5. A legacy-compatibility composition decision for that route: either the
   existing legacy loop runs once under the same host path, or the route is
   explicitly NextGen-only under an owner-approved design. Silence is not a
   third option.

WP-1 may add the registry and synthetic test-only contracts to prove the
mechanism. It must not add 76 production payload types or enable any of the 76
unimplemented kinds. The catalog metadata is an inventory, not an activation
list.

### 3.3 Args-kind registry

`GeneratedEventRegistry` (internal) holds one generated `EventContract<TArgs>`
per implemented kind. The generated code is the only source of the mapping.
There is no reflection discovery and no runtime search through loaded types.

The contract adapter exposes, internally:

- `EventKind Kind`, `EventPhase Phase`, `bool Cancellable`, `bool MutableProposal`;
- a private-copy operation for pre proposals;
- `CopyFrom`/commit for accepted staged changes (mutable pre only);
- the sticky cancel state and first-reason operation (cancellable pre only);
- validation of the final proposal (delegated to the contract's validator);
- the args type used by the public generic surface.

Registration validates `typeof(TArgs)` against this registry and throws
`ArgumentException` on mismatch, as the current `Subscribe<TArgs>` does. It does
not try to coerce, reflect or adapt an arbitrary type. Public payloads are
generated POCOs, like `BeforeDamageArgs` / `AfterDamageArgs`; helper contract
types stay internal.

## 4. Public API surface

All signatures below are design sketches. Implementing them is a separate,
reviewed change after the runtime gate.

### 4.1 Plugin-facing registration

`INextGenPluginRegistration` gains:

```csharp
public enum EventAvailability
{
    Unavailable = 0,
    CatalogOnly = 1,
    Enabled = 2
}

public interface INextGenPluginRegistration
{
    // Existing availability flags and damage methods remain.
    EventAvailability GetAvailability(EventKind kind);

    IDisposable Register<TArgs>(
        EventKind kind,
        EventHandler<TArgs> handler,
        int priority = 0,
        string? handlerName = null)
        where TArgs : class;

    // Existing methods, preserved:
    IDisposable RegisterBeforeDamage(EventHandler<BeforeDamageArgs> handler, int priority = 0, string? handlerName = null);
    IDisposable RegisterAfterDamage(EventHandler<AfterDamageArgs> handler, int priority = 0, string? handlerName = null);
}
```

Rules:

- `Register<TArgs>` is the only generic entry. It validates kind/payload
  correspondence, owner liveness, non-disposed service and route availability,
  then returns an `IDisposable` revocable handle.
- Null argument, type mismatch and an undefined/unsupported kind are programmer
  errors and keep the Stage 4 exception convention:
  `ArgumentNullException`, `ArgumentException`,
  `NotSupportedException` (no pipeline) or `InvalidOperationException` (route
  not active / service disposed), as appropriate. No exception is swallowed
  into a false success.
- `RegisterBeforeDamage` and `RegisterAfterDamage` keep their current names,
  parameters, return type and exceptions. Internally they call the generic
  registry with their fixed kind. Existing tests and real plugins must not need
  changes.
- Disposing a handle is idempotent and removes only that subscription. Host
  generation retirement still revokes every subscription of that generation
  even if the plugin never disposes its handles.
- The service instance remains per plugin generation. It must not expose
  `EventBus`, the host, a dispatch method or a way to enumerate other plugins.
- The handler is synchronous. Asynchronous continuation is out of scope; a
  deferred action must be scheduled through the generation-owned scheduler, not
  by capturing a callback beyond unload.

`Context.Services.Get<INextGenPluginRegistration>()` keeps its current meaning.
The service is absent while NextGen is OFF; a plugin that only uses generic
registration must therefore check/obtain the service in the supported way and
must not reflect for a fallback.

Adding members to a published interface is source-breaking for any independent
implementer, even though plugins are only consumers of this host-owned service.
The interface is not meant to be implemented by plugins. All in-tree host and
test implementations must be updated in the same change as the interface, and
the migration note must state that no third-party implementation of
`INextGenPluginRegistration` is supported. A separate typed successor interface
would avoid even that source break but would add a second service lookup; WP-1
prefers one service with additive members because the host is the sole
implementer. This choice is recorded for the Lead's API review.

### 4.2 Host-facing typed dispatch

Dispatching is host-owned. The design adds a host dispatcher in the NextGen
runtime/host boundary with this shape (name illustrative):

```csharp
public sealed class EventDispatchContext
{
    public EventKind Kind { get; }
    public RoundEpoch Epoch { get; }
    public long NativeSequence { get; }
    public string? CorrelationId { get; }
}

public sealed class EventDispatchResult<TArgs>
{
    public EventKind Kind { get; }
    public EventPhase Phase { get; }
    public TArgs Args { get; }
    public bool Cancelled { get; }
    public string? CancelReason { get; }
    public bool DepthExceeded { get; }
    public IReadOnlyList<HandlerInvocation> Invocations { get; }
    public IReadOnlyList<EventFault> Faults { get; }
}

public OperationOutcome<EventDispatchResult<TArgs>> Dispatch<TArgs>(
    EventKind kind,
    TArgs args,
    EventDispatchContext context)
    where TArgs : class;
```

- The dispatcher is obtained by the Greenfield host composition, not published
  as a plugin service. It is not the `EventBus` itself.
- `Dispatch` never invokes native state or commits anything. It returns the
  handler decision/report. The native ingress applies its own commit once.
- Handler faults are captured in `Faults` and do not make the whole dispatch
  throw. A dispatch that ran to completion may still report
  `OperationStatus.Applied` with `Cancelled` set for a veto encountered along
  the way: a proposed veto is a valid decision, not an infrastructure failure.
- Depth exhaustion, wrong-thread admission, stale epoch, invalid final proposal
  and missing/unavailable route are typed non-success outcomes. They never
  manufacture a `Cancelled` value or an "applied" result.

### 4.3 Dispatch result semantics

| Situation | `OperationStatus` | Value / native effect |
|---|---|---|
| Dispatch completed, no veto | `Applied` | `Args` is the final proposal or the immutable snapshot; native applies/continues its own logic. |
| Pre handler veto accepted (cancellable contract) | `Applied` | `Cancelled = true`, first reason retained; native must not commit. This is a successful decision, not an exception. |
| One or more handlers threw | The dispatch outcome can still be `Applied` | Faults are recorded and isolated. Pre: only non-faulting handlers' changes survive. Post: the commit is untouched. |
| Owner-thread admission failed | `Rejected` | No handler invoked; native proposal unchanged; record an owner-thread diagnostic. |
| Dispatch recursion limit exceeded | `CallbackDepthExceeded` | No handlers invoked past the limit. Pre: no commit. Post/state/lifecycle: the already occurring game fact is not rolled back; report truncation. |
| Epoch no longer current | `Stale` | No handler invoked; deferred/round-scoped work does not cross a round. The host obtains the error from the dispatch result, never by re-dispatching. |
| Final proposal fails generated validation | `ValidationFailed` | Native keeps its seed/current value; no partial accepted proposal; the report contains the failing detail. |
| Kind not enabled, or adapter unavailable | `Unsupported` (or `NotFound` where the existing contract vocabulary is more exact) | Native keeps its own path; no handler receives an event that has no real pipeline. |

`OperationStatus.Cancelled` is not used for a normal pre veto. That status
means the operation itself was cancelled; using it for a handler decision would
make a successful veto indistinguishable from a failed dispatch. The host
must read `Value.Cancelled`, not just `IsSuccess`.

`OperationResult` remains the command-path type. Dispatch returns an
`OperationOutcome<T>` because every terminal status, including a veto, carries
the typed decision report. There is no fake success value and no null value for
a completed dispatch.

## 5. Generic dispatch semantics

### 5.1 Handler order and reentrancy

The generic path uses the same total order as `EventBus.CompareEntries`:
priority descending, plugin id ordinal ascending, generation ascending,
subscription sequence ascending. It snapshots the ordered entries before
invoking any handler, so a handler that subscribes or disposes during dispatch
does not mutate the currently iterated list. Added handlers become eligible for
later dispatches; revoked/inactive owners are skipped even if they were in the
snapshot.

The dispatch-depth counter is shared across all event kinds and across generic
and damage dispatches. A depth of 32 is the existing limit; it is not reset per
kind. If an inventory handler synchronously triggers a damage handler which
triggers another event, all three levels count toward the same limit. This
closes cross-kind recursion loops at the same boundary the damage slice already
uses. A pre-depth failure means no commit; a post/state/lifecycle depth failure
is reported but the native fact that already occurred is not reversed.

### 5.2 Pre proposals

For a contract with `MutableProposal = true`:

- The caller's `args` is the baseline. Every handler receives a fresh private
  clone of the current accepted baseline.
- A handler's changes, including a cancellation, become visible only after the
  handler returns normally. A throwing handler's staged copy is discarded,
  rolling back its changes and any cancellation it requested.
- Each accepted change merges into the baseline before the next handler sees
  it. Cancellation is sticky: a later handler cannot un-cancel, and the first
  non-empty reason wins. The current damage behavior of continuing through the
  remaining handlers after a veto is preserved; final native code must still
  treat the proposal as a no-commit.
- The baseline is published to the caller's object at the end of dispatch.
- A cancellation surface exists only for contracts whose `Cancellable` flag is
  true. A non-cancellable pre kind such as `PlayerLeaving` is an observation
  dispatch: it must not gain a veto method merely because its phase is pre.

For a contract with `MutableProposal = false` (including read-only pre
observations and post/state snapshots), payloads have no public setters and the
bus passes the immutable instance. No generic staging/rollback machinery may
weaken that immutability.

### 5.3 Post, state and lifecycle

- **Post** is dispatched only after native commit, with authoritative values
  supplied by the ingress. It never runs for a vetoed or failed commit. A post
  handler cannot undo or change the committed state.
- **State** is an immutable snapshot of native state that changed. It has no
  veto or transition authority and must not synthesize a second state change.
- **Lifecycle** is an immutable host/round fact. It is dispatched once per
  transition and is not replayed after a reconnect or generation reload. A
  plugin that is not yet loaded does not receive an earlier lifecycle event.
- Faults in these phases are isolated and reported; they do not abort the
  native game loop.

### 5.4 Epoch, sequence and deferred work

- Each dispatch carries the `RoundEpoch` pinned by the ingress. Mirrored
  round/connection events must use the epoch of the fact they describe, not a
  later epoch read after a concurrent round transition.
- A dispatch whose pinned epoch is no longer current returns `Stale` without
  invoking handlers, except that `RoundEnded` may be dispatched against the
  epoch that is still current while its native transition is completing.
  `RoundStarted` and `RoundRestarted` are dispatched only after the new epoch
  is installed. This rule is explicit per lifecycle route, not inferred from
  handler timing.
- Subscribers do not receive a scheduler through the event API. If a handler
  needs later work it uses the generation-owned deferred API, with its captured
  epoch and ownership token. Generation unload cancels that work; a round end
  invalidates round-scoped work. An event dispatch never revives an old
  deferred handle.
- `NativeSequence` and `CorrelationId` are provided for dead-letter/diagnostic
  correlation. They are not a global ordering guarantee across event kinds.

### 5.5 Global ordering is not introduced

WP-1 adds no cross-kind total order and no priority between different event
kinds. The documented per-kind order is the only ordering guarantee. The host
ingress's phase order (pre before commit, post after commit) remains the
authority. "One dispatch model" means one mechanism and one set of invariants,
not a new global event log.

## 6. Native ingress reuse and new-wire classification

### 6.1 Why reusing a route is a capability claim

All 59 allocated MVP kinds already have an existing SLForge route in
`events.v3.json`. That proves identity reuse, not payload completeness:

- A read-only route can carry enough state for a post/state/lifecycle
  observation, but only a payload audit can prove each field exists at the
  native call site.
- A pre route can be reused only if it can pass the managed proposal/veto back
  to the native owner before that owner commits. A route name in the catalog
  does not itself prove that a decision channel exists.
- The per-kind payload proposals from the A2/A3/A4 workstreams were not on disk
  at this design point. This document therefore defines the adapter boundary
  and classification rules, and does not invent payload fields.

### 6.2 Adapter classes

| Class | Meaning | Wire action |
|---|---|---|
| **A — adapter-only reuse** | The existing route and event identity are sufficient for a read-only dispatch, or for a pre event that has no cancellation/veto surface (`PlayerLeaving`). The host adds a typed adapter and a public payload; no new event kind or route. | Reuse existing route. No new event identity. Payload audit still required; a missing field cannot be invented. |
| **B — pre decision reuse** | A cancellable pre event needs the managed proposal and veto to return to native before commit, alongside any mutation. | Reuse route and identity. The adapter must prove the existing route carries the decision response. If it does not, the route is **New Wire / ADR required**, not enabled. |
| **N — new wire** | No existing route can carry the required data or decision. | New wire fields/route require an ADR, version bump and old-wire default, per `STAGE5-PLAN.md`. Not part of WP-1. |

### 6.3 Classification of the 59 MVP kinds

The join below uses `events.v3.json` for kind, phase, cancellability and route,
and `source/target-catalog.json` for `delivery_phase`. `target-catalog.json`
does not carry `event_kind`, so there is no independent per-kind catalog join
beyond this identity mapping.

- **A (55):** 46 post, 4 state, 4 lifecycle, and 1 non-cancellable pre
  (`PlayerLeaving`).
- **B (4):** `BeforeDamage`, `BeforeRoleChange`, `ConnectionOpening`,
  `BeforeCustomEffectApplied`.
- **N in this wave: 0**. However the three B kinds other than `BeforeDamage`
  are gated on the decision-channel audit in §6.1; failure of that audit moves
  them to N/ADR and they are not enabled in Wave 1.
- No new event kind or route is proposed for any of the 59.

`BeforeDamage` is class B because its pre decision/veto channel is the Stage 4
precedent already implemented in code (Stage 4 runtime is still NOT RUN).
`AfterDamage` is class A because it is post-commit and read-only. Their
inclusion here is a classification, not new Stage 5 implementation.

| Kind | Event | Domain | Phase | Cancellable | Existing route | Class |
|---:|---|---|---|---|---|---|
| 1 | `RoleChanged` | player | post | no | `RoleChanged` | A |
| 3 | `PlayerJoined` | player | lifecycle | no | `PlayerJoined` | A |
| 4 | `PlayerLeaving` | player | pre | no | `PlayerLeaving` | A |
| 5 | `BeforeDamage` | player | pre | yes | `BeforeDamage` | B |
| 6 | `BeforeRoleChange` | player | pre | yes | `BeforeRoleChange` | B |
| 7 | `PlayerDied` | player | post | no | `PlayerDied` | A |
| 8 | `PlayerHealed` | player | post | no | `PlayerHealed` | A |
| 9 | `EffectStateChanged` | effect | state | no | `EffectStateChanged` | A |
| 10 | `ConnectionOpening` | round | pre | yes | `ConnectionOpening` | B |
| 11 | `ConnectionOpened` | round | post | no | `ConnectionOpened` | A |
| 12 | `ConnectionClosed` | round | post | no | `ConnectionClosed` | A |
| 13 | `ItemPickedUp` | inventory | post | no | `ItemPickedUp` | A |
| 14 | `ItemDropped` | inventory | post | no | `ItemDropped` | A |
| 15 | `ItemSelected` | inventory | post | no | `ItemSelected` | A |
| 16 | `ItemRemoved` | inventory | post | no | `ItemRemoved` | A |
| 17 | `ItemUseStarted` | inventory | post | no | `ItemUseStarted` | A |
| 18 | `ItemUseActivated` | inventory | post | no | `ItemUseActivated` | A |
| 19 | `ItemUseCompleted` | inventory | post | no | `ItemUseCompleted` | A |
| 20 | `ItemUseCancelled` | inventory | post | no | `ItemUseCancelled` | A |
| 21 | `ShotFired` | inventory | post | no | `ShotFired` | A |
| 22 | `AttachmentChanged` | inventory | state | no | `AttachmentChanged` | A |
| 23 | `ReloadStarted` | inventory | post | no | `ReloadStarted` | A |
| 24 | `ReloadCompleted` | inventory | post | no | `ReloadCompleted` | A |
| 25 | `ReloadCancelled` | inventory | post | no | `ReloadCancelled` | A |
| 26 | `DoorInteracted` | facility | post | no | `DoorInteracted` | A |
| 27 | `ElevatorUsed` | facility | post | no | `ElevatorUsed` | A |
| 28 | `LockerToggled` | facility | post | no | `LockerToggled` | A |
| 29 | `RoundStarted` | round | lifecycle | no | `RoundStarted` | A |
| 30 | `RoundEnded` | round | lifecycle | no | `RoundEnded` | A |
| 31 | `WaveSpawned` | round | post | no | `WaveSpawned` | A |
| 32 | `WarheadStarted` | warhead | post | no | `WarheadStarted` | A |
| 33 | `WarheadDetonated` | warhead | post | no | `WarheadDetonated` | A |
| 35 | `GeneratorStarted` | facility | post | no | `GeneratorStarted` | A |
| 36 | `GeneratorEngaged` | facility | post | no | `GeneratorEngaged` | A |
| 37 | `TeslaShocked` | facility | post | no | `TeslaShocked` | A |
| 38 | `DecontaminationPhaseChanged` | facility | state | no | `DecontaminationPhaseChanged` | A |
| 41 | `AdminToyInteracted` | facility | post | no | `AdminToyInteracted` | A |
| 49 | `ThrowableThrown` | inventory | post | no | `ThrowableThrown` | A |
| 50 | `WarheadCancelled` | warhead | post | no | `WarheadCancelled` | A |
| 54 | `SpectatingTargetChanged` | player | state | no | `SpectatingTargetChanged` | A |
| 55 | `RadioToggled` | inventory | post | no | `RadioToggled` | A |
| 56 | `WarheadLeverToggled` | warhead | post | no | `WarheadLeverToggled` | A |
| 57 | `GeneratorUnlocked` | facility | post | no | `GeneratorUnlocked` | A |
| 58 | `GeneratorDoorToggled` | facility | post | no | `GeneratorDoorToggled` | A |
| 59 | `GeneratorActivationStopped` | facility | post | no | `GeneratorActivationStopped` | A |
| 62 | `RoundRestartRequested` | round | post | no | `RoundRestartRequested` | A |
| 63 | `RoundRestarted` | round | lifecycle | no | `RoundRestarted` | A |
| 65 | `GrenadeExploded` | inventory | post | no | `GrenadeExploded` | A |
| 66 | `JailbirdAttacked` | inventory | post | no | `JailbirdAttacked` | A |
| 67 | `JailbirdExploded` | inventory | post | no | `JailbirdExploded` | A |
| 69 | `WarheadPanelUnlocked` | warhead | post | no | `WarheadPanelUnlocked` | A |
| 71 | `DryFired` | inventory | post | no | `DryFired` | A |
| 72 | `MicroHidExploded` | inventory | post | no | `MicroHidExploded` | A |
| 73 | `MicroHidWindDown` | inventory | post | no | `MicroHidWindDown` | A |
| 74 | `BeforeCustomEffectApplied` | effect | pre | yes | `BeforeCustomEffectApplied` | B |
| 75 | `CustomEffectApplied` | effect | post | no | `CustomEffectApplied` | A |
| 76 | `CustomEffectRemoved` | effect | post | no | `CustomEffectRemoved` | A |
| 77 | `CustomEffectTicked` | effect | post | no | `CustomEffectTicked` | A |
| 78 | `AfterDamage` | player | post | no | `AfterDamage` | A |

The other 19 allocated kinds are P3.1 and outside the first wave. They remain
frozen enum values and `CatalogOnly`; they are not enabled by this design.

### 6.4 Per-route adapter contract

Each enabled route gets one host-owned ingress adapter, for example a typed
wrapper over the existing managed callback. Its responsibilities, in order:

1. Admit the native call on the owner thread if a guard is configured.
2. Pin the round epoch and capture diagnostic identity.
3. Build the generated payload from authoritative native fields only.
4. Run the one typed dispatch.
5. If the kind is pre, validate the final proposal and return the veto/mutation
   to the native owner **before** its single commit.
6. If the kind is post/state/lifecycle, dispatch after the native fact exists
   and never trigger another native write from the dispatch.
7. Report handler faults/truncation without making them look like native state.

The adapter does not pre-empt the legacy path. For bridge-compatible routes,
the host keeps its existing composition: run the NextGen dispatch and, in the
same managed path, run the legacy loop once with the resulting proposal. A
dispatch failure for a pre bridge follows the Stage 4 fallback policy: discard
the failed NextGen result, keep the native seed/current values and run the
legacy loop once so native still receives one coherent decision and commits at
most once. Post dispatches are additive after a successful commit and cannot
roll it back. The exact fallback for each new route is fixed in that route's
wave design; WP-1 does not silently choose a next-gen-only decision authority.

A plugin that retains a legacy subscription and also registers a NextGen
handler for the same concern will be invoked through both. This is intentional
and must be documented in migration notes; the host itself still runs each
system once. There is no hidden dedupe by handler name.

## 7. Lifecycle and ownership

### 7.1 Registration window

- The registration service is created for one active plugin generation and
  published only while its host session allows registration.
- A service that is disposed rejects new registrations with
  `ObjectDisposedException`. A subscription handle is idempotent under
  concurrent disposal.
- When a generation starts draining, callback admission closes. New
  registrations are rejected; in-flight callbacks are allowed to finish and
  unload waits for them. No handler can be invoked after the generation is
  unloaded.
- Registration is deterministic at the public boundary. A handler added during
  a dispatch is not invoked by that same snapshot; it is eligible on the next
  dispatch, provided the generation is still active.

### 7.2 Unload and reload

- Unloading a generation automatically revokes every subscription, handle and
  deferred callback owned by it, including subscriptions whose handles the
  plugin failed to dispose. Revocation is exact-once and does not depend on
  plugin cooperation.
- Reload creates a new generation id and a fresh registration set. A handler
  from the old generation never survives into the new one, and a new generation
  is never treated as the old owner even if the plugin id and name are
  identical.
- No static event singleton, static cache or unowned handler can be registered
  through this service. The native host does not proxy an unloaded generation's
  registration.

### 7.3 Owner-thread and failure boundaries

- Dispatch is synchronous and runs on the owner thread when an
  `OwnerThreadGuard` was supplied to the bus/dispatcher. Wrong-thread admission
  returns a typed `Rejected` result and invokes no handler.
- Handler exceptions are isolated and do not escape into the game loop. The
  bus keeps the accepted pre baseline and reports faults; for post it leaves
  the committed fact alone. Exception isolation is a reliability boundary, not
  a security sandbox.
- A faulting handler's subscription is not silently deleted. It remains
  registered (subject to the plugin lifecycle) and can fault again; the host
  reports the diagnostic. A malicious handler can still block or crash the
  process; untrusted code requires out-of-process isolation.

## 8. Migration path

1. **WP-1 unit proof:** Add the generic registry and synthetic test contracts;
   re-express the two damage channels on the generic path and prove behavior
   parity. No production event is enabled.
2. **WP-2 damage wave:** Move the existing pre/post damage path behind the
   generic dispatch driver. Keep the public damage methods and exact Stage 4
   semantics. This is the first real typed route, not a second damage pipeline.
3. **Per-domain waves:** For each event, reconcile the payload with the
   native route, add the generated payload and adapter, enable the route behind
   its activation decision, and add the per-kind tests. One representative
   vertical path per domain before scaling the table.
4. **Legacy migration for plugin authors:** Show the before/after mapping
   from a legacy handler to `Register<TArgs>`. Tell the author to retire the
   legacy subscription for the same concern; retaining both is an explicit
   double-delivery choice. Do not auto-rewrite plugin source.
5. **Deprecation:** Do not remove `RegisterBeforeDamage` /
   `RegisterAfterDamage` in Stage 5. Any future deprecation requires evidence
   that real plugin authors have migrated, plus a separate decision. There is
   no flag-day rename in this design.

The public method names in this design are additive. If a generated per-kind
convenience helper is added later (for example a compile-time mapping
attribute), it must forward to the same generic entry and must not create a
parallel registry.

## 9. Non-goals

- No new event kind, no new event route, no wire-format change. Any such
  change needs its own ADR and version handling under `STAGE5-PLAN.md`.
- No implementation of the 280 unallocated MVP identities or the 19 P3.1
  allocated kinds in WP-1.
- No generated payload classes for catalog-only kinds and no fake payloads to
  make the enum look complete.
- No reflection discovery, no host-internal access by a plugin, no
  test-only registration presented as production support.
- No async, parallel or fire-and-forget handler execution; no new cross-event
  ordering layer, global queue or event sourcing.
- No C# authoritative health/inventory/world store, no duplicate commit and no
  host-side event replay after reconnect or reload.
- No change to legacy subscribers' behavior while NextGen is OFF.
- No runtime execution or evidence upgrade while the Sem slot is held and
  Stage 4 runtime evidence is missing.
- No semantic overload of "post" as "after a veto"; no post dispatch on a
  failed/vetoed commit.

## 10. Staged test plan (all gates gated)

Every test below is **NOT RUN** at this design point. "Runtime" tests require a
Lead-recorded Sem release and accepted Stage 4 gates; they cannot be replaced
by synthetic tests.

| Stage | Scope | Must prove | Evidence label when executed |
|---|---|---|---|
| T0 | Static review of this design and current code | Signatures preserve Stage 4; 59-kind classification matches source; no hidden new wire. | STATIC VERIFIED (design only) |
| T1 | Unit tests, synthetic typed contract | Ordering tie-breaks; staged pre rollback; sticky first cancel reason; post immutability; per-handler fault isolation; depth limit across kinds; args/kind mismatch; registration during dispatch snapshot. | BUILD VERIFIED + unit evidence (when allowed and run) |
| T2 | Damage parity tests | Generic path matches every existing `BeforeDamage`/`AfterDamage` test; `RegisterBeforeDamage`/`RegisterAfterDamage` behavior unchanged; legacy OFF path unchanged. | BUILD VERIFIED (static test evidence only unless run) |
| T3 | Lifecycle tests | Generation unload auto-revokes; reload never leaks subscriptions; disposing service rejects new registration; no callback after unload; deferred scheduler work is stale across round/session and generation unload. | BUILD VERIFIED (test evidence) |
| T4 | Host composition tests | Service absent when NextGen OFF; route-specific availability; legacy loop once; no host double dispatch; bridge failure fallback uses native seed and one legacy pass; one host does not switch mode at runtime. | BUILD VERIFIED + host test evidence |
| T5 | Per-route contract tests | Payload fields match the native snapshot; pre decision reaches native before commit; post only after commit; vetos produce no commit; no synthetic state. | BUILD VERIFIED per route; RUNTIME VERIFIED only with T6 |
| T6 | Real runtime, Windows and Linux | Real plugins using the public registration service; one full vertical path per first-wave domain; capture process logs, OS, SHAs, counts and commands; old-wire/default-off run alongside. | RUNTIME VERIFIED only after evidence is reviewed; still not ACCEPTED until Lead records acceptance |
| T7 | Fault/conflict scenario in a real plugin host | Two owners with conflict order, cancel vs mutation, fault, unload/reload under load; no deadlock or surviving handler. | RUNTIME VERIFIED after evidence review |

Additional acceptance checks for WP-1 specifically:

- A kind with no contract/route cannot be registered or dispatched, even
  though its enum value exists and appears in the catalog.
- A pre event with `Cancellable = false` has no veto surface in its public
  payload and cannot produce a veto from a handler.
- A post/state/lifecycle args object cannot be mutated by a handler.
- A handler cannot obtain a dispatch gateway, the bus or another plugin's
  subscriptions from the service it receives.
- A stale epoch dispatch leaves the handler uninvoked, and no deferred handle
  becomes valid again after a round restart or a new server session.

The first real runtime target is not the full 59 kinds. It is one enabled
vertical path per first-wave domain (damage, inventory, facility, round,
effect, warhead), each with Windows and Linux evidence. The per-kind waves
then fill the rest of the table.

## 11. Open inputs and decisions

1. **WP-0 payload proposals.** A2/A3/A4's per-kind identity maps and payload
   proposals are not present as standalone files at this anchor. This design
   does not invent field names or mutability; each wave must supply them.
2. **Pre decision channels.** Verify the existing routes for
   `BeforeRoleChange`, `ConnectionOpening` and `BeforeCustomEffectApplied` can
   carry a managed veto/proposal back before commit. `BeforeDamage` already has
   the Stage 4 pattern; the other three are not proven by the catalog.
3. **Pre mutation policy.** `PlayerLeaving` is a non-cancellable pre event;
   its payload contract must say whether it has any mutable fields. Phase
   alone does not grant mutation.
4. **Lifecycle epoch placement.** `RoundEnded` dispatches against the ending
   epoch; `RoundStarted`/`RoundRestarted` dispatch after the new epoch is
   installed. This is a proposed rule and needs the native round owner's
   confirmation before implementation.
5. **Per-route activation flags and names.** These belong to each route's
   wave. WP-1 adds no new environment flag and no mass "enable all events"
   switch. Activation is captured at host startup, as in the Stage 4 damage
   route.
6. **Generic convenience overloads.** The generic `Register<TArgs>` is the
   required surface. Any compile-time helper is optional and must not change
   the error/availability semantics or introduce reflection.

## 12. Source anchors checked for this design

- `docs/nextgen/STAGE5-PLAN.md` — one dispatch model, wave order, evidence
  labels, public-only plugin access.
- `docs/nextgen/STAGE5-PLAYER-ROLES-EFFECTS.md:678-688` — generic
  `Register<TArgs>` proposal and preservation of damage methods.
- `docs/nextgen/STAGE5-WORLD-ROUND-SERVICES.md:178-202` — host registration and
  generic event surface.
- `slforge/nextgen/contracts/events.v3.json` — 682 identities; 78 allocated,
  59 MVP with an existing route; phase/cancellation fields used in the table.
- `slforge/nextgen/contracts/source/target-catalog.json` — 682 targets,
  `delivery_phase`; no `event_kind` field.
- `slforge/nextgen/SLForge.NextGen.Runtime/Events/EventBus.cs` — current generic
  subscribe stub, damage dispatch, ordering, depth, staged rollback.
- `.../Events/BeforeDamageEvent.cs`, `AfterDamageEvent.cs`, `EventFault.cs`,
  `EventSubscription.cs`, `IEventOwner.cs`, `IEventRevocationBinding.cs`.
- `.../Hosting/NextGenPluginRegistration.cs` — current plugin-facing methods
  and generation-bound registration.
- `.../Hosting/ProposalOnlyBeforeDamageBridge.cs` — proposal-only native-safe
  pattern and legacy compatibility composition.
- `.../Scheduling/RoundEpoch.cs`, `DeferredHandle.cs`, `DeferredScope.cs`,
  `DeferredToken.cs`; `.../Threading/OwnerThreadGuard.cs`.
- `slforge/greenfield/SLForge.Host.Game/Hosting/GameHost.cs`,
  `Runtime/ManagedNotificationSession.cs` — host activation, service
  publication and captured-mode behavior.
- `Night-Coordination/Locks/SLOT-STATUS.md` and
  `docs/nextgen/STAGE4-RUNTIME-QUEUE.md` — slot HOLD, runtime NOT RUN.

No build, test, native wire, plugin load or runtime command was executed for
this document. All implementation and runtime evidence items remain PLANNED or
NOT RUN.
