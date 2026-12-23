# Stage 5 — Inventory Commands, Services, Snapshot and Handle Inventory

Task: **task-70**. Scope: the non-event public inventory surface — commands, services, argument/result types, permissions, owner-thread rules, immutable snapshots and handles, and the exact gaps between that surface and what exists today.

**Status: STATIC DESIGN ONLY.** No source, runtime, contract, build, or test change was made for this task. Every runtime, build, and test label in this document is **NOT RUN**. The only verified statements are source/documentation facts, marked **STATIC VERIFIED** with the inspected path. Proposed types and method names are explicitly marked **PROPOSED**.

## 1. Scope, boundaries, and rules used here

### 1.1 In scope

- Inventory, item, firearm-related item state, and pickup operations needed as the non-event public surface for the 101 inventory event contracts in task-65.
- The current command registration/permission surface and the current inventory/player/item/pickup SDK methods.
- Additive service, request, result, snapshot, and identity types.
- Permissions and sender-surface rules, including server console, Remote Admin, client console, and Query senders.
- Typed `OperationResult` status mapping, idempotency, revisions, owner-thread rules, queueing and generation lifetime rules.
- Mapping each proposed surface to the task-65 contracts and to the lab plugins that can exercise it.

### 1.2 Out of scope

- Event payload shapes, event ordering, event field nullability, and pre/post cancellation semantics: **task-65**. Those are consumed here only as stable contract ID references.
- Native wire, ABI, host/plugin RPC, code generation, builds, runtime implementation, and tests.
- New permissions, new engine enums, and attachment-code semantics.
- Implementing a new lab plugin.

### 1.3 Non-negotiable compatibility rules

1. No existing public member is renamed, removed, or given new semantics by this design.
2. Existing `Inventory`, `Item`, `CustomItemInstance`, `Pickup`, `PickupSnapshot`, `Firearm`, `FirearmSnapshot`, and `InventorySnapshot` APIs remain usable.
3. Every surface added here is marked as an addition. A surface named in this document must not be cited as existing until it is implemented and separately verified.
4. Existing public names are kept. The new shared identity values are `ItemRef` (from task-65) and an additive `InventoryState`. The unresolved `AttachmentIdentifier` is not introduced as a command argument by this design (see §5.4).
5. The typed result/revision primitives are reused from the existing NextGen runtime rather than re-declared in the SDK. This creates a packaging dependency that must be resolved before implementation (§9, G-12).
6. Commands are an administration boundary only. The plugin-facing service is a trusted-plugin boundary; permissions do not gate plugin service calls (§7.3).

### 1.4 Evidence labels in this document

| Label | Meaning here |
|---|---|
| STATIC VERIFIED | Stated fact authored by reading the cited source at the time of this task; no execution. |
| PROPOSED | Design addition, not present in any source at the time of this task. |
| NOT RUN | Any build, test, deploy, or runtime confirmation. There are no runtime claims in this document. |

Evidence base inspected (all **STATIC VERIFIED**, no runtime):

- `slforge/SLForge.SDK/Plugin/Commands.cs`
- `slforge/SLForge.SDK/Plugin/AdminCommands.cs`
- `slforge/SLForge.SDK/Plugin/Services.cs`
- `slforge/SLForge.SDK/Plugin/Plugin.cs`
- `slforge/SLForge.SDK/Plugin/OwnerQueue.cs`
- `slforge/SLForge.SDK/Features/Inventory/Inventory.cs`
- `slforge/SLForge.SDK/Features/Items/Item.cs`
- `slforge/SLForge.SDK/Features/Items/ItemTypeId.cs`
- `slforge/SLForge.SDK/Features/Items/InventorySnapshot.cs`
- `slforge/SLForge.SDK/Features/Items/PublicItems.cs`
- `slforge/SLForge.SDK/Features/Items/CustomItems.cs`
- `slforge/SLForge.SDK/Features/Pickups/Pickup.cs`
- `slforge/SLForge.SDK/Features/Firearms/Firearm.cs`
- `slforge/SLForge.SDK/Features/Players/Player.cs`
- `slforge/SLForge.SDK/Features/Players/PlayerSnapshot.cs`
- `slforge/SLForge.SDK/Events/Player/PlayerEvents.cs`
- `slforge/nextgen/SLForge.NextGen.Runtime/Results/*`
- `slforge/nextgen/SLForge.NextGen.Runtime/Commands/*`
- `slforge/nextgen/SLForge.NextGen.Runtime/Revisions/*`
- `slforge/nextgen/SLForge.NextGen.Runtime/Threading/OwnerThreadAdmission.cs`
- `docs/lab/API-COVERAGE.md`
- `slforge/lab/README.md`
- `slforge/lab/plugins/CustomItems/CustomItems.cs`
- `slforge/lab/plugins/AdminTools/AdminTools.cs`
- `slforge/lab/plugins/WorldController/WorldController.cs`
- `docs/nextgen/STAGE5-PLAN.md`
- task-65 deliverable: `docs/nextgen/stage5/INVENTORY-PAYLOAD-PROPOSALS.md` and its JSON companion

## 2. Current public surface — what actually exists

This section is the complete inventory of the relevant current surface. Nothing below is a proposal.

### 2.1 Command registration and dispatch (existing)

Source: `slforge/SLForge.SDK/Plugin/Commands.cs`, `AdminCommands.cs`, `Plugin.cs`, `OwnerQueue.cs` (**STATIC VERIFIED**).

| Existing member | Actual behavior |
|---|---|
| `IPluginCommands.Register(name, handler, permission)` | Registers a plugin command. Immediate handler returns `string?`; handler runs on the dispatch path. The optional permission is a built-in RA permission name or custom name. |
| `IPluginCommands.Register(name, aliases, handler, permission)` | Same, with aliases. Names match case-insensitively; a single token, ≤64 chars, no whitespace/control, not starting with `/`, `!`, `@`, `$`. One plugin cannot register the same name twice. Across plugins, first loaded claim wins. All claims disappear on unload/reload. Built-in server commands always win. |
| `IPluginCommands.RegisterQueued(name, handler, permission)` | Queues the handler on the plugin's owner queue; dispatch returns `"Queued."` (or a queue-unavailable message); a stopped generation or full queue rejects admission. No execution result is returned to the sender. |
| `IPluginCommands.RegisterQueued(name, aliases, handler, permission)` | Same with aliases. |
| `IPluginCommands.RegisterPublic`, `RegisterPublicQueued` (extensions) | Register explicitly ungated commands. They are callable on every sender surface, **including client console**. |
| `IPluginCommands.RegisterAdmin`, `RegisterQueuedAdmin` (extensions) | Register with a typed `AdminPermission`; the host checks that permission on every command surface before dispatch. |
| `PluginCommandContext` | `Name`, `Args` (`IReadOnlyList<string>`), `SenderKind`, `ConnectionId`, `PlayerIncarnation`, `Permissions`. Also offers `TryGetScopedSenderIdentity`, `IncarnationIdentity`, and sender-player helpers. |
| `CommandSenderKind` | `ServerConsole = 0`, `RemoteAdmin = 1`, `Query = 2`, `ClientConsole = 3` (**STATIC VERIFIED**). |
| `AdminPermission` | Built-in typed permissions; relevant names include `GivingItems`, `GameplayData`, `PlayersManagement`, `FacilityManagement`. The server console's effective permission mask is all bits. A client-console player with a granted permission can pass the normal permission gate. |

**Exact command-layer gaps, not features:**

- There is **no typed command result**. Inline handlers return `string?`; queued handlers return only an admission acknowledgement.
- There is **no command-response channel** for a queued handler to deliver an execution result to the sender.
- The existing gate checks **permission, not sender kind** after permission. A client-console player with a granted admin permission is not excluded by `RegisterAdmin`.
- There is no built-in inventory command family. Existing inventory/lab commands are plugin-owned commands, such as `lab-item-spawn` in the CustomItems lab.
- Built-in engine/server commands exist and always win over plugin command claims. This design does not add engine commands.

### 2.2 Current inventory surface (existing)

Source: `Features/Inventory/Inventory.cs`, `Features/Items/Item.cs`, `InventorySnapshot.cs` (**STATIC VERIFIED**).

`Inventory` is a handle-backed view of one player's inventory with an `EntityHandle Handle`. It carries no owner property; an owner is resolved internally. Reads and writes are synchronous and either return `bool` or throw `GameEntityUnavailableException`.

| Existing inventory member | Signature / result | Notes |
|---|---|---|
| `Items` | `IReadOnlyList<Item>` | Creates live item facades from a copied entry list. |
| `Snapshots` | `IReadOnlyList<InventoryEntry>` | Copied entries from one read. |
| `Capture()` | `InventorySnapshot` | Captures slots with live `Item` facades plus type. |
| `Ammo` | `IReadOnlyList<AmmoEntry>` | Copied reserve-ammo entries. |
| `CurrentSerial` | `ushort?` | Selected serial, or `null` when nothing is held. |
| `CurrentItem`, `TryGetCurrentItem`, `TryGetCurrentFirearm` | Live item/firearm views | Read helpers. |
| `HasItem(ItemTypeId)` / `HasItem(int)` | `bool` | Type lookup. |
| `TryGetItem(ushort serial, out Item)`, `GetItem(ushort)` | live `Item` | By serial. |
| `TryGetItem(ItemTypeId, out Item)`, `GetItem(ItemTypeId)` | live `Item` | First match by type. |
| `TryGetFirearm(ushort, out Firearm)`, `GetFirearm(ushort)` | live `Firearm` | Only if the item is a firearm held by this player. |
| `TryGive(ItemTypeId, out ushort serial)`, `Give`, `Add` | grant one non-ammo item | Native admin grant path. |
| `TryGiveAmmo(ItemTypeId, ushort amount)` / `GiveAmmo` | reserve ammo | Amount 0 throws `ArgumentOutOfRangeException` before the native call. |
| `TryGetAmmo`, `GetAmmo` | reserve amount lookup | `uint` amount returned; missing type reads as 0 via `GetAmmo`. |
| `TrySetAmmo(ItemTypeId, ushort)`, `SetAmmo` | set exact reserve amount, including 0 | Increasing beyond the host limit fails. |
| `TrySelect(ushort serial)`, `Select` | select serial, serial 0 = holster | Native restrictions still apply. |
| `TryRemoveFirst(ItemTypeId)`, `RemoveFirst` | remove the first item of a type | Not a serial/generation-addressed removal. |
| `TryDrop(ushort serial)`, `Drop` | client drop path | Includes jar/primed side effects; serial only, no generation argument. |
| `TryClear()`, `Clear()` | strip the inventory | Whole-inventory action. |

