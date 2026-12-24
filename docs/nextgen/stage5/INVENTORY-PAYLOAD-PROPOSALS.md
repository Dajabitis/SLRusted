# Stage 5 — Inventory payload contract proposals

**Task-65 static proposal.** This document and its JSON companion map all **101** P3-MVP inventory target events to proposed payload fields, C#/Rust types, mutability, cancellation and route requirements. It is preparation for the Stage 5 payload/schema work (A2 WP-0), not an implementation.

> **Status: STATIC PROPOSAL — NOT IMPLEMENTED — NOT BUILT — NOT TESTED.**
> Runtime labels: **NOT RUN**. No source, runtime, generated-contract, or ADR file was edited by this task.

- Machine-readable companion: `docs/nextgen/stage5/inventory-payload-proposals.json`
- Target catalog: `slforge/nextgen/contracts/source/target-catalog.json` (P3-MVP inventory slice, 101 events)
- Related scope/route analysis: `docs/nextgen/STAGE5-INVENTORY-WEAPONS.md`

## 1. Scope and evidence

The 101 target records are the P3-MVP inventory/items/weapons slice of the source target catalog. The proposal covers every record, including records with no current SLForge route, so the schema work is not limited to the 22 already-routed events.

| Measure | Count |
|---|---:|
| Target events | 101 |
| Pre / post / state | 51 / 45 / 5 |
| Cancellable pre events | 50 |
| Events with an existing SLForge route | 22 |
| Events with no existing SLForge route | 79 |
| Argument rows (all fields) | 598 |
| Data / cancellation-control field rows | 498 / 100 |
| Catalog type-conflict events | 8 |

Counts were computed from the catalog in this task. The catalog has 51 pre, 45 post and 5 state records. The 51 pre records comprise 24 `pre_proposal`, 26 cancellable `veto_only`, and one non-cancellable `veto_only` (`SLF3.INVENTORY.AIM_WEAPON.PRE`). The 8 type conflicts are listed in §5.

## 2. Payload conventions

These conventions follow the draft WP-0 conventions supplied by A2 on task-64. They are provisional until the WP-0 ADR is accepted.

- **One payload per target ID.** Payload class names are the catalog `payload_type_proposal` names. IDs are append-only; no target ID is renamed or collapsed.
- **C# surface.** Namespace `SLForge.NextGen.Contracts`; payload classes are sealed; C# property names equal the target-catalog argument names. Payload property names are PascalCase as catalogued.
- **Rust surface.** Field names are the snake_case form of the C# names; C# nullables become `Option<T>`; ordered collections become `Vec<T>`. The Rust payload mirror is part of the WP-0 schema, not an existing Rust implementation.
- **JSON/wire names.** The canonical JSON name is the C# property name. This is A2’s draft; the ADR may choose camelCase on the wire.
- **Nullability.** Nullability comes from the resolved catalog type union and is never silently removed. In particular, the six `Item?`/`Item` conflicts remain nullable `ItemRef?`; null is meaningful and must not become `default`.
- **Collections.** `IEnumerable<T>` and `List<T>` normalize to ordered `IReadOnlyList<T>` / `Vec<T>`. Order is preserved.
- **Post/state payloads.** Immutable, get-only snapshots with no setters, no veto and no cancel surface. They are captured only after a successful commit.
- **Pre payloads.** Data fields are read-only except the fields marked mutable by the catalog. Cancellable pre payloads expose the standard sticky control surface below.
- **Nested objects.** Item, player, pickup and firearm fields are immutable snapshots, not live SDK operations. Mutating nested object state is not part of a payload contract; intended changes must appear as explicit mutable scalar fields.

### 2.1 Standard pre cancellation surface

All 50 cancellable pre events expose the same control surface as the frozen damage pre payload (`BeforeDamageArgs`). `IsAllowed` and `IsCancelled` appear in the catalog as arguments and are represented by this standard surface, not as two unrelated ordinary booleans.

```csharp
public bool IsCancelled { get; }
public string? CancelReason { get; }
public bool IsAllowed { get; set; }   // false cancels; true never un-cancels
public void Cancel(string? reason = null)
```

Semantics: sticky cancellation; the first non-empty reason wins; a veto prevents mutation commit, post dispatch and world-state change. Each handler runs against a staged copy and its changes commit only if the handler succeeds. Exceptions discard that handler’s stage. `SLF3.INVENTORY.AIM_WEAPON.PRE` is the one pre event with `cancellation_supported: false` and `cancel_control: none`; it exposes no cancel surface (see G5).

Pre `Clone()` / `CopyFrom(...)` copy only the catalog-mutable data fields, matching the existing damage staging pattern. Post/state snapshots do not have clone/copy surfaces.

### 2.2 Handler surfaces

| Surface | Events | Contract |
|---|---:|---|
| `cancellable-pre` | 50 | See §2.1. Read-only except mutable catalog data. |
| `non-cancellable-pre` | 1 (`AIM_WEAPON.PRE`) | Read-only observation at the pre position; no veto, no mutation. |
| `read-only` post | 45 | Immutable after-commit snapshot. |
| `read-only` state | 5 | Immutable after-commit state snapshot. |

No registration or dispatch API for these payloads exists in the NextGen runtime as of this task. S4-01 exposes only `RegisterBeforeDamage` / `RegisterAfterDamage`; adding an inventory registration surface is a Stage 5/6 implementation prerequisite, not part of this proposal.

## 3. SDK reuse and new DTOs

Live SDK operation handles (`Player`, `Item`, `Pickup`, `Firearm`, `AdminToy`) are **not** payload fields. The contracts reuse the SDK’s immutable value/snapshot types where they exist:

| Catalog type(s) | Proposed field type | Why |
|---|---|---|
| `Player` | `PlayerIncarnationIdentity` | Identity snapshot; no live player operations. The same normalization is already used by the source event contracts. |
| `Pickup`, `AmmoPickup`, `RadioPickup`, `KeycardPickup`, `Scp330Pickup`, `BodyArmorPickup`, `MicroHIDPickup` | `PickupSnapshot` | Existing immutable pickup observation; preserves handle, type, serial, pose and saved ammo. |
| `Firearm`, `FirearmItem`, `RevolverFirearm` | `FirearmSnapshot` | Existing immutable firearm state; no live firearm operations. |
| `AdminToy?`, `InteractableToy` | `AdminToySnapshot?` / `AdminToySnapshot` | Existing immutable toy observation. |
| `Door` | `DoorSnapshot` | Existing immutable door observation. |
| `PlayerIncarnationIdentity` | same | Existing SDK value. |
| `ItemTypeId`, `RadioRange`, `ItemDropReason`, `ItemPickupSource`, `ItemRemovalCause`, `IntercomState` | same | Existing SDK enums. |

New/proposed shapes:

- **`ItemRef`** — proposed shared DTO (A2 confirmed it is not an existing type). Used for `Item` and all item-derived objects (`Usable`, `UsableItem`, `Consumable`, `Jailbird*`, `Radio*` item forms, `CoinItem`, keycard item, SCP-330 item, throwable item, marshmallow, body-armor item). Proposed shape: `readonly record struct ItemRef(PlayerIncarnationIdentity Owner, ushort Serial, ulong Generation, ItemTypeId Type)`. ADR pending.
- **`AttachmentIdentifier`** — new value DTO; source member shape is missing (G3). Collections preserve order.
- **`Vec3`** — Rust payload-local vector for `Vector3`; C# uses `System.Numerics.Vector3`.
- **Missing engine enums** — `AmmoType`, `ItemType`, `RadioMessages.RadioRangeLevel`, `JailbirdWearState`, `JailbirdMessageType`, `MicroHidPhase`, `FiringState`, `FirearmType` use raw `int` / `i32` fallback, per A2 policy (no invented typed enum). Candidate normalizations are recorded but not applied.
- **Opaque object references** — `Rigidbody`, `Projectile`, `SearchSession`, `PickupSearchCompletor` have no SDK snapshot; the proposal uses existing `EntityHandle` provisionally (G4).

## 4. Type policy

All 65 unique catalog type strings are resolved below. The JSON contains the same table plus per-field source types and SDK provenance.

