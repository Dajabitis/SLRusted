# Stage 5 — Commands, Services and Snapshots for World, Round, Admin and Warhead

- **Task:** task-75 (Agent 4 `lifecycle-scheduler`)
- **Baseline:** `3fa654c4` on `feature/slforge-nextgen`
- **Status:** STATIC DESIGN PROPOSAL. Not implemented, not an API freeze, not
  approved for generation.
- **Evidence labels:** design review only. Builds, tests, runtime, native and
  acceptance: **NOT RUN**. No file in this document is runtime evidence.
- **Scope:** the 160 P3-MVP events in `world_props` (80), `generator` (17),
  `round_flow` (28), `server_admin` (23) and `warhead` (12), from the
  non-event side: typed plugin commands, services, immutable snapshots and
  scoped handles.
- **Out of scope:** event payload DTOs and event wire definitions, native wire
  and inbound ingress, route allocation, implementation, builds, and any
  promise about which events are enabled. Those belong to
  `docs/nextgen/STAGE5-WP1-GENERIC-DISPATCH.md`,
  `docs/nextgen/STAGE5-TIME-OWNERSHIP.md` and
  `docs/nextgen/stage5/WORLD-ROUND-PAYLOAD-PROPOSALS.md`.
- **Binding standards:** `docs/nextgen/adr/ADR-WP0-DECISIONS.md`
  (ADR-WP0-04/05 accepted at `75cc2859`), the host owner-thread rule in
  `STAGE5-TIME-OWNERSHIP.md`, and the command/revision primitives in
  `slforge/nextgen/SLForge.NextGen.Runtime`.

This document does not duplicate the time/ownership matrix. It cites that
matrix for epoch transitions, and it does not redefine the accepted event
cancellation fields.

## 1. Decisions in one page

| # | Decision |
|---|---|
| D-1 | Plugin-origin actions are a **typed capability service**, not a player/admin command router. They are callable only by a loaded plugin on the owner thread. Console, remote-admin, query and client-console callers reach them only through a plugin command that the host permission-checks first. |
| D-2 | Every action maps to a **currently public SDK game action**. No new game behaviour is proposed. New native reads or revisions required to expose the action safely are listed as API/native gaps, not silently assumed. |
| D-3 | Entity-target actions require an **exact revision precondition**. Creates and the whole-facility bulk action use scope and native validation because no target revision exists. |
| D-4 | Scopes use the **full round identity** and a **world generation**. The existing `CommandEnvelope.RoundEpoch` is a single `long`; it is not treated as the authoritative scope. A3's reviewed preference is to extend the envelope with one shared full-scope key that is validated and included in the processor cache key; an adapter-only fallback must scope-namespace command ids. See §7.2. |
| D-5 | Actions reuse `OperationResult`, `OperationStatus`, `OperationError`, `RevisionPrecondition` and the A3 command processor's idempotency rules. No new `OperationStatus` is introduced. Deferred native effects are represented by an **action receipt**, not by claiming the later effect happened. Under the accepted shared convention (O-16), `Applied` means handled/accepted and commit observation lives only in the receipt. |
| D-6 | No `INextGenAdminActionService`, no ban/kick/config/reload command and no SDK admin query are proposed. The 23 `server_admin` events are observations; admin authority remains the open U7 decision. Admin toys are world objects controlled by plugin capability, not by an admin permission. |
| D-7 | Cancellation follows ADR-WP0-05 exactly: sticky stored `IsCancelled`, first non-empty `CancelReason`, `Cancel(string? reason = null)`, writable `IsAllowed` only on catalog-marked pre events. Action-level `OperationStatus.Cancelled` is a different layer and does not expose those fields. |
| D-8 | Snapshots are immutable values, never authority. A reference remains usable only while its plugin generation, round, world generation and entity generation are current and, for writes, its revision precondition holds. |
| D-9 | Harness/platform time stays native. No new C# timer commits game state. Durations supplied to native actions (for example a room blackout) are forwarded, not scheduled in managed code. |
| D-10 | No action in this surface is published before the native read/commit, world-generation and veto-route gates in §11 are met. The table is a target design, not a claim of available API. |

## 2. Current public surface and exact gaps

### 2.1 Existing game actions that can back a typed command

The SDK is the source of truth for what plugins can already do. All line
references below are to this checkout at the baseline.

| Area | Existing public control | Existing public read | Exact gap for the typed surface |
|---|---|---|---|
| Round | `Round.TrySetLocked`, `Round.TryForceStart`, `Round.TryCancelEnding` (`slforge/SLForge.SDK/World/Server/Round.cs:12-16`) | `Round.State` (`Round.cs:11`), `RoundSnapshot` has `IsStarted`, `IsSummaryActive`, `IsLocked`, `ElapsedSeconds` | `RoundSnapshot` has no session, round, epoch, world generation or revision. The `Try*` calls return `bool` with no typed refusal or admission receipt. No typed NextGen service exists. |
| Respawn waves | `Respawn.TryRequestWave` (`Round.cs:32`) | `Respawn.Waves` (`Round.cs:30`), `WaveSnapshot` | No scoped wave identity/revision and no typed request result. No `Round`<->wave consistency guarantee under one snapshot. |
| Doors | `Door.TrySetOpen`, `TrySetLock`, `TryRepair` (`slforge/SLForge.SDK/World/Facility/Door.cs:84,93,109`) | `DoorSnapshot` (`Door.cs:6-14`), `Doors.List/TryGet` (`Door.cs:133-135`) | `DoorSnapshot` carries handle/component but no world generation or revision. Captured door state is explicitly stale after changes; `TryRepair` consumes the captured `DoorSnapshot` (`Door.cs:109,117`). `bool` cannot distinguish stale, rejected and not-found. |
| Rooms / lights | `Room.TrySetLightColor`, `TryBlackout` (`slforge/SLForge.SDK/World/Facility/Room.cs:105,114`) | `Room`, `RoomSnapshot`; `Facility.Rooms` (`Room.cs:133`) | No scoped room reference or revision. Blackout takes seconds and returns a light count; there is no typed result or generation check. |
| Generator bulk action | `Facility.TryEngageAllGenerators` (`Room.cs:142`) | No public generator state read | The method only forces all generators into the engaged state. There is no public read of generator state, no per-generator reference and no revision. A `GeneratorSnapshotRead` provider is still an unmet need from the payload work. |
| Elevators | `Elevator.TrySend`, `Elevator.TrySetDynamicLock` (`slforge/SLForge.SDK/World/Facility/Elevator.cs:32,35`) | No public elevator snapshot in the current SDK | No typed reference, no read of dynamic-lock/sequencer state, no revision. Proposed payload DTOs would need an accepted native read provider before this surface can expose them. |
| Intercom | `Intercom.TrySetState` (`slforge/SLForge.SDK/World/Facility/Intercom.cs:16`) | `Intercom.TryGetState` (`Intercom.cs:19`) | State is a read/write singleton without a scope or revision. It is a possible structure action, but it is not exposed by a typed service today. |
| Admin toys | `AdminToy.TrySetTransform`, `TrySetPrimitiveColor`, `TrySetText`, `TryDestroy`; `AdminToys.TrySpawnPrimitive` (`slforge/SLForge.SDK/World/Scene/AdminToy.cs:51,59,68,77,98,116`) | `AdminToySnapshot` (`AdminToy.cs:6`), handle plus transform only; kind/shape/colour/text are write-only (`AdminToy.cs:5`) | No scope, world generation or revision. The read model cannot confirm primitive kind or written colour/text; those must not appear in a snapshot. |
| Warhead | `Warhead.TryStart`, `TryCancel`, `TryForceTime`, `TrySetLocked`, `TrySetEnabled` (`slforge/SLForge.SDK/World/Facility/Warhead.cs:13-21`) | `Warhead.TryRead` / `WarheadSnapshot` | Read is unscoped and unrevisioned. Start/cancel/force-time have no typed admission result. No per-round scoped warhead handle. |
| Whole world | No world-level control | `MapSnapshot.Capture` is explicitly non-atomic and read-only (`slforge/SLForge.SDK/World/Facility/MapSnapshot.cs`); `MapSnapshot` has rooms/doors/pickups | No world generation, no world revision, no stable handle convention across map replacement. A captured map cannot prove liveness. |
| Admin authority | `IPluginCommands.RegisterAdmin` / `RegisterQueuedAdmin` with `AdminPermission` (`slforge/SLForge.SDK/Plugin/AdminCommands.cs:121-158`); 32 built-in permission names (`AdminCommands.cs:75-106`) | `PluginCommandContext` including `Permissions` and sender kind | No public SDK action for ban, kick, configuration, reload, all-player spawn or arbitrary admin command execution. There is no admin-action service to expose, and no public admin query surface. |

