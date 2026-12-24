# Stage 5 WP-0 - MVP event batch proposal (280 events)

**Task 64, A2 (contracts-codegen).** Static contract-planning deliverable for the 280 P3-MVP events whose `eventKind` is `null`. No runtime implementation is included.

> **Status: ACCEPTED as static contract-planning decisions.** Lead acceptance record: `docs/nextgen/adr/ADR-WP0-DECISIONS.md` (commit `75cc2859`), accepting ADR-WP0-01..09. The machine-readable proposal of record is `docs/nextgen/stage5/wp0-event-batch.json` (committed at `198491b1`). The EventKind reservation 79..358 is **approved but not applied** to `events.v3.json`; no route, handler, generated contract or runtime label is changed.

> **Evidence:** static checks only - **STATIC VERIFIED** for the counts and invariants listed here. Build, tests and runtime are **NOT RUN**. Nothing in this batch is claimed as IMPLEMENTED, ACCEPTED at runtime, or RUNTIME VERIFIED.

## 0. Count reconciliation with the acceptance record

The accepted ADR record was written when the proposal reported **275 unresolved fields in 151 events**. The committed JSON and this narrative record **237 unresolved fields in 142 events**. The difference is a static reconciliation made before commit (geometry types mapped to `System.Numerics`, and mutable immutable-DTO fields treated as replaceable under ADR-WP0-05). No EventKind, identity, ordering, route or public-name decision changed. The authoritative acceptance scope is the ADR record; the current counts below are the final static counts of the committed proposal. The Lead should refresh the count note if an exact reference is needed.

## 1. Scope and inputs

In scope: EventKind allocation for 280 events, their typed payload proposal, public-name stability findings, unresolved work, and ADR decisions. Out of scope: applying the reservation to `events.v3.json`, generating C#/Rust contracts, adding routes or public methods, handlers, dispatchers, and runtime verification.

| Input | SHA-256 (prefix) | Use |
|---|---|---|
| `slforge/nextgen/contracts/events.v3.json` | `31fb8c6d224ec7fa...` |  |
| `slforge/nextgen/contracts/source/target-catalog.json` | `547c1c24cc6655d7...` |  |
| `docs/nextgen/stage5/inventory-payload-proposals.json` | `1bc4d1443cc3d86f...` | A3 inventory payload input |
| `docs/nextgen/stage5/world-round-payload-proposals.json` | `5f1db5750c5d6e58...` | A4 world/round payload input |
| `docs/nextgen/STAGE5-WP1-GENERIC-DISPATCH.md` | `e3ae6ca086a0fcaf...` | WP-1 allocation/name/cancellation consistency check |
| `docs/nextgen/adr/ADR-WP0-DECISIONS.md` | `3219f3a9b5896a19...` | Lead acceptance record for ADR-WP0-01..09 (commit 75cc2859) |

The full SHA-256 values are stored in the JSON `sources` array. Ordering follows the current `events.v3.json` allocation policy, not a pre-existing external list.

## 2. EventKind allocation (ADR-WP0-01, -02, -07, -08)

The 280 events are taken in **`events.v3.json` file order**, filtered to `deliveryPhase == P3-MVP` and `currentEventKind == null`. There is no sorting, no renumbering and no reuse. The reservation starts at **79** and ends at **358**; the next free kind is **359**.

- First reserved kind: **79** - `SLF3.ADMIN.ALL_PLAYER_SPAWN.LIFECYCLE` (`ServerAllPlayersSpawned`).

- Last reserved kind: **358** - `SLF3.WARHEAD.STOP.PRE` (`WarheadStopping`).

- Existing allocation before this batch: **78** kinds (59 MVP + P3.1). They are unchanged.

- The JSON records per-event `eventKindStatus: proposed-not-frozen`. The ADR acceptance approves 79..358 as a planning reservation; it is **not** applied to source and confers no route.

- The 59 already-allocated MVP kinds remain identities. No existing kind, ID, alias, route or public method is changed. P3.1 and P4 events stay `eventKind: null` (ADR-WP0-08).


### Batch composition

**Source group**