| Source catalog type | C# | Rust | Disposition | Note |
|---|---|---|---|---|
| `AdminToy?` | `AdminToySnapshot?` | `Option<AdminToySnapshot>` | reuse-sdk-snapshot | SDK snapshot value reused; no live AdminToy handle. |
| `AmmoPickup` | `PickupSnapshot` | `PickupSnapshot` | reuse-sdk-snapshot | Pickup-derived object normalized to PickupSnapshot. |
| `AmmoPickup?` | `PickupSnapshot?` | `Option<PickupSnapshot>` | reuse-sdk-snapshot | Pickup-derived object normalized to PickupSnapshot. |
| `AmmoType` | `int` | `i32` | unresolved-enum-int-fallback | Missing engine enum; raw-int fallback. Candidate normalization: ItemTypeId; value parity unverified. |
| `BodyArmorItem?` | `ItemRef?` | `Option<ItemRef>` | new-shared-dto | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `BodyArmorPickup` | `PickupSnapshot` | `PickupSnapshot` | reuse-sdk-snapshot | Pickup-derived object normalized to PickupSnapshot. |
| `CoinItem` | `ItemRef` | `ItemRef` | new-shared-dto | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Consumable` | `ItemRef` | `ItemRef` | new-shared-dto | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Door` | `DoorSnapshot` | `DoorSnapshot` | reuse-sdk-snapshot | SDK snapshot value reused; no live Door handle. |
| `Firearm` | `FirearmSnapshot` | `FirearmSnapshot` | reuse-sdk-snapshot | SDK snapshot value reused; no live Firearm handle. |
| `FirearmItem` | `FirearmSnapshot` | `FirearmSnapshot` | reuse-sdk-snapshot | Firearm-derived object normalized to FirearmSnapshot. |
| `FirearmType` | `int` | `i32` | unresolved-enum-int-fallback | Missing engine enum; raw-int fallback. |
| `FiringState` | `int` | `i32` | unresolved-enum-int-fallback | Missing engine enum; raw-int fallback. |
| `IEnumerable<AmmoPickup>` | `IReadOnlyList<PickupSnapshot>` | `Vec<PickupSnapshot>` | collection-normalized | Ordered; PickupSnapshot elements. |
| `IEnumerable<AttachmentIdentifier>` | `IReadOnlyList<AttachmentIdentifier>` | `Vec<AttachmentIdentifier>` | collection-normalized | Ordered; IReadOnlyList/Vec. |
| `InteractableToy` | `AdminToySnapshot` | `AdminToySnapshot` | reuse-sdk-snapshot | Toy object normalized to AdminToySnapshot. |
| `IntercomState` | `IntercomState` | `IntercomState` | reuse-sdk-enum | Existing SDK enum reused. |
| `Item` | `ItemRef` | `ItemRef` | new-shared-dto | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Item?` | `ItemRef?` | `Option<ItemRef>` | new-shared-dto | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `ItemDropReason` | `ItemDropReason` | `ItemDropReason` | reuse-sdk-enum | Existing SDK enum reused. |
| `ItemPickupSource` | `ItemPickupSource` | `ItemPickupSource` | reuse-sdk-enum | Existing SDK enum reused. |
| `ItemRemovalCause` | `ItemRemovalCause` | `ItemRemovalCause` | reuse-sdk-enum | Existing SDK enum reused. |
| `ItemType` | `int` | `i32` | unresolved-enum-int-fallback | Missing engine enum; raw-int fallback. Candidate normalization: ItemTypeId; value parity unverified. |
| `ItemTypeId` | `ItemTypeId` | `ItemTypeId` | reuse-sdk-enum | Existing SDK enum reused. |
| `Jailbird` | `ItemRef` | `ItemRef` | new-shared-dto | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `JailbirdItem` | `ItemRef` | `ItemRef` | new-shared-dto | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `JailbirdMessageType` | `int` | `i32` | unresolved-enum-int-fallback | Missing engine enum; raw-int fallback. |
| `JailbirdWearState` | `int` | `i32` | unresolved-enum-int-fallback | Missing engine enum; raw-int fallback. |
| `KeycardItem` | `ItemRef` | `ItemRef` | new-shared-dto | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `KeycardPickup` | `PickupSnapshot` | `PickupSnapshot` | reuse-sdk-snapshot | Pickup-derived object normalized to PickupSnapshot. |
| `List<AttachmentIdentifier>` | `IReadOnlyList<AttachmentIdentifier>` | `Vec<AttachmentIdentifier>` | collection-normalized | Ordered; IReadOnlyList/Vec. |
| `Marshmallow` | `ItemRef` | `ItemRef` | new-shared-dto | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `MicroHIDPickup` | `PickupSnapshot` | `PickupSnapshot` | reuse-sdk-snapshot | Pickup-derived object normalized to PickupSnapshot. |
| `MicroHidPhase` | `int` | `i32` | unresolved-enum-int-fallback | Missing engine enum; raw-int fallback. |
| `Pickup` | `PickupSnapshot` | `PickupSnapshot` | reuse-sdk-snapshot | SDK snapshot value reused; no live Pickup handle. |
| `Pickup?` | `PickupSnapshot?` | `Option<PickupSnapshot>` | reuse-sdk-snapshot | SDK snapshot value reused; no live Pickup handle. |
| `PickupSearchCompletor` | `EntityHandle` | `EntityHandle` | reuse-sdk-handle | No SDK snapshot exists; provisional opaque SDK handle. WP-0 to confirm. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | reuse-sdk-snapshot | SDK snapshot value reused; no live Player handle. |
| `Player?` | `PlayerIncarnationIdentity?` | `Option<PlayerIncarnationIdentity>` | reuse-sdk-snapshot | SDK snapshot value reused; no live Player handle. |
| `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | reuse-sdk-value | Existing SDK value reused. |
| `PlayerIncarnationIdentity?` | `PlayerIncarnationIdentity?` | `Option<PlayerIncarnationIdentity>` | reuse-sdk-value | Existing SDK value reused. |
| `Projectile` | `EntityHandle` | `EntityHandle` | reuse-sdk-handle | No SDK snapshot exists; provisional opaque SDK handle. WP-0 to confirm. |
| `Radio` | `ItemRef` | `ItemRef` | new-shared-dto | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `RadioItem` | `ItemRef` | `ItemRef` | new-shared-dto | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `RadioMessages.RadioRangeLevel` | `int` | `i32` | unresolved-enum-int-fallback | Missing engine enum; raw-int fallback. Candidate normalization: RadioRange; value parity unverified. |
| `RadioPickup` | `PickupSnapshot` | `PickupSnapshot` | reuse-sdk-snapshot | Pickup-derived object normalized to PickupSnapshot. |
| `RadioRange` | `RadioRange` | `RadioRange` | reuse-sdk-enum | Existing SDK enum reused. |
| `RevolverFirearm` | `FirearmSnapshot` | `FirearmSnapshot` | reuse-sdk-snapshot | Firearm subtype normalized to FirearmSnapshot. |
| `Rigidbody` | `EntityHandle` | `EntityHandle` | reuse-sdk-handle | No SDK snapshot exists; provisional opaque SDK handle. WP-0 to confirm. |
| `Scp330Item` | `ItemRef` | `ItemRef` | new-shared-dto | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Scp330Pickup` | `PickupSnapshot` | `PickupSnapshot` | reuse-sdk-snapshot | Pickup-derived object normalized to PickupSnapshot. |
| `SearchSession` | `EntityHandle` | `EntityHandle` | reuse-sdk-handle | No SDK snapshot exists; provisional opaque SDK handle. WP-0 to confirm. |
| `ThrowableItem` | `ItemRef` | `ItemRef` | new-shared-dto | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Usable` | `ItemRef` | `ItemRef` | new-shared-dto | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `UsableItem` | `ItemRef` | `ItemRef` | new-shared-dto | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Vector3` | `System.Numerics.Vector3` | `Vec3` | framework-vector | C# existing numeric vector; Rust payload-local Vec3. |
| `bool` | `bool` | `bool` | primitive |  |
| `byte` | `byte` | `u8` | primitive |  |
| `float` | `float` | `f32` | primitive |  |
| `int` | `int` | `i32` | primitive |  |
| `int?` | `int?` | `Option<i32>` | primitive |  |
| `string?` | `string?` | `Option<String>` | primitive |  |
| `uint` | `uint` | `u32` | primitive |  |
| `ulong` | `ulong` | `u64` | primitive |  |
| `ushort` | `ushort` | `u16` | primitive |  |

## 5. Type-conflict resolutions

The catalog reports eight events with type conflicts. All eight have a proposed resolved type; native/ADR confirmation is still required before code generation. No conflict is handled by silently truncating or defaulting a value.

| # | Target event | Field | Source types | Resolved C# / Rust | Resolution |
|---|---|---|---|---|---|
| 1 | `SLF3.INVENTORY.AMMO_DROP.POST` | `Amount` | `int`, `ushort` | `int` / `i32` | Conflict int/ushort resolved to int; validate 0..65535 at commit boundary. |
| 2 | `SLF3.INVENTORY.AMMO_DROP.PRE` | `Amount` | `int`, `ushort` | `int` / `i32` | Conflict int/ushort resolved to int; validate 0..65535 at commit boundary. |
| 3 | `SLF3.INVENTORY.ATTACHMENT_CHANGE.PRE` | `Item` | `Item?`, `Item` | `ItemRef?` / `Option<ItemRef>` | Conflict Item?/Item resolved to nullable ItemRef?; null preserved. |
| 4 | `SLF3.INVENTORY.CHANGE_ITEM.STATE` | `OldItem` | `Item?`, `Item` | `ItemRef?` / `Option<ItemRef>` | Conflict Item?/Item resolved to nullable ItemRef?; null preserved. |
| 5 | `SLF3.INVENTORY.RELOAD_WEAPON.POST` | `Item` | `Item?`, `Item` | `ItemRef?` / `Option<ItemRef>` | Conflict Item?/Item resolved to nullable ItemRef?; null preserved. |
| 6 | `SLF3.INVENTORY.RELOAD_WEAPON.PRE` | `Item` | `Item?`, `Item` | `ItemRef?` / `Option<ItemRef>` | Conflict Item?/Item resolved to nullable ItemRef?; null preserved. |
| 7 | `SLF3.INVENTORY.UNLOAD_WEAPON.POST` | `Item` | `Item?`, `Item` | `ItemRef?` / `Option<ItemRef>` | Conflict Item?/Item resolved to nullable ItemRef?; null preserved. |
| 8 | `SLF3.INVENTORY.UNLOAD_WEAPON.PRE` | `Item` | `Item?`, `Item` | `ItemRef?` / `Option<ItemRef>` | Conflict Item?/Item resolved to nullable ItemRef?; null preserved. |

Resolution notes:

- **`Amount` (AMMO_DROP pre/post).** Resolved to `int` / `i32`. If the native consumer requires `ushort`, the commit boundary must validate `0..65535` and reject an invalid staged value; it must not truncate or wrap. ADR/native confirmation is pending (G6).
- **`Item` (ATTACHMENT_CHANGE.PRE, RELOAD_WEAPON.PRE/POST, UNLOAD_WEAPON.PRE/POST) and `OldItem` (CHANGE_ITEM.STATE).** Resolved to `ItemRef?` / `Option<ItemRef>`. Null is meaningful (no item / empty slot) and is preserved; it is not `default(ItemRef)`. The source-specific non-null case remains non-null at runtime while the shared contract exposes the union type.

## 6. Aliases, duplicate fields and research gaps

### 6.1 Alias and duplicate handling

- **No event has duplicate argument names.** Across events, many names recur (for example `Player`, `Item`, `Serial`), which is expected and does not imply a shared payload class.
- **Item forms.** `Item`, `Usable`, `UsableItem`, `Consumable`, `Jailbird`, `JailbirdItem`, `Radio`, `RadioItem`, `CoinItem`, `KeycardItem`, `Scp330Item`, `ThrowableItem`, `Marshmallow` and `BodyArmorItem` all project to `ItemRef`; the source field name and source type are still recorded in the JSON.
- **Pickup forms.** `Pickup` and the typed pickup objects project to `PickupSnapshot`; their distinct source type is a narrowing hint, not a separate payload contract.
- **Firearm forms.** `Firearm`, `FirearmItem` and `RevolverFirearm` project to `FirearmSnapshot`.
- **Toys.** `AdminToy?` and `InteractableToy` project to `AdminToySnapshot?` / `AdminToySnapshot`.
- **Identity duplication is intentional.** Events that carry `Player`, `PlayerId`, `PlayerIncarnation`, `IncarnationIdentity`, `ConnectionId` and `NetId` keep all catalog fields. They are not deduplicated or dropped: the target contract is the union of the source contracts.
- **No normalization is applied to missing engine enums.** They stay raw ints until member/parity research is complete.

### 6.2 Gaps and escalations

- **G1 — Engine enum member tables absent.** AmmoType, ItemType, RadioMessages.RadioRangeLevel, JailbirdWearState, JailbirdMessageType, MicroHidPhase, FiringState, FirearmType have no SLForge SDK enum definitions in this checkout. _Action:_ Use raw int fallback now; freeze member tables and value-parity checks in the ADR before typed exposure.
- **G2 — ItemRef is a new shared DTO, not an SDK type.** A2 confirmed ItemRef is a proposed shared DTO pending ADR. Its shape and null semantics are not yet frozen. _Action:_ Adopt or revise the proposed shape in WP-0; keep Item?/Item nullable projection.
- **G3 — AttachmentIdentifier has no resolved source shape.** The catalog gives only the type name; member/identity semantics are absent. _Action:_ Research SLAPI/Exiled attachment identifier representation before codegen.
- **G4 — Opaque objects have no SDK snapshot.** Rigidbody, Projectile, SearchSession and PickupSearchCompletor use provisional EntityHandle references. _Action:_ Confirm whether these are entity handles; otherwise define small ref DTOs in WP-0.
- **G5 — AIM_WEAPON.PRE is veto_only but non-cancellable.** It has cancel_control none and no cancellation controls. It is treated as read-only observation at the pre position. _Action:_ Contract owner to confirm that no veto is intended; do not synthesize cancel controls.
- **G6 — AMMO_DROP amount width.** int vs ushort conflict resolved to int with 0..65535 validation at commit. _Action:_ Native consumer must confirm range enforcement; no truncation.
- **G7 — No consumer route/registration exists yet.** All 101 inventory events are unimplemented in NextGen; 51 pre events have no host route and 79 events have no SLForge route. S4-01 registers damage only. _Action:_ Stage 6 implementation is gated on S4-01 extension plus route/adapter work; these payloads do not create routes.
- **G8 — Item identity and custom item representation.** ItemRef uses serial/generation/owner to preserve generation safety; custom item identity is not in the catalog. _Action:_ Keep generation; cover custom items in the ItemRef ADR and test serial reuse.
- **G9 — Candidate enum normalizations need parity proof.** ItemType -> ItemTypeId, AmmoType -> ItemTypeId, RadioMessages.RadioRangeLevel -> RadioRange are candidates only; raw int is used now. _Action:_ Compare source enum members before any typed normalization.
- **G10 — Arbitrary nested object mutation is out of scope.** Only catalog-mutable data fields are writable. Item, Player, Pickup and Firearm are snapshots and their nested state is not mutable. _Action:_ Do not add setters on snapshot or handle fields; represent intended changes as explicit mutable scalar fields.

The missing-engine-enum fallback affects **22** field rows in **16** events: `SLF3.INVENTORY.AMMO_DROP.POST`, `SLF3.INVENTORY.AMMO_DROP.PRE`, `SLF3.INVENTORY.AMMO_PICK_UP.POST`, `SLF3.INVENTORY.AMMO_PICK_UP.PRE`, `SLF3.INVENTORY.ATTACHMENT_PREF_SEND.POST`, `SLF3.INVENTORY.ATTACHMENT_PREF_SEND.PRE`, `SLF3.INVENTORY.CHANGE_HID_MICRO_PICKUP_STATE.PRE`, `SLF3.INVENTORY.CHANGE_JAILBIRD_STATE_WEAR.POST`, `SLF3.INVENTORY.CHANGE_JAILBIRD_STATE_WEAR.PRE`, `SLF3.INVENTORY.CHANGE_RADIO_RANGE.PRE`, `SLF3.INVENTORY.CHANGE_RADIO_RANGE.STATE`, `SLF3.INVENTORY.DISRUPTOR_FIRE.PRE`, `SLF3.INVENTORY.ITEM_SPAWN.PRE`, `SLF3.INVENTORY.JAILBIRD_MESSAGE_PROCESS.POST`, `SLF3.INVENTORY.JAILBIRD_MESSAGE_PROCESS.PRE`, `SLF3.INVENTORY.PREFERENCE_RECEIVE.PRE`. The full field-level list is in the JSON under `missingEngineEnums.affectedFields`.

## 7. Event payload index

`Fields` is the number of catalog argument rows including cancellation controls. Routes list only current legacy-host routes; none of these events is dispatched by NextGen today.

| Target ID | Payload class | Phase / mutability | Cancel | Existing route (gate) | Field rows |
|---|---|---|---|---|---:|
| `SLF3.INVENTORY.ABORT_SEARCH_TOY.POST` | `InventorySearchToyAbortedArgs` | post / read_only | no | none; new NextGen route required | 3 |
| `SLF3.INVENTORY.ACTIVATE_ITEM_USE.POST` | `ItemUseActivatedArgs` | post / read_only | no | `ItemUseActivated` (`SLFORGE_PRIVATE_ITEM_LIFECYCLE_POST` -> `ItemLifecyclePost`) | 7 |
| `SLF3.INVENTORY.ADD_ITEM.POST` | `InventoryItemAddedArgs` | post / read_only | no | none; new NextGen route required | 3 |
| `SLF3.INVENTORY.ADS_CHANGE_FIREARM.STATE` | `FirearmAdsChangedArgs` | state / read_only | no | `FirearmAdsChanged` (base Events, always offered) | 4 |
| `SLF3.INVENTORY.AIM_WEAPON.PRE` | `InventoryAimedWeaponArgs` | pre / veto_only (no cancellation controls; observation only) | no | none; new NextGen route required | 5 |
| `SLF3.INVENTORY.AMMO_CHANGE.PRE` | `InventoryChangingAmmoArgs` | pre / pre_proposal | yes | none; new NextGen route required | 7 |
| `SLF3.INVENTORY.AMMO_DROP.POST` | `InventoryDroppedAmmoArgs` | post / read_only | no | none; new NextGen route required | 8 |
| `SLF3.INVENTORY.AMMO_DROP.PRE` | `InventoryDroppingAmmoArgs` | pre / pre_proposal | yes | none; new NextGen route required | 7 |
| `SLF3.INVENTORY.AMMO_PICK_UP.POST` | `InventoryPickedUpAmmoArgs` | post / read_only | no | none; new NextGen route required | 5 |
| `SLF3.INVENTORY.AMMO_PICK_UP.PRE` | `InventoryPickingUpAmmoArgs` | pre / pre_proposal | yes | none; new NextGen route required | 7 |
| `SLF3.INVENTORY.AMMO_SEARCH.PRE` | `InventorySearchingAmmoArgs` | pre / veto_only | yes | none; new NextGen route required | 5 |
| `SLF3.INVENTORY.APPLY_EFFECT_ITEM_USAGE.PRE` | `InventoryItemUsageEffectsApplyingArgs` | pre / pre_proposal | yes | none; new NextGen route required | 6 |
| `SLF3.INVENTORY.ARMOR_PICK_UP.POST` | `InventoryPickedUpArmorArgs` | post / read_only | no | none; new NextGen route required | 3 |
| `SLF3.INVENTORY.ARMOR_PICK_UP.PRE` | `InventoryPickingUpArmorArgs` | pre / veto_only | yes | none; new NextGen route required | 5 |
| `SLF3.INVENTORY.ARMOR_SEARCH.PRE` | `InventorySearchingArmorArgs` | pre / veto_only | yes | none; new NextGen route required | 5 |
| `SLF3.INVENTORY.ATTACHMENT_CHANGE.PRE` | `InventoryChangingAttachmentsArgs` | pre / pre_proposal | yes | none; new NextGen route required | 12 |
| `SLF3.INVENTORY.ATTACHMENT_CHANGE.STATE` | `AttachmentChangedArgs` | state / read_only | no | `AttachmentChanged` (`SLFORGE_PRIVATE_INVENTORY_STATE_POST` -> `InventoryStatePost`) | 14 |
| `SLF3.INVENTORY.ATTACHMENT_PREF_SEND.POST` | `InventorySentAttachmentsPrefsArgs` | post / read_only | no | none; new NextGen route required | 4 |
| `SLF3.INVENTORY.ATTACHMENT_PREF_SEND.PRE` | `InventorySendingAttachmentsPrefsArgs` | pre / pre_proposal | yes | none; new NextGen route required | 6 |
| `SLF3.INVENTORY.ATTACK_JAILBIRD.POST` | `JailbirdAttackedArgs` | post / read_only | no | `JailbirdAttacked` (`SLFORGE_PRIVATE_STOCK_ITEM_POST` -> `StockItemPost`) | 9 |
| `SLF3.INVENTORY.BATTERY_PICKUP_RADIO_USE.PRE` | `InventoryUsingRadioPickupBatteryArgs` | pre / pre_proposal | yes | none; new NextGen route required | 5 |
| `SLF3.INVENTORY.BATTERY_RADIO_USE.PRE` | `InventoryUsingRadioBatteryArgs` | pre / pre_proposal | yes | none; new NextGen route required | 6 |
| `SLF3.INVENTORY.CACKL.PRE` | `InventoryCacklingArgs` | pre / veto_only | yes | none; new NextGen route required | 5 |
| `SLF3.INVENTORY.CANCEL_ITEM_USE.POST` | `ItemUseCancelledArgs` | post / read_only | no | `ItemUseCancelled` (`SLFORGE_PRIVATE_ITEM_LIFECYCLE_POST` -> `ItemLifecyclePost`) | 11 |
| `SLF3.INVENTORY.CANCEL_ITEM_USE.PRE` | `InventoryCancellingUsingItemArgs` | pre / veto_only | yes | none; new NextGen route required | 6 |
| `SLF3.INVENTORY.CANCEL_RELOAD.POST` | `ReloadCancelledArgs` | post / read_only | no | `ReloadCancelled` (`SLFORGE_PRIVATE_ITEM_LIFECYCLE_POST` -> `ItemLifecyclePost`) | 8 |
| `SLF3.INVENTORY.CHANGE_HID_MICRO_PICKUP_STATE.PRE` | `InventoryChangingMicroHIDPickupStateArgs` | pre / pre_proposal | yes | none; new NextGen route required | 5 |
| `SLF3.INVENTORY.CHANGE_ITEM.PRE` | `InventoryChangingItemArgs` | pre / pre_proposal | yes | none; new NextGen route required | 6 |
| `SLF3.INVENTORY.CHANGE_ITEM.STATE` | `InventoryChangedItemArgs` | state / read_only | no | none; new NextGen route required | 4 |
| `SLF3.INVENTORY.CHANGE_JAILBIRD_STATE_WEAR.POST` | `InventoryJailbirdChangedWearStateArgs` | post / read_only | no | none; new NextGen route required | 5 |
| `SLF3.INVENTORY.CHANGE_JAILBIRD_STATE_WEAR.PRE` | `InventoryJailbirdChangingWearStateArgs` | pre / pre_proposal | yes | none; new NextGen route required | 7 |
| `SLF3.INVENTORY.CHANGE_PRESET_RADIO.PRE` | `InventoryChangingRadioPresetArgs` | pre / pre_proposal | yes | none; new NextGen route required | 7 |
| `SLF3.INVENTORY.CHANGE_RADIO_RANGE.PRE` | `InventoryChangingRadioRangeArgs` | pre / pre_proposal | yes | none; new NextGen route required | 7 |
| `SLF3.INVENTORY.CHANGE_RADIO_RANGE.STATE` | `InventoryChangedRadioRangeArgs` | state / read_only | no | none; new NextGen route required | 5 |
| `SLF3.INVENTORY.CHARGE_COMPLETE_JAILBIRD.PRE` | `InventoryJailbirdChargeCompleteArgs` | pre / veto_only | yes | none; new NextGen route required | 5 |
| `SLF3.INVENTORY.CHARG_JAILBIRD.PRE` | `InventoryChargingJailbirdArgs` | pre / veto_only | yes | none; new NextGen route required | 5 |
| `SLF3.INVENTORY.COIN_FLIPP.POST` | `InventoryFlippedCoinArgs` | post / read_only | no | none; new NextGen route required | 4 |
| `SLF3.INVENTORY.COIN_FLIPP.PRE` | `InventoryFlippingCoinArgs` | pre / pre_proposal | yes | none; new NextGen route required | 6 |
| `SLF3.INVENTORY.COMPLETE_ITEM_USE.POST` | `ItemUseCompletedArgs` | post / read_only | no | `ItemUseCompleted` (`SLFORGE_PRIVATE_ITEM_USE_COMPLETED` -> `ItemUseCompleted`) | 11 |
| `SLF3.INVENTORY.COMPLETE_ITEM_USE.PRE` | `InventoryUsingItemCompletedArgs` | pre / veto_only | yes | none; new NextGen route required | 5 |
| `SLF3.INVENTORY.COMPLETE_RELOAD.POST` | `ReloadCompletedArgs` | post / read_only | no | `ReloadCompleted` (`SLFORGE_PRIVATE_ITEM_LIFECYCLE_POST` -> `ItemLifecyclePost`) | 8 |
| `SLF3.INVENTORY.CONSUM_ITEM.PRE` | `InventoryConsumingItemArgs` | pre / veto_only | yes | none; new NextGen route required | 5 |
| `SLF3.INVENTORY.DISRUPTOR_FIRE.PRE` | `InventoryDisruptorFiringArgs` | pre / pre_proposal | yes | none; new NextGen route required | 5 |
| `SLF3.INVENTORY.DISRUPTOR_FIRE_MODE_TOGGLE.STATE` | `InventoryToggledDisruptorFiringModeArgs` | state / read_only | no | none; new NextGen route required | 4 |
| `SLF3.INVENTORY.DOWN_HID_MICRO_WIND.POST` | `MicroHidWindDownArgs` | post / read_only | no | `MicroHidWindDown` (`SLFORGE_PRIVATE_STOCK_ITEM_POST` -> `StockItemPost`) | 7 |
| `SLF3.INVENTORY.DROP_ITEM.POST` | `ItemDroppedArgs` | post / read_only | no | `ItemDropped` (base Events, always offered) | 13 |
| `SLF3.INVENTORY.DROP_ITEM.PRE` | `InventoryDroppingItemArgs` | pre / pre_proposal | yes | none; new NextGen route required | 6 |
| `SLF3.INVENTORY.DRYFIR_WEAPON.PRE` | `InventoryDryfiringWeaponArgs` | pre / veto_only | yes | none; new NextGen route required | 5 |
| `SLF3.INVENTORY.DRY_FIRE.POST` | `DryFiredArgs` | post / read_only | no | `DryFired` (`SLFORGE_PRIVATE_FIREARM_FIRE_POST` -> `FirearmFirePost`) | 7 |
| `SLF3.INVENTORY.DRY_FIRE_WEAPON.POST` | `InventoryDryFiredWeaponArgs` | post / read_only | no | none; new NextGen route required | 4 |
| `SLF3.INVENTORY.DRY_FIRE_WEAPON.PRE` | `InventoryDryFiringWeaponArgs` | pre / veto_only | yes | none; new NextGen route required | 6 |
| `SLF3.INVENTORY.EXPLOD_GRENADE.POST` | `GrenadeExplodedArgs` | post / read_only | no | `GrenadeExploded` (`SLFORGE_PRIVATE_THROWN_GRENADE_POST` -> `ThrownGrenadePost`) | 3 |
| `SLF3.INVENTORY.EXPLOD_HID_MICRO.POST` | `MicroHidExplodedArgs` | post / read_only | no | `MicroHidExploded` (`SLFORGE_PRIVATE_STOCK_ITEM_POST` -> `StockItemPost`) | 6 |
| `SLF3.INVENTORY.EXPLOD_JAILBIRD.POST` | `JailbirdExplodedArgs` | post / read_only | no | `JailbirdExploded` (`SLFORGE_PRIVATE_STOCK_ITEM_POST` -> `StockItemPost`) | 6 |
| `SLF3.INVENTORY.FIRE_SHOOT.POST` | `ShotFiredArgs` | post / read_only | no | `ShotFired` (`SLFORGE_PRIVATE_FIREARM_FIRE_POST` -> `FirearmFirePost`) | 9 |
| `SLF3.INVENTORY.FLASHLIGHT_TOGGLE_WEAPON.PRE` | `InventoryTogglingWeaponFlashlightArgs` | pre / pre_proposal | yes | none; new NextGen route required | 6 |
| `SLF3.INVENTORY.INSPECT_ITEM.POST` | `InventoryInspectedItemArgs` | post / read_only | no | none; new NextGen route required | 2 |
| `SLF3.INVENTORY.INSPECT_ITEM.PRE` | `InventoryInspectingItemArgs` | pre / veto_only | yes | none; new NextGen route required | 4 |
| `SLF3.INVENTORY.INSPECT_KEYCARD.POST` | `InventoryInspectedKeycardArgs` | post / read_only | no | none; new NextGen route required | 3 |
| `SLF3.INVENTORY.INSPECT_KEYCARD.PRE` | `InventoryInspectingKeycardArgs` | pre / veto_only | yes | none; new NextGen route required | 5 |
| `SLF3.INVENTORY.INTERACT_KEYCARD.PRE` | `InventoryKeycardInteractingArgs` | pre / veto_only | yes | none; new NextGen route required | 6 |
| `SLF3.INVENTORY.INTERCOM_USE.POST` | `InventoryUsedIntercomArgs` | post / read_only | no | none; new NextGen route required | 2 |
| `SLF3.INVENTORY.INTERCOM_USE.PRE` | `InventoryUsingIntercomArgs` | pre / pre_proposal | yes | none; new NextGen route required | 4 |
| `SLF3.INVENTORY.ITEM_PICK_UP.POST` | `ItemPickedUpArgs` | post / read_only | no | `ItemPickedUp` (base Events, always offered) | 12 |
| `SLF3.INVENTORY.ITEM_PICK_UP.PRE` | `InventoryPickingUpItemArgs` | pre / veto_only | yes | none; new NextGen route required | 4 |
| `SLF3.INVENTORY.ITEM_REMOVE.POST` | `ItemRemovedArgs` | post / read_only | no | `ItemRemoved` (`SLFORGE_PRIVATE_INVENTORY_STATE_POST` -> `InventoryStatePost`) | 11 |
| `SLF3.INVENTORY.ITEM_SELECT.POST` | `ItemSelectedArgs` | post / read_only | no | `ItemSelected` (`SLFORGE_PRIVATE_INVENTORY_STATE_POST` -> `InventoryStatePost`) | 9 |
| `SLF3.INVENTORY.ITEM_SPAWN.POST` | `InventoryItemSpawnedArgs` | post / read_only | no | none; new NextGen route required | 1 |
| `SLF3.INVENTORY.ITEM_SPAWN.PRE` | `InventoryItemSpawningArgs` | pre / pre_proposal | yes | none; new NextGen route required | 3 |
| `SLF3.INVENTORY.ITEM_START_USE.POST` | `ItemUseStartedArgs` | post / read_only | no | `ItemUseStarted` (`SLFORGE_PRIVATE_ITEM_LIFECYCLE_POST` -> `ItemLifecyclePost`) | 7 |
| `SLF3.INVENTORY.ITEM_THREW.POST` | `InventoryThrewItemArgs` | post / read_only | no | none; new NextGen route required | 3 |
| `SLF3.INVENTORY.ITEM_THROW.PRE` | `InventoryThrowingItemArgs` | pre / veto_only | yes | none; new NextGen route required | 5 |
| `SLF3.INVENTORY.ITEM_USE.POST` | `InventoryUsedItemArgs` | post / read_only | no | none; new NextGen route required | 5 |
| `SLF3.INVENTORY.ITEM_USE.PRE` | `InventoryUsingItemArgs` | pre / veto_only | yes | none; new NextGen route required | 6 |
| `SLF3.INVENTORY.JAILBIRD_MESSAGE_PROCESS.POST` | `InventoryProcessedJailbirdMessageArgs` | post / read_only | no | none; new NextGen route required | 4 |
| `SLF3.INVENTORY.JAILBIRD_MESSAGE_PROCESS.PRE` | `InventoryProcessingJailbirdMessageArgs` | pre / pre_proposal | yes | none; new NextGen route required | 8 |
| `SLF3.INVENTORY.PICKUP_SEARCH.POST` | `InventorySearchedPickupArgs` | post / read_only | no | none; new NextGen route required | 2 |
| `SLF3.INVENTORY.PICKUP_SEARCH.PRE` | `InventorySearchingPickupArgs` | pre / pre_proposal | yes | none; new NextGen route required | 7 |
| `SLF3.INVENTORY.PICK_SCP330_UP.POST` | `InventoryPickedUpScp330Args` | post / read_only | no | none; new NextGen route required | 5 |
| `SLF3.INVENTORY.PICK_SCP330_UP.PRE` | `InventoryPickingUpScp330Args` | pre / veto_only | yes | none; new NextGen route required | 5 |
| `SLF3.INVENTORY.PREFERENCE_RECEIVE.PRE` | `InventoryReceivingPreferenceArgs` | pre / pre_proposal | yes | none; new NextGen route required | 8 |
| `SLF3.INVENTORY.PROJECTILE_THREW.POST` | `InventoryThrewProjectileArgs` | post / read_only | no | none; new NextGen route required | 7 |
| `SLF3.INVENTORY.PROJECTILE_THROW.PRE` | `InventoryThrowingProjectileArgs` | pre / pre_proposal | yes | none; new NextGen route required | 7 |
| `SLF3.INVENTORY.PUNCH.PRE` | `InventoryPunchingArgs` | pre / veto_only | yes | none; new NextGen route required | 5 |
| `SLF3.INVENTORY.RADIO_TOGGLE.POST` | `RadioToggledArgs` | post / read_only | no | `RadioToggled` (`SLFORGE_PRIVATE_CASSIE_RADIO_POST` -> `CassieRadioPost`) | 9 |
| `SLF3.INVENTORY.RADIO_TOGGLE.PRE` | `InventoryTogglingRadioArgs` | pre / veto_only | yes | none; new NextGen route required | 6 |
| `SLF3.INVENTORY.RADIO_USE.POST` | `InventoryUsedRadioArgs` | post / read_only | no | none; new NextGen route required | 5 |
| `SLF3.INVENTORY.RADIO_USE.PRE` | `InventoryUsingRadioArgs` | pre / pre_proposal | yes | none; new NextGen route required | 7 |
| `SLF3.INVENTORY.RELOAD_START.POST` | `ReloadStartedArgs` | post / read_only | no | `ReloadStarted` (`SLFORGE_PRIVATE_ITEM_LIFECYCLE_POST` -> `ItemLifecyclePost`) | 8 |
| `SLF3.INVENTORY.RELOAD_WEAPON.POST` | `InventoryReloadedWeaponArgs` | post / read_only | no | none; new NextGen route required | 5 |
| `SLF3.INVENTORY.RELOAD_WEAPON.PRE` | `InventoryReloadingWeaponArgs` | pre / veto_only | yes | none; new NextGen route required | 7 |
| `SLF3.INVENTORY.REVOLVER_SPINN.POST` | `InventorySpinnedRevolverArgs` | post / read_only | no | none; new NextGen route required | 3 |
| `SLF3.INVENTORY.REVOLVER_SPINN.PRE` | `InventorySpinningRevolverArgs` | pre / veto_only | yes | none; new NextGen route required | 5 |
| `SLF3.INVENTORY.SEARCH_TOY.POST` | `InventorySearchedToyArgs` | post / read_only | no | none; new NextGen route required | 3 |
| `SLF3.INVENTORY.SEARCH_TOY.PRE` | `InventorySearchingToyArgs` | pre / veto_only | yes | none; new NextGen route required | 5 |
| `SLF3.INVENTORY.SHOOT_WEAPON.POST` | `InventoryShotWeaponArgs` | post / read_only | no | none; new NextGen route required | 4 |
| `SLF3.INVENTORY.SHOOT_WEAPON.PRE` | `InventoryShootingWeaponArgs` | pre / veto_only | yes | none; new NextGen route required | 6 |
| `SLF3.INVENTORY.SWING.PRE` | `InventorySwingingArgs` | pre / veto_only | yes | none; new NextGen route required | 5 |
| `SLF3.INVENTORY.THROW_THROWABLE.POST` | `ThrowableThrownArgs` | post / read_only | no | `ThrowableThrown` (`SLFORGE_PRIVATE_THROWN_GRENADE_POST` -> `ThrownGrenadePost`) | 10 |
| `SLF3.INVENTORY.UNLOAD_WEAPON.POST` | `InventoryUnloadedWeaponArgs` | post / read_only | no | none; new NextGen route required | 5 |
| `SLF3.INVENTORY.UNLOAD_WEAPON.PRE` | `InventoryUnloadingWeaponArgs` | pre / veto_only | yes | none; new NextGen route required | 7 |

## 8. Route and registration implications

- The payload proposal is **not** a route proposal. All 101 events remain `implemented: false` in the inventory contract.
- The 22 events with existing SLForge routes are post/state events; all 51 pre events have no host route. The existing route gates are shown in the index. New pre dispatch (and the 79 currently unrouted events) needs S4-01 extension plus host adapter work.
- `ItemPickedUp`, `ItemDropped` and `FirearmAdsChanged` are base Events callbacks and always offered; the other routed events remain behind their listed private gates. The gate is a host prerequisite, not a payload field.
- No runtime label is changed by this document; the implementation tasks must run their own build/test checks and report actual results.

## 9. Handoff and acceptance

- All 101 P3-MVP inventory events are present once, with field schemas, source types, mutability and cancellation controls.
- The 8 catalog conflicts are resolved by proposal (six nullable item cases, two amount cases) and flagged for ADR/native confirmation.
- Existing SDK value/snapshot reuse and the need for `ItemRef` / other new shapes are identified; live SDK operation handles are excluded.
- Gaps are escalated with owners and next actions rather than being silently invented.
- **Validation performed:** static catalog checks only. **Build/tests: NOT RUN.** No source or generated files changed.
- A2 owns the WP-0 event batch; this file is meant to be referenced by that work rather than duplicated. A3 owns the two files in this task.

## Appendix A — Per-event field schemas

Each block is the proposed payload for one target ID. `Control` values of `cancellation_control` are the standard surface from §2.1, not ordinary independent fields. `Source SDK` records which source family supplied the argument. `Resolution` records the type-policy action or a conflict note.

### A.1 item_weapon_use (55 events)

#### `SLF3.INVENTORY.ACTIVATE_ITEM_USE.POST` — `ItemUseActivatedArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: `ItemUseActivated` (`SLFORGE_PRIVATE_ITEM_LIFECYCLE_POST` -> `ItemLifecyclePost`)

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `ConnectionId` | `int` | `i32` | no | data | slforge |  |
| `IncarnationIdentity` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | slforge | Existing SDK value reused. |
| `ItemType` | `ItemTypeId` | `ItemTypeId` | no | data | slforge | Existing SDK enum reused. |
| `NetId` | `uint` | `u32` | no | data | slforge |  |
| `PlayerId` | `int` | `i32` | no | data | slforge |  |
| `PlayerIncarnation` | `ulong` | `u64` | no | data | slforge |  |
| `Serial` | `uint` | `u32` | no | data | slforge |  |