### 2.2 Existing command/revision primitives and their gaps

| Primitive | What exists | Gap for this design |
|---|---|---|
| `CommandEnvelope<TCommand>` | `CommandId`, `GenerationId`, `RoundEpoch` (`long`), `ExpectedRevision`, payload (`slforge/nextgen/SLForge.NextGen.Runtime/Commands/CommandEnvelope.cs:39-49`). Non-blank ids; non-negative round epoch. | A single `long` cannot distinguish `(session, round)`. Also there is no world generation. The authoritative scope must be a separate public value that the host validates, not this lossy field. |
| `CommandProcessor<TCommand,TResult>` | Result cache keyed by `(generationId, commandId)`; bounded LRU; purges on generation rollover; owner-thread only; non-throwing; first result cached; scope checks before handler (`slforge/nextgen/SLForge.NextGen.Runtime/Commands/CommandProcessor.cs:25,105,196,223`). | It models the command/replay mechanics well, but not the world-generation gate or a typed "accepted, effect pending" receipt. It should be reused under an adapter, not copied. |
| `OperationStatus` and mapping | `Applied`, `Rejected`, `Cancelled`, `Stale`, `RevisionMismatch`, `Expired`, `ValidationFailed`, `Unsupported`, `NotFound`, `Duplicate`, `CallbackDepthExceeded`; `ErrorCode` has the matching failure vocabulary, including `StaleEntity`, `GenerationMismatch`, `RoundMismatch`, `MissingRevision`, `OwnerThreadViolation`. `OperationStatusMap` maps `GenerationMismatch` and `RoundMismatch` to `Expired`. | No new status is needed. World-generation mismatch can use `Expired` + `GenerationMismatch`; the error detail should distinguish it from plugin-generation expiry. Do not silently map a stale entity to `Expired`; `Stale` is for entity identity. |
| `Revision` / `RevisionPrecondition` | Monotonic per-entity revision starting at `Initial=0`; `None` or `Exact`; snapshots carry revisions and do not grant writes. | Current SDK snapshots for round, door, room, warhead and admin toys do not carry revision, so exact preconditions cannot be enforced until native and read-provider work adds them. |
| Host publication | `INextGenPluginRegistration` is the only NextGen public surface currently registered by `ManagedNotificationSession` (`slforge/greenfield/SLForge.Host.Game/Runtime/ManagedNotificationSession.cs:85-86`); service access goes through `Context.Services`. | No typed world/round service is registered. Publication must follow the same lifecycle/disposal as the NextGen bridge and must be absent when NextGen is off. |

### 2.3 What the 160 events require from this layer

The event layer itself is owned by A1/A2/A3. This table maps only the
non-event need so that the two halves do not diverge.

| Event group | Primary non-event need | Design answer | Still open |
|---|---|---|---|
| `world_props` 80 | Identity and revision for doors, rooms, lights, generators, elevators, admin toys and the other world props observed by events. | Scoped views for the controllable entities; per-entity revision; typed reads for generator/elevator. | Full prop set for payload snapshots is A3's `FacilityWorldSnapshotRead`; this document does not define all 80 payload shapes. |
| `generator` 17 | Generator state for pre/post, plus the one existing bulk action. | `GeneratorView` over the proposed generator payload DTO; `EngageAllGenerators`; no invented per-generator controls. | No existing read or per-generator control; pending native provider and DTO acceptance. |
| `round_flow` 28 | Stable round scope across end/start; wave admission and snapshots. | `RoundService` reads/writes, scoped `RoundRef`; wave request and typed wave views. | No current round revision or wave request receipt; world generation boundary must be agreed. |
| `server_admin` 23 | Observation only; permission routing; admin attribution. | No admin action surface. Existing `IPluginCommands` remains the only admin-gated plugin command route. | U7 admin authority/audit; see §11. |
| `warhead` 12 | Scoped warhead state and the five existing controls. | `WarheadService` with `WarheadRef` and typed results. | Warhead revision and any native pre-veto path. |

## 3. Proposed public surface

All names below are working names for API review. They are not an accepted
naming decision. `RoundScope`, `Revision` and other public projections must
match A1's/A3's final public types; a plugin must not need a reference to an
internal runtime namespace.

### 3.1 Services

Proposed to be published through the existing service-access seam
(`Context.Services`) and resolvable only while NextGen is active:

```csharp
public interface INextGenRoundService
{
    OperationResult<RoundView> Read();
    OperationResult<RoundWavesView> ReadWaves();
    OperationResult<ActionReceipt> SetLocked(RoundSetLockedCommand command);
    OperationResult<ActionReceipt> ForceStart(RoundForceStartCommand command);
    OperationResult<ActionReceipt> CancelEnding(RoundCancelEndingCommand command);
    OperationResult<ActionReceipt> RequestWave(WaveRequestCommand command);
}

public interface INextGenWorldService
{
    OperationResult<WorldView> ReadWorld();
    OperationResult<IReadOnlyList<DoorView>> ReadDoors();
    OperationResult<DoorView> ReadDoor(DoorRef target);
    OperationResult<IReadOnlyList<RoomView>> ReadRooms();
    OperationResult<RoomView> ReadRoom(RoomRef target);
    OperationResult<IReadOnlyList<GeneratorView>> ReadGenerators();
    OperationResult<IReadOnlyList<ElevatorView>> ReadElevators();
    OperationResult<IntercomView> ReadIntercom();
    OperationResult<ActionReceipt> SetDoorOpen(DoorOpenCommand command);
    OperationResult<ActionReceipt> SetDoorLock(DoorLockCommand command);
    OperationResult<ActionReceipt> RepairDoor(DoorRepairCommand command);
    OperationResult<ActionReceipt> SetRoomLightColor(RoomLightCommand command);
    OperationResult<ActionReceipt> BlackoutRoom(RoomBlackoutCommand command);
    OperationResult<ActionReceipt> EngageAllGenerators(EngageAllGeneratorsCommand command);
    OperationResult<ActionReceipt> SendElevator(ElevatorSendCommand command);
    OperationResult<ActionReceipt> SetElevatorDynamicLock(ElevatorLockCommand command);
    OperationResult<ActionReceipt> SetIntercomState(IntercomSetStateCommand command);
}

public interface INextGenAdminToyService
{
    OperationResult<IReadOnlyList<AdminToyView>> ReadToys();
    OperationResult<AdminToyView> ReadToy(AdminToyRef target);
    OperationResult<ActionReceipt> SpawnPrimitive(SpawnPrimitiveCommand command);
    OperationResult<ActionReceipt> SetTransform(AdminToySetTransformCommand command);
    OperationResult<ActionReceipt> SetPrimitiveColor(AdminToySetColorCommand command);
    OperationResult<ActionReceipt> SetText(AdminToySetTextCommand command);
    OperationResult<ActionReceipt> Destroy(AdminToyDestroyCommand command);
}

public interface INextGenWarheadService
{
    OperationResult<WarheadView> Read();
    OperationResult<ActionReceipt> Start(WarheadStartCommand command);
    OperationResult<ActionReceipt> Cancel(WarheadCancelCommand command);
    OperationResult<ActionReceipt> ForceTime(WarheadForceTimeCommand command);
    OperationResult<ActionReceipt> SetLocked(WarheadSetLockedCommand command);
    OperationResult<ActionReceipt> SetEnabled(WarheadSetEnabledCommand command);
}
```

Notes:

- These are four cohesive interfaces, not one god-service. There is no
  `INextGenAdminService`.
- Read methods use `OperationResult<T>` so that a stale scope is still a typed
  result. `OperationStatus.Applied` on a read means "the current view was
  returned"; it is not a write acknowledgement. Reads have no command id, no
  cache and no write authority.
- Write methods return `OperationResult<ActionReceipt>`; the receipt shape is in
  §5. Read methods never create an idempotency entry.
- A plugin must acquire the service from the current context; a reference
  retained across a plugin generation must not be used to bypass the current
  call scope. The host binds the caller's plugin generation, not the command
  payload, so a plugin cannot forge another generation.
- No method accepts a sender, permissions mask, admin flag or player identity.
  Authority comes from the host command that called the plugin and from the
  plugin generation; it is not supplied by this layer. See §8.

### 3.2 Common command fields, scopes and references

Every command has:

- `string CommandId` — caller-minted idempotency key, same semantics as the
  existing `CommandEnvelope` (`CommandId` non-blank). The host does not accept a
  plugin-supplied `GenerationId`.
- A scope or target reference.
- `RevisionPrecondition ExpectedRevision` for entity-target actions; it must be
  `Exact` (using the revision from a view). `None` fails validation for those
  actions rather than committing a blind write.

Proposed value vocabulary (conceptual; exact public type names still need API
approval):

```csharp
// Public projection of the runtime's (session, round) identity.
public readonly record struct RoundScope(long Session, long Round);

// A new monotonic world-generation value scoped to one server session.
public readonly record struct WorldScope(RoundScope Round, long WorldGeneration);

// References identify; they do not own and are not capabilities.
public readonly record struct DoorRef(WorldScope Scope, EntityHandle Handle, uint ComponentIndex);
public readonly record struct RoomRef(WorldScope Scope, ulong WorldId, uint RoomIndex);
public readonly record struct GeneratorRef(WorldScope Scope, EntityHandle Handle, GeneratorColliderId Collider);
public readonly record struct ElevatorRef(WorldScope Scope, ElevatorGroup Group);
public readonly record struct AdminToyRef(WorldScope Scope, EntityHandle Handle);
public readonly record struct RoundRef(WorldScope Scope);
public readonly record struct WorldRef(WorldScope Scope);
public readonly record struct WarheadRef(WorldScope Scope);

// Entity views wrap the existing/proposed state; they add freshness metadata.
public sealed record RoundView(RoundRef Target, Revision Revision, RoundSnapshot State);
public sealed record WorldView(WorldRef Target, Revision Revision, long WorldGeneration);
public sealed record DoorView(DoorRef Target, Revision Revision, DoorSnapshot State);
public sealed record RoomView(RoomRef Target, Revision Revision, RoomSnapshot State);
public sealed record GeneratorView(GeneratorRef Target, Revision Revision, GeneratorSnapshot State);
public sealed record ElevatorView(ElevatorRef Target, Revision Revision, ElevatorSnapshot State);
public sealed record IntercomView(WorldScope Scope, Revision Revision, IntercomState State);
public sealed record AdminToyView(AdminToyRef Target, Revision Revision, AdminToySnapshot State);
public sealed record WarheadView(WarheadRef Target, Revision Revision, WarheadSnapshot State);
```

- `WorldGeneration` is a new host/native value. It advances when the facility
  world is replaced, even if the numeric round does not change. A round reset
  alone advances the full round epoch. A handle must match **all** of its
  applicable identity components.
- `DoorRef` retains the existing `(EntityHandle, ComponentIndex)` identity. A
  door component's revision is per component, not per network object.
- `RoomRef` retains the existing `(WorldId, Index)` identity. `GeneratorRef`
  and `ElevatorRef` are new public handles; their underlying identity fields
  must come from the native read provider, not from a guessed enum value.
  `GeneratorColliderId` is the proposed task-67 type, not an accepted public
  type; the generator reference is therefore gated with G5.
- `RoundWavesView` is a freshness wrapper for the wave read: scope, round
  revision and a read-only list whose entries carry the accepted wave identity
  and state. The wave payload shape remains A3/A2's contract work.
- The views contain snapshots, not live SDK objects. A view may be retained as
  data; retaining it does not establish liveness.