`Item` is a live handle of one player insertion: `Owner`, `Serial`, `Generation`, existence/type checks, `TryReadSnapshot`, `TryAsFirearm`, `TrySelect`, and `TryDrop`. **The serial alone is not the identity**; the item comment states that the serial can be reused, and `Item` carries the insertion generation.

`InventoryEntry` and `AmmoEntry` are copied value entries. `AmmoEntry` is for reserve ammo, **not** firearm magazine rounds.

`ItemTypeId` is an SDK enum with a 15.0 member table (values include `None = -1` through `Scp021j = 69`). The enum comment states that unknown values may exist in later schemas. Raw numeric values can be cast; command validation must not assume the enum table is exhaustive.

### 2.3 Current snapshots and handles (existing)

| Type | Kind | Current content | Limitation for the new surface |
|---|---|---|---|
| `InventorySnapshot` | Immutable read-only collection of slots | `InventorySlot(Item Item, ItemTypeId Type)` | Contains live `Item` handles; **no revision**; slots re-read against the live owner. Not a durable cross-generation snapshot. |
| `Item` | Live handle-backed facade | Owner, serial, generation, type/firearm access | Live only for the current owner phase/generation; use value identity for queued or durable work. |
| `Inventory` | Live handle-backed view | `Handle` plus sync methods | No revision, no typed failures, no command id. |
| `ItemTypeId` | Value enum | Closed member table for 15.0 | Unknown values require raw integer handling at event/schema boundaries. |
| `PickupSnapshot` | Immutable value snapshot | `EntityHandle Handle`, `ItemTypeId Type`, `ushort Serial`, `Vector3 Position`, `Quaternion Rotation`, `bool IsLocked`, `ushort? SavedAmmo` | No revision. The item serial is not the identity; the handle is. The handle can be reused only under a new generation. |
| `Pickup` | Live handle-backed view | Wraps a `PickupSnapshot`; refresh/destroy operations | Not durable beyond its generation. |
| `Pickups` | Static API | `List`, `Get`, `TryGet`, `TrySpawn`, `Spawn`, `TryDestroy` | Spawn returns a fresh observation when already listed; otherwise the requested type/pose with serial 0 (unknown until refresh). |
| `Player` | Live handle-backed player facade | `Handle`, connection/net/player IDs, `Identity`, inventory, stats, reads | Live for the host/generation; not durable across disconnect/world reset. |
| `PlayerIdentity` | Value identity | Handle, connection id, net id, player id | No incarnation generation. |
| `PlayerIncarnationIdentity` | Value identity | `ConnectionId`, `NetId`, `PlayerId`, `ulong Incarnation` | Existing event-side identity; has `TryResolve(out Player)` in owner context. This is the durable target for this design. |
| `PlayerSnapshot` | Immutable value snapshot | `PlayerIdentity Identity`, `float Health` | Limited health snapshot; not an inventory snapshot. |
| `FirearmSnapshot` | Immutable value snapshot | Serial, type, magazine/chambered ammo, cocked/busy/equipped/personal, `uint AttachmentCode` | Does not carry the item owner/generation identity; use with the item/generation context. |
| `Firearm` | Live view of an `Item` | `TrySetAmmo(int rounds)`, `TrySetAttachments(uint requested, out uint actual)`, `SetAttachments` | Both mutations are current-held/idle-firearm guarded; the attachment code may be normalised by the host. |
| `ItemUsedEvent` | Custom-item callback value | `Player`, `TypeId`, `State` | Lab/plugin custom-item surface, not one of the 101 inventory event contracts. |
| `CustomItemInstance` | Live custom-item handle | Serial, generation, type id, `IsAssigned`, `Exists`, state get/set, destroy | Identity is serial+generation. The internal constructor prevents arbitrary construction from outside; registrations and instances are removed on owning-generation unload. |
| `CustomItemType` | Live registration handle | Type id, appearance, generation, `Unregister` | Owned by one plugin registration/generation. |
| `CustomItem` | Abstract plugin definition | `Id`, `Name`, `Appearance`, `OnUsed` | Registrations use `IPluginCustomItems`; the registration id is a single token, server-wide unique, single token ≤128 bytes. |
| `PlayerIncarnationIdentity` | Value identity | See above | Existing event identity; the new service resolves it on the owner thread. |

### 2.4 Current custom-item surface (existing)

Source: `Features/Items/PublicItems.cs`, `Features/Items/CustomItems.cs`, `Plugin/CustomItems.cs` (**STATIC VERIFIED**).

| Existing API | Behavior |
|---|---|
| `IPluginCustomItems.Register(string id, ItemTypeId appearance)` | Register a custom item type from owner work after the first drain. Registration is server-wide unique and removed on unload. |
| `CustomItems.TrySpawnToPlayer(Player, string typeId, out CustomItemInstance)`, `SpawnToPlayer` | Spawn a custom item to a player using the type registry. |
| `CustomItems.TrySpawnWorld`, `SpawnWorld` | Spawn a custom item in the world. |
| `CustomItems.TryGetTypeId(ushort serial, out string typeId)` | Look up a custom type from a current serial. No generation argument. |
| `Inventory.Add<T>(string state)` | The public custom-item grant with initial state. It validates no NUL and ≤16384 UTF-8 bytes. It spawns, then sets state; if setting state throws, it attempts `TryDestroy` and rethrows. It is a live-API helper, not a typed, revisioned service. |
| `CustomItemInstance.TrySetState` / `SetState` | Mutates the state of the exact serial+generation; no caller-ownership or permission check in the public method itself. |
| `ItemUsedEvent` / `CustomItem.OnUsed` | Custom-item use callback. |

### 2.5 Existing NextGen runtime primitives already available for reuse

Source: `slforge/nextgen/SLForge.NextGen.Runtime/Results`, `/Commands`, `/Revisions`, `/Threading` (**STATIC VERIFIED**).

These exist in the runtime but are **not currently exposed by the public SDK**. The SDK project file has no reference to the NextGen runtime (STATIC VERIFIED), so the design must solve packaging before implementation.

| Primitive | Existing behavior relevant to this design |
|---|---|
| `OperationResult`, `OperationResult<T>`, `OperationStatus`, `OperationError`, `ErrorCode` | Typed results and errors. `OperationStatus` values: `Applied=0`, `Rejected=1`, `Cancelled=2`, `Stale=3`, `RevisionMismatch=4`, `Expired=5`, `ValidationFailed=6`, `Unsupported=7`, `NotFound=8`, `Duplicate=9`, `CallbackDepthExceeded=10`. `OperationError` is immutable and never thrown. |
| `Revision` | Per-entity monotonic revision, starts at `Revision.Initial` (0); `Next()` computes +1. Immutable. |
| `RevisionPrecondition` | `None` or `Exact(Revision)`. `TryCheck`/`Check` produce typed mismatch errors. Check and commit must be one atomic owner-thread step. |
| `CommandEnvelope`, `CommandEnvelope<TCommand>` | Immutable `CommandId`, `GenerationId`, `RoundEpoch`, `ExpectedRevision`, payload. Validation requires non-blank command and generation ids and non-negative round epoch. |
| `CommandProcessor<TCommand,TResult>` | Idempotent per command id while the current generation and round are retained; default cache capacity 1024; LRU. A round change (`AdvanceRound`, or `BeginGeneration` with a different round) clears the cache, so the same id may execute again in the new round. A duplicate while retained returns the cached original result — **including the original success or failure** — without revalidating the payload. It checks owner thread, envelope validation, generation, and round before invoking the handler. Off-owner/validation/generation/round rejections occur before caching. Successful and handler-fault results are cached. A handler exception is caught and returned as `Rejected` + `ErrorCode.HandlerFault` and cached. Not thread-safe. |
| `OwnerThreadAdmission` | Existing admission/rejection primitive with `Admitted` / `WrongThread`. |
| `OperationStatus.Duplicate` | Exists as a typed success status, but the current `CommandProcessor` returns the **cached original result** on replay; it does not convert a replay to `Duplicate`. Do not rely on `Duplicate` as a replay indicator for this surface. |
| `ErrorCode` relevant values | `EntityNotFound`, `StaleEntity`, `RevisionMismatch`, `ValidationFailed`, `InvalidCommand`, `MissingRevision`, `Cancelled`, `Rejected`, `Expired`, `Unsupported`, `AlreadyProcessed`, `EntityMismatch`, `GenerationMismatch`, `RoundMismatch`, `HandlerFault`, `Disposed`, `RevisionOverflow`, `CallbackDepthExceeded`, `OwnerThreadViolation`. |