#### `SLF3.INVENTORY.ADS_CHANGE_FIREARM.STATE` — `FirearmAdsChangedArgs`

`state` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: `FirearmAdsChanged` (base Events, always offered)

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Aimed` | `bool` | `bool` | no | data | slforge |  |
| `ItemType` | `int` | `i32` | no | data | slforge |  |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | slforge | Existing SDK value reused. |
| `Serial` | `ushort` | `u16` | no | data | slforge |  |

#### `SLF3.INVENTORY.AIM_WEAPON.PRE` — `InventoryAimedWeaponArgs`

`pre` · `veto_only (no cancellation controls; observation only)` · handler surface `non-cancellable-pre` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Aiming` | `bool` | `bool` | no | data | labapi |  |
| `FirearmItem` | `FirearmSnapshot` | `FirearmSnapshot` | no | data | labapi | Firearm-derived object normalized to FirearmSnapshot. |
| `Item` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |
| `Weapon` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |

#### `SLF3.INVENTORY.AMMO_CHANGE.PRE` — `InventoryChangingAmmoArgs`

`pre` · `pre_proposal` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

Mutable data fields: `NewAmmo`.

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Firearm` | `FirearmSnapshot` | `FirearmSnapshot` | no | data | exiled | SDK snapshot value reused; no live Firearm handle. |
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `NewAmmo` | `byte` | `u8` | yes | data | exiled |  |
| `OldAmmo` | `byte` | `u8` | no | data | exiled |  |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | exiled | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.AMMO_DROP.POST` — `InventoryDroppedAmmoArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `AmmoPickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | labapi | Pickup-derived object normalized to PickupSnapshot. |
| `AmmoPickups` | `IReadOnlyList<PickupSnapshot>` | `Vec<PickupSnapshot>` | no | data | exiled | Ordered; PickupSnapshot elements. |
| `AmmoType` | `int` | `i32` | no | data | exiled | Missing engine enum; raw-int fallback. Candidate normalization: ItemTypeId; value parity unverified. |
| `Amount` | `int` | `i32` | no | data | labapi, exiled | Conflict int/ushort resolved to int; validate 0..65535 at commit boundary. |
| `ItemType` | `int` | `i32` | no | data | exiled | Missing engine enum; raw-int fallback. Candidate normalization: ItemTypeId; value parity unverified. |
| `Pickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | labapi | SDK snapshot value reused; no live Pickup handle. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi, exiled | SDK snapshot value reused; no live Player handle. |
| `Type` | `int` | `i32` | no | data | labapi | Missing engine enum; raw-int fallback. Candidate normalization: ItemTypeId; value parity unverified. |

#### `SLF3.INVENTORY.AMMO_DROP.PRE` — `InventoryDroppingAmmoArgs`

`pre` · `pre_proposal` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

Mutable data fields: `Amount`, `Type`.

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `AmmoType` | `int` | `i32` | no | data | exiled | Missing engine enum; raw-int fallback. Candidate normalization: ItemTypeId; value parity unverified. |
| `Amount` | `int` | `i32` | yes | data | labapi, exiled | Conflict int/ushort resolved to int; validate 0..65535 at commit boundary. |
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi, exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `ItemType` | `int` | `i32` | no | data | exiled | Missing engine enum; raw-int fallback. Candidate normalization: ItemTypeId; value parity unverified. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi, exiled | SDK snapshot value reused; no live Player handle. |
| `Type` | `int` | `i32` | yes | data | labapi | Missing engine enum; raw-int fallback. Candidate normalization: ItemTypeId; value parity unverified. |

#### `SLF3.INVENTORY.AMMO_PICK_UP.POST` — `InventoryPickedUpAmmoArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `AmmoAmount` | `ushort` | `u16` | no | data | labapi |  |
| `AmmoPickup` | `PickupSnapshot?` | `Option<PickupSnapshot>` | no | data | labapi | Pickup-derived object normalized to PickupSnapshot. |
| `AmmoType` | `int` | `i32` | no | data | labapi | Missing engine enum; raw-int fallback. Candidate normalization: ItemTypeId; value parity unverified. |
| `Pickup` | `PickupSnapshot?` | `Option<PickupSnapshot>` | no | data | labapi | SDK snapshot value reused; no live Pickup handle. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.AMMO_PICK_UP.PRE` — `InventoryPickingUpAmmoArgs`

`pre` · `pre_proposal` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

Mutable data fields: `AmmoAmount`.

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `AmmoAmount` | `ushort` | `u16` | yes | data | labapi |  |
| `AmmoPickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | labapi | Pickup-derived object normalized to PickupSnapshot. |
| `AmmoType` | `int` | `i32` | no | data | labapi | Missing engine enum; raw-int fallback. Candidate normalization: ItemTypeId; value parity unverified. |
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Pickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | labapi | SDK snapshot value reused; no live Pickup handle. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.AMMO_SEARCH.PRE` — `InventorySearchingAmmoArgs`

`pre` · `veto_only` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `AmmoPickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | labapi | Pickup-derived object normalized to PickupSnapshot. |
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Pickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | labapi | SDK snapshot value reused; no live Pickup handle. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.ATTACHMENT_CHANGE.PRE` — `InventoryChangingAttachmentsArgs`

`pre` · `pre_proposal` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

Mutable data fields: `NewAttachmentIdentifiers`, `NewAttachments`.

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `CurrentAttachmentIdentifiers` | `IReadOnlyList<AttachmentIdentifier>` | `Vec<AttachmentIdentifier>` | no | data | exiled | Ordered; IReadOnlyList/Vec. |
| `CurrentCode` | `uint` | `u32` | no | data | exiled |  |
| `Firearm` | `FirearmSnapshot` | `FirearmSnapshot` | no | data | exiled | SDK snapshot value reused; no live Firearm handle. |
| `FirearmItem` | `FirearmSnapshot` | `FirearmSnapshot` | no | data | labapi | Firearm-derived object normalized to FirearmSnapshot. |
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi, exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi, exiled | Conflict Item?/Item resolved to nullable ItemRef?; null preserved. |
| `NewAttachmentIdentifiers` | `IReadOnlyList<AttachmentIdentifier>` | `Vec<AttachmentIdentifier>` | yes | data | exiled | Ordered; IReadOnlyList/Vec. |
| `NewAttachments` | `uint` | `u32` | yes | data | labapi |  |
| `NewCode` | `uint` | `u32` | no | data | exiled |  |
| `OldAttachments` | `uint` | `u32` | no | data | labapi |  |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi, exiled | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.ATTACHMENT_CHANGE.STATE` — `AttachmentChangedArgs`