- No `WorldGeneration` or round/session fields exist in the current SDK. They
  are public additions, not claims about the current model.

## 4. Command catalog

Every command below is a typed wrapper over a current public action. No new
game rule is introduced. The command field set is the common set in §3.2;
only the action-specific fields are shown. Unless a row says otherwise,
`ExpectedRevision` is required and exact. "Receipt" means
`OperationResult<ActionReceipt>`; reads are the typed getters in §3.1.

| ID | Command / method | Existing public action | Action-specific fields | Revision | Receipt / caveat |
|---|---|---|---|---|---|
| R1 | `RoundSetLockedCommand` / `SetLocked` | `Round.TrySetLocked(bool)` | `bool Locked`; `RoundRef Target` | Exact round revision | `CommitObserved` reports whether the authoritative read shows the lock state at commit. Native may treat this as a request. |
| R2 | `RoundForceStartCommand` / `ForceStart` | `Round.TryForceStart()` | `RoundRef Target` | Exact round revision | A forced start may be queued by native. Do not report "round started" before the current-scope state/event confirms it. |
| R3 | `RoundCancelEndingCommand` / `CancelEnding` | `Round.TryCancelEnding()` | `RoundRef Target` | Exact round revision | Same receipt rule as R2. |
| R4 | `WaveRequestCommand` / `RequestWave` | `Respawn.TryRequestWave(WaveType)` | `WaveType Wave`, `RoundRef Target` | Exact round revision | Wave addition may be immediate or queued. Use the typed wave read; do not infer from the bool/return alone. |
| D1 | `DoorOpenCommand` / `SetDoorOpen` | `Door.TrySetOpen(bool)` | `DoorRef Target`, `bool Open` | Exact door-component revision | Existing action is a trusted server override, not a player interaction. |
| D2 | `DoorLockCommand` / `SetDoorLock` | `Door.TrySetLock(DoorLockReason, bool)` | `DoorRef Target`, `DoorLockReason Reason`, `bool Enabled` | Exact door-component revision | Only lock bits native accepts as plugin-writable apply. A no-op is still `Applied` only if native accepts it. |
| D3 | `DoorRepairCommand` / `RepairDoor` | `Door.TryRepair()` | `DoorRef Target` | Exact door-component revision | Must not use a stale captured `DoorSnapshot` as authority; the host re-resolves the current component and revision at commit. |
| L1 | `RoomLightCommand` / `SetRoomLightColor` | `Room.TrySetLightColor(Vector4)` | `RoomRef Target`, `Vector4 Color` | Exact room revision | Colour is a game value; native validates range. |
| L2 | `RoomBlackoutCommand` / `BlackoutRoom` | `Room.TryBlackout(float seconds, out uint lights)` | `RoomRef Target`, `float Seconds` | Exact room revision | `Seconds` is forwarded to native; see §6.4. A typed receipt may expose the returned light count as result data after native confirmation. |
| G1 | `EngageAllGeneratorsCommand` / `EngageAllGenerators` | `Facility.TryEngageAllGenerators()` | `WorldRef` (scope only) | No target revision | Whole-facility action; native validates. A per-generator postcondition is observable only through `ReadGenerators`, which is currently missing. |
| E1 | `ElevatorSendCommand` / `SendElevator` | `Elevator.TrySend(ElevatorGroup, uint)` | `ElevatorRef Target`, `uint Level` | Exact elevator revision | No current snapshot means this command is blocked until the read/revision provider exists. |
| E2 | `ElevatorLockCommand` / `SetElevatorDynamicLock` | `Elevator.TrySetDynamicLock(ElevatorGroup, bool)` | `ElevatorRef Target`, `bool Locked` | Exact elevator revision | Same provider blocker as E1. |
| I1 | `IntercomSetStateCommand` / `SetIntercomState` | `Intercom.TrySetState(IntercomState)` | `IntercomState State`; scope | Exact intercom revision | Existing read is a singleton; typed revision must be supplied by a new read provider. |
| A1 | `SpawnPrimitiveCommand` / `SpawnPrimitive` | `AdminToys.TrySpawnPrimitive(PrimitiveSettings, out AdminToy)` | `PrimitiveSettings Settings`; scope | None (create) | Receipt identifies the newly created `AdminToyRef`; do not infer it from the input pose. |
| A2 | `AdminToySetTransformCommand` / `SetTransform` | `AdminToy.TrySetTransform(ObjectPose)` | `AdminToyRef Target`, `ObjectPose Pose` | Exact toy revision | Existing action accepts a live toy handle; the typed host must re-resolve the entity under its current scope. |
| A3 | `AdminToySetColorCommand` / `SetPrimitiveColor` | `AdminToy.TrySetPrimitiveColor(Vector4)` | `AdminToyRef Target`, `Vector4 Color` | Exact toy revision | Host accepts only primitive toys. It is write-only; a snapshot cannot confirm the written colour. |
| A4 | `AdminToySetTextCommand` / `SetText` | `AdminToy.TrySetText(string)` | `AdminToyRef Target`, `string Text` | Exact toy revision | Host accepts only text toys. It is write-only. |
| A5 | `AdminToyDestroyCommand` / `Destroy` | `AdminToy.TryDestroy()` | `AdminToyRef Target` | Exact toy revision | After a successful destroy the reference is dead; do not reuse it. |
| W1 | `WarheadStartCommand` / `Start` | `Warhead.TryStart()` | `WarheadRef Target` | Exact warhead revision | Countdown timing stays native. A start may be deferred; use the receipt and subsequent state. |
| W2 | `WarheadCancelCommand` / `Cancel` | `Warhead.TryCancel()` | `WarheadRef Target` | Exact warhead revision | Same receipt rule. |
| W3 | `WarheadForceTimeCommand` / `ForceTime` | `Warhead.TryForceTime(float)` | `WarheadRef Target`, `float Seconds` | Exact warhead revision | Forwarded duration; no managed timer. |
| W4 | `WarheadSetLockedCommand` / `SetLocked` | `Warhead.TrySetLocked(bool)` | `WarheadRef Target`, `bool Locked` | Exact warhead revision | — |
| W5 | `WarheadSetEnabledCommand` / `SetEnabled` | `Warhead.TrySetEnabled(bool)` | `WarheadRef Target`, `bool Enabled` | Exact warhead revision | — |

Deliberately not in this increment:

- No command for ban, kick, team change, configuration reload, plugin reload,
  all-player spawn or arbitrary command execution. No public SDK action exists
  for them.
- No command for radio/CASSIE/public broadcast. They are existing public
  utility actions but not part of this 160-event control slice; adding them
  would be a separate scope and authority decision.
- No command for an item drop/pickup, elevator sequence, decontamination phase
  or other structure action that is not in the five groups above. Those remain
  event/payload work.
