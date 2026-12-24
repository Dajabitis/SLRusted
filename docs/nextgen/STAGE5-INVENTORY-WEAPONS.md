# SLForge NextGen — Stage 5: Inventory, Items and Weapons API (A3)

Status: **STATIC READINESS MAP — NOT IMPLEMENTED, NOT RUNTIME VERIFIED.**
Prepared: 2026-12-23 (MSK), tree `feature/slforge-nextgen` at `3fe0850f`.
Owner: A3 (`commands-revision`), task-59.

This document maps the P3-MVP inventory/items/weapons contract surface and a
dependency-ordered implementation plan. It does not implement any event, add a
registration API, change contracts, or claim production support. No build, test,
game launch or server run was performed for this document. Counts and source
references below were checked with lightweight Python/static inspection only.

The Stage 4 gate still applies: **do not mass-implement these events until the
Lead has confirmed S4-01 (supported production registration) by runtime
evidence.** At the time of writing that confirmation has not been recorded in
this task's evidence.

## 1. Evidence and selection

### 1.1 Sources inspected

- `slforge/nextgen/contracts/source/target-catalog.json` — the accepted P3
  target catalog (682 entries). Selection: `delivery_phase == "P3-MVP"` and
  `domain == "inventory"`.
- `slforge/nextgen/contracts/events.v3.json` — generated/source event identity
  view (682 entries). All inventory entries report `implemented: false`.
- `slforge/greenfield/SLForge.Host.Game/Hosting/GameRouteOptions.cs` — current
  route gates.
- `slforge/greenfield/SLForge.Host.Game/Hosting/GetGameEvents.cs` and
  `slforge/greenfield/SLForge.Host.Game/Interop/EventProvider.g.cs` — current
  native callback advertisement.
- `slforge/greenfield/SLForge.Host.Game/Events/Inventory/*`,
  `Events/Firearms/FirearmNotifications.cs` and other current ingress/notification
  code — existing route path into the legacy SDK channels.
- `slforge/nextgen/SLForge.NextGen.Runtime/Hosting/NextGenPluginRegistration.cs`
  — S4-01 production registration surface (damage only at this time).
- `slforge/nextgen/SLForge.NextGen.Contracts/Generated/GeneratedEventContracts.g.cs`
  — current generated identity/payload surface.
- `slforge/SLForge.SDK/Plugin/CustomItems.cs` and
  `slforge/SLForge.SDK/Features/Items/CustomItems.cs` — existing SDK custom-items
  API. See §8.

### 1.2 Scope boundary

**Primary scope:** the 101 P3-MVP events in the `inventory` domain. That is the
unit used for the counts and the appendix.

**Not counted:** the four P4 inventory events (
`SLF3.INVENTORY.AMMO_SEARCH.POST`, `SLF3.INVENTORY.ARMOR_SEARCH.POST`,
`SLF3.INVENTORY.CREATE_PICKUP.POST`, `SLF3.INVENTORY.DESTROY_PICKUP.POST`)
and all P3.1 events.

**Adjacent scopes that share native ingress or lifecycle semantics** are recorded
here for coordination, not claimed by A3:

- Player/effects (A2): `SLF3.PLAYER.SHOOT.PRE/POST`,
  `SLF3.PLAYER.ENERGY_HID_MICRO_USE.PRE`, `SLF3.PLAYER.HIT.POST`,
  `SLF3.EFFECT.FLASHLIGHT_TOGGLE_WEAPON.PRE/POST` and the other player
  shooting/hitmarker events. The inventory `AIM_WEAPON`, `SHOOT_WEAPON` and
  weapon-flashlight events overlap the same gameplay sites.
- Facility/world (A4): `SLF3.FACILITY.ITEM_SPAWN.PRE`, `ADD_PICKUP.POST`,
  `DESTROY_PICKUP.POST`, `CHANGE_GRENADE_INTO.PRE/POST`,
  `EXPLOD_GRENADE.PRE`, `EFFECT_GRENADE_SPAWN.PRE`. These are the native pickup
  spawn/destroy boundary used by item drops, explosions and custom item lifetimes.
- Custom items (SDK): see §8. Existing SDK custom-item APIs remain the ownership
  boundary; no NextGen equivalent exists.

The partition must be confirmed by the Lead before any group is implemented, so
that two agents do not create callbacks for the same native hook.

### 1.3 Verified facts (STATIC VERIFIED)

| Fact | Count / result |
|---|---|
| P3-MVP inventory events | **101** |
| Phase split | **pre 51**, **post 45**, **state 5** |
| Pre cancellation semantics | **24** `pre_proposal` + cancellation; **26** `veto_only` + cancellation; **1** non-cancellable `veto_only` (`SLF3.INVENTORY.AIM_WEAPON.PRE`) |
| Post/state cancellation | none; all post and state events are `read_only` |
| Existing SlForge route/`EventKind` | **22** (all post or state; 20 post + 2 state) |
| No existing route | **79** (all 51 pre + 25 post + 3 state) |
| NextGen-implemented inventory events | **0 of 101** (`events.v3.json`: all inventory entries `implemented: false`) |
| Source-contract coverage | all 101 have at least one LabAPI/Exiled/SLForge source contract; 22 also have an SLForge route |
| Payload type conflicts in catalog | 8 events, see §4 |

The 22 existing routes are: `AttachmentChanged`, `DryFired`,
`FirearmAdsChanged`, `GrenadeExploded`, `ItemDropped`, `ItemPickedUp`,
`ItemRemoved`, `ItemSelected`, `ItemUseActivated`, `ItemUseCancelled`,
`ItemUseCompleted`, `ItemUseStarted`, `JailbirdAttacked`, `JailbirdExploded`,
`MicroHidExploded`, `MicroHidWindDown`, `RadioToggled`, `ReloadCancelled`,
`ReloadCompleted`, `ReloadStarted`, `ShotFired`, `ThrowableThrown`.

## 2. Current baseline

### 2.1 Legacy SDK and host

The legacy SDK already receives the 22 routed events. The generated NextGen
descriptor surface knows their route/public-method names, and the Greenfield
host has native callbacks and route gates for them. Current host route gates
include:

| Event(s) | Host callback / gate |
|---|---|
| `ItemPickedUp`, `ItemDropped`, `FirearmAdsChanged` | base `Events` callbacks; always offered when the host is ready |
| `ItemUseStarted`, `ItemUseActivated`, `ItemUseCancelled`, `ReloadStarted`, `ReloadCompleted`, `ReloadCancelled` | `SLFORGE_PRIVATE_ITEM_LIFECYCLE_POST` → `GameRouteOptions.ItemLifecyclePost` |
| `ItemUseCompleted` | `SLFORGE_PRIVATE_ITEM_USE_COMPLETED` → `GameRouteOptions.ItemUseCompleted` |
| `ItemSelected`, `ItemRemoved`, `AttachmentChanged` | `SLFORGE_PRIVATE_INVENTORY_STATE_POST` → `GameRouteOptions.InventoryStatePost` |
| `ShotFired`, `DryFired` | `SLFORGE_PRIVATE_FIREARM_FIRE_POST` → `GameRouteOptions.FirearmFirePost` |
| `ThrowableThrown`, `GrenadeExploded` | `SLFORGE_PRIVATE_THROWN_GRENADE_POST` → `GameRouteOptions.ThrownGrenadePost` |
| `JailbirdAttacked`, `JailbirdExploded`, `MicroHidExploded`, `MicroHidWindDown` | `SLFORGE_PRIVATE_STOCK_ITEM_POST` → `GameRouteOptions.StockItemPost` |
| `RadioToggled` | `SLFORGE_PRIVATE_CASSIE_RADIO_POST` → `GameRouteOptions.CassieRadioPost` |