`state` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: `AttachmentChanged` (`SLFORGE_PRIVATE_INVENTORY_STATE_POST` -> `InventoryStatePost`)

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `ConnectionId` | `int` | `i32` | no | data | slforge |  |
| `FirearmItem` | `FirearmSnapshot` | `FirearmSnapshot` | no | data | labapi | Firearm-derived object normalized to FirearmSnapshot. |
| `IncarnationIdentity` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | slforge | Existing SDK value reused. |
| `Item` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `ItemType` | `ItemTypeId` | `ItemTypeId` | no | data | slforge | Existing SDK enum reused. |
| `NetId` | `uint` | `u32` | no | data | slforge |  |
| `NewAttachments` | `uint` | `u32` | no | data | labapi |  |
| `NewCode` | `uint` | `u32` | no | data | slforge |  |
| `OldAttachments` | `uint` | `u32` | no | data | labapi |  |
| `OldCode` | `uint` | `u32` | no | data | slforge |  |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |
| `PlayerId` | `int` | `i32` | no | data | slforge |  |
| `PlayerIncarnation` | `ulong` | `u64` | no | data | slforge |  |
| `Serial` | `uint` | `u32` | no | data | slforge |  |

#### `SLF3.INVENTORY.ATTACHMENT_PREF_SEND.POST` — `InventorySentAttachmentsPrefsArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `FirearmType` | `int` | `i32` | no | data | labapi | Missing engine enum; raw-int fallback. Candidate normalization: ItemTypeId; value parity unverified. |
| `NewAttachments` | `uint` | `u32` | no | data | labapi |  |
| `OldAttachments` | `uint` | `u32` | no | data | labapi |  |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.ATTACHMENT_PREF_SEND.PRE` — `InventorySendingAttachmentsPrefsArgs`

`pre` · `pre_proposal` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

Mutable data fields: `FirearmType`, `NewAttachments`.

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `FirearmType` | `int` | `i32` | yes | data | labapi | Missing engine enum; raw-int fallback. Candidate normalization: ItemTypeId; value parity unverified. |
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `NewAttachments` | `uint` | `u32` | yes | data | labapi |  |
| `OldAttachments` | `uint` | `u32` | no | data | labapi |  |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.ATTACK_JAILBIRD.POST` — `JailbirdAttackedArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: `JailbirdAttacked` (`SLFORGE_PRIVATE_STOCK_ITEM_POST` -> `StockItemPost`)

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Charged` | `bool` | `bool` | no | data | slforge |  |
| `ConnectionId` | `int` | `i32` | no | data | slforge |  |
| `Damage` | `float` | `f32` | no | data | slforge |  |
| `HitPlayer` | `bool` | `bool` | no | data | slforge |  |
| `IncarnationIdentity` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | slforge | Existing SDK value reused. |
| `NetId` | `uint` | `u32` | no | data | slforge |  |
| `PlayerId` | `int` | `i32` | no | data | slforge |  |
| `PlayerIncarnation` | `ulong` | `u64` | no | data | slforge |  |
| `Serial` | `uint` | `u32` | no | data | slforge |  |