- No admin event or audit synthesis: invoking a typed world action is not an
  admin command execution and must not pretend to be one. See §8.3.

## 5. Receipts and deferred effects

The SDK actions return `bool`, and some native actions are requests whose state
transition is observed later. A typed API must not turn that into a false
"state already changed" payload.

```csharp
public sealed record ActionReceipt(
    WorldScope Scope,
    string CommandId,
    bool CommitObserved,
    Revision? CurrentRevision,
    string? NativeRequestId);

public sealed record ActionReceipt<TAfter>(
    WorldScope Scope,
    string CommandId,
    bool CommitObserved,
    Revision? CurrentRevision,
    TAfter? After,
    string? NativeRequestId);
```

- `CommitObserved = true` means the immediate commit is observable through the
  authoritative owner-thread state when the command returns. `After` may carry a
  fresh view; it is still a snapshot, not a subscription.
- `CommitObserved = false` means native **accepted** the action but the effect is
  pending (for example, a queued round transition). `After` is null unless the
  native adapter can supply a valid current view. It does not promise that a
  later event will fire, and it never schedules one.
- The receipt does not carry an `IsCancelled`, `IsAllowed` or `CancelReason`
  field. Cancellation is a result status; see §9.
- The receipt's `Scope` is the scope that the host validated. On replay the
  original receipt is returned unchanged. `After` and `CurrentRevision` in a
  replayed receipt are historical values from the original execution; they
  must not be presented or treated as current. Read current state and revision
  again if the caller needs them.
- **Accepted shared status convention (O-16):** `OperationStatus.Applied` means
  the typed operation was accepted or handled successfully at the command
  boundary. Whether an authoritative state change was observed is carried only
  by the surface's result/receipt (`CommitObserved` on this surface), not
  inferred from `Applied` alone. See `COMMANDS-SERVICES-INVENTORY.md` §6. The
  synchronous inventory surface uses `Applied` only for observed success; this
  deferred surface may use `Applied` with `CommitObserved=false`. No new
  `OperationStatus` is introduced.
- `NativeRequestId` is an optional opaque correlation value, not an idempotency
  key. If the native action has no correlatable id, the field is null and the
  implementation must not invent one. If authoritative post-action state cannot
  be observed, `After` and `CurrentRevision` stay null.

## 6. Snapshots and lifetime

### 6.1 Reuse of state shapes

The non-event views above deliberately wrap existing state shapes rather than
copy their fields:

- Round: existing `RoundSnapshot`.
- Door: existing `DoorSnapshot`.
- Room: existing `RoomSnapshot`.
- Admin toy: existing `AdminToySnapshot`.
- Warhead: existing `WarheadSnapshot`.
- Intercom: existing `IntercomState`.

Generator and elevator state do not have a current public SDK read surface.
The proposals in `stage5/WORLD-ROUND-PAYLOAD-PROPOSALS.md` (`GeneratorSnapshot`,
`GeneratorColliderId`, `ElevatorSnapshot`, `ElevatorPanelSnapshot`,
`ElevatorSequence`) are **not accepted wholesale** (ADR-WP0-03/06). The
non-event service must reuse whatever BCL/SDK shape is finally accepted for
those native facts; it must not freeze a second competing shape. Until that
shape is accepted and a native read provider exists, `GeneratorView`,
`ElevatorView`, E1, E2, I1 and the generator action remain gated.

Admin toy kind, shape, colour and text are write-only in the current SDK
(`AdminToy.cs:5`). A typed `AdminToyView` therefore contains only the existing
transform observation and freshness metadata. It must not claim to report
unavailable fields.

### 6.2 Read collection semantics

`ReadDoors`, `ReadRooms`, `ReadGenerators`, `ReadElevators`, `ReadToys` and
`ReadWaves` are captured on the owner thread during one call. They are
read-only data, not an atomic multi-entity transaction. Each item has its own
revision. Do not use a collection as a revision precondition for a group of
entities: commit checks are per target (or native-defined for the whole-facility
bulk action).

### 6.3 Lifetime rules

| Holder | Valid while | Invalidated by | Result on invalid use |
|---|---|---|---|
| A `*View` | The value always exists as data. | Live state changes; the view remains stale data. | A new read is needed. A view never grants a write. |
| A `*Ref` for read | The plugin call context, round and world are current. | Plugin generation retirement, round change, world-generation advance. | `Expired` (scope); if only the entity generation changed, `Stale`; if the entity is absent, `NotFound`. |
| A `*Ref` for an exact write | All read conditions plus the target revision equals the precondition. | Any target-state change, including a change to a revision not observed by the caller. | `RevisionMismatch`; no write. |
| A whole-facility / create action | The world scope is current. | World-generation advance or round change. | `Expired`; no write. |
| A service reference | The service is published and the caller has an active plugin-generation context. | NextGen off/unload. | The service is unavailable, or the call fails with a typed rejected/expired result; it is never a successful no-op. |

- A round change invalidates all handles for the old epoch even when the map
  survived and entity ids are numerically unchanged.
- A world regenerated inside the same round has a new `WorldGeneration`; old
  entity handles are invalid even if their numeric generations happen to
  restart.
- An entity id reuse is caught by the existing generational `EntityHandle`.
  `WorldGeneration` is not a substitute for it, and the entity generation is not
  a substitute for `WorldGeneration`.
- A reference does not "refresh" in place. Re-read and construct a new command
  from the new view and revision.
- No handle or snapshot may be persisted to disk as a durable capability. After
  a restart the old plugin generation and round scope are gone; only a new
  read may identify a current entity.

## 7. Status, revisions, idempotency and scope

### 7.1 Status mapping

This table refines the existing `OperationStatusMap`; it does not add a status.
The command processor's non-throwing state checks use the same typed mapping.

| Situation | Result |
|---|---|
| Command accepted; immediate effect observed | `Applied` (success), receipt `CommitObserved=true` |
| Command accepted; effect pending in native | `Applied` (success), receipt `CommitObserved=false` |
| Bad command id, missing required revision, invalid argument/enum/range | `ValidationFailed`, `ErrorCode.InvalidCommand` or `ValidationFailed`; no native call |
| Missing exact revision on an entity action | `ValidationFailed`, `ErrorCode.MissingRevision`; no native call |
| Target entity does not exist in current scope | `NotFound`, `ErrorCode.EntityNotFound` |
| Target entity handle generation is stale | `Stale`, `ErrorCode.StaleEntity` |
| Target revision differs (including after a concurrent change) | `RevisionMismatch`, `ErrorCode.RevisionMismatch` |
| Full round scope differs | `Expired`, `ErrorCode.RoundMismatch` |
| World generation differs | `Expired`, `ErrorCode.GenerationMismatch` with a world-scope detail |
| Plugin generation retired or service not published for this generation | `Expired` / rejected per the A3 processor; never `Applied` |
| Native rule or policy refuses the action | `Rejected`, `ErrorCode.Rejected` |
| A pre handler/policy vetoes an action that really traverses a pre event | `Cancelled`, `ErrorCode.Cancelled` (no commit) |
| Action or input form unsupported by the current native build/map | `Unsupported`, `ErrorCode.Unsupported` |
| Handler throws | A3's isolated failure (`Rejected`/`HandlerFault`); side effects may be unknown; not retried under the same id |
| Tracked same-id replay with a valid scope | Cached original result returned; not re-executed |
| Owner-thread violation | `Rejected`, `ErrorCode.OwnerThreadViolation`; no native call |
| Callback depth exceeded | `CallbackDepthExceeded`, `ErrorCode.CallbackDepthExceeded`; no native call |