Those routes currently end at the legacy host notifications
(`InventoryNotifications`, `StockItemPostNotifications`, `FirearmNotifications`,
`CassieRadioPostNotifications`, etc.) and publish to legacy SDK channels. They
do **not** dispatch a NextGen event.

### 2.2 NextGen runtime

- `SLForge.NextGen.Runtime` currently has the damage pre/post bridge only. A
  search for `Inventory`, `ItemUse`, `ItemPicked`, `ItemDropped` or `ShotFired`
  in that project finds no inventory event pipeline.
- `INextGenPluginRegistration` (S4-01) exposes only
  `RegisterBeforeDamage` and `RegisterAfterDamage`
  (`SLForge.NextGen.Runtime/Hosting/NextGenPluginRegistration.cs`). There is no
  supported plugin-facing way to register an inventory/items/weapons handler.
- The generated contracts file contains the existing 22 route names in its
  `EventKind` enum and descriptors, but **no inventory payload classes** are
  generated. For example, `ItemUseCompletedArgs` appears only as the descriptor
  string in `GeneratedEventContracts.g.cs`; only `BeforeDamageArgs` and
  `AfterDamageArgs` exist as payload classes. Implementing these events is
  therefore a contract-materialization change, not just a new dispatch method.
- The native ingress ABI is a read-only `Events` callback table. Its callbacks
  return an integer status to the native caller; there is no generic pre-event
  proposal with returned chosen values and cancellation disposition. The 51
  pre events cannot be added by reusing the existing post-callback shape.

## 3. Findings and how they constrain implementation

| ID | Finding | Evidence | Consequence |
|---|---|---|---|
| F-01 | All 101 P3-MVP inventory events are unimplemented in NextGen. | `events.v3.json` has 0 implemented inventory events; no inventory dispatcher in `SLForge.NextGen.Runtime`. | No existing NextGen runtime path can be reused; the document maps a new one. |
| F-02 | 79 of 101 have no existing SlForge route/`EventKind`; none of the 51 pre events has a route. | Target-catalog `current_slforge_routes`; `events.v3.json` route/`eventKind` fields. | Native ingress must be added for 51 pre, 25 post and 3 state events. Existing route callbacks cannot be the whole path. |
| F-03 | The only supported registration API is damage-specific. | `INextGenPluginRegistration` (S4-01) contains only the two damage methods. | A new inventory registration surface is required before plugins can subscribe. |
| F-04 | Contract payload generation is missing for inventory events. | No `ItemUseCompletedArgs` class; only damage payload classes exist. | Codegen/payload work is a prerequisite and needs a frozen identity/payload decision. |
| F-05 | Pre events need a native pre-mutation result channel and atomic commit. | Current callbacks are post-only and read-only; target catalog marks 24 `pre_proposal`, 26 `veto_only` cancellable, and 1 non-cancellable. | Veto/proposal support cannot be faked in the managed layer; the native hook must honor cancellation and chosen values before mutating the game. |
| F-06 | 8 payload fields have conflicting source types. | Catalog `type_conflicts`: `AMMO_DROP` (`Amount`), `ATTACHMENT_CHANGE.PRE`, `RELOAD_WEAPON` pre/post and `UNLOAD_WEAPON` pre/post (`Item`), and `CHANGE_ITEM.STATE` (`OldItem`). | Do not auto-generate DTOs for these events until the source-of-truth shape is chosen. |
| F-07 | Custom item events expose custom metadata asymmetrically. | Only `ItemUseCompleted` has `CustomGeneration`, `CustomState`, `CustomTypeGeneration`, `CustomTypeId`; the other item lifecycle events do not. | Custom-item identity can be recovered reliably only at completion, or needs an approved payload addition. See §8. |
| F-08 | Cross-domain item/weapon hooks are owned elsewhere but share the same native events. | Facility item spawn/destroy/pickup and player shoot/MicroHID/hitmarker events are adjacent P3-MVP contracts. | Scope and native-hook ownership must be agreed with A2/A4 before shared ingress is built. |
| F-09 | Stage 4 registration is not runtime-confirmed here. | Task instruction; no runtime evidence in this task. | Implementation remains blocked behind S4-01; this map is static only. |

## 4. P3-MVP inventory event groups

The groups below are an editorial partition used only for planning; the
authoritative identity remains the target ID. Every event appears in exactly one
group. "Existing" means an SlForge route + host callback for legacy delivery
exists, not that NextGen dispatch exists.

| Group | Total | pre/post/state | Existing routes | Native ingress still needed | NextGen runtime path |
|---|---:|---|---:|---|---|
| Item use lifecycle | 10 | 5/5/0 | 4 | 5 pre + 1 post | pre pipeline for using/completing/cancelling/consuming/applying effects; post read-only after the existing ItemUse routes and after the one new post callback |
| Ownership, drop, transfer, inspect, spawn | 13 | 5/7/1 | 4 | 5 pre + 3 post + 1 state | duplicate/cursor/pickup/drop gates at their native sites; post observations after pickup/drop/select/remove/change |
| Ammo and armor | 9 | 6/3/0 | 0 | 6 pre + 3 post | all new callbacks; pre proposal for ammo changes/drops/pickups, veto-only for searches/pickups |
| Pickup search, SCP-330 search, toys and coin | 10 | 5/5/0 | 0 | 10 | all new callbacks; search result and pickup gates are native pre sites |
| Radio and intercom | 11 | 7/3/1 | 1 | 7 pre + 2 post + 1 state | battery/drain/preset/range/intercom gates; `RadioToggled` route only for its existing post |
| Keycard | 3 | 2/1/0 | 0 | 3 | inspect/interact pre callbacks and one new post |
| Weapon flashlight | 1 | 1/0/0 | 0 | 1 | pre toggle gate; coordinate with A2's effect flashlight event |
| Firearm, attachments, reload, aim and melee | 27 | 13/11/3 | 7 | 13 pre + 9 post + 2 state | all new pre gates plus existing ads/attachment/reload post callbacks; shot/dry-fire post reuse |
| Throwables and projectiles | 6 | 2/4/0 | 2 | 2 pre + 2 post | throw/explosion pre gates and two new post events; `ThrowableThrown`/`GrenadeExploded` reuse |
| Jailbird and MicroHID | 11 | 5/6/0 | 4 | 5 pre + 2 post | charge/wear/message gates and new post callbacks; four existing post routes reuse |

The existing-route groups deliberately include all 22 currently routed events,
so that Wave 1 below can prove the NextGen path without inventing new native
callbacks.

## 5. Concrete runtime path

### 5.1 Path A — existing 22 post/state routes