#### `SLF3.INVENTORY.BATTERY_PICKUP_RADIO_USE.PRE` — `InventoryUsingRadioPickupBatteryArgs`

`pre` · `pre_proposal` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

Mutable data fields: `Drain`.

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Drain` | `float` | `f32` | yes | data | exiled |  |
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Pickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | exiled | SDK snapshot value reused; no live Pickup handle. |
| `RadioPickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | exiled | Pickup-derived object normalized to PickupSnapshot. |

#### `SLF3.INVENTORY.BATTERY_RADIO_USE.PRE` — `InventoryUsingRadioBatteryArgs`

`pre` · `pre_proposal` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

Mutable data fields: `Drain`.

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Drain` | `float` | `f32` | yes | data | exiled |  |
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | exiled | SDK snapshot value reused; no live Player handle. |
| `Radio` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |

#### `SLF3.INVENTORY.CANCEL_ITEM_USE.POST` — `ItemUseCancelledArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: `ItemUseCancelled` (`SLFORGE_PRIVATE_ITEM_LIFECYCLE_POST` -> `ItemLifecyclePost`)

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `ConnectionId` | `int` | `i32` | no | data | slforge |  |
| `IncarnationIdentity` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | slforge | Existing SDK value reused. |
| `Item` | `ItemRef` | `ItemRef` | no | data | labapi, exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `ItemType` | `ItemTypeId` | `ItemTypeId` | no | data | slforge | Existing SDK enum reused. |
| `NetId` | `uint` | `u32` | no | data | slforge |  |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi, exiled | SDK snapshot value reused; no live Player handle. |
| `PlayerId` | `int` | `i32` | no | data | slforge |  |
| `PlayerIncarnation` | `ulong` | `u64` | no | data | slforge |  |
| `Serial` | `uint` | `u32` | no | data | slforge |  |
| `Usable` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `UsableItem` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |

#### `SLF3.INVENTORY.CANCEL_ITEM_USE.PRE` — `InventoryCancellingUsingItemArgs`

`pre` · `veto_only` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi, exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef` | `ItemRef` | no | data | labapi, exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi, exiled | SDK snapshot value reused; no live Player handle. |
| `Usable` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `UsableItem` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |

#### `SLF3.INVENTORY.CANCEL_RELOAD.POST` — `ReloadCancelledArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: `ReloadCancelled` (`SLFORGE_PRIVATE_ITEM_LIFECYCLE_POST` -> `ItemLifecyclePost`)

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `ConnectionId` | `int` | `i32` | no | data | slforge |  |
| `IncarnationIdentity` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | slforge | Existing SDK value reused. |
| `ItemType` | `ItemTypeId` | `ItemTypeId` | no | data | slforge | Existing SDK enum reused. |
| `NetId` | `uint` | `u32` | no | data | slforge |  |
| `PlayerId` | `int` | `i32` | no | data | slforge |  |
| `PlayerIncarnation` | `ulong` | `u64` | no | data | slforge |  |
| `Serial` | `uint` | `u32` | no | data | slforge |  |
| `Unloading` | `bool` | `bool` | no | data | slforge |  |

#### `SLF3.INVENTORY.CHANGE_HID_MICRO_PICKUP_STATE.PRE` — `InventoryChangingMicroHIDPickupStateArgs`

`pre` · `pre_proposal` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