| Source group | Events |
|---|---|
| A4 | 136 |
| A3 | 80 |
| A2 | 64 |

**Domain**

| Domain | Events |
|---|---|
| facility | 86 |
| inventory | 80 |
| player | 53 |
| admin | 23 |
| round | 20 |
| effect | 11 |
| warhead | 7 |

**Capability**

| Capability | Events |
|---|---|
| world_props | 74 |
| item_weapon_use | 50 |
| inventory_pickup | 41 |
| server_admin | 23 |
| round_flow | 20 |
| session | 15 |
| generator | 12 |
| effects | 11 |
| admin_moderation | 9 |
| damage_health | 7 |
| roles_spawn | 7 |
| warhead | 7 |
| profile | 4 |

**Phase**

| Phase | Events |
|---|---|
| pre | 154 |
| post | 99 |
| state | 16 |
| lifecycle | 11 |

**Mutability**

| Mutability | Events |
|---|---|
| read_only | 126 |
| pre_proposal | 98 |
| veto_only | 56 |

### Allocation order proof (first 10 and last 5)

| Kind | Target ID | Group | Phase | Mutability |
|---|---|---|---|---|
| 79 | `SLF3.ADMIN.ALL_PLAYER_SPAWN.LIFECYCLE` | A4 | lifecycle | read_only |
| 80 | `SLF3.ADMIN.BAN_ISSUE.POST` | A4 | post | read_only |
| 81 | `SLF3.ADMIN.BAN_REVOKE.POST` | A4 | post | read_only |
| 82 | `SLF3.ADMIN.CHAT_SEND.POST` | A4 | post | read_only |
| 83 | `SLF3.ADMIN.COMMAND_EXECUTE.POST` | A4 | post | read_only |
| 84 | `SLF3.ADMIN.CONFIG_RELOAD.POST` | A4 | post | read_only |
| 85 | `SLF3.ADMIN.GAMEPLAY_RELOAD.POST` | A4 | post | read_only |
| 86 | `SLF3.ADMIN.PERMISSION_RELOAD.POST` | A4 | post | read_only |
| 87 | `SLF3.ADMIN.PLUGIN_RELOAD.POST` | A4 | post | read_only |
| 88 | `SLF3.ADMIN.RA_RELOAD.POST` | A4 | post | read_only |
| 354 | `SLF3.WARHEAD.CHANGE_LEVER_STATUS.PRE` | A4 | pre | veto_only |
| 355 | `SLF3.WARHEAD.DEADMAN_INITIAT_SWITCH.PRE` | A4 | pre | veto_only |
| 356 | `SLF3.WARHEAD.DETONATE.PRE` | A4 | pre | pre_proposal |
| 357 | `SLF3.WARHEAD.START.PRE` | A4 | pre | pre_proposal |
| 358 | `SLF3.WARHEAD.STOP.PRE` | A4 | pre | pre_proposal |

The full ordered mapping is in the JSON `events` array. Collision checks are recorded in `allocation.collisionChecks`; the batch contains no duplicate target ID and no EventKind outside 79..358.

### Legacy-route events without an EventKind

| Reserved kind | Target ID | Preserved legacy route | Group |
|---|---|---|---|
| 120 | `SLF3.FACILITY.AUDIO_LOG_PLAYBACK_START.POST` | `AudioLogPlaybackStarted` | A4 |
| 275 | `SLF3.INVENTORY.ADS_CHANGE_FIREARM.STATE` | `FirearmAdsChanged` | A3 |
| 335 | `SLF3.ROUND.ENTER_PLAYER_WAIT.LIFECYCLE` | `WaitingForPlayersEntered` | A4 |

These 3 events already have routes and are included in the reservation so their target identity can be represented. Their dispatch identity remains the target ID; no new route is created and route ingress is not changed by this proposal.

## 3. Payload schema

Each event has one payload shape keyed by target ID, carrying the `events.v3.json` payload type name. The C# properties are PascalCase catalog names; Rust fields are their snake_case mirrors. Post, state and lifecycle payloads are immutable snapshots. Pre payloads carry the standard cancellation surface described below.


### 3.1 Conventions