```text
native game site
  -> existing Rust projection/EventKind
  -> existing Events callback (optional route flag or base callback)
  -> existing managed ingress (Inventory/Firearm/StockItem/Radio)
  -> existing legacy SDK channel (unchanged)
  -> NEW NextGen read-only dispatcher
  -> handlers registered through a NEW inventory registration surface
```

Requirements:

- Add the read-only dispatch after the existing legacy publish so that the legacy
  channel remains behaviorally unchanged. A handler exception must not prevent
  later handlers or corrupt the already-committed legacy delivery.
- Gate the new dispatch on an opt-in NextGen inventory capability and on the
  route being enabled. Route-off and NextGen-off states must remain exactly as
  they are today.
- Use immutable, snapshot payloads. Project the existing ingress values rather
  than re-reading mutable game objects after the callback.
- Reuse the ordering, handler isolation and lifecycle ownership established by
  S4-01, but the registration surface is new; do not overload damage methods.

### 5.2 Path B — 79 events with no existing route

```text
native pre/post/state site
  -> NEW wire projection + callback (append-only ABI entry)
  -> NEW host offer + route gate
  -> NEW managed ingress projection
  -> NEW NextGen read-only or pre-proposal dispatch
  -> native cancellation/commit consumption where applicable
```

For all events this requires an owning native hook, an immutable managed payload,
the matching route gate, and an opt-in NextGen gate. For the 51 pre events the
callback must have an explicit result contract:

- **veto-only pre events (26 cancellable + 1 non-cancellable):** return whether
  the action is allowed to continue; no changed payload is accepted.
- **pre-proposal events (24):** return cancellation state and the accepted
  replacement values after all handlers have run, with per-handler rollback and
  a final commit/validate step. The native site must apply the final proposal or
  veto before mutating state.
- No new pre callback should be modeled as a fire-and-forget notification; that
  would make cancellation impossible and would violate the contract's
  cancellation/mutability fields.

The `AIM_WEAPON.PRE` event is the one pre entry that is both non-cancellable and
`veto_only`. It should be treated as a non-cancellable pre observation unless
the native site confirms a reason to reject it; do not silently make it
cancellable.

### 5.3 Ordering and identity rules

- Existing route events: legacy publish first, NextGen post dispatch second;
  logger/diagnostic failure must not block the original native result.
- New read-only events: dispatch after commit, after the native state is
  observable; exactly once per native event.
- `ItemPickedUp`/`ItemDropped` transfer identity uses the serial and player
  incarnation/pickup net id from the catalog. A post event must never derive a
  handle from a serial alone if the catalog supplies a generation/incarnation.
- Custom items use the existing SDK serial + generation identity. A wrapped
  serial must not be treated as the same custom instance. See §8.

## 6. Dependency-ordered implementation plan

### P0 — Stage 4 gate (blocking)

Wait for the Lead's explicit S4-01 runtime acceptance. Before that, only design,
review and inventory-specific static tests may be added. No inventory payload
class, registration method, callback, route or event dispatch should be merged.

Exit: recorded S4-01 runtime evidence and the Lead's go-ahead.

### P1 — Freeze contracts and payloads

1. Freeze the 101 target IDs, phases, cancellation/mutability and payload source
   shape in a generated machine-readable fixture.
2. Resolve the 8 `type_conflicts` in §3/F-06 and the object-vs-identity payload
   choices for `Item`, `Player`, `Pickup`, `Usable`, `UsableItem`, etc.
3. Generate immutable C#/Rust payload DTOs for the selected events. Preserve all
   existing `EventKind` values 1..78 and existing routes; do not renumber.
4. Decide the append-only identity allocation for the 79 events without an
   existing route. Do not recycle legacy EventKind values.
5. Add snapshot/identity tests that fail if counts or target IDs drift.

Exit: generated payloads validate against the catalog and the generated EventKind
surface is append-only.

### P2 — Registration and dispatch engine

1. Add a production plugin-facing inventory registration surface as an additive
   extension to S4-01. Prefer a grouped interface over 101 methods; the exact
   shape is an open Lead decision (see §9).
2. Implement the read-only post dispatcher and the pre proposal pipeline using
   S4-01's ordering, rollback, exception isolation and lifecycle ownership.
3. Expose the route/NextGen gates and ensure route-off behavior is unchanged.
4. Add unit tests for registration, unload/reload cleanup, ordering, exceptions,
   duplicate subscription rejection and stale callback isolation.

Exit: a plugin can register, dispose and reload handlers with no reflection and
no legacy subscription duplication.

### P3 — Native ingress

1. Add new callbacks for the 79 no-route events, grouped by native hook site.
2. Add pre callbacks and the native pre-commit consumption path for the 51 pre
   events; do not implement pre as post.
3. For the 22 existing routes, add managed adapters at the existing notification
   boundary; they must not alter the legacy delivery order.
4. Extend host route options/env gates only additively. New callbacks must be
   absent when their route is off.
5. Pair each new callback with the owning A2/A4 site for shared hooks (item
   spawn/destroy, pickup add, player shooting, weapon flashlight, MicroHID).

Exit: native callback/ingress contract tests pass; off-route advertisement is
byte-for-byte compatible with the existing table.

### P4 — Delivery waves

The wave order is driven by native risk, not by event count. Each wave must first
pass C# unit tests and then the runtime gate available for that wave.

| Wave | Surface | Events | Why first |
|---|---|---:|---|
| W1 | Read-only post/state with an existing route | 22 | Proves registration, payloads and adapters end-to-end with no new native callback or cancellation semantics. |
| W2 | Read-only post/state with a new callback | 28 | Adds native ingress for 25 post + 3 state events; still no veto/proposal. |
| W3 | Veto-only pre; includes non-cancellable AIM observation | 27 | Adds the cancellation return path and proves that rejection precedes native mutation. |
| W4 | Pre-proposal | 24 | Adds the hardest native contract: mutable values, rollback, validate/commit and atomic consumption. |
| W5 | Custom-item and cross-domain hardening | shared | Runs alongside W1–W4 after identity decisions; must include the existing custom-item fixture round trip and cross-owner callback ownership checks. |

Total: 22 + 28 + 27 + 24 = 101. Wave 5 is not additional event count; it is the
integration/acceptance pass for item identity and shared hooks.

Exit for each wave: static rules, unit tests, native contract tests and any
authorized runtime tests are recorded with honest labels. Until execution, each
test is `NOT RUN`, not "passed".

### P5 — Acceptance

- Confirm every one of the 101 IDs is either implemented with a catalog-to-wire
  trace or explicitly deferred; no silent omissions.
- Re-run the Stage 4 production registration gate; a new inventory-specific
  registration surface must not regress damage.
- Record Linux/Windows runtime evidence separately from static evidence if and
  only if a heavy-compute slot is granted.
- Update `ACCEPTANCE.md` only after evidence exists; this map alone is not an
  acceptance record.

## 7. Required runtime evidence (later, not now)

1. **Registration:** a real plugin registers an inventory handler through the
   supported service, receives events, and is cleaned up on unload.
2. **Post path:** the 22 existing route events reach NextGen handlers exactly
   once with legacy behavior unchanged, including route-off runs.