Notes:

- `Duplicate` is not the normal replay status here. Replay returns the original
  cached result; `Duplicate` remains available for a host-duplicate signal.
- World-generation expiry uses the existing `GenerationMismatch`/`Expired`
  mapping and adds context identifying the world scope. If A3 prefers a
  dedicated code later, that is an additive change requiring the normal status
  review; this design does not add one.
- "Not supported" must be honest. It is not a substitute for a native handler
  fault or a stale scope.

### 7.2 Scope gate, the existing `long` envelope and idempotency

The authoritative scope check uses the full `(session, round)` and world
generation. It cannot use the existing single `long` `CommandEnvelope.RoundEpoch`
as the only check. A3's static review prefers a real envelope extension with one
shared full-scope key — `(Session, Round, WorldGeneration)` or an opaque
equivalent — rather than a world-specific runtime type. The preferred bridge:

1. The host resolves the target/scope against the current `RoundEpochSource`
   identity and current world generation on the owner thread.
2. The envelope carries that full scope, the plugin generation and the command
   id. The processor validates the full scope and includes it in the cache key,
   so the same id in a different scope is a different command.
3. The handler re-checks the full scope at commit, as required by the
   host/native commit rule. A change during a callback or queued action cannot
   bypass the check.
4. A stale scope is rejected before the replay cache lookup, following the
   existing processor's order. A retry with an old scope therefore returns a
   stale/expired result, not a cached success. A retry with the same id and a
   still-current scope can hit the cache.

Current source fact on which this rests: the existing cache key is only
`(GenerationId, CommandId)` (`CommandProcessor.cs:58,159`), with `RoundEpoch`
checked separately. The round part is now guarded: `AdvanceRound` and
`BeginGeneration` clear the cache when the round changes, so the same id reused
in a new round cannot receive an old round's cached result (task-90). A
session/world-generation change without a round change is still not
distinguishable by this key. Until the envelope extension exists, adapter-only
handling is acceptable only with this additional safeguard:

- **Scope-namespace the internal command id** (or keep an adapter-owned
  scope+id cache) so a caller reusing the same id in a new valid scope can never
  receive an old scope's cached result. The step-4 pre-cache scope check
  protects only retries that carry the old scope. In fallback mode the idempotency
  key is effectively `(plugin generation, full scope, command id)`.
- Keep the scope check before the cache lookup, and keep the commit-time scope
  re-check.

This avoids forking the command processor while clearly marking the lossy-envelope
gap. A3 owns the final envelope shape; if it is extended, the adapter must pass
the full scope through and the processor must validate and key on it.

### 7.3 Idempotency guarantees and limits

- With the preferred envelope extension, the first valid command with a given
  `(plugin generation, full scope, commandId)` runs at most once while its
  cached result is retained. In adapter-only fallback, the scope-namespaced id
  or adapter-owned scope+id cache provides the same separation.
- The processor's LRU is bounded (default 1024). Once an entry is evicted, a
  replay can run again. This surface does not claim unbounded exactly-once
  delivery; plugins must keep ids stable and must not rely on an evicted entry.
- Validation failures, scope failures and off-owner calls are not cached.
  Handler faults are cached as failures per the existing processor semantics.
- Generation rollover or a round change purges the cache. A restart or reload
  starts a new generation, so old command ids are not deduplicated across it.
- Ids are per plugin generation and per scope, not global. Two plugins may
  independently use `"cmd-1"`; they cannot consume each other's cache entry.
  Reusing an id in a new valid scope must not return the previous scope's
  result: the extension separates it by cache key, and the fallback
  scope-namespaces it. A plugin should still mint a fresh id for each new
  action rather than deliberately carrying an id across scopes.

### 7.4 Revision rules

- Every entity view carries the revision of the state it observed. An exact
  write uses that revision. The host checks the revision at the authoritative
  commit point, not merely when decoding the command.
- A state-changing action increments the target revision once on the server
  commit. Managed code must not increment a second parallel revision. This
  document does not implement revision accounting; A3 owns the primitive and
  native owns the commit.
- The round revision changes only when the authoritative round state changes;
  a round transition also changes the full scope. A wave change is not a round
  revision change solely because a wave was added unless the accepted state
  model says it is.
- Rejected, stale or cancelled actions do not increment a revision unless the
  native commit actually occurred. A handler fault must never be reported as a
  clean no-change.
- The `CommandEnvelope.ExpectedRevision` is passed through; no blind write is
  allowed for an entity-target command.

## 8. Authority, routing and the caller model

### 8.1 What the current command routing actually does

The existing plugin command surface is:

- `IPluginCommands.Register` and `RegisterQueued`; admin and public variants
  (`slforge/SLForge.SDK/Plugin/Commands.cs`, `AdminCommands.cs`).
- `AdminPermission` is a closed set of 32 built-in names
  (`AdminCommands.cs:75-106`). `RegisterAdmin` takes one of these plus a
  handler and optional aliases; `RegisterPublic` is the explicit no-admin-gate
  form. `RegisterQueued`/`RegisterPublicQueued` variants enable queued,
  non-immediate handling (`AdminCommands.cs:121-158`).
- `PluginCommandContext` carries the sender's permissions and sender kind. The
  host decides whether a sender is allowed before the handler runs. The plugin
  does not decide console/remote-admin/client-console permission.
- A plugin command may not shadow a command name the server already owns; the
  plugin registers only names the host has not already claimed.
- The server console's sender kind has all permission bits. Other sender kinds
  are checked against their supplied permissions. A query sender has no live
  player context and is not a game-actor identity.

This document does not change those rules, command names or the permission
list.

### 8.2 Typed actions are plugin capabilities

- A typed action is not a new console command. There is no player command name
  for `INextGenWorldService.SetDoorOpen`, no remote-admin verb and no query
  route.
- A plugin that wants a player/admin-facing feature must register a normal
  plugin command (with an admin permission where appropriate) and, after the
  host has admitted the sender, call the typed service from its handler. The
  queued variant should be used when the action must run on the owner thread
  after the command acknowledgement.