- **Identity:** event payloads use the existing event identity `SLForge.SDK.Events.PlayerIncarnationIdentity`, not the handle-based `SLForge.SDK.Features.Players.PlayerIdentity`. `DAMAGE_DOOR.PRE.Player` is `PlayerIncarnationIdentity?` (ADR-WP0-04).

- **No live objects:** live engine `Player`, `Item`, `Pickup`, `Firearm` and similar handles are not exposed. Stable snapshots or identities are used; opaque engine handles map to `SLForge.SDK.EntityHandle`.

- **Nullability:** catalog nullability is preserved; a union containing a nullable member becomes nullable. Same-canonical-type unions (e.g. `Item?`/`Item`) collapse to one nullable type.

- **Collections:** sequence sources become `IReadOnlyList<T>` (Rust `Vec<T>`), dictionaries become `IReadOnlyDictionary<K,V>` (Rust `HashMap<K,V>`). `HashSet` ordering is not contractual.

- **Geometry:** `Vector2`/`Vector3`/`Quaternion` use `System.Numerics` in C# and payload-local `Vec2`/`Vec3`/`Quat` in Rust. `Color` is a proposed shared DTO.

- **DTO layer:** no live SDK object crosses the pre/post boundary. New shared DTOs are limited to `ItemRef`, `AttachmentIdentifier` and `Color`; other engine objects require a snapshot/handle DTO before generation.

- **Raw enum fallback:** an engine enum without an SDK equivalent is represented as an explicitly flagged raw integer. It is an **unresolved marker**, not a typed API.

- **No unsupported conversions:** unresolved engine objects are not flattened to arbitrary primitives. Unshaped A4 DTOs are not imported merely because a name exists.

### 3.2 Example: `SLF3.FACILITY.DAMAGE_DOOR.PRE`

Reserved kind **162**, payload `FacilityDoorDamagingArgs`, payload shape `mutable-pre-proposal`.

| Property | C# type | Mutable | Resolution | Unresolved |
|---|---|---|---|---|
| `Damage` | `float` | yes | mapped | no |
| `DamageType` | `int` | yes | unresolved | yes |
| `Door` | `DoorSnapshot` | no | mapped | no |
| `Footprint` | `unresolved` | no | unresolved | yes |
| `IsAllowed` | `bool` | yes | mapped | no |
| `IsCancelled` | `bool` | no | mapped | no |
| `Player` | `PlayerIncarnationIdentity?` | no | union-normalized | no |

`DamageType` is a raw-int fallback (flagged unresolved); `Footprint` has no stable DTO; the remaining fields are mapped. `IsAllowed` and `IsCancelled` are generated cancellation controls, not catalog arguments.

### 3.3 Cancellation - ADR-WP0-05

One standard applies to all 682 events. For every cancellable pre event the generated surface is:

```text
IsCancelled { get; }              // authoritative, persisted, read-only
CancelReason { get; }             // first non-empty reason wins
IsAllowed { get; set; }            // false cancels; true never un-cancels
Cancel(string? reason = null)      // canonical explicit cancel
Clone(); CopyFrom(...);
```

- `IsCancelled` is sticky and is **not** `!IsAllowed`. Setting `IsAllowed = true` after a cancel does not un-cancel.
- Cancellation is per handler staged-copy state, survives later handlers, and blocks data commit, post dispatch and world-state change. Faults are isolated and do not count as a veto.
- `veto_only` pre events expose only the cancellation controls; non-cancellable pre events expose no cancellation surface. Post, state and lifecycle payloads are read-only.
- A4's task-67 convention (`IsAllowed` with a derived `IsCancelled` and no `Cancel(reason)`) is superseded; A4 must revise before ABI freeze. A3 task-65 and A1 WP-1 already follow the sticky surface.

- Batch effect: **280** events, **154** pre, **152** cancellable pre, **2** non-cancellable pre (`SLF3.INVENTORY.AIM_WEAPON.PRE`, `SLF3.PLAYER.DROP_NOTH.PRE`). The 1,254 payload fields include **304** generated cancellation-control members on cancellable pre payloads; **950** fields come from catalog arguments.