### 2.6 Existing owner-thread and queued-work rules (existing)

Source: `Plugin/OwnerQueue.cs`, `Plugin/Plugin.cs`, `Plugin/Services.cs`, `OwnerThreadAdmission.cs` (**STATIC VERIFIED**).

- Live reads and writes require the host owner-command context.
- The owner queue is per plugin/generation, bounded (capacity 64), and runs callbacks on the owner thread.
- `TryPostToOwner`, `RunOnServerAsync`, `RunOnce`, `RunEvery` are the plugin-facing owner-work helpers. The queued generation rejects work once stopped; pending work is stopped/cancelled on unload.
- A generation's `LifetimeToken` is cancelled on unload. Queue callbacks do not survive generation retirement.
- Async code must not block or yield between the precondition check and the commit.
- The host catches and logs callback faults; failures of queued callbacks are not returned to a command sender.
- The custom-item registry requires registration on owner work after the first drain; unload removes registrations and destroys owned instances.

## 3. Exact gaps in the current public surface

These are the gaps this design addresses or explicitly records. They are not claims that an implementation exists.

| Gap | Exact current condition | Consequence | Handled by |
|---|---|---|---|
| G-01 Typed outcomes absent | Inventory operations return `bool` or throw; no operation result or error code. | Callers cannot branch on stale/revision/validation/unsupported without exception handling. | New service result types (§4, §6). |
| G-02 No operation identity | No command id or logical operation identity for inventory mutations. | No idempotency; a retry can grant twice. | §8. |
| G-03 No inventory revision | No revision on `Inventory`, `InventorySnapshot`, any sync mutation, or any event. | No compare-and-swap for concurrent operations; lost updates and ambiguous retries. | New `InventoryState.Revision` and exact preconditions. |
| G-04 Revision not in reads | The only capture, `Inventory.Capture()`, has no revision. | A caller cannot form a safe precondition from a read. | New `ReadInventory` and `InventoryState`; existing `Capture` unchanged. |
| G-05 No durable item value | `Item` is a live handle; `InventorySnapshot` embeds live items; the only durable item identity used by events is task-65's proposed `ItemRef`. | Queued work cannot safely carry a live handle into a later owner phase. | Adopt `ItemRef`; do not use `Item` as a queued target. |
| G-06 Serial-only target ambiguity | `TryDrop`, `TrySelect`, `TryGetFirearm`, and `TrySetAmmo`-targeted state are serial/current-item based; `TryRemoveFirst` is type- and order-based. | Serial reuse and multiple copies of one type make exact target selection and idempotency unreliable. | Every new item operation takes `ItemRef` (owner + serial + generation + type); remove is exact-target only. |
| G-07 No exact-item remove | Only `TryRemoveFirst(ItemTypeId)` exists. | No API to remove a specified serial/generation and distinguish which copy was removed. | `RemoveItem(ItemRef)` as a public addition. |
| G-08 No revision-guarded atomic sequence for custom initial state | `Inventory.Add<T>(state)` validates, spawns, sets state, and attempts destroy on failure. It is synchronous and untyped. | Per-operation preconditions/idempotency do not cover this helper. | New `GiveCustomItem` with initial state only for the owning plugin generation; validation before mutation and cleanup on state failure. |
| G-09 No typed grant results | `TryGive` returns a bool and an out serial; `Add`/`Give` return live handles or throw. | Caller cannot tell validation vs state vs target failure or receive a durable identity atomically. | New results with `ItemRef`. |
| G-10 No permission boundary for inventory operations | Sync methods are callable by any plugin on owner thread; no permission concept applies. | Any plugin can exercise all inventory effects without a gate. This is an intentional trusted-plugin boundary, but it is undocumented as a policy. | Documented; commands carry the admin gate (§7). No new plugin permission system. |
| G-11 No sender-kind filter for admin inventory commands | Permission gates allow a client-console player who holds the permission. `RegisterPublic` is available to all senders. | A granted admin permission alone would allow client-console item manipulation. | Proposed bridge policy: admin-only sender allowlist + explicit target (§7). |
| G-12 No typed command result delivery | Inline command handlers return only a string; queued handlers only acknowledge admission. | The service's `OperationResult` cannot be returned through the existing command API; a read command cannot reply with a snapshot after queueing. | Scope decision: no read command; mutation commands acknowledge only; typed outcomes are for service callers (§7.4). |
| G-13 No custom-state ownership check in the current instance API | Any caller with serial+generation can set state through `CustomItemInstance`; there is no caller-generation check. | A plugin could corrupt another plugin's custom item state. | New service restricts `SetCustomItemState` and non-empty initial state to the custom type's owning plugin generation. Existing public API is untouched; the restriction applies to the new path. |
| G-14 No command-bound generation/round in public SDK | Plugins have no public current-generation id (STATIC VERIFIED: no SDK member exposes it). Existing NextGen envelopes require one. | Plugins cannot build valid `CommandEnvelope` values themselves. | The host stamps current generation and round and owns the `CommandProcessor` mapping; public requests carry only `CommandId` (§8.1). |
| G-15 Public SDK does not reference NextGen runtime | `SLForge.SDK.csproj` has no project/runtime reference (STATIC VERIFIED). | The existing typed primitives are not reachable from the public surface as packaged today. | Required dependency decision (§9, G-12). |
| G-16 No durable idempotency beyond an LRU | `CommandProcessor` caches at most its capacity (default 1024 per processor); eviction makes a replay a new execution. | Pickup spawn/destroy have no revision guard, so a replay after eviction can duplicate or misreport. Inventory mutations rely on exact revisions to turn an evicted replay into `RevisionMismatch`. | Documented as an acceptance limitation; pickup idempotency requires a durable index or a new guarantee (§8.3). |
| G-17 Pickup create/destroy not revisioned | Pickups have handles and snapshots but no revision. There is no pickup bundle revision. | No compare-and-swap for world-object mutations; only handle generation and the idempotency cache guard them. | Explicitly out of the inventory revision domain; acceptance limitation G-16 applies. |
| G-18 No existing lab exercises this typed surface | The CustomItems lab uses the legacy custom-item APIs; no lab calls a typed inventory operation. | A successful build of the API would not demonstrate behavior without a lab extension. | Mapping in §10; a future lab extension is required for acceptance. This task implements none. |
| G-19 Attachment command argument unresolved | `AttachmentIdentifier` has no fixed shape in task-65; the current host setter takes a raw `uint` code. | A command surface typed with `AttachmentIdentifier` would invent semantics. | Keep the existing `uint` requested/actual code in the command/service (§5.4); events retain their own unresolved `AttachmentIdentifier`. |
| G-20 `ItemRef` not frozen | Task-65 marks `ItemRef` as proposed pending the A2 WP-0 ADR. | This design cannot be accepted before that identity is frozen. | Adopt it as a named dependency; do not redefine a second item identity. |

## 4. Proposed public service (additive)

### 4.1 Placement and capability probe

**PROPOSED** new optional capability member on `IModuleContext`:

```csharp
namespace SLForge.SDK.Plugin;

public interface IModuleContext
{
    // Existing members omitted...

    /// <summary>
    /// Optional host inventory command service. Null when the host does not offer it.
    /// All members require the opening generation's owner thread.
    /// </summary>
    SLForge.SDK.Features.Items.IInventoryOperations? InventoryOperations => null;
}
```

Why this shape:

- It is additive with a default implementation, so existing implementations of `IModuleContext` continue to compile.
- It is optional at runtime: an older host or a host without the capability returns `null`; a plugin must probe rather than assume the service.
- It is not placed in `IServiceAccess` because that registry is the plugin service registry; a host-owned gameplay capability should not be replaceable by a plugin `Register<T>` call.
- `InventoryOperations` is distinct from the existing `Inventory` value type and does not collide with it.

**Depends on:** the frozen `ItemRef` identity (§5.2) and access to the NextGen runtime types from the SDK (§9).

### 4.2 Interface

```csharp
namespace SLForge.SDK.Features.Items;

public interface IInventoryOperations
{
    OperationResult<InventoryState> ReadInventory(PlayerIncarnationIdentity owner);

    OperationResult<InventoryChangeResult> GiveItem(GiveItemRequest request);
    OperationResult<InventoryChangeResult> GiveCustomItem(GiveCustomItemRequest request);
    OperationResult<InventoryChangeResult> GiveAmmo(GiveAmmoRequest request);
    OperationResult<InventoryChangeResult> SetAmmo(SetAmmoRequest request);
    OperationResult<InventoryChangeResult> RemoveItem(RemoveItemRequest request);
    OperationResult<InventoryChangeResult> ClearInventory(ClearInventoryRequest request);
    OperationResult<InventoryChangeResult> DropItem(DropItemRequest request);
    OperationResult<InventoryChangeResult> SelectItem(SelectItemRequest request);
    OperationResult<InventoryChangeResult> SetCustomItemState(SetCustomItemStateRequest request);
    OperationResult<InventoryChangeResult> SetFirearmAmmo(SetFirearmAmmoRequest request);
    OperationResult<FirearmAttachmentChangeResult> SetFirearmAttachments(SetFirearmAttachmentsRequest request);
    OperationResult<PickupSnapshot> SpawnPickup(SpawnPickupRequest request);
    OperationResult<PickupSnapshot> DestroyPickup(DestroyPickupRequest request);
}
```

`OperationResult<T>` and its status/error components are the existing NextGen runtime types (§2.5). `ReadInventory` returns a failure result for owner-thread violations and an inactive caller generation; it does not throw for those conditions.