Mutable data fields: `NewPhase`.

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `MicroHID` | `PickupSnapshot` | `PickupSnapshot` | no | data | exiled | Pickup-derived object normalized to PickupSnapshot. |
| `NewPhase` | `int` | `i32` | yes | data | exiled | Missing engine enum; raw-int fallback. |
| `Pickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | exiled | SDK snapshot value reused; no live Pickup handle. |

#### `SLF3.INVENTORY.CHANGE_JAILBIRD_STATE_WEAR.POST` — `InventoryJailbirdChangedWearStateArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Item` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Jailbird` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `NewWearState` | `int` | `i32` | no | data | exiled | Missing engine enum; raw-int fallback. |
| `OldWearState` | `int` | `i32` | no | data | exiled | Missing engine enum; raw-int fallback. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | exiled | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.CHANGE_JAILBIRD_STATE_WEAR.PRE` — `InventoryJailbirdChangingWearStateArgs`

`pre` · `pre_proposal` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

Mutable data fields: `NewWearState`.

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Jailbird` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `NewWearState` | `int` | `i32` | yes | data | exiled | Missing engine enum; raw-int fallback. |
| `OldWearState` | `int` | `i32` | no | data | exiled | Missing engine enum; raw-int fallback. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | exiled | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.CHARGE_COMPLETE_JAILBIRD.PRE` — `InventoryJailbirdChargeCompleteArgs`

`pre` · `veto_only` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Jailbird` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | exiled | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.CHARG_JAILBIRD.PRE` — `InventoryChargingJailbirdArgs`

`pre` · `veto_only` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Jailbird` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | exiled | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.COMPLETE_ITEM_USE.POST` — `ItemUseCompletedArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: `ItemUseCompleted` (`SLFORGE_PRIVATE_ITEM_USE_COMPLETED` -> `ItemUseCompleted`)

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `ConnectionId` | `int` | `i32` | no | data | slforge |  |
| `CustomGeneration` | `ulong` | `u64` | no | data | slforge |  |
| `CustomState` | `string?` | `Option<String>` | no | data | slforge |  |
| `CustomTypeGeneration` | `ulong` | `u64` | no | data | slforge |  |
| `CustomTypeId` | `string?` | `Option<String>` | no | data | slforge |  |
| `IncarnationIdentity` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | slforge | Existing SDK value reused. |
| `ItemType` | `ItemTypeId` | `ItemTypeId` | no | data | slforge | Existing SDK enum reused. |
| `NetId` | `uint` | `u32` | no | data | slforge |  |
| `PlayerId` | `int` | `i32` | no | data | slforge |  |
| `PlayerIncarnation` | `ulong` | `u64` | no | data | slforge |  |
| `Serial` | `uint` | `u32` | no | data | slforge |  |

#### `SLF3.INVENTORY.COMPLETE_ITEM_USE.PRE` — `InventoryUsingItemCompletedArgs`

`pre` · `veto_only` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | exiled | SDK snapshot value reused; no live Player handle. |
| `Usable` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |

#### `SLF3.INVENTORY.COMPLETE_RELOAD.POST` — `ReloadCompletedArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: `ReloadCompleted` (`SLFORGE_PRIVATE_ITEM_LIFECYCLE_POST` -> `ItemLifecyclePost`)

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `ConnectionId` | `int` | `i32` | no | data | slforge |  |
| `IncarnationIdentity` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | slforge | Existing SDK value reused. |
| `ItemType` | `ItemTypeId` | `ItemTypeId` | no | data | slforge | Existing SDK enum reused. |
| `NetId` | `uint` | `u32` | no | data | slforge |  |
| `PlayerId` | `int` | `i32` | no | data | slforge |  |
| `PlayerIncarnation` | `ulong` | `u64` | no | data | slforge |  |
| `Serial` | `uint` | `u32` | no | data | slforge |  |
| `Unloading` | `bool` | `bool` | no | data | slforge |  |

#### `SLF3.INVENTORY.DISRUPTOR_FIRE.PRE` — `InventoryDisruptorFiringArgs`

`pre` · `pre_proposal` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

Mutable data fields: `Attacker`.

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Attacker` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | yes | data | exiled | SDK snapshot value reused; no live Player handle. |
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Pickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | exiled | SDK snapshot value reused; no live Pickup handle. |
| `State` | `int` | `i32` | no | data | exiled | Missing engine enum; raw-int fallback. |

#### `SLF3.INVENTORY.DISRUPTOR_FIRE_MODE_TOGGLE.STATE` — `InventoryToggledDisruptorFiringModeArgs`

`state` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `FirearmItem` | `FirearmSnapshot` | `FirearmSnapshot` | no | data | labapi | Firearm-derived object normalized to FirearmSnapshot. |
| `Item` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |
| `SingleShotMode` | `bool` | `bool` | no | data | labapi |  |

#### `SLF3.INVENTORY.DOWN_HID_MICRO_WIND.POST` — `MicroHidWindDownArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: `MicroHidWindDown` (`SLFORGE_PRIVATE_STOCK_ITEM_POST` -> `StockItemPost`)

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `ConnectionId` | `int` | `i32` | no | data | slforge |  |
| `IncarnationIdentity` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | slforge | Existing SDK value reused. |
| `NetId` | `uint` | `u32` | no | data | slforge |  |
| `PlayerId` | `int` | `i32` | no | data | slforge |  |
| `PlayerIncarnation` | `ulong` | `u64` | no | data | slforge |  |
| `Readiness` | `float` | `f32` | no | data | slforge |  |
| `Serial` | `uint` | `u32` | no | data | slforge |  |

#### `SLF3.INVENTORY.DRYFIR_WEAPON.PRE` — `InventoryDryfiringWeaponArgs`

`pre` · `veto_only` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Firearm` | `FirearmSnapshot` | `FirearmSnapshot` | no | data | exiled | SDK snapshot value reused; no live Firearm handle. |
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | exiled | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.DRY_FIRE.POST` — `DryFiredArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: `DryFired` (`SLFORGE_PRIVATE_FIREARM_FIRE_POST` -> `FirearmFirePost`)

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `ConnectionId` | `int` | `i32` | no | data | slforge |  |
| `IncarnationIdentity` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | slforge | Existing SDK value reused. |
| `ItemType` | `ItemTypeId` | `ItemTypeId` | no | data | slforge | Existing SDK enum reused. |
| `NetId` | `uint` | `u32` | no | data | slforge |  |
| `PlayerId` | `int` | `i32` | no | data | slforge |  |
| `PlayerIncarnation` | `ulong` | `u64` | no | data | slforge |  |
| `Serial` | `uint` | `u32` | no | data | slforge |  |

#### `SLF3.INVENTORY.DRY_FIRE_WEAPON.POST` — `InventoryDryFiredWeaponArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `FirearmItem` | `FirearmSnapshot` | `FirearmSnapshot` | no | data | labapi | Firearm-derived object normalized to FirearmSnapshot. |
| `Item` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |
| `Weapon` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |

#### `SLF3.INVENTORY.DRY_FIRE_WEAPON.PRE` — `InventoryDryFiringWeaponArgs`

`pre` · `veto_only` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `FirearmItem` | `FirearmSnapshot` | `FirearmSnapshot` | no | data | labapi | Firearm-derived object normalized to FirearmSnapshot. |
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |
| `Weapon` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |

#### `SLF3.INVENTORY.EXPLOD_GRENADE.POST` — `GrenadeExplodedArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: `GrenadeExploded` (`SLFORGE_PRIVATE_THROWN_GRENADE_POST` -> `ThrownGrenadePost`)

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `AttackerConnectionId` | `int?` | `Option<i32>` | no | data | slforge |  |
| `AttackerIdentity` | `PlayerIncarnationIdentity?` | `Option<PlayerIncarnationIdentity>` | no | data | slforge | Existing SDK value reused. |
| `Position` | `System.Numerics.Vector3` | `Vec3` | no | data | slforge | C# existing numeric vector; Rust payload-local Vec3. |

#### `SLF3.INVENTORY.EXPLOD_HID_MICRO.POST` — `MicroHidExplodedArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: `MicroHidExploded` (`SLFORGE_PRIVATE_STOCK_ITEM_POST` -> `StockItemPost`)

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `ConnectionId` | `int` | `i32` | no | data | slforge |  |
| `IncarnationIdentity` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | slforge | Existing SDK value reused. |
| `NetId` | `uint` | `u32` | no | data | slforge |  |
| `PlayerId` | `int` | `i32` | no | data | slforge |  |
| `PlayerIncarnation` | `ulong` | `u64` | no | data | slforge |  |
| `Serial` | `uint` | `u32` | no | data | slforge |  |

#### `SLF3.INVENTORY.EXPLOD_JAILBIRD.POST` — `JailbirdExplodedArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: `JailbirdExploded` (`SLFORGE_PRIVATE_STOCK_ITEM_POST` -> `StockItemPost`)

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `ConnectionId` | `int` | `i32` | no | data | slforge |  |
| `IncarnationIdentity` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | slforge | Existing SDK value reused. |
| `NetId` | `uint` | `u32` | no | data | slforge |  |
| `PlayerId` | `int` | `i32` | no | data | slforge |  |
| `PlayerIncarnation` | `ulong` | `u64` | no | data | slforge |  |
| `Serial` | `uint` | `u32` | no | data | slforge |  |

#### `SLF3.INVENTORY.FIRE_SHOOT.POST` — `ShotFiredArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: `ShotFired` (`SLFORGE_PRIVATE_FIREARM_FIRE_POST` -> `FirearmFirePost`)

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `AmmoType` | `ItemTypeId` | `ItemTypeId` | no | data | slforge | Existing SDK enum reused. |
| `Bullets` | `int` | `i32` | no | data | slforge |  |
| `ConnectionId` | `int` | `i32` | no | data | slforge |  |
| `IncarnationIdentity` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | slforge | Existing SDK value reused. |
| `ItemType` | `ItemTypeId` | `ItemTypeId` | no | data | slforge | Existing SDK enum reused. |
| `NetId` | `uint` | `u32` | no | data | slforge |  |
| `PlayerId` | `int` | `i32` | no | data | slforge |  |
| `PlayerIncarnation` | `ulong` | `u64` | no | data | slforge |  |
| `Serial` | `uint` | `u32` | no | data | slforge |  |

#### `SLF3.INVENTORY.FLASHLIGHT_TOGGLE_WEAPON.PRE` — `InventoryTogglingWeaponFlashlightArgs`

`pre` · `pre_proposal` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

Mutable data fields: `NewState`.

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Firearm` | `FirearmSnapshot` | `FirearmSnapshot` | no | data | exiled | SDK snapshot value reused; no live Firearm handle. |
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `NewState` | `bool` | `bool` | yes | data | exiled |  |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | exiled | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.INTERCOM_USE.POST` — `InventoryUsedIntercomArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Player` | `PlayerIncarnationIdentity?` | `Option<PlayerIncarnationIdentity>` | no | data | labapi | SDK snapshot value reused; no live Player handle. |
| `State` | `IntercomState` | `IntercomState` | no | data | labapi | Existing SDK enum reused. |

#### `SLF3.INVENTORY.INTERCOM_USE.PRE` — `InventoryUsingIntercomArgs`

`pre` · `pre_proposal` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

Mutable data fields: `State`.

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |
| `State` | `IntercomState` | `IntercomState` | yes | data | labapi | Existing SDK enum reused. |

#### `SLF3.INVENTORY.ITEM_START_USE.POST` — `ItemUseStartedArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: `ItemUseStarted` (`SLFORGE_PRIVATE_ITEM_LIFECYCLE_POST` -> `ItemLifecyclePost`)

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `ConnectionId` | `int` | `i32` | no | data | slforge |  |
| `IncarnationIdentity` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | slforge | Existing SDK value reused. |
| `ItemType` | `ItemTypeId` | `ItemTypeId` | no | data | slforge | Existing SDK enum reused. |
| `NetId` | `uint` | `u32` | no | data | slforge |  |
| `PlayerId` | `int` | `i32` | no | data | slforge |  |
| `PlayerIncarnation` | `ulong` | `u64` | no | data | slforge |  |
| `Serial` | `uint` | `u32` | no | data | slforge |  |

#### `SLF3.INVENTORY.ITEM_USE.POST` — `InventoryUsedItemArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `CausedByHolstering` | `bool` | `bool` | no | data | exiled |  |
| `Item` | `ItemRef` | `ItemRef` | no | data | labapi, exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi, exiled | SDK snapshot value reused; no live Player handle. |
| `Usable` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `UsableItem` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |

#### `SLF3.INVENTORY.ITEM_USE.PRE` — `InventoryUsingItemArgs`

`pre` · `veto_only` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi, exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef` | `ItemRef` | no | data | labapi, exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi, exiled | SDK snapshot value reused; no live Player handle. |
| `Usable` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `UsableItem` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |

#### `SLF3.INVENTORY.JAILBIRD_MESSAGE_PROCESS.POST` — `InventoryProcessedJailbirdMessageArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Item` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `JailbirdItem` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Message` | `int` | `i32` | no | data | labapi | Missing engine enum; raw-int fallback. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.JAILBIRD_MESSAGE_PROCESS.PRE` — `InventoryProcessingJailbirdMessageArgs`

`pre` · `pre_proposal` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

Mutable data fields: `AllowAttack`, `AllowInspect`, `Message`.

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `AllowAttack` | `bool` | `bool` | yes | data | labapi |  |
| `AllowInspect` | `bool` | `bool` | yes | data | labapi |  |
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `JailbirdItem` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Message` | `int` | `i32` | yes | data | labapi | Missing engine enum; raw-int fallback. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.RADIO_USE.POST` — `InventoryUsedRadioArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Drain` | `float` | `f32` | no | data | labapi |  |
| `Item` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |
| `Radio` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `RadioItem` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |

#### `SLF3.INVENTORY.RADIO_USE.PRE` — `InventoryUsingRadioArgs`

`pre` · `pre_proposal` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

Mutable data fields: `Drain`.

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Drain` | `float` | `f32` | yes | data | labapi |  |
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |
| `Radio` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `RadioItem` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |

#### `SLF3.INVENTORY.RELOAD_START.POST` — `ReloadStartedArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: `ReloadStarted` (`SLFORGE_PRIVATE_ITEM_LIFECYCLE_POST` -> `ItemLifecyclePost`)

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `ConnectionId` | `int` | `i32` | no | data | slforge |  |
| `IncarnationIdentity` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | slforge | Existing SDK value reused. |
| `ItemType` | `ItemTypeId` | `ItemTypeId` | no | data | slforge | Existing SDK enum reused. |
| `NetId` | `uint` | `u32` | no | data | slforge |  |
| `PlayerId` | `int` | `i32` | no | data | slforge |  |
| `PlayerIncarnation` | `ulong` | `u64` | no | data | slforge |  |
| `Serial` | `uint` | `u32` | no | data | slforge |  |
| `Unloading` | `bool` | `bool` | no | data | slforge |  |

#### `SLF3.INVENTORY.RELOAD_WEAPON.POST` — `InventoryReloadedWeaponArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Firearm` | `FirearmSnapshot` | `FirearmSnapshot` | no | data | exiled | SDK snapshot value reused; no live Firearm handle. |
| `FirearmItem` | `FirearmSnapshot` | `FirearmSnapshot` | no | data | labapi | Firearm-derived object normalized to FirearmSnapshot. |
| `Item` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi, exiled | Conflict Item?/Item resolved to nullable ItemRef?; null preserved. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi, exiled | SDK snapshot value reused; no live Player handle. |
| `Weapon` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |

#### `SLF3.INVENTORY.RELOAD_WEAPON.PRE` — `InventoryReloadingWeaponArgs`

`pre` · `veto_only` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Firearm` | `FirearmSnapshot` | `FirearmSnapshot` | no | data | exiled | SDK snapshot value reused; no live Firearm handle. |
| `FirearmItem` | `FirearmSnapshot` | `FirearmSnapshot` | no | data | labapi | Firearm-derived object normalized to FirearmSnapshot. |
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi, exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi, exiled | Conflict Item?/Item resolved to nullable ItemRef?; null preserved. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi, exiled | SDK snapshot value reused; no live Player handle. |
| `Weapon` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |

#### `SLF3.INVENTORY.SHOOT_WEAPON.POST` — `InventoryShotWeaponArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `FirearmItem` | `FirearmSnapshot` | `FirearmSnapshot` | no | data | labapi | Firearm-derived object normalized to FirearmSnapshot. |
| `Item` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |
| `Weapon` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |

#### `SLF3.INVENTORY.SHOOT_WEAPON.PRE` — `InventoryShootingWeaponArgs`

`pre` · `veto_only` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `FirearmItem` | `FirearmSnapshot` | `FirearmSnapshot` | no | data | labapi | Firearm-derived object normalized to FirearmSnapshot. |
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |
| `Weapon` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |

#### `SLF3.INVENTORY.UNLOAD_WEAPON.POST` — `InventoryUnloadedWeaponArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Firearm` | `FirearmSnapshot` | `FirearmSnapshot` | no | data | exiled | SDK snapshot value reused; no live Firearm handle. |
| `FirearmItem` | `FirearmSnapshot` | `FirearmSnapshot` | no | data | labapi | Firearm-derived object normalized to FirearmSnapshot. |
| `Item` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi, exiled | Conflict Item?/Item resolved to nullable ItemRef?; null preserved. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi, exiled | SDK snapshot value reused; no live Player handle. |
| `Weapon` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |

#### `SLF3.INVENTORY.UNLOAD_WEAPON.PRE` — `InventoryUnloadingWeaponArgs`

`pre` · `veto_only` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Firearm` | `FirearmSnapshot` | `FirearmSnapshot` | no | data | exiled | SDK snapshot value reused; no live Firearm handle. |
| `FirearmItem` | `FirearmSnapshot` | `FirearmSnapshot` | no | data | labapi | Firearm-derived object normalized to FirearmSnapshot. |
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi, exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi, exiled | Conflict Item?/Item resolved to nullable ItemRef?; null preserved. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi, exiled | SDK snapshot value reused; no live Player handle. |
| `Weapon` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |

### A.2 inventory_pickup (46 events)

#### `SLF3.INVENTORY.ABORT_SEARCH_TOY.POST` — `InventorySearchToyAbortedArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `AdminToy` | `AdminToySnapshot?` | `Option<AdminToySnapshot>` | no | data | labapi | SDK snapshot value reused; no live AdminToy handle. |
| `Interactable` | `AdminToySnapshot` | `AdminToySnapshot` | no | data | labapi | Toy object normalized to AdminToySnapshot. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.ADD_ITEM.POST` — `InventoryItemAddedArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Item` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Pickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | exiled | SDK snapshot value reused; no live Pickup handle. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | exiled | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.APPLY_EFFECT_ITEM_USAGE.PRE` — `InventoryItemUsageEffectsApplyingArgs`

`pre` · `pre_proposal` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

Mutable data fields: `ContinueProcess`.

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `ContinueProcess` | `bool` | `bool` | yes | data | labapi |  |
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |
| `UsableItem` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |

#### `SLF3.INVENTORY.ARMOR_PICK_UP.POST` — `InventoryPickedUpArmorArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `BodyArmorItem` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Item` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.ARMOR_PICK_UP.PRE` — `InventoryPickingUpArmorArgs`

`pre` · `veto_only` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `BodyArmorPickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | labapi | Pickup-derived object normalized to PickupSnapshot. |
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Pickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | labapi | SDK snapshot value reused; no live Pickup handle. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.ARMOR_SEARCH.PRE` — `InventorySearchingArmorArgs`

`pre` · `veto_only` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `BodyArmorPickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | labapi | Pickup-derived object normalized to PickupSnapshot. |
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Pickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | labapi | SDK snapshot value reused; no live Pickup handle. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.CACKL.PRE` — `InventoryCacklingArgs`

`pre` · `veto_only` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Marshmallow` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | exiled | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.CHANGE_ITEM.PRE` — `InventoryChangingItemArgs`

`pre` · `pre_proposal` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

Mutable data fields: `Item`.

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi, exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef` | `ItemRef` | yes | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `NewItem` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `OldItem` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi, exiled | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.CHANGE_ITEM.STATE` — `InventoryChangedItemArgs`

`state` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Item` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `NewItem` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `OldItem` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi, exiled | Conflict Item?/Item resolved to nullable ItemRef?; null preserved. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi, exiled | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.CHANGE_PRESET_RADIO.PRE` — `InventoryChangingRadioPresetArgs`

`pre` · `pre_proposal` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

Mutable data fields: `NewValue`.

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `NewValue` | `RadioRange` | `RadioRange` | yes | data | exiled | Existing SDK enum reused. |
| `OldValue` | `RadioRange` | `RadioRange` | no | data | exiled | Existing SDK enum reused. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | exiled | SDK snapshot value reused; no live Player handle. |
| `Radio` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |

#### `SLF3.INVENTORY.CHANGE_RADIO_RANGE.PRE` — `InventoryChangingRadioRangeArgs`

`pre` · `pre_proposal` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

Mutable data fields: `Range`.

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |
| `Radio` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `RadioItem` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Range` | `int` | `i32` | yes | data | labapi | Missing engine enum; raw-int fallback. Candidate normalization: RadioRange; value parity unverified. |

#### `SLF3.INVENTORY.CHANGE_RADIO_RANGE.STATE` — `InventoryChangedRadioRangeArgs`

`state` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Item` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |
| `Radio` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `RadioItem` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Range` | `int` | `i32` | no | data | labapi | Missing engine enum; raw-int fallback. Candidate normalization: RadioRange; value parity unverified. |

#### `SLF3.INVENTORY.COIN_FLIPP.POST` — `InventoryFlippedCoinArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `CoinItem` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `IsTails` | `bool` | `bool` | no | data | labapi |  |
| `Item` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.COIN_FLIPP.PRE` — `InventoryFlippingCoinArgs`

`pre` · `pre_proposal` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

Mutable data fields: `IsTails`.

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `CoinItem` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsTails` | `bool` | `bool` | yes | data | labapi |  |
| `Item` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.CONSUM_ITEM.PRE` — `InventoryConsumingItemArgs`

`pre` · `veto_only` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Consumable` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | exiled | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.DROP_ITEM.POST` — `ItemDroppedArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: `ItemDropped` (base Events, always offered)

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `ConnectionId` | `int` | `i32` | no | data | slforge |  |
| `IncarnationIdentity` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | slforge | Existing SDK value reused. |
| `ItemType` | `ItemTypeId` | `ItemTypeId` | no | data | slforge | Existing SDK enum reused. |
| `NetId` | `uint` | `u32` | no | data | slforge |  |
| `Pickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | labapi, exiled | SDK snapshot value reused; no live Pickup handle. |
| `PickupNetId` | `uint` | `u32` | no | data | slforge |  |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi, exiled | SDK snapshot value reused; no live Player handle. |
| `PlayerId` | `int` | `i32` | no | data | slforge |  |
| `PlayerIncarnation` | `ulong` | `u64` | no | data | slforge |  |
| `Reason` | `ItemDropReason` | `ItemDropReason` | no | data | slforge | Existing SDK enum reused. |
| `Serial` | `uint` | `u32` | no | data | slforge |  |
| `Throw` | `bool` | `bool` | no | data | labapi |  |
| `WasThrown` | `bool` | `bool` | no | data | exiled |  |

#### `SLF3.INVENTORY.DROP_ITEM.PRE` — `InventoryDroppingItemArgs`

`pre` · `pre_proposal` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

Mutable data fields: `IsThrown`, `Throw`.

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi, exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsThrown` | `bool` | `bool` | yes | data | exiled |  |
| `Item` | `ItemRef` | `ItemRef` | no | data | labapi, exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi, exiled | SDK snapshot value reused; no live Player handle. |
| `Throw` | `bool` | `bool` | yes | data | labapi |  |

#### `SLF3.INVENTORY.INSPECT_ITEM.POST` — `InventoryInspectedItemArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Item` | `ItemRef` | `ItemRef` | no | data | labapi, exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi, exiled | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.INSPECT_ITEM.PRE` — `InventoryInspectingItemArgs`

`pre` · `veto_only` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi, exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef` | `ItemRef` | no | data | labapi, exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi, exiled | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.INSPECT_KEYCARD.POST` — `InventoryInspectedKeycardArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Item` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `KeycardItem` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.INSPECT_KEYCARD.PRE` — `InventoryInspectingKeycardArgs`

`pre` · `veto_only` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `KeycardItem` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.INTERACT_KEYCARD.PRE` — `InventoryKeycardInteractingArgs`