- **Runtime alignment note:** task-80 aligned the existing `BeforeDamageArgs.Cancel` and the hand-written Rust mirror to ADR-WP0-05's first **non-empty** reason rule on 2026-12-23, with generator, golden-hash and regression-test updates. The change is source-only; no build or test has run.

## 4. Conflicts, unions and unresolved work

The proposal has **14** events with source type conflicts and **14** union-normalized or width-conflicted fields. Same-canonical-type unions are collapsed; width/semantic unions remain unresolved. The conflict rows are:

| Target | Field | Source types | Resolved C# type | Treatment |
|---|---|---|---|---|
| `SLF3.FACILITY.DAMAGE_DOOR.PRE` | `Player` | Player? / Player | `PlayerIncarnationIdentity?` | union-normalized |
| `SLF3.INVENTORY.AMMO_DROP.POST` | `Amount` | int / ushort | `int` | unresolved-union-width |
| `SLF3.INVENTORY.RELOAD_WEAPON.POST` | `Item` | Item? / Item | `ItemRef?` | union-normalized |
| `SLF3.INVENTORY.UNLOAD_WEAPON.POST` | `Item` | Item? / Item | `ItemRef?` | union-normalized |
| `SLF3.INVENTORY.AMMO_DROP.PRE` | `Amount` | int / ushort | `int` | unresolved-union-width |
| `SLF3.INVENTORY.ATTACHMENT_CHANGE.PRE` | `Item` | Item? / Item | `ItemRef?` | union-normalized |
| `SLF3.INVENTORY.RELOAD_WEAPON.PRE` | `Item` | Item? / Item | `ItemRef?` | union-normalized |
| `SLF3.INVENTORY.UNLOAD_WEAPON.PRE` | `Item` | Item? / Item | `ItemRef?` | union-normalized |
| `SLF3.INVENTORY.CHANGE_ITEM.STATE` | `OldItem` | Item? / Item | `ItemRef?` | union-normalized |
| `SLF3.PLAYER.BAN.POST` | `Player` | Player? / Player | `PlayerIncarnationIdentity?` | union-normalized |
| `SLF3.PLAYER.AUTHENTICAT.PRE` | `Signature` | byte[]? / byte[] | `byte[]?` | union-normalized |
| `SLF3.PLAYER.BANN.PRE` | `Player` | Player? / Player | `PlayerIncarnationIdentity?` | union-normalized |
| `SLF3.PLAYER.DIE.PRE` | `Attacker` | Player? / Player | `PlayerIncarnationIdentity?` | union-normalized |
| `SLF3.ROUND.END.PRE` | `LeadingTeam` | RoundSummary.LeadingTeam / LeadingTeam | `RoundWinner` | union-normalized |

The 14 union sources are the same 14 rows shown above; 12 collapse to a nullable canonical type and the 2 `Amount` disagreements remain unresolved. The full compressed list is also in the JSON `unionFields` array.

**Unresolved:** **237** fields in **142** events (`unresolved` 234, `unresolved-union-width` 2, `unresolved-mutable-object` 1). By source group: A2 **60**, A3 **24**, A4 **153**.

Main blockers, all recorded per field in JSON (do not generate these payloads yet):

- engine enum value inventories / raw-int fallbacks (for example `ItemType`, `FirearmType`, and other enum tokens);
- complex engine objects with no accepted snapshot/handle DTO (for example `RespawnWave`, room/collider/effect types);
- the `int`/`ushort` `Amount` width union in AMMO_DROP PRE/POST;
- A4's 46 proposed new value types and enum inventories, which are **not** accepted wholesale (ADR-WP0-03/06).

The JSON lists all **89** unresolved source-type tokens and all 237 unresolved field rows (`unresolved.typeTokens`, `unresolved.fields`). The ten tokens with the most occurrences are:

| Source type token | Offered C# type | Field occurrences |
|---|---|---|
| `Structure?` | `unresolved` | 13 |
| `Generator` | `unresolved` | 12 |
| `Damage` | `unresolved` | 10 |
| `ItemType` | `int` | 10 |
| `BanDetails` | `unresolved` | 9 |
| `Elevator` | `unresolved` | 8 |
| `BanHandler.BanType` | `int` | 6 |
| `Hazard` | `unresolved` | 6 |
| `ShootingTargetToy` | `unresolved` | 6 |
| `CommandType` | `int` | 4 |

A raw-int fallback such as `ItemType -> int` is listed as unresolved even though it is mappable; it is a placeholder, not an accepted typed contract.

## 5. Public-name stability (ADR-WP0-07)

- All **59** already-allocated MVP kinds keep their existing IDs, aliases, routes and public names; all 78 existing allocated kinds are unchanged.
- All **280** new names are provisional Phase 3 research names and require a separate naming ADR before publication as ABI. This proposal does not publish or rename them.
- Aliases are copied verbatim from `events.v3.json`; no alias is added or removed.
- The only catalog/v3 public-name mismatch is `SLF3.INVENTORY.DRYFIR_WEAPON.PRE`: v3 `InventoryDryFireWeapon` is preserved per Stage 3 D-016 despite the catalog spelling `InventoryDryfiringWeapon`.
- New EventKinds do not authorize routes. A route may exist only with an allocated EventKind and real ingress (A1 WP-1 rule).

## 6. ADR decisions (all accepted as static planning)

| ADR | Topic | Status | Accepted decision |
|---|---|---|---|
| ADR-WP0-01 | EventKind batch reservation and ordering | ACCEPTED | Reserve 79..358 for the 280 events in v3 file order; append-only; no routes/public methods. |
| ADR-WP0-02 | EventKind activation vs implementation | ACCEPTED | EventKind numbers are reservations; a kind activates only after Stage 4 acceptance and real ingress. |
| ADR-WP0-03 | Identity/snapshot DTO layer | ACCEPTED | Pure DTO/snapshot payloads; existing SDK values first; only ItemRef, AttachmentIdentifier and Color are new shared DTOs; BCL/geometry may use System.Numerics; no live SDK objects. |
| ADR-WP0-04 | Nullable and union types | ACCEPTED | Preserve nullability; collapse same-canonical unions only; keep width/semantic unions unresolved; DAMAGE_DOOR.PRE.Player is PlayerIncarnationIdentity?. |
| ADR-WP0-05 | Mutability and cancellation | ACCEPTED | One sticky-cancellation standard for all 682: read-only authoritative IsCancelled, first non-empty CancelReason, writable IsAllowed (false cancels, true never un-cancels), Cancel(reason). A4's derived convention is superseded. Replaceable immutable DTO fields are field-replaced; nested mutation is not implied. |
| ADR-WP0-06 | Engine enums and unresolved objects | ACCEPTED | Do not invent engine enums; raw-int fallback is flagged unresolved; complex engine objects need accepted snapshot/handle DTOs first. |
| ADR-WP0-07 | Public names | ACCEPTED | Existing IDs, aliases, kinds, routes and public names stay intact; all 280 new names remain provisional; keep v3 InventoryDryFireWeapon. |
| ADR-WP0-08 | P4 handling | ACCEPTED | Do not allocate P3.1 or P4 kinds in WP-0. |
| ADR-WP0-09 | Cross-team identity and canonical aliases | ACCEPTED | Use PlayerIncarnationIdentity for event identity; handle-based PlayerIdentity is not the event actor. Canonical alias groups remain source-named until a separate alias ADR. |

Authoritative record: `docs/nextgen/adr/ADR-WP0-DECISIONS.md` (commit `75cc2859`). The JSON records the same decisions with `status: ACCEPTED as static planning decision`.

## 7. Cross-team reconciliation

**A3 (task-65).** 80 batch events; **0** C# type mismatches; **0** open mutability conflicts. Shared agreements: `ItemRef`, `AttachmentIdentifier`, `Color`, `PickupSnapshot`, `AdminToySnapshot`, `ItemType raw-int fallback`, `EntityHandle for opaque handles`, `System.Numerics vectors / Rust Vec2,Vec3,Quat`. A3's unresolved fields in this batch are raw-enum fallbacks and the `Amount` width conflict, not C# type disagreements.