**No new read method for pickups is proposed.** `Pickups.List/Get/TryGet` already exist and remain the pickup read path. Spawn/destroy results are snapshots. No new firearm/custom-state read method is proposed; existing item/firearm snapshots and the item-use callback remain the detailed read paths. This avoids inventing a second set of snapshot APIs before their need is demonstrated.

### 4.3 Proposed argument types

All records are immutable. `CommandId` is chosen by the caller; generation and round are bound by the host. `RevisionPrecondition` is the existing type.

```csharp
public sealed record GiveItemRequest(
    string CommandId,
    RevisionPrecondition ExpectedInventoryRevision,
    PlayerIncarnationIdentity Owner,
    ItemTypeId Type);

public sealed record GiveCustomItemRequest(
    string CommandId,
    RevisionPrecondition ExpectedInventoryRevision,
    PlayerIncarnationIdentity Owner,
    string TypeId,
    string InitialState);

public sealed record GiveAmmoRequest(
    string CommandId,
    RevisionPrecondition ExpectedInventoryRevision,
    PlayerIncarnationIdentity Owner,
    ItemTypeId AmmoType,
    ushort Amount);

public sealed record SetAmmoRequest(
    string CommandId,
    RevisionPrecondition ExpectedInventoryRevision,
    PlayerIncarnationIdentity Owner,
    ItemTypeId AmmoType,
    ushort Amount);

public sealed record RemoveItemRequest(
    string CommandId,
    RevisionPrecondition ExpectedInventoryRevision,
    ItemRef Item);

public sealed record ClearInventoryRequest(
    string CommandId,
    RevisionPrecondition ExpectedInventoryRevision,
    PlayerIncarnationIdentity Owner);

public sealed record DropItemRequest(
    string CommandId,
    RevisionPrecondition ExpectedInventoryRevision,
    ItemRef Item);

public sealed record SelectItemRequest(
    string CommandId,
    RevisionPrecondition ExpectedInventoryRevision,
    ItemRef Item);

public sealed record SetCustomItemStateRequest(
    string CommandId,
    RevisionPrecondition ExpectedInventoryRevision,
    ItemRef Item,
    string State);

public sealed record SetFirearmAmmoRequest(
    string CommandId,
    RevisionPrecondition ExpectedInventoryRevision,
    ItemRef Item,
    int Rounds);

public sealed record SetFirearmAttachmentsRequest(
    string CommandId,
    RevisionPrecondition ExpectedInventoryRevision,
    ItemRef Item,
    uint RequestedAttachmentCode);

public sealed record SpawnPickupRequest(
    string CommandId,
    ItemTypeId Type,
    Vector3 Position,
    Quaternion Rotation);

public sealed record DestroyPickupRequest(
    string CommandId,
    EntityHandle Pickup);
```

Required input semantics (all **PROPOSED** validation rules):

- `CommandId`: non-empty, no whitespace-only value, no control characters, at most 128 UTF-16 code units. It is required for every mutation. It must not be reused for a different logical operation in the same plugin generation. `SpawnPickup` and `DestroyPickup` also require it. `ReadInventory` has no command id.
- `ExpectedInventoryRevision`: must be `RevisionPrecondition.Exact(...)` for every player-inventory mutation. `RevisionPrecondition.None` is rejected with `ValidationFailed` / `MissingRevision`. There is no implicit "current revision" read for service callers; they read first. (The command bridge reads at execution, §7.5.)
- `Owner`: must be a resolvable `PlayerIncarnationIdentity`. A non-default/default identity is `ValidationFailed`; a captured identity that no longer resolves is `Stale`.
- Item target types use `ItemRef` from task-65. For all item-target operations, `ItemRef.Owner` is the target owner. A different owner cannot be supplied separately, so a target cannot be spliced together from unrelated snapshots.
- `Type` for `GiveItem` must be a non-`None` stock item type accepted by the host's grant path. Ammo types are not accepted through `GiveItem`; use `GiveAmmo`.
- `TypeId` and `InitialState`: `TypeId` must name a currently registered custom item type. State is limited to 16384 UTF-8 bytes and must not contain NUL. A non-empty `InitialState` is allowed only when the calling plugin generation owns that custom type. The same ownership rule applies to `SetCustomItemState`.
- `GiveAmmo`: `Amount > 0`; `SetAmmo`: any `ushort` including 0; both take the host's reserve-ammo limits. Ammo type validity and limits are host checks.
- `SetFirearmAmmo`: rounds value is a host-validated integer; negative and over-limit values are validation failures. The item must be the applicable host firearm.
- `SetFirearmAttachments`: `RequestedAttachmentCode` is the host's current raw `uint` bitmask. The result contains both requested and host-validated actual codes, so normalisation is never hidden. No `AttachmentIdentifier` is used here.
- `SpawnPickup`: position and rotation are values; no revision precondition. `DestroyPickup`: target is the pickup's generational `EntityHandle`.
- Existing `ItemTypeId` values may be cast from integers. The host must reject unsupported values; this design adds no enum member table.

### 4.4 Proposed result and snapshot types

```csharp
public sealed record InventoryState(
    PlayerIncarnationIdentity Owner,
    Revision Revision,
    IReadOnlyList<ItemRef> Items,
    IReadOnlyList<AmmoEntry> Ammo,
    ItemRef? CurrentItem);

public sealed record InventoryChangeResult(
    InventoryState Inventory,
    ItemRef? AffectedItem);

public sealed record FirearmAttachmentChangeResult(
    InventoryState Inventory,
    ItemRef Item,
    uint RequestedAttachmentCode,
    uint ActualAttachmentCode);
```

Rules:

- `InventoryState` is a defensive, flat copy of state at the moment of the operation. The lists are read-only copies; they are not live views of the native inventory and contain no live handles. Immutability is a value guarantee, not a claim that native state cannot change after the copy.
- `Revision` is the inventory revision of the represented state. On `Applied`, it is the revision **after** the mutation. On a failed result there is no payload state.
- `InventoryChangeResult.AffectedItem` is the new `ItemRef` for a grant, or the target `ItemRef` for an item-target mutation. It is `null` only for operations with no single affected item (for example, some clear/ammo operations may choose to expose the target only via inventory).
- A successful mutation returns the post-mutation inventory state so callers do not need an immediately adjacent read to continue. The revision in that state is the next precondition.
- `AffectedItem` for a give is always based on the host-observed insertion identity; it is not constructed from a guessed serial.
- `PickupSnapshot` is the existing value type and remains the pickup result. On spawn, the existing semantic applies: if the host does not list the new pickup immediately, the serial can be 0 and the handle is the identity; callers must refresh before trusting serial/pose. This design does not change that.
- `AmmoEntry` is the existing reserve-ammo record. `CurrentItem` is `null` when nothing is held.

### 4.5 Proposed operation semantics

| Operation | Required visible effect | Existing behavior it preserves |
|---|---|---|
| `ReadInventory` | One owner-step capture of revision, item refs, reserve ammo, current item. No mutation. | Same facts available through `Inventory.Snapshots`/`Ammo`/`CurrentSerial`, without live handles and with a revision. |
| `GiveItem` | Grant exactly one stock item; return its insertion identity; bump revision once. | Existing non-ammo admin grant path; rejects ammo types. |
| `GiveCustomItem` | Grant one registered custom item, optionally with initial state; return its exact serial+generation; bump revision once. | `Inventory.Add<T>(state)` behavior, but typed, revisioned, and ownership-checked for state. |
| `GiveAmmo` | Add reserve ammo only; bump revision once. | Not magazine rounds. Amount 0 is invalid. |
| `SetAmmo` | Set exact reserve amount, including 0; bump revision once. | Existing reserve-ammo limits. |
| `RemoveItem` | Remove exactly the item identified by `ItemRef`; bump revision once. | New exact-target route; does not use `RemoveFirst`. |
| `ClearInventory` | Remove all held items in one committed operation; bump revision once. | Whole-inventory strip, now revision-guarded and typed. |
| `DropItem` | Drop exactly the identified item through the existing drop path; bump revision once. If the native drop path does not remove it, no successful revision. | Jar/primed drop side effects are not bypassed. |
| `SelectItem` | Select exactly the identified item (or holster semantics are not exposed through this service). | Native selection restrictions apply. Holster remains a serial-0 call on the existing API only. |
| `SetCustomItemState` | Set the state of the exact custom item; bump revision once. Allowed only for the custom type's owning plugin generation. | Existing state bytes limit and no NUL. |
| `SetFirearmAmmo` | Set magazine rounds on the exact idle, applicable firearm; bump revision once. | Existing `Firearm.TrySetAmmo` host restrictions. |
| `SetFirearmAttachments` | Apply the requested raw code to the exact applicable firearm; return requested and actual; bump revision once. | Existing "currently held, non-busy" rule and host validation are not relaxed. |
| `SpawnPickup` | Spawn one pickup with position/rotation; return its handle snapshot. No inventory revision change. | Existing `Pickups.TrySpawn` behavior and unknown-serial caveat. |
| `DestroyPickup` | Destroy exactly the generational pickup handle; return its last snapshot. No inventory revision change. | Existing handle/generation semantics. |

"Bump revision once" means exactly one commit step for that target, not once per item. A failed or replayed command does not bump it.

## 5. Durable identities, snapshots, and handles across generations

### 5.1 The rule

A live handle is valid only inside the owner phase and plugin generation that opened it. No live handle is carried in a queued operation, a `CommandEnvelope`, a revisioned result, or a snapshot. Durable targets are value identities, and every execution resolves them again before committing. A value snapshot is evidence of a past observation, **not proof of current existence**.

### 5.2 Adopted `ItemRef`