- The typed service never receives the permission mask. It cannot be tricked
  into "raising" a public command to admin or admin to player. A plugin that
  registers a public command and then calls a door action is choosing public
  access to a plugin capability; that is the plugin author's trust decision,
  just as a plugin calling `Door.TrySetOpen` today. The host must not claim
  the typed call was permission-checked by `AdminPermission`.
- Server console, remote admin and client console differ only in the host's
  admission and sender context. Since the action service accepts no sender,
  that distinction stops at the plugin command boundary; it is not passed
  through as authority. If a plugin needs the sending player identity for its
  own logic, it uses the existing `PluginCommandContext` in its command handler,
  not by inventing an actor field on the action service.
- `PluginCommandContext.Permissions` is not a substitute for a native action
  check. Do not cache a permission decision inside the service; the host's
  current dispatch is the authority. A later call made from a timer/task must
  not inherit a prior sender's permission.

### 8.3 Admin events and audit attribution

- The 23 `server_admin` events describe observations of actual admin/server
  activity. Their payloads are read-only under ADR-WP0-05.
- Calling `SetDoorOpen`, `ForceStart` or `SpawnPrimitive` through this typed
  service must **not** emit a synthetic "admin command executed" event and
  must not label the action as executed by the admin who triggered a plugin
  command. The actor for the typed action is the plugin generation plus the
  command id, unless a future accepted audit design defines a host-attested
  actor chain.
- There is no public API to pass `AdminPermission` or a command-sender reference
  into these services.
- Whether a plugin-origin world action needs an admin-audit record, and how a
  host-attested initiating sender is represented, is open (U7). Do not solve it
  by overloading `server_admin` events or this service.

## 9. Cancellation standard and this surface

This section applies ADR-WP0-05; it does not redefine it.

- The event-argument cancellation standard is: stored read-only `IsCancelled`;
  writable `IsAllowed` only on catalog-marked cancellable pre events; setting
  `IsAllowed=false` cancels; setting it `true` never un-cancels; the canonical
  `Cancel(string? reason = null)` is a behavior method, not a serialized field
  or wire command; first non-empty `CancelReason` wins; post, state and
  lifecycle payloads expose no cancellation control.
- None of the command argument types, views or receipts in this design expose
  `IsCancelled`, `IsAllowed` or `CancelReason`. Those are event-dispatch
  concerns.
- Dispatch-layer cancellation is not an action result. A handler that calls
  `Cancel` on a pre event prevents that event's commit and post dispatch. The
  native action's own outcome is separate: if the action genuinely traversed a
  pre event and was vetoed, the typed action returns `OperationStatus.Cancelled`
  with `ErrorCode.Cancelled`; if the action path has no pre event, there is no
  veto surface to expose.
- Whether a plugin-origin action traverses the same pre events as the native
  player/admin action is **not assumed**. It is a gating question (§11, G1),
  not a promise in this catalog.
- No cancellation state is persisted in views or handles. No event payload
  definition is changed by this document.
- This supersedes any earlier A4 wording that derived cancellation from
  `IsAllowed`; there is no per-domain exception.

## 10. Mapping to payload contracts and lab/world scenarios

### 10.1 Contract mapping

| This surface | Contract/runtime relation | Owner |
|---|---|---|
| `RoundScope` / `WorldScope` | Must be the same identity as the accepted dispatch scope and the payloads' round/world identity. The runtime `RoundEpoch` already defines `(session, round)`; world generation is new. | A1/A2 for the public scope; A3 for command/revision integration |
| Refs and views | Reuse stable SDK value types (`EntityHandle`, `RoundSnapshot`, `DoorSnapshot`, `RoomSnapshot`, `AdminToySnapshot`, `WarheadSnapshot`, enums). Do not reinterpret payload aliases as new truth. | A4 proposal; A3 accepts final DTO/value-type set |
| Generator/elevator structures | Reuse the accepted generator/elevator read shapes; current task-67 types are proposals, not accepted wholesale. | A3 with A1/A2; native read provider gap |
| `Decision D-7` / §9 | ADR-WP0-05 accepted at `75cc2859`; ADR-WP0-04 sets `DAMAGE_DOOR.PRE.Player` to `PlayerIncarnationIdentity?`. Neither changes this non-event command shape. | Lead ADR; A2 event-runtime |
| 160-event coverage | Event payloads remain in task-67; this document classifies the non-event action/read surface only. | A4 task-75; A2/A3 event work |
| Existing `CommandEnvelope` | Reuse the processor and cache; carry the full scope separately. No claim that the existing single `long` is a full epoch. | A3 |

The accepted ADR's `PlayerIncarnationIdentity` choice is recorded here for
cross-reference only. This action layer has no player-actor parameter and does
not convert it to a handle-based identity.

### 10.2 Prepared lab/world scenarios

These are static design scenarios for A5/A6 to implement later under the W3
plugin-lab rule (real plugins using public SDK only; no reflection or host
internals). They are **NOT RUN** and none is claimed as a test.

| Scenario | Setup | Required static assertions |
|---|---|---|
| `S5-WR-01` stale round handle | A real plugin captures a door view, then the round ends and a new session/round begins; it calls D3 with the old ref and the captured revision. | Result is `Expired`/`RoundMismatch`; native call and revision change do not occur; the new round's entity is unaffected. No handler runs on the old epoch. |
| `S5-WR-02` revision conflict | Two captured door views at the same revision; the first D2 commit succeeds; the second uses its old revision. | First `Applied` with an incremented revision; second `RevisionMismatch`; exactly one lock-bit change. |
| `S5-WR-03` idempotent replay, scope reuse and eviction | One command id is sent twice in a valid scope; the same id is then reused in a new valid scope after a round/world change; finally the cache is exercised past its bound in a test-only adapter. | Same-scope replay returns the cached original without a second native call. New-scope reuse does not return the old scope's result (extended key or scope-namespaced fallback). Old-scope retry is `Expired` before the cache. The eviction limit is documented, not implied away. |
| `S5-WR-04` owner thread and generation retirement | A queued command runs on the owner thread and reaches A1/D3; a second call originates off-owner; a plugin generation is retired before a queued call. | Off-owner returns `Rejected`/`OwnerThreadViolation` and no native call. A retired generation cannot resolve or successfully use the service. No direct callback reaches native from a non-owner thread. |
| `S5-WR-05` world regeneration | A map/world generation advances within the same numeric round after a handle is captured. | Old-scope D1/D2/D3 and admin-toy actions return `Expired`/world-scope evidence; no action lands on the new world even if an id is reused. |
| `S5-WR-06` deferred round transition | R2 is accepted, but the round does not change synchronously. | Result is `Applied` with `CommitObserved=false`; no managed timer exists; the later `RoundStarted`/lifecycle event carries the new scope; old handles are then invalid. This scenario is blocked until the native route provides an admission receipt. |
| `S5-WR-07` admin permission boundary | A plugin registers an admin-gated command that calls D1; console succeeds, a remote-admin sender without the permission is rejected before the handler; a queued `/query` sender cannot execute it. | The host decides permission; no typed service argument can bypass it. The success result is attributable to the plugin command, not a fabricated server-admin event. |
| `S5-WR-08` admin observation is read-only | An admin command/ban event is observed; the plugin attempts to use the typed world surface to perform an admin action. | There is no admin action method to call; the event args are read-only; only existing registered plugin commands can be used. |
| `S5-WR-09` cancellation layering | Where G1 is resolved to a pre-routed action, a pre handler calls `Cancel("reason")`; a later pre handler observes sticky cancellation and a later `IsAllowed=true` does not un-cancel. A second handler calls `Cancel(null)`. | Dispatch suppresses commit/post per ADR-WP0-05; the typed action returns `Cancelled`/`Cancelled` and does not change revision; the first non-empty reason is retained. If G1 is not yet resolved, the test is blocked rather than simulated. |
| `S5-WR-10` create and destroy | A1 spawns a primitive and returns a fresh ref; A2 transforms it; A5 destroys it; subsequent reads/mutations use the old ref. | Created ref includes the new entity generation; destroy makes it unavailable (`NotFound`/`Stale` as applicable); no snapshot claims write-only colour/text values. |