3. **New post path:** at least one event from each new callback family is shown
   arriving from a real native hook; a synthetic host call alone is not enough
   for native acceptance.
4. **Veto:** a pre handler vetoes an action and the game state shows that the
   action did not commit.
5. **Proposal:** a pre handler changes a mutable field and the game uses the
   changed value; another handler's change can be rolled back; final commit is
   deterministic.
6. **Custom items:** the existing custom-item fixture's register/spawn/drop/
   pickup/use/remove chain is observed through the NextGen path with the correct
   custom generation/type identity.
7. **Cross-domain:** item spawn/destroy and shared pickup hooks have exactly one
   owner and no duplicate dispatch.

## 8. Backup design — item use, pickup and custom items

### 8.1 Item-use group

Events: pre `ITEM_USE`, `COMPLETE_ITEM_USE`, `CANCEL_ITEM_USE`, `CONSUM_ITEM`,
`APPLY_EFFECT_ITEM_USAGE`; post `ITEM_USE` (legacy, no route), `ITEM_START_USE`,
`ACTIVATE_ITEM_USE`, `COMPLETE_ITEM_USE`, `CANCEL_ITEM_USE`.

The existing route path is started → activated → completed/cancelled. The
catalog's pre events add gates for starting use, completing use, cancelling use,
consuming an item and applying item-usage effects. All five are pre; the
completion and application pre events are proposal-capable. The plan must map
each pre gate to the native decision it protects, rather than adding a generic
"before item use" callback with no native consumer.

`ItemUseCompleted` is the only item-use event carrying `CustomGeneration`,
`CustomState`, `CustomTypeGeneration` and `CustomTypeId`. A NextGen handler can
identify a custom instance at completion from the serial plus those fields. At
earlier lifecycle points, the serial may be enough for vanilla items but is not
sufficient to prove a custom type across a wrap. That gap is listed in §9.

### 8.2 Pickup/drop/transfer group

The existing routes are `ItemPickedUp`, `ItemDropped`, `ItemSelected` and
`ItemRemoved`. The catalog adds pre gates for pickup, drop, changing the held
item, item spawn and inspection, plus new post observations for add, spawn and
inspect and a new state observation for the held-item change. Item spawn/destroy
is shared with A4's facility contracts; an item created by the facility path must
not be dispatched twice.

Use the catalog's `ItemPickupSource`, `ItemDropReason`, serial, pickup net id,
incarnation and type fields when projecting into NextGen. Do not add a new
"current item" lookup that could resolve a wrapped serial or a later
incarnation. The custom item's generation is the identity guard.

### 8.3 Existing SDK custom-items integration points

The existing SDK path is the ownership boundary for custom item types and
instances:

- `Plugin.CustomItems` (`IPluginCustomItems.Register`) registers a type scoped
  to the plugin instance/generation. Unload/reload removes its registrations and
  live instances.
- `SLForge.SDK.Features.Items.CustomItems` creates/spawns and handles instances
  using native custom-item callbacks; instances are identified by serial plus
  generation and carry a plugin-owned state string.
- The Game APIs are declared in `SLForge.SDK/GameTables.g.cs`
  (`CustomItemRegister`, `CustomItemSpawnPlayer`, `CustomItemSpawnWorld`,
  `CustomItemSetState`, `CustomItemGetState`, `CustomItemDestroy`,
  `CustomItemTypeOf`, `CustomItemUnregisterType`).
- The custom-item fixture subscribes to the legacy `ItemUseCompleted` event and
  uses the captured tonic identity, not a late serial lookup. That is the
  identity rule NextGen must preserve.

NextGen does **not** currently expose custom-item registration or mutation
methods. Adding one would be a new API surface, not a migration of existing
events. Until the Lead decides otherwise, the plan should keep custom-item
type/instance ownership in the SDK and let NextGen handlers observe the
appropriate inventory events; NextGen handlers must not independently
register/destroy the same native type.

## 9. Open decisions for the Lead

| Decision | Why it blocks | Proposed default |
|---|---|---|
| D-01 Confirm S4-01 runtime and release the Stage 5 implementation gate | The explicit task instruction; no inventory implementation is valid before this. | Wait. |
| D-02 Inventory registration API shape | S4-01 only covers damage; 101 event-specific methods would be unwieldy. | Additive grouped registration service, e.g. by group/channel, reusing S4-01 handler ownership; exact API needs A1/runtime agreement. |
| D-03 Append-only event identity for the 79 route-less events | They have target IDs but no existing `EventKind` route identity. | New NextGen allocation range; do not reuse legacy IDs. |
| D-04 Native ABI for 51 pre events | A read-only callback cannot cancel or commit values. | Separate pre callback/result contract with veto-only and proposal forms. |
| D-05 Type conflicts and object payloads | 8 conflicting fields and embedded `Item`/`Player` objects. | Stable IDs/DTOs chosen by contract owner; freeze before DTO generation. |
| D-06 Scope split with A2/A4 | Duplicate hooks or missing native sites would invalidate event coverage. | A3 owns the 101 inventory target IDs; A2/A4 own their adjacent target IDs and share the declared hook sites. |
| D-07 NextGen custom-items API | Only the SDK currently owns custom-item registration; only completion exposes custom metadata. | Keep SDK ownership for now; decide separately whether NextGen needs registration and custom fields on earlier events. |
| D-08 Legacy/NextGen precedence on the 22 existing routes | Both legacy and NextGen handlers may exist for the same event. | Legacy delivery unchanged; NextGen read-only post dispatch after it; document handler duplication risk as in Stage 4. |

## 10. Test strategy and work split

### 10.1 Static tests (can be added now; no build)

- Assert the 101 catalog selection and the counts in §1.3 from JSON.
- Assert all 101 IDs are unique, all phases/mutabilities match, and the 22 route
  names match the EventKind-backed routes.
- Assert the generated payload/identity fixture contains every selected ID and
  no append-only identity was renumbered.
- Assert the appendix in this document matches the extracted catalog rows (IDs,
  public names, phases, cancellability, routes).

### 10.2 C# unit tests (after P1/P2, not run now)

- Read-only post dispatch: deterministic order, all handlers run, exceptions
  isolated, duplicate handlers rejected if the host policy requires it, disposal
  removes handlers, reload creates a new generation.
- Pre veto: cancellation sticky across handlers; no handler observes a committed
  mutation; final result cancels at the native site.
- Pre proposal: per-handler rollback, chosen replacement values reach the native
  caller, validation failure cancels, stale handler/generation is rejected.
- Route gating: every new callback is null/absent when its route is off; legacy
  route tests remain unchanged.
- Custom identity: a stale serial+generation is rejected; the serial alone does
  not match a different generation or incarnation.

### 10.3 Native and integration tests (after P3 and a slot is released; NOT RUN)

- Host contract tests for callback offer/withdraw, table byte compatibility and
  invalid callback input.
- Real native hook tests for each family, including item-use completion and
  pickup/drop identity, using the existing host E2E lane.
- Pre veto at the real native site: item remains, projectile is not thrown,
  reload does not start, etc., according to the event's declared semantics.