Adopt task-65's proposed shared identity without changing its shape:

```csharp
public readonly record struct ItemRef(
    PlayerIncarnationIdentity Owner,
    ushort Serial,
    ulong Generation,
    ItemTypeId Type);
```

- It is proposed, not frozen (task-65 G2, A2 WP-0 ADR pending).
- `ItemRef` is the target for all item-addressed operations and the item value inside `InventoryState`.
- It carries the insertion generation, preserving the distinction that the native item serial can be reused.
- It carries the owner incarnation, so player reconnect/reuse cannot redirect an item operation.
- It carries the type for diagnostics and matching; the target is still resolved by the owner/serial/generation triplet.
- It contains no live API facade. Constructing a well-formed `ItemRef` does not authorize an operation; resolution and ownership checks happen at execution.
- The public request must not accept separate fields that can disagree with the `ItemRef` owner. The record keeps the identity atomic.

### 5.3 Existing identity types and their permitted use

| Identity | Cross-owner-phase? | Cross-generation? | Use in this design |
|---|---|---|---|
| `Item` | No | No | Never queued; can be read/used in current owner work. Its `Generation` is copied into `ItemRef` for the service. |
| `Inventory` | No | No | Never queued; used only for immediate reads/writes on the owner thread. |
| `Player` | No | No | Never queued as a target. Use its `Identity` only for diagnostics; use `PlayerIncarnationIdentity` for durable commands. |
| `PlayerIdentity` | Not durable for reconnect | No | Existing live metadata snapshot. Not a command target. |
| `PlayerIncarnationIdentity` | Yes, as a value to resolve | Re-resolution can fail or resolve to a different current player; it is not a live authority | Durable player target for inventory commands and the owner component of `ItemRef`. |
| `ItemRef` | Yes, as a value to resolve | Resolution uses the generation; a recycled serial resolves to another item and yields `Stale` for the old ref | Durable item target. |
| `PickupSnapshot` | Yes, as value evidence | Handle generation is part of the identity; an old handle is not reused for a different object | Return value and read-side evidence. For mutation, queue only `EntityHandle` (no live `Pickup`). |
| `EntityHandle` | Yes | Generation-aware | Pickup target and read handle. |
| `ItemTypeId` | Yes | N/A | Value argument and snapshot field. |
| `CustomItemInstance` | No as a live mutation facade | No | Not queued. Its serial+generation may inform an `ItemRef`; destruction/ownership follows custom registration lifetime. |
| `CustomItemType` | No | No | Not exposed by the new service. Custom type liveness is checked by type id at resolution. |
| `Firearm`, `FirearmSnapshot` | No as live facade (snapshot values are copyable) | No generation on the snapshot alone | `Firearm` is never queued. `FirearmSnapshot` is read-side data; it lacks an owner/generation and is therefore paired with `ItemRef` by the caller. |

### 5.4 `AttachmentIdentifier` and attachment codes

Task-65 leaves `AttachmentIdentifier` unresolved (G3). This design does **not** define its shape and does **not** use it as a command argument. The current public setter `Firearm.TrySetAttachments(uint requested, out uint actual)` and `FirearmSnapshot.AttachmentCode` use a raw `uint` attachment code, and the host can return a normalised code different from the request. The new operation preserves exactly those semantics:

- Request field: `uint RequestedAttachmentCode`.
- Result fields: `uint RequestedAttachmentCode`, `uint ActualAttachmentCode`.
- Event payloads continue to own the unresolved `AttachmentIdentifier` representation.

Once an ADR freezes `AttachmentIdentifier`, a later additive API can accept it and project to this host code. This design does not imply the current raw code is the final event representation.

### 5.5 Generation-lifetime behavior of the new surface

The following are **PROPOSED** bounds to be implemented by the host service:

- A service instance belongs to a host generation. A call whose owning plugin generation has retired returns `OperationStatus.Expired` with `ErrorCode.GenerationMismatch` and performs no mutation.
- A command admitted under generation G cannot commit under G+1. The host binds `GenerationId` when processing; queued plugin work that survives no unload cannot cross G→G+1 because the generation owner queue cancels on unload. The service is not a back door around that rule.
- Round binding follows the same rule using the host's current round epoch. A command whose bound round differs at execution returns `Expired`/`RoundMismatch`.
- Custom item registrations and instances are not transferable across their owner plugin generation. A call that tries to set state of a retired plugin's custom item fails as `NotFound`/`Stale` or `Unsupported`/`Rejected` according to the resolution step; it never writes into a new generation's instance. The exact mapping is a handler rule; see §6.
- `PlayerIncarnationIdentity` and `ItemRef` values may be retained after a generation ends. Retaining or copying them grants no authority. A later resolution that fails with the supplied generation or owner yields a typed failure.
- Pickup handles retained after a world/generation reset are not authority. The host resolves the handle; if it no longer exists, `DestroyPickup` returns `Stale`.
- No live handle is stored in `CommandProcessor` payloads or cache entries. Cached results contain only immutable values. The service must not enable cache entries to resurrect live handles.

## 6. Typed result and error semantics

**Accepted shared cross-surface status convention (O-16 closed at the design level; runtime verification NOT RUN).** Across the typed command surfaces, `OperationStatus.Applied` means the typed operation was accepted or handled successfully at the command boundary. Whether an authoritative state change has been observed is carried by the surface's own result or receipt, and must not be inferred from the status alone. This inventory surface is fully synchronous: every successful mutation is a commit, and the returned post-state and revision are the commit evidence, so `Applied` here always means an observed commit. A deferred surface (task-75's `ActionReceipt`) may use `Applied` with `CommitObserved=false` to mean accepted but not yet observed; its callers must read the receipt and must not infer a state change from `Applied`. This defines the meaning of the existing status only; it introduces no new `OperationStatus`.

### 6.1 Status mapping for this surface

All statuses are the existing `OperationStatus` values. The table defines which ones this surface actually produces. "No effect" means the operation reports failure without a successful revision bump.

| Status | When produced here | Error code and details | State effect | Cached by the processor? |
|---|---|---|---|---|
| `Applied` | Mutation committed, or read captured, or pickup created/destroyed. On this synchronous surface, success always denotes an observed action. | None. Result payload present only for `OperationResult<T>` success. | Exactly the described effect; one revision bump for inventory mutations. | Yes (mutations); read is not through a command processor. |
| `Rejected` | A well-formed request is refused by a host/game rule (for example, the player cannot be given the item, the item cannot be dropped, the firearm is busy, the player is unavailable in a way the handler maps to rejection). Also the off-owner rejection from the existing runtime. | `Rejected`; off-owner uses `OwnerThreadViolation`. | No successful effect/revision. Handler faults are not semantic rejections. | Yes for handler results, including this status; off-owner is rejected before caching. |
| `Stale` | Supplied player incarnation no longer resolves; `ItemRef` resolves by owner+serial to a different generation (serial reuse); pickup handle no longer exists; queued target was resolved earlier and is no longer valid. | `StaleEntity`. | No effect. | Yes when produced by a handler. |
| `RevisionMismatch` | Current inventory revision differs from the required exact `ExpectedInventoryRevision`. | `RevisionMismatch` with `expectedRevision` and `actualRevision` (typed details plus `OperationError.Revision`). | No effect. | Yes when produced by a handler. |
| `Expired` | Bound generation or round differs at execution; caller generation is inactive. | `GenerationMismatch` or `RoundMismatch`; inactive caller uses `GenerationMismatch`. | No effect. | Generation/round checks occur before caching; an inactive-caller service result is not a processor cache entry. |
| `ValidationFailed` | Malformed command id, missing required exact revision, invalid state (NUL, over 16384 UTF-8 bytes), invalid amount, invalid custom type id/unknown custom type, wrong item category, malformed handle, or an envelope validation failure. | `InvalidCommand` for command id/envelope errors; `MissingRevision` for a missing revision; `ValidationFailed` for argument validation; `NotFound` is used where the failure is strictly "unknown custom type". | No effect. | Yes when handler validation fails; envelope failures are returned before the cache. |
| `Unsupported` | The operation is not available for this host/item/target capability (for example, a requested state mutation on an item the host cannot classify as a custom item, or a firearm operation on a non-applicable item where the host models it as "unsupported capability" rather than a rejecting rule). | `Unsupported`. | No effect. | Yes when handler-derived. |
| `NotFound` | An unknown custom item type id; a non-resolving item serial where no matching item exists; a pickup that never existed or whose identity does not match (choose this only when the handler cannot distinguish "gone" from "never existed"); unknown/unsupported target. | `EntityNotFound`. | No effect. | Yes when handler-derived. |
| `Cancelled` | Reserved by the type system. This surface does not add a pre-commit cancellation hook or event action; it must not be emitted merely because a pre-event could theoretically cancel. | `Cancelled`. | No effect. | N/A until a hook exists. |
| `Duplicate` | Not emitted by a `CommandProcessor` replay. A replay returns the cached original result (which may itself be `Applied`). A dedicated adapter that explicitly reports duplicate dispatch could use this status outside this design. | N/A here. | No additional effect. | N/A. |
| `CallbackDepthExceeded` | Not produced by this surface; this surface does not synchronously invoke plugin event callbacks inside the commit step. | `CallbackDepthExceeded` if a future callback design creates this condition. | No effect guaranteed only if the commit step is reentrancy-safe. | N/A. |

### 6.2 Resolution rules to keep the mapping deterministic