**A4 (task-67).** 136 batch events; 497 fields compared. A4 offers a type where WP-0 is still unresolved for **153** fields; 1 WP-0 unresolved mutable-object field remains (`SLF3.ROUND.RESPAWN_WAVE.PRE.Roles`). A4 proposes **46** new value types and **4** canonical alias groups; those are not imported/applied wholesale.

A4 items to reconcile before contract generation:

- Cancellation wording (`IsAllowed`, derived `IsCancelled`, no `Cancel(reason)`) is rejected; use ADR-WP0-05.
- Event identity must use `PlayerIncarnationIdentity`, not handle-based `PlayerIdentity`; A4's own TBD on incarnation for post payloads is resolved for the batch by the Lead decision (ADR-WP0-04/09).
- A4's 46 new value types and enum inventories remain proposals of A4; WP-0 does not accept them wholesale. A BCL-only contracts project reference/topology decision is still needed.
- A4's canonical alias groups (incarnation vs decomposed IDs, warhead `IsAuto`/`Automatic`, round `LeadingTeam`/`Winner`, summary flags) stay source-named; any alias generation needs a separate ADR. One name difference was observed: `SLF3.WARHEAD.START.PRE` has `IsAutomatic` in WP-0 and no same-named field in A4.
- The 2 route-only A4 events without EventKind remain route-preserved and receive reserved kinds/no new routes.

**A1 (WP-1).** Allocation rules agree: no route without a contract and real ingress; kinds are not implemented from this batch; the 280 remain out of implementation scope. A1's sticky first-reason cancellation matches ADR-WP0-05. The Lead's first-non-empty detail still needs runtime parity in existing args as noted above.

## 8. Validation and evidence

- 280 selected events, all `deliveryPhase == P3-MVP` and `currentEventKind == null`; no duplicate target IDs.
- Reserved kinds are contiguous 79..358 and unique; existing kinds 1..78 are untouched; next free is 359.
- 59 existing allocated MVP kinds remain identities; 3 legacy-route events retain their routes and no new route is proposed.
- 14 type-conflict events and 14 union fields are recorded; the two `int`/`ushort` disagreements remain unresolved.
- Cancellation controls: 152 cancellable pre; 2 non-cancellable pre; all post/state/lifecycle payloads read-only.
- A3 comparison: 0 C# type mismatches and 0 open mutable conflicts in the committed reconciliation.
- No source files in the protected set were edited by this static proposal: `events.v3.json`, `event-identity.golden.json`, generated C#/Rust, handlers, routes and runtime code are unchanged.

**Not run:** build, code generation, tests, dispatcher tests and runtime smoke tests. This narrative is static analysis; all runtime labels remain NOT RUN. The accepted ADR record approves the reservation only. Source application is deferred to a compiled/tested change set in a build slot.

## 9. Hand-off

- **Lead:** keep the 79..358 reservation as accepted-but-unapplied; the unresolved count note in the ADR has been refreshed to 237/142; when a build slot opens, apply the reservation to `events.v3.json` and regenerate contracts, with no route activation.
- **A4:** revise task-67 cancellation and identity conventions; reconcile the 46 value types and enum inventories; keep canonical aliases unapplied.
- **A1:** keep the sticky cancellation surface and the no-route-without-ingress rule; align the existing `BeforeDamageArgs` first-non-empty detail when runtime work is authorized.
- **A2 (this task):** admission is static only; no build/test/runtime claim.


## Appendix - proposal record fields

The JSON is the machine-readable source of truth. Its main sections are:

- `allocation` - reservation, ordering basis, distribution and legacy routes.
- `events[280]` - target ID, proposed kind, payload and per-field resolution.
- `payloadConventions` - identity, nullability, collections, geometry, cancellation and unsupported conversions.
- `typeCrosswalk` - every source type token and its C#/Rust mapping or unresolved status.
- `typeConflicts`, `unionFields`, `unresolved` - the conflict and blocker list.
- `adrDecisions`, `acceptance`, `crossTeamReconciliation` - decisions and team reconciliation.


_End of narrative. Only static planning work was performed._