`pre` · `veto_only` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Door` | `DoorSnapshot` | `DoorSnapshot` | no | data | exiled | SDK snapshot value reused; no live Door handle. |
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `KeycardPickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | exiled | Pickup-derived object normalized to PickupSnapshot. |
| `Pickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | exiled | SDK snapshot value reused; no live Pickup handle. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | exiled | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.ITEM_PICK_UP.POST` — `ItemPickedUpArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: `ItemPickedUp` (base Events, always offered)

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `ConnectionId` | `int` | `i32` | no | data | slforge |  |
| `FromLocker` | `bool` | `bool` | no | data | slforge |  |
| `IncarnationIdentity` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | slforge | Existing SDK value reused. |
| `Item` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `ItemType` | `ItemTypeId` | `ItemTypeId` | no | data | slforge | Existing SDK enum reused. |
| `NetId` | `uint` | `u32` | no | data | slforge |  |
| `PickupNetId` | `uint` | `u32` | no | data | slforge |  |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |
| `PlayerId` | `int` | `i32` | no | data | slforge |  |
| `PlayerIncarnation` | `ulong` | `u64` | no | data | slforge |  |
| `Serial` | `uint` | `u32` | no | data | slforge |  |
| `Source` | `ItemPickupSource` | `ItemPickupSource` | no | data | slforge | Existing SDK enum reused. |

#### `SLF3.INVENTORY.ITEM_PICK_UP.PRE` — `InventoryPickingUpItemArgs`

`pre` · `veto_only` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi, exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Pickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | labapi, exiled | SDK snapshot value reused; no live Pickup handle. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi, exiled | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.ITEM_REMOVE.POST` — `ItemRemovedArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: `ItemRemoved` (`SLFORGE_PRIVATE_INVENTORY_STATE_POST` -> `InventoryStatePost`)

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Cause` | `ItemRemovalCause` | `ItemRemovalCause` | no | data | slforge | Existing SDK enum reused. |
| `ConnectionId` | `int` | `i32` | no | data | slforge |  |
| `IncarnationIdentity` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | slforge | Existing SDK value reused. |
| `Item` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `ItemType` | `ItemTypeId` | `ItemTypeId` | no | data | slforge | Existing SDK enum reused. |
| `NetId` | `uint` | `u32` | no | data | slforge |  |
| `Pickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | exiled | SDK snapshot value reused; no live Pickup handle. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | exiled | SDK snapshot value reused; no live Player handle. |
| `PlayerId` | `int` | `i32` | no | data | slforge |  |
| `PlayerIncarnation` | `ulong` | `u64` | no | data | slforge |  |
| `Serial` | `uint` | `u32` | no | data | slforge |  |

#### `SLF3.INVENTORY.ITEM_SELECT.POST` — `ItemSelectedArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: `ItemSelected` (`SLFORGE_PRIVATE_INVENTORY_STATE_POST` -> `InventoryStatePost`)

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `ConnectionId` | `int` | `i32` | no | data | slforge |  |
| `IncarnationIdentity` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | slforge | Existing SDK value reused. |
| `ItemType` | `ItemTypeId` | `ItemTypeId` | no | data | slforge | Existing SDK enum reused. |
| `NetId` | `uint` | `u32` | no | data | slforge |  |
| `PlayerId` | `int` | `i32` | no | data | slforge |  |
| `PlayerIncarnation` | `ulong` | `u64` | no | data | slforge |  |
| `PreviousSerial` | `uint` | `u32` | no | data | slforge |  |
| `PreviousType` | `ItemTypeId` | `ItemTypeId` | no | data | slforge | Existing SDK enum reused. |
| `Serial` | `uint` | `u32` | no | data | slforge |  |

#### `SLF3.INVENTORY.ITEM_SPAWN.POST` — `InventoryItemSpawnedArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Pickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | labapi | SDK snapshot value reused; no live Pickup handle. |

#### `SLF3.INVENTORY.ITEM_SPAWN.PRE` — `InventoryItemSpawningArgs`

`pre` · `pre_proposal` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

Mutable data fields: `ItemType`.

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `ItemType` | `int` | `i32` | yes | data | labapi | Missing engine enum; raw-int fallback. Candidate normalization: ItemTypeId; value parity unverified. |

#### `SLF3.INVENTORY.ITEM_THREW.POST` — `InventoryThrewItemArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Pickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | labapi | SDK snapshot value reused; no live Pickup handle. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |
| `Rigidbody` | `EntityHandle` | `EntityHandle` | no | data | labapi | No SDK snapshot exists; provisional opaque SDK handle. WP-0 to confirm. |

#### `SLF3.INVENTORY.ITEM_THROW.PRE` — `InventoryThrowingItemArgs`

`pre` · `veto_only` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Pickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | labapi | SDK snapshot value reused; no live Pickup handle. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |
| `Rigidbody` | `EntityHandle` | `EntityHandle` | no | data | labapi | No SDK snapshot exists; provisional opaque SDK handle. WP-0 to confirm. |

#### `SLF3.INVENTORY.PICKUP_SEARCH.POST` — `InventorySearchedPickupArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Pickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | labapi | SDK snapshot value reused; no live Pickup handle. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.PICKUP_SEARCH.PRE` — `InventorySearchingPickupArgs`

`pre` · `pre_proposal` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

Mutable data fields: `SearchCompletor`, `SearchSession`, `SearchTime`.

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi, exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Pickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | labapi, exiled | SDK snapshot value reused; no live Pickup handle. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi, exiled | SDK snapshot value reused; no live Player handle. |
| `SearchCompletor` | `EntityHandle` | `EntityHandle` | yes | data | exiled | No SDK snapshot exists; provisional opaque SDK handle. WP-0 to confirm. |
| `SearchSession` | `EntityHandle` | `EntityHandle` | yes | data | exiled | No SDK snapshot exists; provisional opaque SDK handle. WP-0 to confirm. |
| `SearchTime` | `float` | `f32` | yes | data | exiled |  |

#### `SLF3.INVENTORY.PICK_SCP330_UP.POST` — `InventoryPickedUpScp330Args`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `CandyItem` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `CandyPickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | labapi | Pickup-derived object normalized to PickupSnapshot. |
| `Item` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Pickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | labapi | SDK snapshot value reused; no live Pickup handle. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.PICK_SCP330_UP.PRE` — `InventoryPickingUpScp330Args`

`pre` · `veto_only` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `CandyPickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | labapi | Pickup-derived object normalized to PickupSnapshot. |
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Pickup` | `PickupSnapshot` | `PickupSnapshot` | no | data | labapi | SDK snapshot value reused; no live Pickup handle. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.PREFERENCE_RECEIVE.PRE` — `InventoryReceivingPreferenceArgs`

`pre` · `pre_proposal` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

Mutable data fields: `NewAttachmentIdentifiers`, `NewCode`.

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `CurrentAttachmentIdentifiers` | `IReadOnlyList<AttachmentIdentifier>` | `Vec<AttachmentIdentifier>` | no | data | exiled | Ordered; IReadOnlyList/Vec. |
| `CurrentCode` | `uint` | `u32` | no | data | exiled |  |
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `int` | `i32` | no | data | exiled | Missing engine enum; raw-int fallback. |
| `NewAttachmentIdentifiers` | `IReadOnlyList<AttachmentIdentifier>` | `Vec<AttachmentIdentifier>` | yes | data | exiled | Ordered; IReadOnlyList/Vec. |
| `NewCode` | `uint` | `u32` | yes | data | exiled |  |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | exiled | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.PROJECTILE_THREW.POST` — `InventoryThrewProjectileArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `FullForce` | `bool` | `bool` | no | data | labapi |  |
| `Item` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Pickup` | `PickupSnapshot?` | `Option<PickupSnapshot>` | no | data | labapi | SDK snapshot value reused; no live Pickup handle. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |
| `Projectile` | `EntityHandle` | `EntityHandle` | no | data | labapi | No SDK snapshot exists; provisional opaque SDK handle. WP-0 to confirm. |
| `ProjectileSettings` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `ThrowableItem` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |

#### `SLF3.INVENTORY.PROJECTILE_THROW.PRE` — `InventoryThrowingProjectileArgs`

`pre` · `pre_proposal` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

Mutable data fields: `FullForce`, `ProjectileSettings`.

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `FullForce` | `bool` | `bool` | yes | data | labapi |  |
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |
| `ProjectileSettings` | `ItemRef` | `ItemRef` | yes | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `ThrowableItem` | `ItemRef` | `ItemRef` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |

#### `SLF3.INVENTORY.PUNCH.PRE` — `InventoryPunchingArgs`

`pre` · `veto_only` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Marshmallow` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | exiled | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.RADIO_TOGGLE.POST` — `RadioToggledArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: `RadioToggled` (`SLFORGE_PRIVATE_CASSIE_RADIO_POST` -> `CassieRadioPost`)

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `ConnectionId` | `int` | `i32` | no | data | slforge |  |
| `Enabled` | `bool` | `bool` | no | data | slforge |  |
| `IncarnationIdentity` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | slforge | Existing SDK value reused. |
| `ItemType` | `ItemTypeId` | `ItemTypeId` | no | data | slforge | Existing SDK enum reused. |
| `NetId` | `uint` | `u32` | no | data | slforge |  |
| `PlayerId` | `int` | `i32` | no | data | slforge |  |
| `PlayerIncarnation` | `ulong` | `u64` | no | data | slforge |  |
| `Range` | `RadioRange` | `RadioRange` | no | data | slforge | Existing SDK enum reused. |
| `Serial` | `uint` | `u32` | no | data | slforge |  |

#### `SLF3.INVENTORY.RADIO_TOGGLE.PRE` — `InventoryTogglingRadioArgs`

`pre` · `veto_only` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `NewState` | `bool` | `bool` | no | data | exiled |  |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | exiled | SDK snapshot value reused; no live Player handle. |
| `Radio` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |

#### `SLF3.INVENTORY.REVOLVER_SPINN.POST` — `InventorySpinnedRevolverArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `Item` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |
| `Revolver` | `FirearmSnapshot` | `FirearmSnapshot` | no | data | labapi | Firearm subtype normalized to FirearmSnapshot. |

#### `SLF3.INVENTORY.REVOLVER_SPINN.PRE` — `InventorySpinningRevolverArgs`

`pre` · `veto_only` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef?` | `Option<ItemRef>` | no | data | labapi | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |
| `Revolver` | `FirearmSnapshot` | `FirearmSnapshot` | no | data | labapi | Firearm subtype normalized to FirearmSnapshot. |

#### `SLF3.INVENTORY.SEARCH_TOY.POST` — `InventorySearchedToyArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `AdminToy` | `AdminToySnapshot?` | `Option<AdminToySnapshot>` | no | data | labapi | SDK snapshot value reused; no live AdminToy handle. |
| `Interactable` | `AdminToySnapshot` | `AdminToySnapshot` | no | data | labapi | Toy object normalized to AdminToySnapshot. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.SEARCH_TOY.PRE` — `InventorySearchingToyArgs`

`pre` · `veto_only` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `AdminToy` | `AdminToySnapshot?` | `Option<AdminToySnapshot>` | no | data | labapi | SDK snapshot value reused; no live AdminToy handle. |
| `Interactable` | `AdminToySnapshot` | `AdminToySnapshot` | no | data | labapi | Toy object normalized to AdminToySnapshot. |
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | labapi | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | labapi | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.SWING.PRE` — `InventorySwingingArgs`

`pre` · `veto_only` · handler surface `cancellable-pre` · cancellable: yes

Existing route: none; new NextGen route required

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `IsAllowed` | `bool` | `bool` | yes | cancellation_control | exiled | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `IsCancelled` | `bool` | `bool` | no | cancellation_control | SLForge target | Standard sticky cancellation control; not independent data. IsAllowed false cancels, true never un-cancels; IsCancelled read-only. |
| `Item` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Jailbird` | `ItemRef` | `ItemRef` | no | data | exiled | Item-derived object projects to proposed shared ItemRef; pending ADR. |
| `Player` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | exiled | SDK snapshot value reused; no live Player handle. |

#### `SLF3.INVENTORY.THROW_THROWABLE.POST` — `ThrowableThrownArgs`

`post` · `read_only` · handler surface `read-only` · cancellable: no

Existing route: `ThrowableThrown` (`SLFORGE_PRIVATE_THROWN_GRENADE_POST` -> `ThrownGrenadePost`)

| Field | C# | Rust | Mut | Control | Source SDK | Resolution |
|---|---|---|---|---|---|---|
| `ConnectionId` | `int` | `i32` | no | data | slforge |  |
| `Cooked` | `bool` | `bool` | no | data | slforge |  |
| `Full` | `bool` | `bool` | no | data | slforge |  |
| `IncarnationIdentity` | `PlayerIncarnationIdentity` | `PlayerIncarnationIdentity` | no | data | slforge | Existing SDK value reused. |
| `ItemType` | `ItemTypeId` | `ItemTypeId` | no | data | slforge | Existing SDK enum reused. |
| `NetId` | `uint` | `u32` | no | data | slforge |  |
| `PlayerId` | `int` | `i32` | no | data | slforge |  |
| `PlayerIncarnation` | `ulong` | `u64` | no | data | slforge |  |
| `ProjectileNetId` | `uint` | `u32` | no | data | slforge |  |
| `Serial` | `uint` | `u32` | no | data | slforge |  |


---

_Static proposal by A3 (task-65). Runtime state: NOT IMPLEMENTED / NOT RUN. The JSON companion is canonical for machine processing; this Markdown is the narrative review surface._