- **Player target:** A supplied `PlayerIncarnationIdentity` that no longer resolves at execution returns `Stale`/`StaleEntity`. A syntactically invalid/default target is `ValidationFailed` and never reaches lookup.
- **Item target:** locate the owner, then the exact serial. No serial => `NotFound`; serial present with a different generation or owner component => `Stale`. Do not fall back to "first item of this type". Do not use only a serial lookup.
- **Pickup target:** an `EntityHandle` that no longer resolves => `Stale`; a default/unassigned handle is `ValidationFailed`.
- **Custom type:** unknown/retired custom type id for a new grant => `NotFound`; the custom type exists but the caller is not its owning generation for a state write => `Rejected` with `Rejected` (or a dedicated detail; no new error code is added). It must not mutate another plugin's state.
- **Revision mismatch is not stale:** a mismatch means the target exists and the caller's view is behind; the target identity is not stale. Do not collapse the two.
- **NotFound vs Stale:** prefer the more specific condition where it can be established without inventing history. The service must not use `NotFound` for a handle whose generation was reused (that is `Stale`) or `Stale` for a malformed/default value (that is `ValidationFailed`).
- **No fallback to a different target.** If the exact item is absent, do not remove "the first item of that type" and do not select another firearm. This is a design requirement to preserve event identity.

### 6.3 Faults versus expected failures

- Expected business outcomes (rules, validation, stale targets, revision mismatch) are typed failures, not exceptions.
- A native primitive returning a competing outcome (for example, a drop path refusing because of game state) is mapped to `Rejected` or a more specific typed status.
- Unexpected handler exceptions are allowed to escape to the existing `CommandProcessor`, which maps them to `Rejected` + `HandlerFault` and caches that result. The service must not blanket-catch all exceptions and disguise a fault as a rule rejection.
- `GameEntityUnavailableException` from a live operation is not a type in the result; the handler must translate anticipated unavailable-target conditions to `Stale`/`NotFound`. If the host cannot distinguish a fault from unavailability, it must fail as `Rejected`/`HandlerFault` rather than guess.
- A recorded `Rejected` + `HandlerFault` result is cached. Reusing the same command id after a fault returns the cached fault. The caller must not assume the state is untouched. The command id contract is therefore "at most once", not "retry with the same id".

## 7. Permissions and command sender rules

### 7.1 The two boundaries

1. **Plugin service boundary** (§4): any loaded plugin can call `IInventoryOperations` on its owner thread. No admin permission applies. This is consistent with the existing public API, where any plugin can call `Inventory.TryGive`, etc. The service is not a sandbox; it adds revisioned, typed behavior and custom-state ownership. It does not introduce a plugin-manifest permission system.
2. **Administration command boundary** (§7.2): the only new permission-gated access. The proposed inventory command bridge registers commands through `IPluginCommands` and is checked by the existing permission gate plus an additional sender-kind policy.

### 7.2 Proposed command family

These names are **PROPOSED command-surface additions**, not existing commands. Their registration must respect the existing name rules and built-in precedence; if a name is already claimed, registration fails or is resolved by the host before the bridge is active. This design does not add engine/server commands.

All commands below are admin commands. None is callable from the client console.

| Proposed command | Arguments | Existing permission | Service mapping | Allowed sender kinds |
|---|---|---|---|---|
| `slforge-inv-give` | `<player> <item>` | `AdminPermission.GivingItems` | `GiveItem` (stock) | `ServerConsole`, `RemoteAdmin` |
| `slforge-inv-give-custom` | `<player> <custom-type-id>` | `AdminPermission.GivingItems` | `GiveCustomItem` with empty initial state | `ServerConsole`, `RemoteAdmin` |
| `slforge-inv-give-ammo` | `<player> <ammo> <amount>` | `AdminPermission.GivingItems` | `GiveAmmo` | `ServerConsole`, `RemoteAdmin` |
| `slforge-inv-set-ammo` | `<player> <ammo> <amount>` | `AdminPermission.GivingItems` | `SetAmmo` | `ServerConsole`, `RemoteAdmin` |
| `slforge-inv-remove` | `<player> <serial>` | `AdminPermission.PlayersManagement` | `RemoveItem` after exact item resolution | `ServerConsole`, `RemoteAdmin` |
| `slforge-inv-clear` | `<player>` | `AdminPermission.PlayersManagement` | `ClearInventory` | `ServerConsole`, `RemoteAdmin` |
| `slforge-inv-drop` | `<player> <serial>` | `AdminPermission.PlayersManagement` | `DropItem` after exact item resolution | `ServerConsole`, `RemoteAdmin` |
| `slforge-inv-select` | `<player> <serial>` | `AdminPermission.PlayersManagement` | `SelectItem` after exact item resolution | `ServerConsole`, `RemoteAdmin` |
| `slforge-inv-set-firearm-ammo` | `<player> <serial> <rounds>` | `AdminPermission.GivingItems` | `SetFirearmAmmo` after exact item resolution | `ServerConsole`, `RemoteAdmin` |
| `slforge-inv-set-attachments` | `<player> <serial> <code>` | `AdminPermission.GivingItems` | `SetFirearmAttachments` after exact item resolution | `ServerConsole`, `RemoteAdmin` |

Deliberate omissions:

- **No read command.** `ReadInventory` is service-only in this design. A queued command cannot return a snapshot through the current `string?`/acknowledgement command surface (G-12). Adding such a command requires a host async-reply mechanism, which is out of scope.
- **No `set-custom-state` command.** The owning plugin alone may write custom state through the new service. An admin command would inject opaque plugin state without the owner's validation (G-13).
- **No pickup commands.** Pickup spawn/destroy remain plugin/service operations. Existing world/lab commands own world-object tools; no new pickup chat commands are proposed.
- **No custom initial state from a command.** `slforge-inv-give-custom` passes an empty initial state; non-empty initial state is service-only for the owning plugin. This prevents command-level bypass of custom-item invariants.

### 7.3 Sender-kind matrix

"Allowed" means the bridge allows dispatch **and** the existing permission gate accepts it. The server console's effective mask is all bits.

| Sender kind | Admin mutation commands | Read/service via plugin command | Notes |
|---|---|---|---|
| `ServerConsole` | Allowed with an explicit target. Permission gate passes by the all-bits console mask. | A plugin may expose a read command; it has no console player. | Never default to a player, "all", or the last target. The console has no player identity. |
| `RemoteAdmin` | Allowed only with the required permission and an explicit target. | Same; requires the explicit target. | A remote-admin player is still not an implicit target. They must name the target. |
| `ClientConsole` | **Denied**, even when the player holds the required permission. | A plugin could intentionally register a self-service/public command under existing rules. This is outside the inventory admin bridge. | This is an additional bridge policy, not current `IPluginCommands` behavior. Do not rely on the permission gate alone. |
| `Query` | **Denied**. | Not an administration surface. | The bridge must reject Query before dispatch. |

This policy is a **PROPOSED behavior addition** for the inventory command bridge. It is testable by invoking the bridge command as each `CommandSenderKind`; those checks are **NOT RUN**.

### 7.4 Why sender kind must be checked explicitly

The current `IPluginCommands` documentation says a permission without a grant is denied "including client-console players"; a permission with a grant is not restricted by sender kind. `RegisterAdmin` gates by permission only. Therefore an inventory admin bridge that wants the matrix above must, after the host's permission check, verify `PluginCommandContext.SenderKind` is `ServerConsole` or `RemoteAdmin`. This design does not change `RegisterAdmin` because that would alter existing public semantics.

### 7.5 Target resolution and command feedback

- `<player>` is resolved to a `PlayerIncarnationIdentity` when the queued owner callback executes, using the same uniqueness rules as existing player queries (RA id, unique nickname/prefix). A missing or ambiguous query is a command parse/usage failure, not a mutation.
- `<serial>` is resolved to the exact `ItemRef` for that player at owner execution before calling the service. The command's arguments are parsed at admission; the player/item resolution and revision read happen in the owner callback immediately before the service call. The revision is then passed as the exact current value, so an unrelated change between dispatch and execution does not cause a spurious human-command failure; the service still perform the check-and-commit atomically.
- A successful command path is queued; the sender receives the existing acknowledgement ("Queued."), not the typed service result. The bridge logs the typed result for operational diagnosis and must not claim success to the sender before the operation returns `Applied`.
- Command retries are idempotent only when the bridge reuses the same `CommandId`. The bridge is expected to generate a fresh command id per accepted invocation; it must not synthesize a second command id for an internal retry of the same invocation.
- The command bridge must not trust user-supplied target strings beyond the host's resolution rules and must not accept raw permissions or attribution from the command arguments.

## 8. Idempotency, revisions, and owner-thread protocol

### 8.1 Host bindings for the public command

The caller supplies `CommandId`; the host owns everything else that the existing `CommandEnvelope` requires:

| Field | Source | Public request field? |
|---|---|---|
| `CommandId` | Caller | Yes |
| `GenerationId` | Host's active generation for the plugin/game call | No; plugins cannot expose it today (G-14) |
| `RoundEpoch` | Host's current logical round | No |
| `ExpectedRevision` | Caller's `ExpectedInventoryRevision` (exact), bound per inventory | Yes |
| Payload | The immutable request record | Yes |

The host composes the existing `CommandEnvelope<TCommand>` / `CommandProcessor` internally. Each operation has its own typed processor (different request/result types), so idempotency is scoped to **(operation, generation, current round, command id)**. A command id reused across different operations is not detected; callers must keep ids unique per logical operation and ideally per plugin generation.

### 8.2 Inline vs queued calls