World-side prerequisites for these scenarios (not available today):

- a real map with at least one damageable door, room lights, a generator set,
  an elevator and a warhead;
- native world-generation reporting and round/session identity exposed through
  a read provider;
- native revision-bearing reads and action admission results;
- for `S5-WR-06`, a native route that reports accepted-but-deferred round
  transitions; for `S5-WR-09`, the route decision from G1.

Any runtime label for these scenarios remains **NOT RUN** until executed on the
recorded candidate SHA with real plugins and a real native world.

## 11. Implementation boundaries, gates and open decisions

### 11.1 Public-API additions versus docs-only work

Must be built/added before this surface is real:

1. **A typed service layer** (the four interfaces in §3.1), host publication
   and disposal through the existing service seam, and a call-context check for
   the active plugin generation and owner thread.
2. **Scope/ref/view/receipt types** as a public SDK projection; the existing
   runtime `RoundEpoch` and revision types cannot be leaked by requiring
   plugins to reference internal namespaces. `RoundScope`, `WorldScope`,
   `WorldGeneration` and the `*Ref` types are new public API.
3. **World generation** as a native/host value and its advancement on facility
   replacement; a session-scoped, monotonic contract must be agreed. No such
   public value exists in the SDK today.
4. **Revision-bearing native reads and commit checks** for round, door
   components, rooms, generators, elevators, intercom and warhead; the
   current SDK reads do not carry revision.
5. **Native read providers** for generator state and elevator state, plus an
   individual intercom revision. The bulk generator action and existing
   elevator controls cannot be exposed safely without those reads.
6. **Action adapter**: host ownership checks, scope gate, command processor
   integration, exact revision checks, replay semantics and the receipt
   semantics for accepted-but-deferred actions. A single `long` round field is
   not sufficient for the authoritative check.
7. **Native request correlation** only if `NativeRequestId` is to be populated;
   it may remain null.
8. **A5/A6 test harness support** for real world fixtures and public-API-only
   plugin tests under the W3 rule.

Docs-only in this task:

- this document and its JSON companion;
- command catalog, authority/routing rules, status mapping, lifetime rules and
  scenario selection;
- references to existing SDK actions, runtime primitives and accepted ADRs.

Not proposed here:

- an admin action service, admin query or admin audit API;
- a new `OperationStatus`, `ErrorCode`, owner-thread mechanism, timer or round
  epoch transition rule;
- new event payloads or event route allocation;
- any change to `AdminPermission`, the plugin command registry, or public SDK
  method signatures without the normal API review.

### 11.2 Blocking gates and open decisions

| ID | Question | Owner / needed decision | Effect if unresolved |
|---|---|---|---|
| G1 | Does a plugin-origin typed action traverse the same native pre-event dispatch as the corresponding player/admin action? | Lead + A2 (event-runtime) + native ingress owner | If yes, §7.1's `Cancelled` mapping is required and an action may be vetoed. If no, never advertise that action as vetoable. Do not publish affected actions until decided. |
| G2 | What is `WorldGeneration`: who allocates it, when does it advance, and is it session-scoped or process-scoped? | A1/A2 + Lead | Without it, old handles can target a regenerated world with the same numeric ids. |
| G3 | Can A3's command envelope carry the full `(session, round)` and world scope, or must the adapter carry them separately? | A3 (`commands-revision`) | A3's static review prefers one shared full-scope key in the envelope, validated and included in the cache key. If not, adapter-only handling must scope-namespace ids or own a scope+id cache; the lossy `long` is never authoritative. |
| G4 | Which native service owns the revision for round, doors, rooms, generators, elevators, intercom, warhead and world? | A3 + native owner | Required before exact preconditions; otherwise those actions cannot launch. |
| G5 | What are the accepted generator/elevator read shapes and their native read providers? | A1/A2/A3 per ADR-WP0-03/06 | E1/E2, `GeneratorView`, `ElevatorView` and the generator control are blocked. |
| G6 | Do plugin-origin actions need admin-audit records, and what actor chain is host-attested? | Lead (U7), A2 | Admin/audit claims remain unimplemented; do not synthesize server-admin events. |
| G7 | Do accepted SDK/admin command interactions require a host-issued action token or actor context beyond the plugin generation? | Lead security/API review | Keep the public surface capability-only; do not add caller-supplied identity to fill the gap. |
| G8 | Can the console/query/player flow enqueue actions safely under the existing queue? | A5/A6 + A2 host | Scenarios S5-WR-07/04 cannot pass; no direct off-owner call is allowed. |

The strongest source-reality checks before implementation are already static
facts: the SDK actions in §2.1 exist, the 32 built-in admin permissions exist,
the A3 processor caches as described, and the host registers only
`INextGenPluginRegistration` today. The new service methods, scope types,
generator/elevator reads and world generation do not exist and are not claimed
to exist.

## 12. Verification status

| Item | Evidence |
|---|---|
| Design review | Static document only; **NOT RUN** as runtime or test evidence. |
| Source inventory links | Inspected files at baseline `3fa654c4`; no build or test executed. |
| API additions | Proposed; **NOT IMPLEMENTED**, **NOT ACCEPTED** as an API freeze. |
| Lab/world scenarios | Prepared only; **NOT RUN**, **NOT ACCEPTED**. |
| ADR alignment | ADR-WP0-04/05 accepted at `75cc2859`; this document cites the accepted wording and does not re-decide it. |
| Native world-generation/revision/read gates | Open; see §11.2. |