- Pre proposal at the real native site: the changed value is observable.
- Custom item round trip with the existing fixture, plus A4 facility pickup
  spawn/destroy and A2 player shooting/MicroHID overlap checks.
- Linux and Windows evidence only if a heavy slot permits; record raw logs,
  hashes and command lines, and label unexecuted tests `NOT RUN`.

No builds or runtime tests were executed for this document. Any future result
must be recorded as runtime-verified only after it actually runs.

---

## Appendix A — Full P3-MVP inventory event map (101)

This is the complete per-event view of
`target-catalog.json` filtered to `P3-MVP` + `inventory`. "Payload" lists the
catalog argument names; exact types and mutability are in the catalog. The
"Existing route" column is the current SlForge route (not NextGen support). The
"Ingress" column describes the required NextGen path. Every row still needs
NextGen payload/registration/dispatch work.

| Target ID | Public name | Phase / mutability / cancellation | Payload arguments | Existing route | Ingress required for NextGen |
|---|---|---|---|---|---|
| `SLF3.INVENTORY.ABORT_SEARCH_TOY.POST` | `InventorySearchToyAborted` | post / read_only / non-cancellable | AdminToy, Interactable, Player | — | NEW post callback/projection |
| `SLF3.INVENTORY.ACTIVATE_ITEM_USE.POST` | `ItemUseActivated` | post / read_only / non-cancellable | ConnectionId, IncarnationIdentity, ItemType, NetId, PlayerId, PlayerIncarnation, Serial | ItemUseActivated | existing host callback; flag ItemLifecyclePost — NextGen adapter required |
| `SLF3.INVENTORY.ADD_ITEM.POST` | `InventoryItemAdded` | post / read_only / non-cancellable | Item, Pickup, Player | — | NEW post callback/projection |
| `SLF3.INVENTORY.ADS_CHANGE_FIREARM.STATE` | `FirearmAdsChanged` | state / read_only / non-cancellable | Aimed, ItemType, Player, Serial | FirearmAdsChanged | existing host callback; flag base Events (always offered) — NextGen adapter required |
| `SLF3.INVENTORY.AIM_WEAPON.PRE` | `InventoryAimedWeapon` | pre / veto_only / non-cancellable | Aiming, FirearmItem, Item, Player, Weapon | — | NEW pre callback/projection |
| `SLF3.INVENTORY.AMMO_CHANGE.PRE` | `InventoryChangingAmmo` | pre / pre_proposal / cancellable | Firearm, IsAllowed, IsCancelled, Item, NewAmmo, OldAmmo, Player | — | NEW pre callback/projection |
| `SLF3.INVENTORY.AMMO_DROP.POST` | `InventoryDroppedAmmo` | post / read_only / non-cancellable | AmmoPickup, AmmoPickups, AmmoType, Amount, ItemType, Pickup, Player, Type | — | NEW post callback/projection |
| `SLF3.INVENTORY.AMMO_DROP.PRE` | `InventoryDroppingAmmo` | pre / pre_proposal / cancellable | AmmoType, Amount, IsAllowed, IsCancelled, ItemType, Player, Type | — | NEW pre callback/projection |
| `SLF3.INVENTORY.AMMO_PICK_UP.POST` | `InventoryPickedUpAmmo` | post / read_only / non-cancellable | AmmoAmount, AmmoPickup, AmmoType, Pickup, Player | — | NEW post callback/projection |
| `SLF3.INVENTORY.AMMO_PICK_UP.PRE` | `InventoryPickingUpAmmo` | pre / pre_proposal / cancellable | AmmoAmount, AmmoPickup, AmmoType, IsAllowed, IsCancelled, Pickup, Player | — | NEW pre callback/projection |
| `SLF3.INVENTORY.AMMO_SEARCH.PRE` | `InventorySearchingAmmo` | pre / veto_only / cancellable | AmmoPickup, IsAllowed, IsCancelled, Pickup, Player | — | NEW pre callback/projection |
| `SLF3.INVENTORY.APPLY_EFFECT_ITEM_USAGE.PRE` | `InventoryItemUsageEffectsApplying` | pre / pre_proposal / cancellable | ContinueProcess, IsAllowed, IsCancelled, Item, Player, UsableItem | — | NEW pre callback/projection |
| `SLF3.INVENTORY.ARMOR_PICK_UP.POST` | `InventoryPickedUpArmor` | post / read_only / non-cancellable | BodyArmorItem, Item, Player | — | NEW post callback/projection |
| `SLF3.INVENTORY.ARMOR_PICK_UP.PRE` | `InventoryPickingUpArmor` | pre / veto_only / cancellable | BodyArmorPickup, IsAllowed, IsCancelled, Pickup, Player | — | NEW pre callback/projection |
| `SLF3.INVENTORY.ARMOR_SEARCH.PRE` | `InventorySearchingArmor` | pre / veto_only / cancellable | BodyArmorPickup, IsAllowed, IsCancelled, Pickup, Player | — | NEW pre callback/projection |
| `SLF3.INVENTORY.ATTACHMENT_CHANGE.PRE` | `InventoryChangingAttachments` | pre / pre_proposal / cancellable | CurrentAttachmentIdentifiers, CurrentCode, Firearm, FirearmItem, IsAllowed, IsCancelled, Item, NewAttachmentIdentifiers, NewAttachments, NewCode, OldAttachments, Player | — | NEW pre callback/projection |
| `SLF3.INVENTORY.ATTACHMENT_CHANGE.STATE` | `AttachmentChanged` | state / read_only / non-cancellable | ConnectionId, FirearmItem, IncarnationIdentity, Item, ItemType, NetId, NewAttachments, NewCode, OldAttachments, OldCode, Player, PlayerId, PlayerIncarnation, Serial | AttachmentChanged | existing host callback; flag InventoryStatePost — NextGen adapter required |
| `SLF3.INVENTORY.ATTACHMENT_PREF_SEND.POST` | `InventorySentAttachmentsPrefs` | post / read_only / non-cancellable | FirearmType, NewAttachments, OldAttachments, Player | — | NEW post callback/projection |
| `SLF3.INVENTORY.ATTACHMENT_PREF_SEND.PRE` | `InventorySendingAttachmentsPrefs` | pre / pre_proposal / cancellable | FirearmType, IsAllowed, IsCancelled, NewAttachments, OldAttachments, Player | — | NEW pre callback/projection |
| `SLF3.INVENTORY.ATTACK_JAILBIRD.POST` | `JailbirdAttacked` | post / read_only / non-cancellable | Charged, ConnectionId, Damage, HitPlayer, IncarnationIdentity, NetId, PlayerId, PlayerIncarnation, Serial | JailbirdAttacked | existing host callback; flag StockItemPost — NextGen adapter required |
| `SLF3.INVENTORY.BATTERY_PICKUP_RADIO_USE.PRE` | `InventoryUsingRadioPickupBattery` | pre / pre_proposal / cancellable | Drain, IsAllowed, IsCancelled, Pickup, RadioPickup | — | NEW pre callback/projection |
| `SLF3.INVENTORY.BATTERY_RADIO_USE.PRE` | `InventoryUsingRadioBattery` | pre / pre_proposal / cancellable | Drain, IsAllowed, IsCancelled, Item, Player, Radio | — | NEW pre callback/projection |
| `SLF3.INVENTORY.CACKL.PRE` | `InventoryCackling` | pre / veto_only / cancellable | IsAllowed, IsCancelled, Item, Marshmallow, Player | — | NEW pre callback/projection |
| `SLF3.INVENTORY.CANCEL_ITEM_USE.POST` | `ItemUseCancelled` | post / read_only / non-cancellable | ConnectionId, IncarnationIdentity, Item, ItemType, NetId, Player, PlayerId, PlayerIncarnation, Serial, Usable, UsableItem | ItemUseCancelled | existing host callback; flag ItemLifecyclePost — NextGen adapter required |
| `SLF3.INVENTORY.CANCEL_ITEM_USE.PRE` | `InventoryCancellingUsingItem` | pre / veto_only / cancellable | IsAllowed, IsCancelled, Item, Player, Usable, UsableItem | — | NEW pre callback/projection |
| `SLF3.INVENTORY.CANCEL_RELOAD.POST` | `ReloadCancelled` | post / read_only / non-cancellable | ConnectionId, IncarnationIdentity, ItemType, NetId, PlayerId, PlayerIncarnation, Serial, Unloading | ReloadCancelled | existing host callback; flag ItemLifecyclePost — NextGen adapter required |
| `SLF3.INVENTORY.CHANGE_HID_MICRO_PICKUP_STATE.PRE` | `InventoryChangingMicroHIDPickupState` | pre / pre_proposal / cancellable | IsAllowed, IsCancelled, MicroHID, NewPhase, Pickup | — | NEW pre callback/projection |
| `SLF3.INVENTORY.CHANGE_ITEM.PRE` | `InventoryChangingItem` | pre / pre_proposal / cancellable | IsAllowed, IsCancelled, Item, NewItem, OldItem, Player | — | NEW pre callback/projection |
| `SLF3.INVENTORY.CHANGE_ITEM.STATE` | `InventoryChangedItem` | state / read_only / non-cancellable | Item, NewItem, OldItem, Player | — | NEW state callback/projection |
| `SLF3.INVENTORY.CHANGE_JAILBIRD_STATE_WEAR.POST` | `InventoryJailbirdChangedWearState` | post / read_only / non-cancellable | Item, Jailbird, NewWearState, OldWearState, Player | — | NEW post callback/projection |
| `SLF3.INVENTORY.CHANGE_JAILBIRD_STATE_WEAR.PRE` | `InventoryJailbirdChangingWearState` | pre / pre_proposal / cancellable | IsAllowed, IsCancelled, Item, Jailbird, NewWearState, OldWearState, Player | — | NEW pre callback/projection |
| `SLF3.INVENTORY.CHANGE_PRESET_RADIO.PRE` | `InventoryChangingRadioPreset` | pre / pre_proposal / cancellable | IsAllowed, IsCancelled, Item, NewValue, OldValue, Player, Radio | — | NEW pre callback/projection |
| `SLF3.INVENTORY.CHANGE_RADIO_RANGE.PRE` | `InventoryChangingRadioRange` | pre / pre_proposal / cancellable | IsAllowed, IsCancelled, Item, Player, Radio, RadioItem, Range | — | NEW pre callback/projection |
| `SLF3.INVENTORY.CHANGE_RADIO_RANGE.STATE` | `InventoryChangedRadioRange` | state / read_only / non-cancellable | Item, Player, Radio, RadioItem, Range | — | NEW state callback/projection |
| `SLF3.INVENTORY.CHARGE_COMPLETE_JAILBIRD.PRE` | `InventoryJailbirdChargeComplete` | pre / veto_only / cancellable | IsAllowed, IsCancelled, Item, Jailbird, Player | — | NEW pre callback/projection |
| `SLF3.INVENTORY.CHARG_JAILBIRD.PRE` | `InventoryChargingJailbird` | pre / veto_only / cancellable | IsAllowed, IsCancelled, Item, Jailbird, Player | — | NEW pre callback/projection |
| `SLF3.INVENTORY.COIN_FLIPP.POST` | `InventoryFlippedCoin` | post / read_only / non-cancellable | CoinItem, IsTails, Item, Player | — | NEW post callback/projection |
| `SLF3.INVENTORY.COIN_FLIPP.PRE` | `InventoryFlippingCoin` | pre / pre_proposal / cancellable | CoinItem, IsAllowed, IsCancelled, IsTails, Item, Player | — | NEW pre callback/projection |
| `SLF3.INVENTORY.COMPLETE_ITEM_USE.POST` | `ItemUseCompleted` | post / read_only / non-cancellable | ConnectionId, CustomGeneration, CustomState, CustomTypeGeneration, CustomTypeId, IncarnationIdentity, ItemType, NetId, PlayerId, PlayerIncarnation, Serial | ItemUseCompleted | existing host callback; flag ItemUseCompleted — NextGen adapter required |
| `SLF3.INVENTORY.COMPLETE_ITEM_USE.PRE` | `InventoryUsingItemCompleted` | pre / veto_only / cancellable | IsAllowed, IsCancelled, Item, Player, Usable | — | NEW pre callback/projection |
| `SLF3.INVENTORY.COMPLETE_RELOAD.POST` | `ReloadCompleted` | post / read_only / non-cancellable | ConnectionId, IncarnationIdentity, ItemType, NetId, PlayerId, PlayerIncarnation, Serial, Unloading | ReloadCompleted | existing host callback; flag ItemLifecyclePost — NextGen adapter required |
| `SLF3.INVENTORY.CONSUM_ITEM.PRE` | `InventoryConsumingItem` | pre / veto_only / cancellable | Consumable, IsAllowed, IsCancelled, Item, Player | — | NEW pre callback/projection |
| `SLF3.INVENTORY.DISRUPTOR_FIRE.PRE` | `InventoryDisruptorFiring` | pre / pre_proposal / cancellable | Attacker, IsAllowed, IsCancelled, Pickup, State | — | NEW pre callback/projection |
| `SLF3.INVENTORY.DISRUPTOR_FIRE_MODE_TOGGLE.STATE` | `InventoryToggledDisruptorFiringMode` | state / read_only / non-cancellable | FirearmItem, Item, Player, SingleShotMode | — | NEW state callback/projection |
| `SLF3.INVENTORY.DOWN_HID_MICRO_WIND.POST` | `MicroHidWindDown` | post / read_only / non-cancellable | ConnectionId, IncarnationIdentity, NetId, PlayerId, PlayerIncarnation, Readiness, Serial | MicroHidWindDown | existing host callback; flag StockItemPost — NextGen adapter required |
| `SLF3.INVENTORY.DROP_ITEM.POST` | `ItemDropped` | post / read_only / non-cancellable | ConnectionId, IncarnationIdentity, ItemType, NetId, Pickup, PickupNetId, Player, PlayerId, PlayerIncarnation, Reason, Serial, Throw, WasThrown | ItemDropped | existing host callback; flag base Events (always offered) — NextGen adapter required |
| `SLF3.INVENTORY.DROP_ITEM.PRE` | `InventoryDroppingItem` | pre / pre_proposal / cancellable | IsAllowed, IsCancelled, IsThrown, Item, Player, Throw | — | NEW pre callback/projection |
| `SLF3.INVENTORY.DRYFIR_WEAPON.PRE` | `InventoryDryfiringWeapon` | pre / veto_only / cancellable | Firearm, IsAllowed, IsCancelled, Item, Player | — | NEW pre callback/projection |
| `SLF3.INVENTORY.DRY_FIRE.POST` | `DryFired` | post / read_only / non-cancellable | ConnectionId, IncarnationIdentity, ItemType, NetId, PlayerId, PlayerIncarnation, Serial | DryFired | existing host callback; flag FirearmFirePost — NextGen adapter required |
| `SLF3.INVENTORY.DRY_FIRE_WEAPON.POST` | `InventoryDryFiredWeapon` | post / read_only / non-cancellable | FirearmItem, Item, Player, Weapon | — | NEW post callback/projection |
| `SLF3.INVENTORY.DRY_FIRE_WEAPON.PRE` | `InventoryDryFiringWeapon` | pre / veto_only / cancellable | FirearmItem, IsAllowed, IsCancelled, Item, Player, Weapon | — | NEW pre callback/projection |
| `SLF3.INVENTORY.EXPLOD_GRENADE.POST` | `GrenadeExploded` | post / read_only / non-cancellable | AttackerConnectionId, AttackerIdentity, Position | GrenadeExploded | existing host callback; flag ThrownGrenadePost — NextGen adapter required |
| `SLF3.INVENTORY.EXPLOD_HID_MICRO.POST` | `MicroHidExploded` | post / read_only / non-cancellable | ConnectionId, IncarnationIdentity, NetId, PlayerId, PlayerIncarnation, Serial | MicroHidExploded | existing host callback; flag StockItemPost — NextGen adapter required |
| `SLF3.INVENTORY.EXPLOD_JAILBIRD.POST` | `JailbirdExploded` | post / read_only / non-cancellable | ConnectionId, IncarnationIdentity, NetId, PlayerId, PlayerIncarnation, Serial | JailbirdExploded | existing host callback; flag StockItemPost — NextGen adapter required |
| `SLF3.INVENTORY.FIRE_SHOOT.POST` | `ShotFired` | post / read_only / non-cancellable | AmmoType, Bullets, ConnectionId, IncarnationIdentity, ItemType, NetId, PlayerId, PlayerIncarnation, Serial | ShotFired | existing host callback; flag FirearmFirePost — NextGen adapter required |
| `SLF3.INVENTORY.FLASHLIGHT_TOGGLE_WEAPON.PRE` | `InventoryTogglingWeaponFlashlight` | pre / pre_proposal / cancellable | Firearm, IsAllowed, IsCancelled, Item, NewState, Player | — | NEW pre callback/projection |
| `SLF3.INVENTORY.INSPECT_ITEM.POST` | `InventoryInspectedItem` | post / read_only / non-cancellable | Item, Player | — | NEW post callback/projection |
| `SLF3.INVENTORY.INSPECT_ITEM.PRE` | `InventoryInspectingItem` | pre / veto_only / cancellable | IsAllowed, IsCancelled, Item, Player | — | NEW pre callback/projection |
| `SLF3.INVENTORY.INSPECT_KEYCARD.POST` | `InventoryInspectedKeycard` | post / read_only / non-cancellable | Item, KeycardItem, Player | — | NEW post callback/projection |
| `SLF3.INVENTORY.INSPECT_KEYCARD.PRE` | `InventoryInspectingKeycard` | pre / veto_only / cancellable | IsAllowed, IsCancelled, Item, KeycardItem, Player | — | NEW pre callback/projection |
| `SLF3.INVENTORY.INTERACT_KEYCARD.PRE` | `InventoryKeycardInteracting` | pre / veto_only / cancellable | Door, IsAllowed, IsCancelled, KeycardPickup, Pickup, Player | — | NEW pre callback/projection |
| `SLF3.INVENTORY.INTERCOM_USE.POST` | `InventoryUsedIntercom` | post / read_only / non-cancellable | Player, State | — | NEW post callback/projection |
| `SLF3.INVENTORY.INTERCOM_USE.PRE` | `InventoryUsingIntercom` | pre / pre_proposal / cancellable | IsAllowed, IsCancelled, Player, State | — | NEW pre callback/projection |
| `SLF3.INVENTORY.ITEM_PICK_UP.POST` | `ItemPickedUp` | post / read_only / non-cancellable | ConnectionId, FromLocker, IncarnationIdentity, Item, ItemType, NetId, PickupNetId, Player, PlayerId, PlayerIncarnation, Serial, Source | ItemPickedUp | existing host callback; flag base Events (always offered) — NextGen adapter required |
| `SLF3.INVENTORY.ITEM_PICK_UP.PRE` | `InventoryPickingUpItem` | pre / veto_only / cancellable | IsAllowed, IsCancelled, Pickup, Player | — | NEW pre callback/projection |
| `SLF3.INVENTORY.ITEM_REMOVE.POST` | `ItemRemoved` | post / read_only / non-cancellable | Cause, ConnectionId, IncarnationIdentity, Item, ItemType, NetId, Pickup, Player, PlayerId, PlayerIncarnation, Serial | ItemRemoved | existing host callback; flag InventoryStatePost — NextGen adapter required |
| `SLF3.INVENTORY.ITEM_SELECT.POST` | `ItemSelected` | post / read_only / non-cancellable | ConnectionId, IncarnationIdentity, ItemType, NetId, PlayerId, PlayerIncarnation, PreviousSerial, PreviousType, Serial | ItemSelected | existing host callback; flag InventoryStatePost — NextGen adapter required |
| `SLF3.INVENTORY.ITEM_SPAWN.POST` | `InventoryItemSpawned` | post / read_only / non-cancellable | Pickup | — | NEW post callback/projection |
| `SLF3.INVENTORY.ITEM_SPAWN.PRE` | `InventoryItemSpawning` | pre / pre_proposal / cancellable | IsAllowed, IsCancelled, ItemType | — | NEW pre callback/projection |
| `SLF3.INVENTORY.ITEM_START_USE.POST` | `ItemUseStarted` | post / read_only / non-cancellable | ConnectionId, IncarnationIdentity, ItemType, NetId, PlayerId, PlayerIncarnation, Serial | ItemUseStarted | existing host callback; flag ItemLifecyclePost — NextGen adapter required |
| `SLF3.INVENTORY.ITEM_THREW.POST` | `InventoryThrewItem` | post / read_only / non-cancellable | Pickup, Player, Rigidbody | — | NEW post callback/projection |
| `SLF3.INVENTORY.ITEM_THROW.PRE` | `InventoryThrowingItem` | pre / veto_only / cancellable | IsAllowed, IsCancelled, Pickup, Player, Rigidbody | — | NEW pre callback/projection |
| `SLF3.INVENTORY.ITEM_USE.POST` | `InventoryUsedItem` | post / read_only / non-cancellable | CausedByHolstering, Item, Player, Usable, UsableItem | — | NEW post callback/projection |
| `SLF3.INVENTORY.ITEM_USE.PRE` | `InventoryUsingItem` | pre / veto_only / cancellable | IsAllowed, IsCancelled, Item, Player, Usable, UsableItem | — | NEW pre callback/projection |
| `SLF3.INVENTORY.JAILBIRD_MESSAGE_PROCESS.POST` | `InventoryProcessedJailbirdMessage` | post / read_only / non-cancellable | Item, JailbirdItem, Message, Player | — | NEW post callback/projection |
| `SLF3.INVENTORY.JAILBIRD_MESSAGE_PROCESS.PRE` | `InventoryProcessingJailbirdMessage` | pre / pre_proposal / cancellable | AllowAttack, AllowInspect, IsAllowed, IsCancelled, Item, JailbirdItem, Message, Player | — | NEW pre callback/projection |
| `SLF3.INVENTORY.PICKUP_SEARCH.POST` | `InventorySearchedPickup` | post / read_only / non-cancellable | Pickup, Player | — | NEW post callback/projection |
| `SLF3.INVENTORY.PICKUP_SEARCH.PRE` | `InventorySearchingPickup` | pre / pre_proposal / cancellable | IsAllowed, IsCancelled, Pickup, Player, SearchCompletor, SearchSession, SearchTime | — | NEW pre callback/projection |
| `SLF3.INVENTORY.PICK_SCP330_UP.POST` | `InventoryPickedUpScp330` | post / read_only / non-cancellable | CandyItem, CandyPickup, Item, Pickup, Player | — | NEW post callback/projection |
| `SLF3.INVENTORY.PICK_SCP330_UP.PRE` | `InventoryPickingUpScp330` | pre / veto_only / cancellable | CandyPickup, IsAllowed, IsCancelled, Pickup, Player | — | NEW pre callback/projection |
| `SLF3.INVENTORY.PREFERENCE_RECEIVE.PRE` | `InventoryReceivingPreference` | pre / pre_proposal / cancellable | CurrentAttachmentIdentifiers, CurrentCode, IsAllowed, IsCancelled, Item, NewAttachmentIdentifiers, NewCode, Player | — | NEW pre callback/projection |
| `SLF3.INVENTORY.PROJECTILE_THREW.POST` | `InventoryThrewProjectile` | post / read_only / non-cancellable | FullForce, Item, Pickup, Player, Projectile, ProjectileSettings, ThrowableItem | — | NEW post callback/projection |
| `SLF3.INVENTORY.PROJECTILE_THROW.PRE` | `InventoryThrowingProjectile` | pre / pre_proposal / cancellable | FullForce, IsAllowed, IsCancelled, Item, Player, ProjectileSettings, ThrowableItem | — | NEW pre callback/projection |
| `SLF3.INVENTORY.PUNCH.PRE` | `InventoryPunching` | pre / veto_only / cancellable | IsAllowed, IsCancelled, Item, Marshmallow, Player | — | NEW pre callback/projection |
| `SLF3.INVENTORY.RADIO_TOGGLE.POST` | `RadioToggled` | post / read_only / non-cancellable | ConnectionId, Enabled, IncarnationIdentity, ItemType, NetId, PlayerId, PlayerIncarnation, Range, Serial | RadioToggled | existing host callback; flag CassieRadioPost — NextGen adapter required |
| `SLF3.INVENTORY.RADIO_TOGGLE.PRE` | `InventoryTogglingRadio` | pre / veto_only / cancellable | IsAllowed, IsCancelled, Item, NewState, Player, Radio | — | NEW pre callback/projection |
| `SLF3.INVENTORY.RADIO_USE.POST` | `InventoryUsedRadio` | post / read_only / non-cancellable | Drain, Item, Player, Radio, RadioItem | — | NEW post callback/projection |
| `SLF3.INVENTORY.RADIO_USE.PRE` | `InventoryUsingRadio` | pre / pre_proposal / cancellable | Drain, IsAllowed, IsCancelled, Item, Player, Radio, RadioItem | — | NEW pre callback/projection |
| `SLF3.INVENTORY.RELOAD_START.POST` | `ReloadStarted` | post / read_only / non-cancellable | ConnectionId, IncarnationIdentity, ItemType, NetId, PlayerId, PlayerIncarnation, Serial, Unloading | ReloadStarted | existing host callback; flag ItemLifecyclePost — NextGen adapter required |
| `SLF3.INVENTORY.RELOAD_WEAPON.POST` | `InventoryReloadedWeapon` | post / read_only / non-cancellable | Firearm, FirearmItem, Item, Player, Weapon | — | NEW post callback/projection |
| `SLF3.INVENTORY.RELOAD_WEAPON.PRE` | `InventoryReloadingWeapon` | pre / veto_only / cancellable | Firearm, FirearmItem, IsAllowed, IsCancelled, Item, Player, Weapon | — | NEW pre callback/projection |
| `SLF3.INVENTORY.REVOLVER_SPINN.POST` | `InventorySpinnedRevolver` | post / read_only / non-cancellable | Item, Player, Revolver | — | NEW post callback/projection |
| `SLF3.INVENTORY.REVOLVER_SPINN.PRE` | `InventorySpinningRevolver` | pre / veto_only / cancellable | IsAllowed, IsCancelled, Item, Player, Revolver | — | NEW pre callback/projection |
| `SLF3.INVENTORY.SEARCH_TOY.POST` | `InventorySearchedToy` | post / read_only / non-cancellable | AdminToy, Interactable, Player | — | NEW post callback/projection |
| `SLF3.INVENTORY.SEARCH_TOY.PRE` | `InventorySearchingToy` | pre / veto_only / cancellable | AdminToy, Interactable, IsAllowed, IsCancelled, Player | — | NEW pre callback/projection |
| `SLF3.INVENTORY.SHOOT_WEAPON.POST` | `InventoryShotWeapon` | post / read_only / non-cancellable | FirearmItem, Item, Player, Weapon | — | NEW post callback/projection |
| `SLF3.INVENTORY.SHOOT_WEAPON.PRE` | `InventoryShootingWeapon` | pre / veto_only / cancellable | FirearmItem, IsAllowed, IsCancelled, Item, Player, Weapon | — | NEW pre callback/projection |
| `SLF3.INVENTORY.SWING.PRE` | `InventorySwinging` | pre / veto_only / cancellable | IsAllowed, IsCancelled, Item, Jailbird, Player | — | NEW pre callback/projection |
| `SLF3.INVENTORY.THROW_THROWABLE.POST` | `ThrowableThrown` | post / read_only / non-cancellable | ConnectionId, Cooked, Full, IncarnationIdentity, ItemType, NetId, PlayerId, PlayerIncarnation, ProjectileNetId, Serial | ThrowableThrown | existing host callback; flag ThrownGrenadePost — NextGen adapter required |
| `SLF3.INVENTORY.UNLOAD_WEAPON.POST` | `InventoryUnloadedWeapon` | post / read_only / non-cancellable | Firearm, FirearmItem, Item, Player, Weapon | — | NEW post callback/projection |
| `SLF3.INVENTORY.UNLOAD_WEAPON.PRE` | `InventoryUnloadingWeapon` | pre / veto_only / cancellable | Firearm, FirearmItem, IsAllowed, IsCancelled, Item, Player, Weapon | — | NEW pre callback/projection |