- A plugin service call must be made from its owner context, synchronously. If it is not on the owner thread, the service returns `Rejected` / `OwnerThreadViolation`. It must **not** auto-queue; the caller must use `TryPostToOwner`/`RunOnServerAsync` or a registered queued command. This keeps the operation identity, revision precondition, and result handling explicit.
- A queued plugin action executes on the owner thread. It may then call the service synchronously. The action must re-resolve player/item targets; it must not carry a live `Item`, `Player`, `Inventory`, `Pickup`, or `Firearm` from its admission.
- A command bridge mutation uses a queued command registration so its handler runs on the owner queue. It captures no live handle in the queue closure; it captures the raw arguments and resolves them in the callback.
- The service is not re-entrant through plugin callbacks. The commit step must validate, check, and commit without an `await`, yield, or synchronous plugin callback. Event emission (if any) is outside this design and must not introduce callbacks between the check and the commit. If a future event hook does so, this design's revision and cancellation mapping must be revisited.

### 8.3 Revisions

- One revision is maintained per **player incarnation's inventory**. Its initial value is `Revision.Initial` (0), consistent with the existing revision primitive.
- Every committed player-inventory mutation increments it exactly once. Reads do not change it. Pickup creation/destruction does not change it.
- `ReadInventory` returns that revision with a snapshot. The next operation supplies `RevisionPrecondition.Exact(snapshot.Revision)`.
- On success, all mutating operations return the post-state revision. On failure, no revision is returned as a payload and no bump occurs.
- A handler must re-check the revision against the live target after resolving the revisioned target and before mutating. The check and mutation are one synchronous owner-thread step. If another operation committed in between, the result is `RevisionMismatch` and no mutation is attempted.
- There is no implicit retry inside the service. A caller may re-read and submit a **new command id** with the new revision. Reusing the old id can return the cached old result. Do not silently retry under the same id.
- A command's expected revision is part of its identity. If a caller reuses a command id with a different expected revision or payload, a retained cache returns the original result; if it has been evicted, the new exact revision may allow a new execution. Callers must not deliberately change arguments under the same id.

### 8.4 Idempotency and cache behavior

- The existing `CommandProcessor` provides exactly-once processing **while the entry is retained in the current round**: the first execution is performed, and the result (success or typed failure) is cached; a duplicate returns that cached result unchanged.
- The cache is per processor and bounded by an LRU (default 1024). It is in memory and scoped to the current generation and round; changing either via `BeginGeneration` or advancing the round clears it. It is not a durable transaction log.
- A replay after cache eviction is a new execution. For inventory mutations, the exact expected revision ensures a successful prior mutation cannot be applied a second time: after the first mutation the revision has advanced, so the evicted replay produces `RevisionMismatch`. For pickups, no revision guard exists, so an evicted replay of `SpawnPickup` can create a second pickup and an evicted replay of `DestroyPickup` can change the result from the original snapshot to `Stale`/`NotFound`. This is a **known acceptance limitation** (G-16/G-17) until a durable idempotency index exists or pickups are included in a revisioned domain.
- A cached `Rejected`/HandlerFault result blocks a retry under the same id. At-most-once is the contract. If a caller needs to retry after a fault, it must first reconcile state and use a new id.
- Duplicate detection does not validate that a replay's payload equals the original payload. The command id is the caller's assertion that it is the same logical operation.
- On generation retirement or a round change, the processor/cache scope is retired and its results are no longer reusable. Command ids do not deduplicate across generations or rounds.

### 8.5 Owner-thread and generation check order (proposed)

For a mutation call, the service should perform these steps in order, all synchronously on the owner thread:

1. Check that the caller generation is active; otherwise return `Expired`/`GenerationMismatch`.
2. Validate the basic request shape (command id, non-default owner, non-default item, required exact revision, state length/NUL). Envelope/command-id validation errors are reported before any handler cache lookup.
3. Let the operation's `CommandProcessor` perform its owner-thread, envelope, generation, and round validation and its idempotency cache lookup.
4. On a cache miss, run the handler: resolve the player, item/pickup, and custom-type ownership; verify the revision; validate host-specific rules; perform the native operation; capture the immutable result; increment the revision once for inventory mutations; cache the result.
5. Return the typed result. On owner-thread rejection from the processor, no handler runs and no cache entry is created.

The read path has no command processor; steps 1-2 still apply, then it captures a consistent owner-step snapshot. Off-owner reads return `Rejected`/`OwnerThreadViolation`.

### 8.6 Generation and owner-queue limits

- Queue admission can reject when the per-plugin/generation owner queue is full (capacity 64). The caller must treat that as admission failure, not as a typed mutation result; no command id may be assumed applied.
- When the generation unloads, pending queued callbacks are dropped. The service must not execute a dropped operation later. This includes inventory changes that would otherwise have been applied.
- A custom item's type registration and instances are bound to the owning generation. The service's ownership check must use the caller generation, not a plugin name or the current process-global registration. This is necessary for the G-13/G-16 lifetime rule.

## 9. Dependencies and decisions required before implementation

1. **Freeze `ItemRef`.** The service, its requests, and `InventoryState` all depend on task-65's proposed `ItemRef` shape. A2 WP-0 ADR must confirm its placement and shape. This document does not propose a competing item identity.
2. **SDK-to-NextGen dependency.** The public SDK must expose the selected existing result/revision types or a single shared primitives assembly. Options: (a) add a dependency from the SDK to a shared NextGen primitives assembly; (b) move/promote those primitives to a neutral contracts assembly consumed by SDK and runtime; (c) duplicate them (not recommended, because typed results would diverge). The recommendation is (a)/(b), so there is one `OperationResult`, `OperationStatus`, `OperationError`, `ErrorCode`, `Revision`, and `RevisionPrecondition` definition. This is a packaging decision for the Lead/A2, not a runtime design.
3. **Frozen `ItemTypeId` member table.** Whether later raw values are valid is a host/engine question. The service accepts the enum but requires the host to validate unknown values. It does not add a member table.
4. **Custom-state ownership API.** The host must tell the service which plugin generation owns a custom type so it can enforce the G-13 rule. This can be a host-side association from the existing `IPluginCustomItems.Register` registration; the public service must not accept an owner-plugin claim from the caller.
5. **Pickup idempotency decision.** Either add a durable idempotency index or explicitly accept the evicted-replay limitation for pickup spawn/destroy. This design records the limitation; acceptance cannot claim exactly-once for pickups without resolving it.
6. **The read-in-command gap.** Either add an async command-reply facility or keep `ReadInventory` service-only. This design takes the service-only route. It does not define a new response channel.
7. **`AttachmentIdentifier`.** Keep this surface on the current `uint` code until task-65's attachment identity research is frozen. No command type is proposed from the unresolved shape.

## 10. Mapping to contracts and lab plugins

### 10.1 How to read this mapping

The 101 task-65 contracts are event contracts; they are not defined, changed, or guaranteed by this command/service design. The table lists the event contracts that a surface would **exercise, prepare state for, or be observed through** when the host raises the corresponding events. "Related" does not mean "this operation emits that event"; event emission and cancellation remain the event-pipeline work. The existing task-65 contract spelling and IDs are used exactly.

Each surface also has a lab-consumer status. No new lab plugin is implemented here.

### 10.2 Contract map

| Proposed surface | Task-65 inventory contracts that use or are exercised through it | Lab consumer (existing or proposed) |
|---|---|---|
| `ReadInventory` | No event. It supports every command below and provides the revision token. | **Proposed** future `lab.custom-items` status/verification use; no current lab calls it. |
| `GiveItem` (stock grant) | `SLF3.INVENTORY.ITEM_SPAWN.PRE`, `SLF3.INVENTORY.ITEM_SPAWN.POST`, `SLF3.INVENTORY.ADD_ITEM.POST` (when the host's spawn/grant path raises them). | `lab.custom-items` is the closest existing inventory-lab consumer, but it uses custom-item grants, not stock grants. A future lab stock-grant case would use this; no current caller. |
| `GiveCustomItem` | `SLF3.INVENTORY.ITEM_SPAWN.PRE`, `SLF3.INVENTORY.ITEM_SPAWN.POST`, `SLF3.INVENTORY.ADD_ITEM.POST` if the host raises them; its custom-state content is also visible to the lab's `ItemUseCompleted` callback. | **Current consumer:** `lab.custom-items` uses the legacy `CustomItems.SpawnToPlayer`/`Inventory.Add<T>` path, not this service. **Proposed:** migrate its spawn/state operations to `GiveCustomItem`/`SetCustomItemState`. |
| `GiveAmmo` | No dedicated "grant reserve ammo" contract. It prepares state for `SLF3.INVENTORY.AMMO_CHANGE.PRE`, `SLF3.INVENTORY.AMMO_PICK_UP.PRE`, `SLF3.INVENTORY.AMMO_PICK_UP.POST`, `SLF3.INVENTORY.RELOAD_WEAPON.PRE`, and `SLF3.INVENTORY.RELOAD_WEAPON.POST` when those transitions occur by gameplay. | No current lab consumer. Proposed lab ammunition setup case. |
| `SetAmmo` | Prepares state for `SLF3.INVENTORY.AMMO_CHANGE.PRE` (if the host's route raises it) and the reload/firing paths listed under `SetFirearmAmmo`; the service itself does not raise gameplay state events. | No current lab consumer. |
| `RemoveItem` | `SLF3.INVENTORY.ITEM_REMOVE.POST` when the host raises a removal for the exact item. | No current lab consumer. |
| `ClearInventory` | `SLF3.INVENTORY.ITEM_REMOVE.POST` for items the host removes; if the removal clears the current item, the host may also raise `SLF3.INVENTORY.CHANGE_ITEM.PRE` and `SLF3.INVENTORY.CHANGE_ITEM.STATE`. No per-item order is promised by this service. | No current lab consumer. |
| `DropItem` | `SLF3.INVENTORY.DROP_ITEM.PRE`, `SLF3.INVENTORY.DROP_ITEM.POST`, `SLF3.INVENTORY.ITEM_THROW.PRE`, `SLF3.INVENTORY.ITEM_THREW.POST` as those host transition paths fire. | No current lab consumer. It uses the existing drop path and does not bypass it. |
| `SelectItem` | `SLF3.INVENTORY.CHANGE_ITEM.PRE`, `SLF3.INVENTORY.CHANGE_ITEM.STATE`, `SLF3.INVENTORY.ITEM_SELECT.POST`. | No current lab consumer. |
| `SetCustomItemState` | No direct inventory event in the 101 contract set. The state value is part of the custom-item lifecycle that can be observed through item-use events (`SLF3.INVENTORY.ITEM_USE.PRE/POST`, `SLF3.INVENTORY.ACTIVATE_ITEM_USE.POST`, `SLF3.INVENTORY.COMPLETE_ITEM_USE.PRE/POST`, `SLF3.INVENTORY.CANCEL_ITEM_USE.PRE/POST`) only when the item is subsequently used. | `lab.custom-items` currently uses `CustomItemInstance.SetState`; it is the proposed consumer after migration. |
| `SetFirearmAmmo` | Prepares magazine state exercised by `SLF3.INVENTORY.RELOAD_WEAPON.PRE`, `SLF3.INVENTORY.RELOAD_WEAPON.POST`, `SLF3.INVENTORY.DRY_FIRE_WEAPON.PRE`, `SLF3.INVENTORY.DRY_FIRE_WEAPON.POST`, `SLF3.INVENTORY.DRY_FIRE.POST`, `SLF3.INVENTORY.FIRE_SHOOT.POST`, and `SLF3.INVENTORY.AMMO_CHANGE.PRE` when gameplay fires. | No current lab consumer. |
| `SetFirearmAttachments` | `SLF3.INVENTORY.ATTACHMENT_CHANGE.PRE`, `SLF3.INVENTORY.ATTACHMENT_CHANGE.STATE`. `SLF3.INVENTORY.ATTACHMENT_PREF_SEND.PRE` and `SLF3.INVENTORY.ATTACHMENT_PREF_SEND.POST` are a client preference path, not this server attachment code; this service does not touch it. | No current lab consumer. |
| `SpawnPickup` | Prepares pickup state later exercised through `SLF3.INVENTORY.ITEM_SPAWN.PRE/POST` if the host raises spawn, and through `SLF3.INVENTORY.ITEM_PICK_UP.PRE/POST`, `SLF3.INVENTORY.AMMO_PICK_UP.PRE/POST`, `SLF3.INVENTORY.PICKUP_SEARCH.PRE/POST`, and toy/armor pickup/search contracts when those interactions occur. | No current lab consumer. Proposed pickup setup case; the existing WorldController only uses admin toys, not pickups. |
| `DestroyPickup` | No dedicated pickup-destroy contract in the 101 set. It removes the target before later pickup/search events can occur. | No current lab consumer. |

### 10.3 Lab plugins: actual state and proposed use

| Lab plugin (existing) | Current inventory-command relevance | Proposed use after implementation |
|---|---|---|
| `slforge/lab/plugins/CustomItems` | Uses `Commands.RegisterAdmin("lab-item-spawn", AdminPermission.GivingItems, ...)`, `CustomItems.TrySpawnToPlayer`, `CustomItemInstance.Serial/Generation`, `ItemUseCompleted`, and owner-queued work. It is the current parity baseline for custom-item grant and state behavior. | Use `GiveCustomItem`, `SetCustomItemState`, and `ReadInventory` for status/verification. It must lose no existing behavior. This is a future lab change, not part of this task. |
| `slforge/lab/plugins/AdminTools` | Demonstrates admin-command success/failure replies and `TryPostToOwner`; uses `PlayersManagement` for heal, plus other permissions. It does not call inventory APIs. | Reference for the bridge's sender/permission policy and queued command style. Optionally add admin inventory scenarios; no implementation here. |
| `slforge/lab/plugins/WorldController` | Uses `AdminPermission.FacilityManagement` and admin toys. No pickup API usage. | Future pickup spawn/destroy tests could use the service; no current use. |
| `slforge/lab/plugins/LifecycleStress` | Public status command; generation lifetime stress context. | Use to prove a queued inventory callback is dropped after unload/reload. No current inventory use. |
| `slforge/lab/plugins/FaultInjection` | Tests command/owner faults and status commands. | Use later for handler-fault mapping and at-most-once retry behavior. No current inventory use. |
| `slforge/lab/plugins/DamageController` | Existing NextGen public-registration precedent; no inventory-command usage. | Not a consumer of this surface. |

**Acceptance implication:** the current lab does not exercise the new typed operation surface. A future lab extension is needed to demonstrate the typed status, revision, idempotency, and sender-kind matrix. This task deliberately implements no lab. All such tests are **NOT RUN**.

## 11. Gaps and acceptance limitations after this proposal

The proposed surface resolves the API-level gaps G-01 through G-13, G-19, and G-20 within its boundary. The following remain open or require a decision before any acceptance claim:

| ID | Open item | Effect on acceptance | Required owner |
|---|---|---|---|
| G-12 | Public SDK has no reference to the existing NextGen result/revision primitives. | The API cannot compile as described until packaging is decided. | Lead/A2. |
| G-13 | Custom-state caller ownership is not enforced by today's instance API; the new path must enforce it. | Must be proven with two plugin generations before state operations are accepted. | Implementation + lab. |
| G-14 | Plugins cannot read a public generation id, so they cannot construct command envelopes themselves. | The host must bind generation/round, and that binding must be tested. | Host/runtime owner. |
| G-16 | Idempotency is LRU-bounded; evicted replay is a new execution. | Exactly-once cannot be claimed for pickup create/destroy. Inventory mutations rely on exact revisions. | Design owner; requires durable index or explicit acceptance. |
| G-17 | No pickup revision domain. | Pickup operations have no compare-and-swap; handle identity and the bounded cache are the only guards. | Design owner. |
| G-18 | No current lab exercises this surface. | No acceptance without a lab consumer/test extension. | Lab owner. |
| G-19 | `AttachmentIdentifier` is unresolved. | The surface intentionally exposes only the existing raw code. It cannot be typed against the event identity yet. | A2 ADR. |
| G-20 | `ItemRef` is not frozen. | All request/result types depending on it are provisional. | A2 WP-0. |
| G-21 | No async command reply. | `ReadInventory` remains service-only; admin chat read commands are unavailable. | Host/command owner. |
| G-22 | No per-message batch transaction. | Each command is one operation and one revision; no atomic multi-target batch is promised. | Future scope. |

## 12. Proposed acceptance checks (all NOT RUN)

These are static-design acceptance checks for the future implementation; none was run for task-70.

1. **Current-surface regression:** existing names/signatures from §2 compile and remain callable; none are removed, renamed, or semantically changed. `InventorySnapshot`, `Item`, `PickupSnapshot`, `Firearm`, and custom-item APIs remain.
2. **Result matrix:** each table row in §6.1 has a test for the status and typed `ErrorCode`; revision increments only on `Applied`; no state change on failures.
3. **Revision conflict:** two operations built from the same snapshot produce one `Applied` and one `RevisionMismatch`; the failure leaves all state unchanged.
4. **Idempotent replay:** replay of a successful mutation with the same `(operation, generation, commandId)` executes once and returns the cached original result; replay after the entry is evicted either returns `RevisionMismatch` for inventory mutations or (for pickups) is documented as a new execution. The test must prove that no second grant/remove occurs.
5. **Generation/round expiry:** a command bound to a retired generation or different round returns `Expired` with the specific mismatch code and does not mutate; unload/cancel tests prove queued work is dropped.
6. **Owner-thread enforcement:** direct off-owner calls return `Rejected`/`OwnerThreadViolation` with no side effect; the approved helpers allow the same operation only after re-resolving on the owner thread.
7. **Stale identity:** serial reuse, player disconnect/reconnect, pickup handle reuse, and custom-type retirement produce the specified `Stale`/`NotFound` outcomes; no fallback to the first matching item or current firearm.
8. **Custom-state ownership:** an unrelated plugin generation attempting `SetCustomItemState` or a non-empty initial state is rejected without changing state; the owning generation succeeds. Existing legacy API behavior is not changed by this test; only the new path is checked.
9. **Permissions and sender kinds:** the full sender-kind × operation matrix is checked, including a client-console player who is granted `GivingItems`/`PlayersManagement`; the bridge denies the client-console path even with the permission. The server console and permitted Remote Admin pass. Query is denied. This requires an explicit bridge check, not just the today's permission gate.
10. **Command result limits:** mutation commands acknowledge queue admission and do not claim applied; no read command exists; the typed result is observed only through the service/lab path.
11. **Lab:** `lab.custom-items` runs its current baseline unchanged; a future lab extension exercises the new service and shows the same uses/state across drop/pickup/use and unload behavior.
12. **Build/run labels:** only after implementation and successful builds/tests may any row in this document move from NOT RUN to a verified label. No such evidence is claimed here.

## 13. Explicit non-changes

- No source file was edited by task-70; this document and its JSON companion are the only deliverables.
- No event payload type is defined, changed, or frozen here.
- No native wire/ABI or command dispatch implementation is proposed.
- No existing permission, command name, SDK method, snapshot, or handle is changed.
- No runtime, build, test, or deploy was run. All runtime labels are **NOT RUN**.
