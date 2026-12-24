# Stage 5 world/round payload proposals

**Task:** A4 Stage 5 world payload contract proposals for the 160 P3-MVP `world_props`, `generator`, `round_flow`, `server_admin`, and `warhead` events.

**Status:** STATIC PROPOSAL ONLY. NOT RUN. No build, runtime, or acceptance evidence is claimed.

**Cancellation convention:** aligned to ADR-WP0-05, accepted at `75cc2859`. The payload/value-type proposals in this document are not accepted wholesale; their shape review is tracked separately.

**Baseline checkout:** `bde085e84b93083a4239c91f01da7fcdae031ca7`. **Sources:** `slforge/nextgen/contracts/source/target-catalog.json` and `slforge/nextgen/contracts/events.v3.json`.

This document is the human-readable companion to [world-round-payload-proposals.json](world-round-payload-proposals.json). The JSON preserves every target ID and every source argument (including aliases and the three type conflicts); this file summarizes the same matrix.

## Scope and counts

- Events: **160** - `world_props` 80, `generator` 17, `round_flow` 28, `server_admin` 23, `warhead` 12.
- Field occurrences: **611**; distinct source field names: **164**; distinct source type strings: **101**.
- Routes: **26** backed, **134** without a native ingress route. Route-only events with no EventKind: `SLF3.FACILITY.AUDIO_LOG_PLAYBACK_START.POST, SLF3.ROUND.ENTER_PLAYER_WAIT.LIFECYCLE`.
- Phase counts: pre 69, post 69, state 9, lifecycle 13. All 69 pre events are cancellable.
- New contract value types referenced: **46**; events needing at least one new snapshot/ref/enum: **85**.
- Mutable pre fields that hold a snapshot/ref/collection: **30** occurrences; see gaps.

## Contract conventions

- Payloads contain **no live game/SDK objects**. Use immutable snapshots, stable references and scalar values captured on the owner thread.
- Per ADR-WP0-05, `IsCancelled` is a stored read-only flag, never derived from `!IsAllowed`. `IsAllowed` is writable only on catalog-marked cancellable pre events: setting it false cancels, setting it true never un-cancels. `Cancel(string? reason = null)` is the canonical behavior method; the first non-empty `CancelReason` wins. Post/state/lifecycle payloads expose no cancellation fields.
- A field marked mutable is replaceable by the proposal. Nested mutation inside an immutable snapshot is not implied; each affected event has a gap entry.
- Collections are read-only views. `Queue<RoleTypeId>` keeps head-first order; dictionaries are value snapshots.
- Existing safe SDK values are reused where they fit. Types not covered by the SDK become new `SLForge.NextGen.Contracts` value types; their shapes stay open pending source verification and A2 review.
- `PlayerIdentity` has no incarnation. Where the source provides `PlayerIncarnationIdentity`, that is the canonical actor identity. For other post/state/lifecycle events that might outlive a reconnect, an incarnation field is still an open gap.
- Public payload names remain provisional per the catalog (ADR required before freezing).

### Event envelope (cross-cutting, not a payload field proposal)

The catalog fields do not carry world-generation, round-epoch, session, or correlation identity. Those must be supplied by a delivery envelope rather than inferred from handles, especially for pre events and post/lifecycle notifications. Recommended scope: target ID + phase, world generation, round epoch/session, owner-thread dispatch context, and a host-local correlation/operation ID where the host supports pre/post pairing. This is a cross-cutting requirement for the gaps in this report, not a concrete API proposal.

## Type conflicts: resolved proposals

| Event | Field | Source types | Proposal | Status |
|---|---|---|---|---|
| `SLF3.FACILITY.DAMAGE_DOOR.PRE` | `Player` | `Player?, Player` | `SLForge.SDK.Features.Players.PlayerIdentity?` - Resolved to nullable `PlayerIdentity?`: the pre-damage source may have no attributable player; a live `Player` object never crosses the contract. | PROPOSED; A2 confirmation required |
| `SLF3.ROUND.END.PRE` | `LeadingTeam` | `RoundSummary.LeadingTeam, LeadingTeam` | `SLForge.SDK.Events.RoundWinner` - Resolved to the existing `SLForge.SDK.Events.RoundWinner` enum. The SDK documents those values as the `RoundSummary.LeadingTeam` wire values, so this single type covers both conflicting source spellings. | PROPOSED; A2 confirmation required |
| `SLF3.ROUND.END.LIFECYCLE` | `LeadingTeam` | `RoundSummary.LeadingTeam, LeadingTeam` | `SLForge.SDK.Events.RoundWinner` - Resolved to `RoundWinner` and deduplicated with `Winner`: the canonical public field is `Winner`; `LeadingTeam` remains a non-generated source alias. | PROPOSED; A2 confirmation required |

All three conflicts are resolved at the type level. None is escalated as an unresolved type choice. A2 WP-0 must still accept the resolutions.

## Duplicate semantics and canonical fields

| Group | Canonical field | Rule | Events |
|---|---|---|---|
| `player-incarnation-identity` | `IncarnationIdentity` (`SLForge.SDK.Events.PlayerIncarnationIdentity`) | Generate one `IncarnationIdentity` of existing `PlayerIncarnationIdentity`; expose `ConnectionId`, `NetId`, `PlayerId`, `PlayerIncarnation` as read-only aliases (or omit them) rather than independent truth. | `SLF3.FACILITY.ACTIVATION_GENERATOR_STOP.POST`, `SLF3.FACILITY.ADMIN_INTERACT_TOY.POST`, `SLF3.FACILITY.DOOR_GENERATOR_TOGGLE.POST`, `SLF3.FACILITY.DOOR_INTERACT.POST`, `SLF3.FACILITY.ELEVATOR_USE.POST`, `SLF3.FACILITY.GENERATOR_START.POST`, `SLF3.FACILITY.GENERATOR_UNLOCK.POST`, `SLF3.FACILITY.LOCKER_TOGGLE.POST`, `SLF3.FACILITY.SHOCK_TESLA.POST`, `SLF3.WARHEAD.LEVER_TOGGLE.POST`, `SLF3.WARHEAD.PANEL_UNLOCK.POST` |
| `warhead-start-automatic` | `Automatic` (`bool`) | One canonical `Automatic` bool for the warhead start events: PRE sources are `IsAuto`/`IsAutomatic`; POST sources are `Automatic`/`IsAutomatic`. | `SLF3.WARHEAD.START.PRE`, `SLF3.WARHEAD.START.POST` |
| `round-end-winner` | `Winner` (`SLForge.SDK.Events.RoundWinner`) | In `ROUND.END.LIFECYCLE`, generate `Winner` once; `LeadingTeam` is the same value/type and is a read-only alias. In `ROUND.END.PRE`, `LeadingTeam` remains the generated field name but is typed as `RoundWinner`. | `SLF3.ROUND.END.LIFECYCLE`, `SLF3.ROUND.END.PRE` |
| `round-end-summary` | `ShowRoundSummary` (`bool`) | Generate `ShowRoundSummary`; `ShowSummary` is a read-only alias of the same bool. | `SLF3.ROUND.END.LIFECYCLE` |

Alias fields stay in the JSON with `generateField: false`; they preserve the source argument for migration. A generated payload has exactly one field per canonical name.

## New contract value types

These are proposals. The current contracts project is BCL-only; no new project, source, or generated file is added by this document.

| Type | Kind | Service needed | Purpose |
|---|---|---|---|
| `SLForge.NextGen.Contracts.BanDetailsSnapshot` | new-dto | AdminSnapshotRead | Ban details (identifier, reason, duration, issuer) for pre/post/state events. |
| `SLForge.NextGen.Contracts.BanType` | new-enum | AdminSnapshotRead | Single canonical enum for `BanType` and `BanHandler.BanType`; values pending. |
| `SLForge.NextGen.Contracts.BreakableGlassSnapshot` | new-dto | FacilityWorldSnapshotRead | State for `BreakableGlass` (window). |
| `SLForge.NextGen.Contracts.CandyKindId` | new-enum | FacilityWorldSnapshotRead | Mirror of `CandyKindID`; exact source values must be verified. |
| `SLForge.NextGen.Contracts.CheckpointDoorSequenceState` | new-enum | FacilityWorldSnapshotRead | Checkpoint-door sequence state; source values pending. |
| `SLForge.NextGen.Contracts.CommandRef` | new-dto | AdminSnapshotRead | Immutable command descriptor/identity for an `ICommand`; the callable object never crosses. |
| `SLForge.NextGen.Contracts.CommandSenderRef` | new-dto | AdminSnapshotRead | Player or server/console command sender; no live `CommandSender`. |
| `SLForge.NextGen.Contracts.CommandType` | new-enum | AdminSnapshotRead | Mirror of command type; values pending. |
| `SLForge.NextGen.Contracts.DamageSnapshot` | new-dto | FacilityWorldSnapshotRead | Immutable damage-handler data (amount, type, attacker context) captured from `Damage`. |
| `SLForge.NextGen.Contracts.DecalPoolType` | new-enum | FacilityWorldSnapshotRead | Mirror of `DecalPoolType`; exact source values must be verified. |
| `SLForge.NextGen.Contracts.DecontaminationState` | new-enum | DecontaminationSnapshotRead | Mirror of decontamination state; values pending. |
| `SLForge.NextGen.Contracts.DoorDamageType` | new-enum | FacilityWorldSnapshotRead | Mirror of `DoorDamageType`; exact source values must be verified. |
| `SLForge.NextGen.Contracts.ElevatorPanelSnapshot` | new-dto | FacilityWorldSnapshotRead | Elevator panel state. |
| `SLForge.NextGen.Contracts.ElevatorSequence` | new-enum | FacilityWorldSnapshotRead | Elevator/elevator-chamber sequence enum; source values pending. |
| `SLForge.NextGen.Contracts.ElevatorSnapshot` | new-dto | FacilityWorldSnapshotRead | Unified elevator/lift state for `Elevator` and `Lift` arguments. |
| `SLForge.NextGen.Contracts.ExplosionGrenadeSettings` | new-dto | FacilityWorldSnapshotRead | Explosion-grenade settings/state. |
| `SLForge.NextGen.Contracts.ExplosionType` | new-enum | FacilityWorldSnapshotRead | Mirror of `ExplosionType`; exact source values must be verified. |
| `SLForge.NextGen.Contracts.FacilityLayoutSnapshot` | new-dto | FacilityLayoutRead | Zone layout material (LCZ/HCZ/EZ) used during facility generation; target variants are mutable proposal inputs. |
| `SLForge.NextGen.Contracts.Faction` | new-enum | RoundFlowSnapshotRead | Mirror of `Faction`; values pending and not automatically interchangeable with `TeamId`. |
| `SLForge.NextGen.Contracts.FootprintSnapshot` | new-dto | FacilityWorldSnapshotRead | Footprint data for the door-damage pre event. |
| `SLForge.NextGen.Contracts.GeneratorColliderId` | new-enum | GeneratorSnapshotRead | Mirror or wrapper for `GeneratorBase.GeneratorColliderId`; exact source values must be verified. |
| `SLForge.NextGen.Contracts.GeneratorSnapshot` | new-dto | GeneratorSnapshotRead | Owner-thread generator state (net id/handle, engaged, locked, collider identity, state) needed by generator pre/post events. |
| `SLForge.NextGen.Contracts.InteractableColliderRef` | new-dto | FacilityWorldSnapshotRead | Stable reference for an interactable collider. |
| `SLForge.NextGen.Contracts.InteractableToySnapshot` | new-dto | FacilityWorldSnapshotRead | State for `InteractableToy`. |
| `SLForge.NextGen.Contracts.ItemRef` | new-dto | FacilityWorldSnapshotRead | Stable reference to an `Item`; used where a live item object must not cross. |
| `SLForge.NextGen.Contracts.LockerChamberRef` | new-dto | FacilityWorldSnapshotRead | Locker plus chamber index reference for `LockerChamber`/`Chamber`. |
| `SLForge.NextGen.Contracts.LockerSnapshot` | new-dto | FacilityWorldSnapshotRead | Locker identity and aggregate state. |
| `SLForge.NextGen.Contracts.MicroHidSnapshot` | new-dto | FacilityWorldSnapshotRead | Micro-HID state for the door-hidden-micro interaction. |
| `SLForge.NextGen.Contracts.ObjectiveRef` | new-dto | AdminSnapshotRead | Stable reference for a server objective. |
| `SLForge.NextGen.Contracts.PhaseFunctionSnapshot` | new-dto | DecontaminationSnapshotRead | Data for the decontamination `PhaseFunction`. |
| `SLForge.NextGen.Contracts.PocketItemSnapshot` | new-dto | FacilityWorldSnapshotRead | Pocket-item state. |
| `SLForge.NextGen.Contracts.ProjectileSnapshot` | new-dto | FacilityWorldSnapshotRead | Common discriminator + data for `Projectile`, timed/time/effect grenade projectiles. |
| `SLForge.NextGen.Contracts.RagdollSnapshot` | new-dto | FacilityWorldSnapshotRead | Ragdoll state; the pre event also supplies a prefab ragdoll. |
| `SLForge.NextGen.Contracts.RespawnWaveSnapshot` | new-dto | WaveSnapshotRead | Data for `RespawnWave`. |
| `SLForge.NextGen.Contracts.RoomConnectorSpawnpointRef` | new-dto | FacilityWorldSnapshotRead | Stable reference for `RoomConnectorSpawnpointBase`. |
| `SLForge.NextGen.Contracts.RoomLightControllerRef` | new-dto | FacilityWorldSnapshotRead | Room plus light-controller reference. |
| `SLForge.NextGen.Contracts.RoundClassListSnapshot` | new-dto | RoundFlowSnapshotRead | Data for `SumInfo_ClassList` in round-end events. |
| `SLForge.NextGen.Contracts.ShootingTargetSnapshot` | new-dto | FacilityWorldSnapshotRead | State for `ShootingTarget`. |
| `SLForge.NextGen.Contracts.ShootingTargetToySnapshot` | new-dto | FacilityWorldSnapshotRead | State for `ShootingTargetToy`. |
| `SLForge.NextGen.Contracts.SpawnableFaction` | new-enum | RoundFlowSnapshotRead | Mirror of `SpawnableFaction`; values pending and not automatically interchangeable with `TeamId`. |
| `SLForge.NextGen.Contracts.SpawnableRoomConnectorType` | new-enum | FacilityLayoutRead | Mirror of the room-connector spawn choice; source values pending. |
| `SLForge.NextGen.Contracts.SpawnableWaveSnapshot` | new-dto | WaveSnapshotRead | Data for `SpawnableWaveBase`. |
| `SLForge.NextGen.Contracts.TimedWaveSnapshot` | new-dto | WaveSnapshotRead | Data for `TimedWave`. |
| `SLForge.NextGen.Contracts.UnitNamingRuleSnapshot` | new-dto | AdminSnapshotRead | Data for `UnitNamingRule`. |
| `SLForge.NextGen.Contracts.WaypointToySnapshot` | new-dto | FacilityWorldSnapshotRead | State for `WaypointToy`. |
| `SLForge.NextGen.Contracts.WorldStructureRef` | new-dto | FacilityWorldSnapshotRead | Stable non-owning handle for `Structure?`; identifies a facility/generator structure without exposing a live object. |

### Services needed for new snapshots and references

All are new, owner-thread typed read/snapshot providers. No typed service for these payloads exists in the host today. `Warhead.TryRead` already reads a warhead snapshot but is not an event ingress.

| Proposed service | Supplies |
|---|---|
| `GeneratorSnapshotRead` | `SLForge.NextGen.Contracts.GeneratorColliderId`, `SLForge.NextGen.Contracts.GeneratorSnapshot` |
| `FacilityLayoutRead` | `SLForge.NextGen.Contracts.FacilityLayoutSnapshot`, `SLForge.NextGen.Contracts.SpawnableRoomConnectorType` |
| `FacilityWorldSnapshotRead` | `SLForge.NextGen.Contracts.BreakableGlassSnapshot`, `SLForge.NextGen.Contracts.CandyKindId`, `SLForge.NextGen.Contracts.CheckpointDoorSequenceState`, `SLForge.NextGen.Contracts.DamageSnapshot`, `SLForge.NextGen.Contracts.DecalPoolType`, `SLForge.NextGen.Contracts.DoorDamageType`, `SLForge.NextGen.Contracts.ElevatorPanelSnapshot`, `SLForge.NextGen.Contracts.ElevatorSequence`, `SLForge.NextGen.Contracts.ElevatorSnapshot`, `SLForge.NextGen.Contracts.ExplosionGrenadeSettings`, `SLForge.NextGen.Contracts.ExplosionType`, `SLForge.NextGen.Contracts.FootprintSnapshot`, `SLForge.NextGen.Contracts.InteractableColliderRef`, `SLForge.NextGen.Contracts.InteractableToySnapshot`, `SLForge.NextGen.Contracts.ItemRef`, `SLForge.NextGen.Contracts.LockerChamberRef`, `SLForge.NextGen.Contracts.LockerSnapshot`, `SLForge.NextGen.Contracts.MicroHidSnapshot`, `SLForge.NextGen.Contracts.PocketItemSnapshot`, `SLForge.NextGen.Contracts.ProjectileSnapshot`, `SLForge.NextGen.Contracts.RagdollSnapshot`, `SLForge.NextGen.Contracts.RoomConnectorSpawnpointRef`, `SLForge.NextGen.Contracts.RoomLightControllerRef`, `SLForge.NextGen.Contracts.ShootingTargetSnapshot`, `SLForge.NextGen.Contracts.ShootingTargetToySnapshot`, `SLForge.NextGen.Contracts.WaypointToySnapshot`, `SLForge.NextGen.Contracts.WorldStructureRef` |
| `RoundFlowSnapshotRead` | `SLForge.NextGen.Contracts.Faction`, `SLForge.NextGen.Contracts.RoundClassListSnapshot`, `SLForge.NextGen.Contracts.SpawnableFaction` |
| `WaveSnapshotRead` | `SLForge.NextGen.Contracts.RespawnWaveSnapshot`, `SLForge.NextGen.Contracts.SpawnableWaveSnapshot`, `SLForge.NextGen.Contracts.TimedWaveSnapshot` |
| `AdminSnapshotRead` | `SLForge.NextGen.Contracts.BanDetailsSnapshot`, `SLForge.NextGen.Contracts.BanType`, `SLForge.NextGen.Contracts.CommandRef`, `SLForge.NextGen.Contracts.CommandSenderRef`, `SLForge.NextGen.Contracts.CommandType`, `SLForge.NextGen.Contracts.ObjectiveRef`, `SLForge.NextGen.Contracts.UnitNamingRuleSnapshot` |
| `DecontaminationSnapshotRead` | `SLForge.NextGen.Contracts.DecontaminationState`, `SLForge.NextGen.Contracts.PhaseFunctionSnapshot` |

## Reused existing SDK/BCL values

| Source type(s) | Canonical type | Note |
|---|---|---|
| `Player`, `Player?` | `SLForge.SDK.Features.Players.PlayerIdentity` | No incarnation in this value. |
| `PlayerIncarnationIdentity`, `PlayerIncarnationIdentity?` | `SLForge.SDK.Events.PlayerIncarnationIdentity` | Canonical actor identity where supplied. |
| `Role` | `SLForge.SDK.Features.Roles.RoleSnapshot` | Immutable role snapshot. |
| `RoleTypeId` | `SLForge.SDK.Features.Roles.RoleTypeId` | Existing enum. |
| `Team` | `SLForge.SDK.Features.Roles.TeamId` | Existing enum; source equality must be verified if source is not literally this enum. |
| `WaveKind` | `SLForge.SDK.Events.WaveKind` | Existing enum. |
| `RoundWinner`, `LeadingTeam`, `RoundSummary.LeadingTeam` | `SLForge.SDK.Events.RoundWinner` | Resolves the round-end conflicts. |
| `ItemType` | `SLForge.SDK.Features.Items.ItemTypeId` | Existing enum. |
| `DoorLockReason` | `SLForge.SDK.World.DoorLockReason` | Existing enum. |
| `Door`, `BlastDoor`, `CheckpointDoor` | `SLForge.SDK.World.DoorSnapshot` | Subtype-specific state is not represented; verify per event. |
| `Room` | `SLForge.SDK.World.RoomSnapshot` | Existing snapshot. |
| `Pickup`, `Pickup?`, `KeycardPickup`, `GrenadePickup`, `Scp244Pickup` | `SLForge.SDK.Features.Items.PickupSnapshot` | Subtype-specific fields (for example keycard permissions) may need extension. |
| `AdminToy?` | `SLForge.SDK.World.AdminToySnapshot?` | Existing snapshot. |
| `AlphaWarheadSyncInfo` | `SLForge.SDK.World.WarheadSnapshot` | Existing snapshot. |
| `Firearm` | `SLForge.SDK.Features.Items.FirearmSnapshot` | Existing snapshot. |
| `Color` | `System.Numerics.Vector4` | RGBA conversion from source color. |
| `StringBuilder` | `string` | Immutable text. |
| `ArraySegment<string>` | `IReadOnlyList<string>` | Read-only view. |
| `Dictionary<Player, RoleTypeId>` | `IReadOnlyDictionary<PlayerIdentity, RoleTypeId>` | Value snapshot. |
| `HashSet<Player>` | `IReadOnlySet<PlayerIdentity>` | Value snapshot. |
| `IEnumerable<Player>`, `IReadOnlyList<Player>`, `List<Player>` | `IReadOnlyList<PlayerIdentity>` | Read-only view. |
| `List<Team>` | `IReadOnlyList<TeamId>` | Read-only view; source parity guarded above. |
| `Queue<RoleTypeId>` | `IReadOnlyList<RoleTypeId>` | Head-first order preserved. |

Primitive property types (`bool`, `int`, `int?`, `uint`, `ulong`, `byte`, `float`, `double`, `string`, `Vector3`, `Quaternion`) map directly to their C# equivalents. `Vector3`/`Quaternion` are `System.Numerics`.

## Per-event payload matrix

A `*` on a field means the source catalog marks it mutable. `alias` fields are retained in JSON for traceability and not generated separately. `[cancellation-control]` marks cancellation-control inputs; `[stored read-only; ADR-WP0-05]` marks the authoritative stored cancellation flag. The compact field form is `Name: Type`.

### world_props (80 events)

#### `SLF3.FACILITY.ANNOUNC_CHAO_ENTRANCE.PRE` - `FacilityAnnouncingChaosEntrance` - `FacilityAnnouncingChaosEntranceArgs`

**Phase/mutability:** `pre` / `veto_only`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Wave`: `SLForge.NextGen.Contracts.TimedWaveSnapshot`
- `Words`: `string`

**Service needs:** `WaveSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.ANNOUNC_ENTRANCE_NTF.PRE` - `FacilityAnnouncingNtfEntrance` - `FacilityAnnouncingNtfEntranceArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `ScpsLeft`: `int` *
- `UnitName`: `string` *
- `UnitNumber`: `int` *
- `Wave`: `SLForge.NextGen.Contracts.TimedWaveSnapshot`

**Service needs:** `WaveSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.ANNOUNC_SCP_TERMINATION.PRE` - `FacilityAnnouncingScpTermination` - `FacilityAnnouncingScpTerminationArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `Role`: `SLForge.SDK.Features.Roles.RoleSnapshot`
- `TerminationCause`: `string` *

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.BLAST_CHANGE_DOOR.PRE` - `FacilityBlastDoorChanging` - `FacilityBlastDoorChangingArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `BlastDoor`: `SLForge.SDK.World.DoorSnapshot`
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `NewState`: `bool` *

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.BLOOD_PLAC.PRE` - `FacilityPlacingBlood` - `FacilityPlacingBloodArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `Attacker`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `HitPosition`: `System.Numerics.Vector3` *
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `RaycastStart`: `System.Numerics.Vector3` *

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.BULLET_HOLE_PLAC.PRE` - `FacilityPlacingBulletHole` - `FacilityPlacingBulletHoleArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `DecalType`: `SLForge.NextGen.Contracts.DecalPoolType` *
- `Firearm`: `SLForge.SDK.Features.Items.FirearmSnapshot`
- `HitPosition`: `System.Numerics.Vector3` *
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Item`: `SLForge.NextGen.Contracts.ItemRef`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `Position`: `System.Numerics.Vector3` *
- `RaycastStart`: `System.Numerics.Vector3` *
- `Rotation`: `System.Numerics.Quaternion` *

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.BUTTON_UNLOCK_WARHEAD.PRE` - `FacilityUnlockingWarheadButton` - `FacilityUnlockingWarheadButtonArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `CanOpen`: `bool` *
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.CHANGE_CHECKPOINT_DOOR_SEQUENCE.PRE` - `FacilityCheckpointDoorSequenceChanging` - `FacilityCheckpointDoorSequenceChangingArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `CheckpointDoor`: `SLForge.SDK.World.DoorSnapshot`
- `CurrentSequence`: `SLForge.NextGen.Contracts.CheckpointDoorSequenceState`
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `NewSequence`: `SLForge.NextGen.Contracts.CheckpointDoorSequenceState` *

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.CHANGE_GRENADE_INTO.PRE` - `FacilityChangingIntoGrenade` - `FacilityChangingIntoGrenadeArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Pickup`: `SLForge.SDK.Features.Items.PickupSnapshot`
- `Type`: `SLForge.SDK.Features.Items.ItemTypeId` *

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.
- Gap: Field `Type` is mutable but is a snapshot/reference value (SLForge.SDK.Features.Items.ItemTypeId); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.

#### `SLF3.FACILITY.CONNECTOR_ROOM_SPAWN.PRE` - `FacilitySpawningRoomConnector` - `FacilitySpawningRoomConnectorArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `ConnectorType`: `SLForge.NextGen.Contracts.SpawnableRoomConnectorType` *
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `RoomBackward`: `SLForge.SDK.World.RoomSnapshot`
- `RoomConnectorSpawnpoint`: `SLForge.NextGen.Contracts.RoomConnectorSpawnpointRef`
- `RoomForward`: `SLForge.SDK.World.RoomSnapshot`

**Service needs:** `FacilityLayoutRead`, `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.DAMAGE_DOOR.PRE` - `FacilityDoorDamaging` - `FacilityDoorDamagingArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `Damage`: `float` *
- `DamageType`: `SLForge.NextGen.Contracts.DoorDamageType` *
- `Door`: `SLForge.SDK.World.DoorSnapshot`
- `Footprint`: `SLForge.NextGen.Contracts.FootprintSnapshot`
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity?` [resolved type conflict]

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.DAMAGE_SHOOT_TARGET.PRE` - `FacilityDamagingShootingTarget` - `FacilityDamagingShootingTargetArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `AdminToy`: `SLForge.SDK.World.AdminToySnapshot?`
- `DamageHandler`: `SLForge.NextGen.Contracts.DamageSnapshot` *
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `ShootingTarget`: `SLForge.NextGen.Contracts.ShootingTargetToySnapshot`
- `Target`: `SLForge.NextGen.Contracts.ShootingTargetSnapshot`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.
- Gap: Field `DamageHandler` is mutable but is a snapshot/reference value (SLForge.NextGen.Contracts.DamageSnapshot); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.

#### `SLF3.FACILITY.DAMAGE_WINDOW.PRE` - `FacilityDamagingWindow` - `FacilityDamagingWindowArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `DamageHandler`: `SLForge.NextGen.Contracts.DamageSnapshot` *
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `Window`: `SLForge.NextGen.Contracts.BreakableGlassSnapshot`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.
- Gap: Field `DamageHandler` is mutable but is a snapshot/reference value (SLForge.NextGen.Contracts.DamageSnapshot); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.

#### `SLF3.FACILITY.DECONTAMINAT.PRE` - `FacilityDecontaminating` - `FacilityDecontaminatingArgs`

**Phase/mutability:** `pre` / `veto_only`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.DIMENSION_INTO_PICKUP_PLAC_POCKET.PRE` - `FacilityPlacingPickupIntoPocketDimension` - `FacilityPlacingPickupIntoPocketDimensionArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `DropTime`: `double` *
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Pickup`: `SLForge.SDK.Features.Items.PickupSnapshot`
- `PocketItem`: `SLForge.NextGen.Contracts.PocketItemSnapshot`
- `Position`: `System.Numerics.Vector3` *
- `ShouldRemove`: `bool` *
- `ShouldWarn`: `bool` *

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.DOOR_HID_MICRO_OPEN.PRE` - `FacilityMicroHIDOpeningDoor` - `FacilityMicroHIDOpeningDoorArgs`

**Phase/mutability:** `pre` / `veto_only`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `Door`: `SLForge.SDK.World.DoorSnapshot`
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Item`: `SLForge.NextGen.Contracts.ItemRef`
- `MicroHID`: `SLForge.NextGen.Contracts.MicroHidSnapshot`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.DOOR_INTERACT.PRE` - `FacilityInteractingDoor` - `FacilityInteractingDoorArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `CanInteract`: `bool` *
- `CanOpen`: `bool` *
- `Collider`: `SLForge.NextGen.Contracts.InteractableColliderRef`
- `ColliderId`: `byte`
- `Door`: `SLForge.SDK.World.DoorSnapshot` *
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.
- Gap: Field `Door` is mutable but is a snapshot/reference value (SLForge.SDK.World.DoorSnapshot); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.

#### `SLF3.FACILITY.DOOR_INTERACT_KEYCARD_THROW.PRE` - `FacilityThrownKeycardInteractingDoor` - `FacilityThrownKeycardInteractingDoorArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `CanOpen`: `bool` *
- `Door`: `SLForge.SDK.World.DoorSnapshot`
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Keycard`: `SLForge.SDK.Features.Items.PickupSnapshot`

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.DOOR_REPAIR.PRE` - `FacilityDoorRepairing` - `FacilityDoorRepairingArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `Door`: `SLForge.SDK.World.DoorSnapshot`
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `RemainingHealth`: `float` *

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.EFFECT_GRENADE_SPAWN.PRE` - `FacilitySpawningGrenadeEffect` - `FacilitySpawningGrenadeEffectArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Pickup`: `SLForge.SDK.Features.Items.PickupSnapshot`
- `Position`: `System.Numerics.Vector3` *
- `Projectile`: `SLForge.NextGen.Contracts.ProjectileSnapshot`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.ELEVATOR_INTERACT.PRE` - `FacilityInteractingElevator` - `FacilityInteractingElevatorArgs`

**Phase/mutability:** `pre` / `veto_only`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `Elevator`: `SLForge.NextGen.Contracts.ElevatorSnapshot`
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCalledFromInside`: `bool`
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Lift`: `SLForge.NextGen.Contracts.ElevatorSnapshot`
- `Panel`: `SLForge.NextGen.Contracts.ElevatorPanelSnapshot`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.EXPLOD_GRENADE.PRE` - `FacilityExplodingGrenade` - `FacilityExplodingGrenadeArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `ExplosionType`: `SLForge.NextGen.Contracts.ExplosionType` *
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Pickup`: `SLForge.SDK.Features.Items.PickupSnapshot`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `Position`: `System.Numerics.Vector3`
- `Projectile`: `SLForge.NextGen.Contracts.ProjectileSnapshot`
- `TargetsToAffect`: `System.Collections.Generic.IReadOnlySet<SLForge.SDK.Features.Players.PlayerIdentity>`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.EXPLOD_PROJECTILE.PRE` - `FacilityProjectileExploding` - `FacilityProjectileExplodingArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `Grenade`: `SLForge.NextGen.Contracts.ProjectileSnapshot`
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Pickup`: `SLForge.SDK.Features.Items.PickupSnapshot?`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity?` *
- `Position`: `System.Numerics.Vector3` *
- `Projectile`: `SLForge.NextGen.Contracts.ProjectileSnapshot?`
- `TimedGrenade`: `SLForge.NextGen.Contracts.ProjectileSnapshot`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.
- Gap: Field `Player` is mutable but is a snapshot/reference value (SLForge.SDK.Features.Players.PlayerIdentity?); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.

#### `SLF3.FACILITY.EXPLOSION_SPAWN.PRE` - `FacilityExplosionSpawning` - `FacilityExplosionSpawningArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `DestroyDoors`: `bool` *
- `ExplosionType`: `SLForge.NextGen.Contracts.ExplosionType` *
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity?` *
- `Position`: `System.Numerics.Vector3` *
- `Settings`: `SLForge.NextGen.Contracts.ExplosionGrenadeSettings` *

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.
- Gap: Field `Player` is mutable but is a snapshot/reference value (SLForge.SDK.Features.Players.PlayerIdentity?); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.
- Gap: Field `Settings` is mutable but is a snapshot/reference value (SLForge.NextGen.Contracts.ExplosionGrenadeSettings); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.

#### `SLF3.FACILITY.FILL_LOCKER.PRE` - `FacilityFillingLocker` - `FacilityFillingLockerArgs`

**Phase/mutability:** `pre` / `veto_only`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `Chamber`: `SLForge.NextGen.Contracts.LockerChamberRef`
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Locker`: `SLForge.NextGen.Contracts.LockerSnapshot`
- `Pickup`: `SLForge.SDK.Features.Items.PickupSnapshot`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.GENERAT.PRE` - `FacilityGenerating` - `FacilityGeneratingArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `EzLayout`: `SLForge.NextGen.Contracts.FacilityLayoutSnapshot`
- `HczLayout`: `SLForge.NextGen.Contracts.FacilityLayoutSnapshot`
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `LczLayout`: `SLForge.NextGen.Contracts.FacilityLayoutSnapshot`
- `Seed`: `int` *
- `TargetEzLayout`: `SLForge.NextGen.Contracts.FacilityLayoutSnapshot` *
- `TargetHczLayout`: `SLForge.NextGen.Contracts.FacilityLayoutSnapshot` *
- `TargetLczLayout`: `SLForge.NextGen.Contracts.FacilityLayoutSnapshot` *

**Service needs:** `FacilityLayoutRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.
- Gap: Field `TargetEzLayout` is mutable but is a snapshot/reference value (SLForge.NextGen.Contracts.FacilityLayoutSnapshot); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.
- Gap: Field `TargetHczLayout` is mutable but is a snapshot/reference value (SLForge.NextGen.Contracts.FacilityLayoutSnapshot); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.
- Gap: Field `TargetLczLayout` is mutable but is a snapshot/reference value (SLForge.NextGen.Contracts.FacilityLayoutSnapshot); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.

#### `SLF3.FACILITY.INTERACT_LEVER_WARHEAD.PRE` - `FacilityInteractingWarheadLever` - `FacilityInteractingWarheadLeverArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `Enabled`: `bool` *
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.INTERACT_LOCKER.PRE` - `FacilityInteractingLocker` - `FacilityInteractingLockerArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `CanOpen`: `bool` *
- `Chamber`: `SLForge.NextGen.Contracts.LockerChamberRef`
- `InteractingChamber`: `SLForge.NextGen.Contracts.LockerChamberRef`
- `InteractingLocker`: `SLForge.NextGen.Contracts.LockerSnapshot`
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Locker`: `SLForge.NextGen.Contracts.LockerSnapshot`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `Structure`: `SLForge.NextGen.Contracts.WorldStructureRef`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.INTERACT_SCP330.PRE` - `FacilityInteractingScp330` - `FacilityInteractingScp330Args`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `AllowPunishment`: `bool` *
- `CandyType`: `SLForge.NextGen.Contracts.CandyKindId` *
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `PlaySound`: `bool` *
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `Uses`: `int` *

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.INTERACT_SHOOT_TARGET.PRE` - `FacilityInteractingShootingTarget` - `FacilityInteractingShootingTargetArgs`

**Phase/mutability:** `pre` / `veto_only`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `AdminToy`: `SLForge.SDK.World.AdminToySnapshot?`
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `ShootingTarget`: `SLForge.NextGen.Contracts.ShootingTargetToySnapshot`
- `Target`: `SLForge.NextGen.Contracts.ShootingTargetSnapshot`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.ITEM_SPAWN.PRE` - `FacilitySpawningItem` - `FacilitySpawningItemArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Pickup`: `SLForge.SDK.Features.Items.PickupSnapshot`
- `ShouldInitiallySpawn`: `bool` *
- `TriggerDoor`: `SLForge.SDK.World.DoorSnapshot` *

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.
- Gap: Field `TriggerDoor` is mutable but is a snapshot/reference value (SLForge.SDK.World.DoorSnapshot); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.

#### `SLF3.FACILITY.LIGHT_OFF_TURN.PRE` - `FacilityTurningOffLights` - `FacilityTurningOffLightsArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `Duration`: `float` *
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `RoomLightController`: `SLForge.NextGen.Contracts.RoomLightControllerRef`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.RAGDOLL_SPAWN.PRE` - `FacilitySpawningRagdoll` - `FacilitySpawningRagdollArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `DamageHandler`: `SLForge.NextGen.Contracts.DamageSnapshot` *
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `Ragdoll`: `SLForge.NextGen.Contracts.RagdollSnapshot`
- `RagdollPrefab`: `SLForge.NextGen.Contracts.RagdollSnapshot`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.
- Gap: Field `DamageHandler` is mutable but is a snapshot/reference value (SLForge.NextGen.Contracts.DamageSnapshot); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.

#### `SLF3.FACILITY.SCP244_SPAWN.PRE` - `FacilityScp244Spawning` - `FacilityScp244SpawningArgs`

**Phase/mutability:** `pre` / `veto_only`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Pickup`: `SLForge.SDK.Features.Items.PickupSnapshot`
- `Room`: `SLForge.SDK.World.RoomSnapshot`
- `Scp244Pickup`: `SLForge.SDK.Features.Items.PickupSnapshot`

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.SPAWN_TEAM_VEHICLE.PRE` - `FacilitySpawningTeamVehicle` - `FacilitySpawningTeamVehicleArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Team`: `SLForge.NextGen.Contracts.SpawnableWaveSnapshot` *

**Service needs:** `WaveSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.
- Gap: Field `Team` is mutable but is a snapshot/reference value (SLForge.NextGen.Contracts.SpawnableWaveSnapshot); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.

#### `SLF3.FACILITY.ADD_ELEVATOR_PICKUP.POST` - `FacilityElevatorPickupAdded` - `FacilityElevatorPickupAddedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Elevator`: `SLForge.NextGen.Contracts.ElevatorSnapshot`
- `Pickup`: `SLForge.SDK.Features.Items.PickupSnapshot`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.ADD_ELEVATOR_PLAYER.POST` - `FacilityElevatorPlayerAdded` - `FacilityElevatorPlayerAddedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Elevator`: `SLForge.NextGen.Contracts.ElevatorSnapshot`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.ADD_PICKUP.POST` - `FacilityPickupAdded` - `FacilityPickupAddedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Pickup`: `SLForge.SDK.Features.Items.PickupSnapshot`

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.ADD_PICKUP_TOY_WAYPOINT.POST` - `FacilityWaypointToyPickupAdded` - `FacilityWaypointToyPickupAddedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Pickup`: `SLForge.SDK.Features.Items.PickupSnapshot`
- `Waypoint`: `SLForge.NextGen.Contracts.WaypointToySnapshot`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.ADD_PLAYER_TOY_WAYPOINT.POST` - `FacilityWaypointToyPlayerAdded` - `FacilityWaypointToyPlayerAddedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `Waypoint`: `SLForge.NextGen.Contracts.WaypointToySnapshot`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.ADMIN_INTERACT_TOY.POST` - `AdminToyInteracted` - `AdminToyInteractedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** `AdminToyInteracted`; **EventKind:** `41`.

- `ColliderId`: `int`
- `ConnectionId -> `IncarnationIdentity` (alias, not generated)`: `int`
- `Destroyed`: `bool`
- `IncarnationIdentity`: `SLForge.SDK.Events.PlayerIncarnationIdentity`
- `NetId -> `IncarnationIdentity` (alias, not generated)`: `uint`
- `Permitted`: `bool`
- `PlayerId -> `IncarnationIdentity` (alias, not generated)`: `int`
- `PlayerIncarnation -> `IncarnationIdentity` (alias, not generated)`: `ulong`
- `ToyNetId`: `uint`

#### `SLF3.FACILITY.ANNOUNC_DECONTAMINATION.POST` - `FacilityAnnouncingDecontamination` - `FacilityAnnouncingDecontaminationArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Id`: `int`
- `IsGlobal`: `bool`
- `PhaseFunction`: `SLForge.NextGen.Contracts.PhaseFunctionSnapshot`
- `State`: `SLForge.NextGen.Contracts.DecontaminationState`

**Service needs:** `DecontaminationSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.AUDIO_LOG_PLAYBACK_START.POST` - `AudioLogPlaybackStarted` - `AudioLogPlaybackStartedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** `AudioLogPlaybackStarted`; **EventKind:** none.

- `AudioLogNetId`: `uint`

- Gap: Route exists but `eventKind` is null; the payload binding is unresolved until EventKind/route allocation.

#### `SLF3.FACILITY.BLOOD_PLAC.POST` - `FacilityPlacedBlood` - `FacilityPlacedBloodArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Attacker`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `HitPosition`: `System.Numerics.Vector3`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `RaycastStart`: `System.Numerics.Vector3`

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.BULLET_HOLE_PLAC.POST` - `FacilityPlacedBulletHole` - `FacilityPlacedBulletHoleArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `DecalType`: `SLForge.NextGen.Contracts.DecalPoolType`
- `HitPosition`: `System.Numerics.Vector3`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `RaycastStart`: `System.Numerics.Vector3`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.BUTTON_UNLOCK_WARHEAD.POST` - `FacilityUnlockedWarheadButton` - `FacilityUnlockedWarheadButtonArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.CHANGE_GRENADE_INTO.POST` - `FacilityChangedIntoGrenade` - `FacilityChangedIntoGrenadeArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Grenade`: `SLForge.SDK.Features.Items.PickupSnapshot`
- `Pickup`: `SLForge.SDK.Features.Items.PickupSnapshot`
- `Projectile`: `SLForge.NextGen.Contracts.ProjectileSnapshot`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.DAMAGE_DOOR.POST` - `FacilityDoorDamaged` - `FacilityDoorDamagedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Damage`: `float`
- `DamageType`: `SLForge.NextGen.Contracts.DoorDamageType`
- `Door`: `SLForge.SDK.World.DoorSnapshot`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity?`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.DAMAGE_SHOOT_TARGET.POST` - `FacilityDamagedShootingTarget` - `FacilityDamagedShootingTargetArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `AdminToy`: `SLForge.SDK.World.AdminToySnapshot?`
- `DamageHandler`: `SLForge.NextGen.Contracts.DamageSnapshot`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `ShootingTarget`: `SLForge.NextGen.Contracts.ShootingTargetToySnapshot`
- `Target`: `SLForge.NextGen.Contracts.ShootingTargetSnapshot`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.DAMAGE_WINDOW.POST` - `FacilityDamagedWindow` - `FacilityDamagedWindowArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `DamageHandler`: `SLForge.NextGen.Contracts.DamageSnapshot`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `Window`: `SLForge.NextGen.Contracts.BreakableGlassSnapshot`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.DESTROY_PICKUP.POST` - `FacilityPickupDestroyed` - `FacilityPickupDestroyedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Pickup`: `SLForge.SDK.Features.Items.PickupSnapshot`

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.DOOR_INTERACT.POST` - `DoorInteracted` - `DoorInteractedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** `DoorInteracted`; **EventKind:** `26`.

- `CanOpen`: `bool`
- `ColliderId`: `int`
- `ConnectionId -> `IncarnationIdentity` (alias, not generated)`: `int`
- `Door`: `SLForge.SDK.World.DoorSnapshot`
- `DoorNetId`: `uint`
- `IncarnationIdentity`: `SLForge.SDK.Events.PlayerIncarnationIdentity`
- `NetId -> `IncarnationIdentity` (alias, not generated)`: `uint`
- `Opened`: `bool`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `PlayerId -> `IncarnationIdentity` (alias, not generated)`: `int`
- `PlayerIncarnation -> `IncarnationIdentity` (alias, not generated)`: `ulong`

#### `SLF3.FACILITY.DOOR_INTERACT_KEYCARD_THROW.POST` - `FacilityThrownKeycardInteractedDoor` - `FacilityThrownKeycardInteractedDoorArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Door`: `SLForge.SDK.World.DoorSnapshot`
- `Keycard`: `SLForge.SDK.Features.Items.PickupSnapshot`

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.DOOR_REPAIR.POST` - `FacilityDoorRepaired` - `FacilityDoorRepairedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Door`: `SLForge.SDK.World.DoorSnapshot`
- `RemainingHealth`: `float`

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.ELEVATOR_INTERACT.POST` - `FacilityInteractedElevator` - `FacilityInteractedElevatorArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Elevator`: `SLForge.NextGen.Contracts.ElevatorSnapshot`
- `Panel`: `SLForge.NextGen.Contracts.ElevatorPanelSnapshot`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.ELEVATOR_PICKUP_REMOVE.POST` - `FacilityElevatorPickupRemoved` - `FacilityElevatorPickupRemovedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Elevator`: `SLForge.NextGen.Contracts.ElevatorSnapshot`
- `Pickup`: `SLForge.SDK.Features.Items.PickupSnapshot`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.ELEVATOR_PLAYER_REMOVE.POST` - `FacilityElevatorPlayerRemoved` - `FacilityElevatorPlayerRemovedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Elevator`: `SLForge.NextGen.Contracts.ElevatorSnapshot`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.ELEVATOR_SEQUENCE.POST` - `FacilityElevatorSequencesUpdated` - `FacilityElevatorSequencesUpdatedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Elevator`: `SLForge.NextGen.Contracts.ElevatorSnapshot`
- `Lift`: `SLForge.NextGen.Contracts.ElevatorSnapshot`
- `Sequence`: `SLForge.NextGen.Contracts.ElevatorSequence`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.ELEVATOR_USE.POST` - `ElevatorUsed` - `ElevatorUsedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** `ElevatorUsed`; **EventKind:** `27`.

- `ColliderId`: `int`
- `ConnectionId -> `IncarnationIdentity` (alias, not generated)`: `int`
- `ElevatorNetId`: `uint`
- `IncarnationIdentity`: `SLForge.SDK.Events.PlayerIncarnationIdentity`
- `NetId -> `IncarnationIdentity` (alias, not generated)`: `uint`
- `PlayerId -> `IncarnationIdentity` (alias, not generated)`: `int`
- `PlayerIncarnation -> `IncarnationIdentity` (alias, not generated)`: `ulong`

#### `SLF3.FACILITY.EXPLOD_PROJECTILE.POST` - `FacilityProjectileExploded` - `FacilityProjectileExplodedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Pickup`: `SLForge.SDK.Features.Items.PickupSnapshot?`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity?`
- `Position`: `System.Numerics.Vector3`
- `Projectile`: `SLForge.NextGen.Contracts.ProjectileSnapshot`
- `TimedGrenade`: `SLForge.NextGen.Contracts.ProjectileSnapshot`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.EXPLOSION_SPAWN.POST` - `FacilityExplosionSpawned` - `FacilityExplosionSpawnedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `DestroyDoors`: `bool`
- `ExplosionType`: `SLForge.NextGen.Contracts.ExplosionType`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity?`
- `Position`: `System.Numerics.Vector3`
- `Settings`: `SLForge.NextGen.Contracts.ExplosionGrenadeSettings`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.GENERAT.POST` - `FacilityGenerated` - `FacilityGeneratedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

No fields.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.INTERACT_LEVER_WARHEAD.POST` - `FacilityInteractedWarheadLever` - `FacilityInteractedWarheadLeverArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Enabled`: `bool`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.INTERACT_LOCKER.POST` - `FacilityInteractedLocker` - `FacilityInteractedLockerArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `CanOpen`: `bool`
- `Chamber`: `SLForge.NextGen.Contracts.LockerChamberRef`
- `Locker`: `SLForge.NextGen.Contracts.LockerSnapshot`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `Structure`: `SLForge.NextGen.Contracts.WorldStructureRef`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.INTERACT_SCP330.POST` - `FacilityInteractedScp330` - `FacilityInteractedScp330Args`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `AllowPunishment`: `bool`
- `CandyType`: `SLForge.NextGen.Contracts.CandyKindId`
- `PlaySound`: `bool`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `Uses`: `int`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.INTERACT_SHOOT_TARGET.POST` - `FacilityInteractedShootingTarget` - `FacilityInteractedShootingTargetArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `AdminToy`: `SLForge.SDK.World.AdminToySnapshot?`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `ShootingTarget`: `SLForge.NextGen.Contracts.ShootingTargetToySnapshot`
- `Target`: `SLForge.NextGen.Contracts.ShootingTargetSnapshot`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.INTERACT_TOY.POST` - `FacilityInteractedToy` - `FacilityInteractedToyArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `AdminToy`: `SLForge.SDK.World.AdminToySnapshot?`
- `Interactable`: `SLForge.NextGen.Contracts.InteractableToySnapshot`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.LOCKER_TOGGLE.POST` - `LockerToggled` - `LockerToggledArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** `LockerToggled`; **EventKind:** `28`.

- `Chamber`: `uint`
- `ColliderId`: `int`
- `ConnectionId -> `IncarnationIdentity` (alias, not generated)`: `int`
- `IncarnationIdentity`: `SLForge.SDK.Events.PlayerIncarnationIdentity`
- `LockerNetId`: `uint`
- `NetId -> `IncarnationIdentity` (alias, not generated)`: `uint`
- `Opened`: `bool`
- `PlayerId -> `IncarnationIdentity` (alias, not generated)`: `int`
- `PlayerIncarnation -> `IncarnationIdentity` (alias, not generated)`: `ulong`

#### `SLF3.FACILITY.PICKUP_REMOVE_TOY_WAYPOINT.POST` - `FacilityWaypointToyPickupRemoved` - `FacilityWaypointToyPickupRemovedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Pickup`: `SLForge.SDK.Features.Items.PickupSnapshot`
- `Waypoint`: `SLForge.NextGen.Contracts.WaypointToySnapshot`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.PLAYER_REMOVE_TOY_WAYPOINT.POST` - `FacilityWaypointToyPlayerRemoved` - `FacilityWaypointToyPlayerRemovedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `Waypoint`: `SLForge.NextGen.Contracts.WaypointToySnapshot`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.RAGDOLL_SPAWN.POST` - `FacilitySpawnedRagdoll` - `FacilitySpawnedRagdollArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `DamageHandler`: `SLForge.NextGen.Contracts.DamageSnapshot`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `Ragdoll`: `SLForge.NextGen.Contracts.RagdollSnapshot`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.SHOCK_TESLA.POST` - `TeslaShocked` - `TeslaShockedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** `TeslaShocked`; **EventKind:** `37`.

- `ConnectionId -> `IncarnationIdentity` (alias, not generated)`: `int`
- `IncarnationIdentity`: `SLForge.SDK.Events.PlayerIncarnationIdentity`
- `NetId -> `IncarnationIdentity` (alias, not generated)`: `uint`
- `PlayerId -> `IncarnationIdentity` (alias, not generated)`: `int`
- `PlayerIncarnation -> `IncarnationIdentity` (alias, not generated)`: `ulong`
- `TeslaGateNetId`: `uint`

#### `SLF3.FACILITY.BLAST_CHANGE_DOOR.STATE` - `FacilityBlastDoorChanged` - `FacilityBlastDoorChangedArgs`

**Phase/mutability:** `state` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `BlastDoor`: `SLForge.SDK.World.DoorSnapshot`
- `NewState`: `bool`

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.CHANGE_CHECKPOINT_DOOR_SEQUENCE.STATE` - `FacilityCheckpointDoorSequenceChanged` - `FacilityCheckpointDoorSequenceChangedArgs`

**Phase/mutability:** `state` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `CheckpointDoor`: `SLForge.SDK.World.DoorSnapshot`
- `CurrentSequence`: `SLForge.NextGen.Contracts.CheckpointDoorSequenceState`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.CHANGE_COLOR_ROOM.STATE` - `FacilityRoomColorChanged` - `FacilityRoomColorChangedArgs`

**Phase/mutability:** `state` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `NewState`: `System.Numerics.Vector4`
- `Room`: `SLForge.SDK.World.RoomSnapshot`

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.CHANGE_DECONTAMINATION_PHASE.STATE` - `DecontaminationPhaseChanged` - `DecontaminationPhaseChangedArgs`

**Phase/mutability:** `state` / `read_only`; **cancellable:** no; **route:** `DecontaminationPhaseChanged`; **EventKind:** `38`.

- `Elapsed`: `float`
- `PhaseIndex`: `int`

#### `SLF3.FACILITY.CHANGE_DOOR_LOCK.STATE` - `FacilityDoorLockChanged` - `FacilityDoorLockChangedArgs`

**Phase/mutability:** `state` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Door`: `SLForge.SDK.World.DoorSnapshot`
- `LockReason`: `SLForge.SDK.World.DoorLockReason`
- `PrevLockReason`: `SLForge.SDK.World.DoorLockReason`

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.CHANGE_ELEVATOR_SEQUENCE.STATE` - `FacilityElevatorSequenceChanged` - `FacilityElevatorSequenceChangedArgs`

**Phase/mutability:** `state` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Elevator`: `SLForge.NextGen.Contracts.ElevatorSnapshot`
- `NewSequence`: `SLForge.NextGen.Contracts.ElevatorSequence`
- `OldSequence`: `SLForge.NextGen.Contracts.ElevatorSequence`

**Service needs:** `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.CHANGE_LIGHT_ROOM.STATE` - `FacilityRoomLightChanged` - `FacilityRoomLightChangedArgs`

**Phase/mutability:** `state` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `NewState`: `bool`
- `Room`: `SLForge.SDK.World.RoomSnapshot`

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.CHECK_CONDITION_END_ROUND.STATE` - `FacilityRoundEndingConditionsCheck` - `FacilityRoundEndingConditionsCheckArgs`

**Phase/mutability:** `state` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `CanEnd`: `bool`

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

### generator (17 events)

#### `SLF3.FACILITY.ACTIVATE_GENERATOR.PRE` - `FacilityActivatingGenerator` - `FacilityActivatingGeneratorArgs`

**Phase/mutability:** `pre` / `veto_only`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `Generator`: `SLForge.NextGen.Contracts.GeneratorSnapshot`
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `Structure`: `SLForge.NextGen.Contracts.WorldStructureRef`

**Service needs:** `GeneratorSnapshotRead`, `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.CLOSE_GENERATOR.PRE` - `FacilityClosingGenerator` - `FacilityClosingGeneratorArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `Generator`: `SLForge.NextGen.Contracts.GeneratorSnapshot`
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `PlayDeniedAnimation`: `bool` *
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `Structure`: `SLForge.NextGen.Contracts.WorldStructureRef`

**Service needs:** `GeneratorSnapshotRead`, `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.DEACTIVATE_GENERATOR.PRE` - `FacilityDeactivatingGenerator` - `FacilityDeactivatingGeneratorArgs`

**Phase/mutability:** `pre` / `veto_only`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `Generator`: `SLForge.NextGen.Contracts.GeneratorSnapshot`
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `Structure`: `SLForge.NextGen.Contracts.WorldStructureRef`

**Service needs:** `GeneratorSnapshotRead`, `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.GENERATOR_INTERACT.PRE` - `FacilityInteractingGenerator` - `FacilityInteractingGeneratorArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `ColliderId`: `SLForge.NextGen.Contracts.GeneratorColliderId` *
- `Generator`: `SLForge.NextGen.Contracts.GeneratorSnapshot`
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `Structure`: `SLForge.NextGen.Contracts.WorldStructureRef`

**Service needs:** `GeneratorSnapshotRead`, `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.GENERATOR_OPEN.PRE` - `FacilityOpeningGenerator` - `FacilityOpeningGeneratorArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `Generator`: `SLForge.NextGen.Contracts.GeneratorSnapshot`
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `PlayDeniedAnimation`: `bool` *
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `Structure`: `SLForge.NextGen.Contracts.WorldStructureRef`

**Service needs:** `GeneratorSnapshotRead`, `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.GENERATOR_STOP.PRE` - `FacilityStoppingGenerator` - `FacilityStoppingGeneratorArgs`

**Phase/mutability:** `pre` / `veto_only`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `Generator`: `SLForge.NextGen.Contracts.GeneratorSnapshot`
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`

**Service needs:** `GeneratorSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.GENERATOR_UNLOCK.PRE` - `FacilityUnlockingGenerator` - `FacilityUnlockingGeneratorArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `CanOpen`: `bool` *
- `Generator`: `SLForge.NextGen.Contracts.GeneratorSnapshot`
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `Structure`: `SLForge.NextGen.Contracts.WorldStructureRef`

**Service needs:** `GeneratorSnapshotRead`, `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.ACTIVATE_GENERATOR.POST` - `FacilityActivatedGenerator` - `FacilityActivatedGeneratorArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Generator`: `SLForge.NextGen.Contracts.GeneratorSnapshot`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `Structure`: `SLForge.NextGen.Contracts.WorldStructureRef`

**Service needs:** `GeneratorSnapshotRead`, `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.ACTIVATION_GENERATOR_STOP.POST` - `GeneratorActivationStopped` - `GeneratorActivationStoppedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** `GeneratorActivationStopped`; **EventKind:** `59`.

- `ConnectionId -> `IncarnationIdentity` (alias, not generated)`: `int`
- `GeneratorNetId`: `uint`
- `IncarnationIdentity`: `SLForge.SDK.Events.PlayerIncarnationIdentity`
- `NetId -> `IncarnationIdentity` (alias, not generated)`: `uint`
- `PlayerId -> `IncarnationIdentity` (alias, not generated)`: `int`
- `PlayerIncarnation -> `IncarnationIdentity` (alias, not generated)`: `ulong`
- `ViaCancelButton`: `bool`

#### `SLF3.FACILITY.CLOSE_GENERATOR.POST` - `FacilityClosedGenerator` - `FacilityClosedGeneratorArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Generator`: `SLForge.NextGen.Contracts.GeneratorSnapshot`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `Structure`: `SLForge.NextGen.Contracts.WorldStructureRef`

**Service needs:** `GeneratorSnapshotRead`, `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.DEACTIVATE_GENERATOR.POST` - `FacilityDeactivatedGenerator` - `FacilityDeactivatedGeneratorArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Generator`: `SLForge.NextGen.Contracts.GeneratorSnapshot`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `Structure`: `SLForge.NextGen.Contracts.WorldStructureRef`

**Service needs:** `GeneratorSnapshotRead`, `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.DOOR_GENERATOR_TOGGLE.POST` - `GeneratorDoorToggled` - `GeneratorDoorToggledArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** `GeneratorDoorToggled`; **EventKind:** `58`.

- `ConnectionId -> `IncarnationIdentity` (alias, not generated)`: `int`
- `GeneratorNetId`: `uint`
- `IncarnationIdentity`: `SLForge.SDK.Events.PlayerIncarnationIdentity`
- `NetId -> `IncarnationIdentity` (alias, not generated)`: `uint`
- `Opened`: `bool`
- `PlayerId -> `IncarnationIdentity` (alias, not generated)`: `int`
- `PlayerIncarnation -> `IncarnationIdentity` (alias, not generated)`: `ulong`

#### `SLF3.FACILITY.ENGAGE_GENERATOR.POST` - `GeneratorEngaged` - `GeneratorEngagedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** `GeneratorEngaged`; **EventKind:** `36`.

- `ActorConnectionId`: `int?`
- `ActorIdentity`: `SLForge.SDK.Events.PlayerIncarnationIdentity?`
- `GeneratorNetId`: `uint`

#### `SLF3.FACILITY.GENERATOR_INTERACT.POST` - `FacilityInteractedGenerator` - `FacilityInteractedGeneratorArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `ColliderId`: `SLForge.NextGen.Contracts.GeneratorColliderId`
- `Generator`: `SLForge.NextGen.Contracts.GeneratorSnapshot`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `Structure`: `SLForge.NextGen.Contracts.WorldStructureRef`

**Service needs:** `GeneratorSnapshotRead`, `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.GENERATOR_OPEN.POST` - `FacilityOpenedGenerator` - `FacilityOpenedGeneratorArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Generator`: `SLForge.NextGen.Contracts.GeneratorSnapshot`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `Structure`: `SLForge.NextGen.Contracts.WorldStructureRef`

**Service needs:** `GeneratorSnapshotRead`, `FacilityWorldSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.FACILITY.GENERATOR_START.POST` - `GeneratorStarted` - `GeneratorStartedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** `GeneratorStarted`; **EventKind:** `35`.

- `ColliderId`: `int`
- `ConnectionId -> `IncarnationIdentity` (alias, not generated)`: `int`
- `GeneratorNetId`: `uint`
- `IncarnationIdentity`: `SLForge.SDK.Events.PlayerIncarnationIdentity`
- `NetId -> `IncarnationIdentity` (alias, not generated)`: `uint`
- `PlayerId -> `IncarnationIdentity` (alias, not generated)`: `int`
- `PlayerIncarnation -> `IncarnationIdentity` (alias, not generated)`: `ulong`

#### `SLF3.FACILITY.GENERATOR_UNLOCK.POST` - `GeneratorUnlocked` - `GeneratorUnlockedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** `GeneratorUnlocked`; **EventKind:** `57`.

- `ConnectionId -> `IncarnationIdentity` (alias, not generated)`: `int`
- `Generator`: `SLForge.NextGen.Contracts.GeneratorSnapshot`
- `GeneratorNetId`: `uint`
- `IncarnationIdentity`: `SLForge.SDK.Events.PlayerIncarnationIdentity`
- `NetId -> `IncarnationIdentity` (alias, not generated)`: `uint`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `PlayerId -> `IncarnationIdentity` (alias, not generated)`: `int`
- `PlayerIncarnation -> `IncarnationIdentity` (alias, not generated)`: `ulong`
- `Structure`: `SLForge.NextGen.Contracts.WorldStructureRef`

**Service needs:** `GeneratorSnapshotRead`, `FacilityWorldSnapshotRead`.

### round_flow (28 events)

#### `SLF3.ROUND.ACTIVATE_DEADMAN_SEQUENCE.PRE` - `RoundDeadmanSequenceActivating` - `RoundDeadmanSequenceActivatingArgs`

**Phase/mutability:** `pre` / `veto_only`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ROUND.CHOOS_QUEUE_START_TEAM.PRE` - `RoundChoosingStartTeamQueue` - `RoundChoosingStartTeamQueueArgs`

**Phase/mutability:** `pre` / `veto_only`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `TeamRespawnQueue`: `System.Collections.Generic.IReadOnlyList<SLForge.SDK.Features.Roles.TeamId>`

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ROUND.CONNECTION_OPEN.PRE` - `ConnectionOpening` - `ConnectionOpeningArgs`

**Phase/mutability:** `pre` / `veto_only`; **cancellable:** yes; **route:** `ConnectionOpening`; **EventKind:** `10`.

- `ConnectionId`: `int`
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]

#### `SLF3.ROUND.DECONTAMINATION_LCZ_START.PRE` - `RoundLczDecontaminationStarting` - `RoundLczDecontaminationStartingArgs`

**Phase/mutability:** `pre` / `veto_only`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ROUND.END.PRE` - `RoundRoundEnding` - `RoundRoundEndingArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `ClassList`: `SLForge.NextGen.Contracts.RoundClassListSnapshot` *
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `LeadingTeam`: `SLForge.SDK.Events.RoundWinner` * [resolved type conflict]

**Service needs:** `RoundFlowSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.
- Gap: Field `ClassList` is mutable but is a snapshot/reference value (SLForge.NextGen.Contracts.RoundClassListSnapshot); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.
- Gap: Field `LeadingTeam` is mutable but is a snapshot/reference value (SLForge.SDK.Events.RoundWinner); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.

#### `SLF3.ROUND.GENERAT_MAP.PRE` - `RoundMapGenerating` - `RoundMapGeneratingArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Seed`: `int` *

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ROUND.RESPAWN_SELECT_TEAM.PRE` - `RoundSelectingRespawnTeam` - `RoundSelectingRespawnTeamArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Team`: `SLForge.NextGen.Contracts.SpawnableFaction`
- `Wave`: `SLForge.NextGen.Contracts.TimedWaveSnapshot` *

**Service needs:** `RoundFlowSnapshotRead`, `WaveSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.
- Gap: Field `Wave` is mutable but is a snapshot/reference value (SLForge.NextGen.Contracts.TimedWaveSnapshot); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.

#### `SLF3.ROUND.RESPAWN_TEAM.PRE` - `RoundRespawningTeam` - `RoundRespawningTeamArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `MaximumRespawnAmount`: `int` *
- `NextKnownTeam`: `SLForge.NextGen.Contracts.Faction`
- `Players`: `System.Collections.Generic.IReadOnlyList<SLForge.SDK.Features.Players.PlayerIdentity>`
- `SpawnQueue`: `System.Collections.Generic.IReadOnlyList<SLForge.SDK.Features.Roles.RoleTypeId>` *
- `Wave`: `SLForge.NextGen.Contracts.TimedWaveSnapshot` *

**Service needs:** `RoundFlowSnapshotRead`, `WaveSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.
- Gap: Field `SpawnQueue` is mutable but is a collection value (System.Collections.Generic.IReadOnlyList<SLForge.SDK.Features.Roles.RoleTypeId>); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.
- Gap: Field `Wave` is mutable but is a snapshot/reference value (SLForge.NextGen.Contracts.TimedWaveSnapshot); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.

#### `SLF3.ROUND.RESPAWN_WAVE.PRE` - `RoundWaveRespawning` - `RoundWaveRespawningArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Roles`: `System.Collections.Generic.IReadOnlyDictionary<SLForge.SDK.Features.Players.PlayerIdentity, SLForge.SDK.Features.Roles.RoleTypeId>` *
- `SpawningPlayers`: `System.Collections.Generic.IReadOnlyList<SLForge.SDK.Features.Players.PlayerIdentity>`
- `Wave`: `SLForge.NextGen.Contracts.RespawnWaveSnapshot`

**Service needs:** `WaveSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.
- Gap: Field `Roles` is mutable but is a collection value (System.Collections.Generic.IReadOnlyDictionary<SLForge.SDK.Features.Players.PlayerIdentity, SLForge.SDK.Features.Roles.RoleTypeId>); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.

#### `SLF3.ROUND.SELECT_TEAM_WAVE.PRE` - `RoundWaveTeamSelecting` - `RoundWaveTeamSelectingArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Wave`: `SLForge.NextGen.Contracts.SpawnableWaveSnapshot` *

**Service needs:** `WaveSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.
- Gap: Field `Wave` is mutable but is a snapshot/reference value (SLForge.NextGen.Contracts.SpawnableWaveSnapshot); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.

#### `SLF3.ROUND.START.PRE` - `RoundRoundStarting` - `RoundRoundStartingArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `OriginalTimeLeft`: `int` *
- `PlayerCount`: `int`
- `TimeLeft`: `int` *
- `TopPlayer`: `int` *

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ROUND.CLOSE_CONNECTION.POST` - `ConnectionClosed` - `ConnectionClosedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** `ConnectionClosed`; **EventKind:** `12`.

- `ConnectionId`: `int`

#### `SLF3.ROUND.CONNECTION_OPEN.POST` - `ConnectionOpened` - `ConnectionOpenedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** `ConnectionOpened`; **EventKind:** `11`.

- `ConnectionId`: `int`

#### `SLF3.ROUND.REQUEST_RESTART.POST` - `RoundRestartRequested` - `RoundRestartRequestedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** `RoundRestartRequested`; **EventKind:** `62`.

- `Automatic`: `bool`

#### `SLF3.ROUND.RESPAWN_TEAM.POST` - `RoundRespawnedTeam` - `RoundRespawnedTeamArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Players`: `System.Collections.Generic.IReadOnlyList<SLForge.SDK.Features.Players.PlayerIdentity>`
- `Wave`: `SLForge.NextGen.Contracts.SpawnableWaveSnapshot`

**Service needs:** `WaveSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ROUND.SPAWN_WAVE.POST` - `WaveSpawned` - `WaveSpawnedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** `WaveSpawned`; **EventKind:** `31`.

- `Spawned`: `int`
- `Wave`: `SLForge.SDK.Events.WaveKind`

#### `SLF3.ROUND.ACTIVATE_DEADMAN_SEQUENCE.LIFECYCLE` - `RoundDeadmanSequenceActivated` - `RoundDeadmanSequenceActivatedArgs`

**Phase/mutability:** `lifecycle` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

No fields.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ROUND.ANNOUNC_DECONTAMINATION_LCZ.LIFECYCLE` - `RoundLczDecontaminationAnnounced` - `RoundLczDecontaminationAnnouncedArgs`

**Phase/mutability:** `lifecycle` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Phase`: `int`

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ROUND.DECONTAMINATION_LCZ_START.LIFECYCLE` - `RoundLczDecontaminationStarted` - `RoundLczDecontaminationStartedArgs`

**Phase/mutability:** `lifecycle` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

No fields.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ROUND.END.LIFECYCLE` - `RoundEnded` - `RoundEndedArgs`

**Phase/mutability:** `lifecycle` / `read_only`; **cancellable:** no; **route:** `RoundEnded`; **EventKind:** `30`.

- `ClassList`: `SLForge.NextGen.Contracts.RoundClassListSnapshot`
- `LeadingTeam -> `Winner` (alias, not generated)`: `SLForge.SDK.Events.RoundWinner` [resolved type conflict]
- `ShowRoundSummary`: `bool`
- `ShowSummary -> `ShowRoundSummary` (alias, not generated)`: `bool`
- `TimeToRestart`: `int`
- `Winner`: `SLForge.SDK.Events.RoundWinner`

**Service needs:** `RoundFlowSnapshotRead`.

#### `SLF3.ROUND.ENTER_PLAYER_WAIT.LIFECYCLE` - `WaitingForPlayersEntered` - `WaitingForPlayersEnteredArgs`

**Phase/mutability:** `lifecycle` / `read_only`; **cancellable:** no; **route:** `WaitingForPlayersEntered`; **EventKind:** none.

- `SceneId`: `ulong`

- Gap: Route exists but `eventKind` is null; the payload binding is unresolved until EventKind/route allocation.

#### `SLF3.ROUND.GENERAT_MAP.LIFECYCLE` - `RoundMapGenerated` - `RoundMapGeneratedArgs`

**Phase/mutability:** `lifecycle` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Seed`: `int`

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ROUND.PLAYER_WAIT.LIFECYCLE` - `RoundWaitingForPlayers` - `RoundWaitingForPlayersArgs`

**Phase/mutability:** `lifecycle` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

No fields.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ROUND.RESPAWN_WAVE.LIFECYCLE` - `RoundWaveRespawned` - `RoundWaveRespawnedArgs`

**Phase/mutability:** `lifecycle` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Players`: `System.Collections.Generic.IReadOnlyList<SLForge.SDK.Features.Players.PlayerIdentity>`
- `Wave`: `SLForge.NextGen.Contracts.RespawnWaveSnapshot`

**Service needs:** `WaveSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ROUND.RESTART.LIFECYCLE` - `RoundRestarted` - `RoundRestartedArgs`

**Phase/mutability:** `lifecycle` / `read_only`; **cancellable:** no; **route:** `RoundRestarted`; **EventKind:** `63`.

No fields.

#### `SLF3.ROUND.SELECT_TEAM_WAVE.LIFECYCLE` - `RoundWaveTeamSelected` - `RoundWaveTeamSelectedArgs`

**Phase/mutability:** `lifecycle` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Wave`: `SLForge.NextGen.Contracts.RespawnWaveSnapshot`

**Service needs:** `WaveSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ROUND.SHUTDOWN.LIFECYCLE` - `RoundShutdown` - `RoundShutdownArgs`

**Phase/mutability:** `lifecycle` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

No fields.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ROUND.START.LIFECYCLE` - `RoundStarted` - `RoundStartedArgs`

**Phase/mutability:** `lifecycle` / `read_only`; **cancellable:** no; **route:** `RoundStarted`; **EventKind:** `29`.

- `PlayersSpawned`: `int`

### server_admin (23 events)

#### `SLF3.ADMIN.ADD_NAME_UNIT.PRE` - `ServerAddingUnitName` - `ServerAddingUnitNameArgs`

**Phase/mutability:** `pre` / `veto_only`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `UnitNamingRule`: `SLForge.NextGen.Contracts.UnitNamingRuleSnapshot`

**Service needs:** `AdminSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ADMIN.BAN.PRE` - `ServerBanUpdating` - `ServerBanUpdatingArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `BanDetails`: `SLForge.NextGen.Contracts.BanDetailsSnapshot` *
- `BanType`: `SLForge.NextGen.Contracts.BanType` *
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `OldBanDetails`: `SLForge.NextGen.Contracts.BanDetailsSnapshot`

**Service needs:** `AdminSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.
- Gap: Field `BanDetails` is mutable but is a snapshot/reference value (SLForge.NextGen.Contracts.BanDetailsSnapshot); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.

#### `SLF3.ADMIN.BAN_ISSUE.PRE` - `ServerBanIssuing` - `ServerBanIssuingArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `BanDetails`: `SLForge.NextGen.Contracts.BanDetailsSnapshot` *
- `BanType`: `SLForge.NextGen.Contracts.BanType` *
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]

**Service needs:** `AdminSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.
- Gap: Field `BanDetails` is mutable but is a snapshot/reference value (SLForge.NextGen.Contracts.BanDetailsSnapshot); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.

#### `SLF3.ADMIN.BAN_REVOKE.PRE` - `ServerBanRevoking` - `ServerBanRevokingArgs`

**Phase/mutability:** `pre` / `veto_only`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `BanDetails`: `SLForge.NextGen.Contracts.BanDetailsSnapshot`
- `BanType`: `SLForge.NextGen.Contracts.BanType`
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]

**Service needs:** `AdminSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ADMIN.CHAT_SEND.PRE` - `ServerSendingAdminChat` - `ServerSendingAdminChatArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Message`: `string` *
- `Sender`: `SLForge.NextGen.Contracts.CommandSenderRef`

**Service needs:** `AdminSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ADMIN.CHEATER_REPORT.PRE` - `ServerReportingCheater` - `ServerReportingCheaterArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `Reason`: `string` *
- `ServerPort`: `int`
- `Target`: `SLForge.SDK.Features.Players.PlayerIdentity`

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ADMIN.COMMAND_EXECUTE.PRE` - `ServerCommandExecuting` - `ServerCommandExecutingArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `Arguments`: `System.Collections.Generic.IReadOnlyList<string>` *
- `Command`: `SLForge.NextGen.Contracts.CommandRef` *
- `CommandFound`: `bool`
- `CommandName`: `string`
- `CommandType`: `SLForge.NextGen.Contracts.CommandType`
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Sender`: `SLForge.NextGen.Contracts.CommandSenderRef` *

**Service needs:** `AdminSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.
- Gap: Field `Arguments` is mutable but is a collection value (System.Collections.Generic.IReadOnlyList<string>); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.
- Gap: Field `Command` is mutable but is a snapshot/reference value (SLForge.NextGen.Contracts.CommandRef); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.
- Gap: Field `Sender` is mutable but is a snapshot/reference value (SLForge.NextGen.Contracts.CommandSenderRef); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.

#### `SLF3.ADMIN.COMPLETE_OBJECTIVE.PRE` - `ServerCompletingObjective` - `ServerCompletingObjectiveArgs`

**Phase/mutability:** `pre` / `veto_only`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Objective`: `SLForge.NextGen.Contracts.ObjectiveRef`

**Service needs:** `AdminSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ADMIN.LOCAL_REPORT.PRE` - `ServerLocalReporting` - `ServerLocalReportingArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `Reason`: `string` *
- `Target`: `SLForge.SDK.Features.Players.PlayerIdentity`

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ADMIN.UNBANN.PRE` - `ServerUnbanning` - `ServerUnbanningArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `BanType`: `SLForge.NextGen.Contracts.BanType`
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `TargetId`: `string` *

**Service needs:** `AdminSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ADMIN.BAN_ISSUE.POST` - `ServerBanIssued` - `ServerBanIssuedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `BanDetails`: `SLForge.NextGen.Contracts.BanDetailsSnapshot`
- `BanType`: `SLForge.NextGen.Contracts.BanType`

**Service needs:** `AdminSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ADMIN.BAN_REVOKE.POST` - `ServerBanRevoked` - `ServerBanRevokedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `BanDetails`: `SLForge.NextGen.Contracts.BanDetailsSnapshot`
- `BanType`: `SLForge.NextGen.Contracts.BanType`

**Service needs:** `AdminSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ADMIN.CHAT_SEND.POST` - `ServerSentAdminChat` - `ServerSentAdminChatArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Message`: `string`
- `Sender`: `SLForge.NextGen.Contracts.CommandSenderRef`

**Service needs:** `AdminSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ADMIN.COMMAND_EXECUTE.POST` - `ServerCommandExecuted` - `ServerCommandExecutedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Arguments`: `System.Collections.Generic.IReadOnlyList<string>`
- `Command`: `SLForge.NextGen.Contracts.CommandRef`
- `CommandName`: `string`
- `CommandType`: `SLForge.NextGen.Contracts.CommandType`
- `ExecutedSuccessfully`: `bool`
- `Response`: `string`
- `Sender`: `SLForge.NextGen.Contracts.CommandSenderRef?`

**Service needs:** `AdminSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ADMIN.CONFIG_RELOAD.POST` - `ServerReloadedConfigs` - `ServerReloadedConfigsArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

No fields.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ADMIN.GAMEPLAY_RELOAD.POST` - `ServerReloadedGameplay` - `ServerReloadedGameplayArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

No fields.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ADMIN.PERMISSION_RELOAD.POST` - `ServerReloadedPermissions` - `ServerReloadedPermissionsArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

No fields.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ADMIN.PLUGIN_RELOAD.POST` - `ServerReloadedPlugins` - `ServerReloadedPluginsArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

No fields.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ADMIN.RA_RELOAD.POST` - `ServerReloadedRA` - `ServerReloadedRAArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

No fields.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ADMIN.RELOAD_TRANSLATION.POST` - `ServerReloadedTranslations` - `ServerReloadedTranslationsArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

No fields.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ADMIN.UNBANN.POST` - `ServerUnbanned` - `ServerUnbannedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `BanType`: `SLForge.NextGen.Contracts.BanType`
- `TargetId`: `string`

**Service needs:** `AdminSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ADMIN.BAN.STATE` - `ServerBanUpdated` - `ServerBanUpdatedArgs`

**Phase/mutability:** `state` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `BanDetails`: `SLForge.NextGen.Contracts.BanDetailsSnapshot`
- `BanType`: `SLForge.NextGen.Contracts.BanType`
- `OldBanDetails`: `SLForge.NextGen.Contracts.BanDetailsSnapshot`

**Service needs:** `AdminSnapshotRead`.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.ADMIN.ALL_PLAYER_SPAWN.LIFECYCLE` - `ServerAllPlayersSpawned` - `ServerAllPlayersSpawnedArgs`

**Phase/mutability:** `lifecycle` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

No fields.

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

### warhead (12 events)

#### `SLF3.WARHEAD.ACTIVATE_PANEL.PRE` - `WarheadActivatingWarheadPanel` - `WarheadActivatingWarheadPanelArgs`

**Phase/mutability:** `pre` / `veto_only`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.WARHEAD.CHANGE_LEVER_STATUS.PRE` - `WarheadChangingLeverStatus` - `WarheadChangingLeverStatusArgs`

**Phase/mutability:** `pre` / `veto_only`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `CurrentState`: `bool`
- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.WARHEAD.DEADMAN_INITIAT_SWITCH.PRE` - `WarheadDeadmanSwitchInitiating` - `WarheadDeadmanSwitchInitiatingArgs`

**Phase/mutability:** `pre` / `veto_only`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

#### `SLF3.WARHEAD.DETONATE.PRE` - `WarheadDetonating` - `WarheadDetonatingArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity` *

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.
- Gap: Field `Player` is mutable but is a snapshot/reference value (SLForge.SDK.Features.Players.PlayerIdentity); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.

#### `SLF3.WARHEAD.START.PRE` - `WarheadStarting` - `WarheadStartingArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `IsAllowed`: `bool` * [cancellation-control]
- `IsAuto -> `Automatic``: `bool` *
- `IsAutomatic -> `Automatic` (alias, not generated)`: `bool` *
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity` *
- `SuppressSubtitles`: `bool` *
- `WarheadState`: `SLForge.SDK.World.WarheadSnapshot` *

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.
- Gap: Field `Player` is mutable but is a snapshot/reference value (SLForge.SDK.Features.Players.PlayerIdentity); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.
- Gap: Field `WarheadState` is mutable but is a snapshot/reference value (SLForge.SDK.World.WarheadSnapshot); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.

#### `SLF3.WARHEAD.STOP.PRE` - `WarheadStopping` - `WarheadStoppingArgs`

**Phase/mutability:** `pre` / `pre_proposal`; **cancellable:** yes; **route:** none; **EventKind:** none.

- `IsAllowed`: `bool` * [cancellation-control]
- `IsCancelled`: `bool` [cancellation-control] [stored read-only; ADR-WP0-05]
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity` *
- `WarheadState`: `SLForge.SDK.World.WarheadSnapshot` *

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.
- Gap: Field `Player` is mutable but is a snapshot/reference value (SLForge.SDK.Features.Players.PlayerIdentity); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.
- Gap: Field `WarheadState` is mutable but is a snapshot/reference value (SLForge.SDK.World.WarheadSnapshot); nested mutation semantics are not defined by an immutable snapshot. Resolve as field replacement or expose a draft DTO.

#### `SLF3.WARHEAD.CANCEL.POST` - `WarheadCancelled` - `WarheadCancelledArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** `WarheadCancelled`; **EventKind:** `50`.

- `ActorConnectionId`: `int?`
- `ActorIdentity`: `SLForge.SDK.Events.PlayerIncarnationIdentity?`

#### `SLF3.WARHEAD.DETONATE.POST` - `WarheadDetonated` - `WarheadDetonatedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** `WarheadDetonated`; **EventKind:** `33`.

- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`

#### `SLF3.WARHEAD.LEVER_TOGGLE.POST` - `WarheadLeverToggled` - `WarheadLeverToggledArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** `WarheadLeverToggled`; **EventKind:** `56`.

- `ConnectionId -> `IncarnationIdentity` (alias, not generated)`: `int`
- `Enabled`: `bool`
- `IncarnationIdentity`: `SLForge.SDK.Events.PlayerIncarnationIdentity`
- `NetId -> `IncarnationIdentity` (alias, not generated)`: `uint`
- `PanelNetId`: `uint`
- `PlayerId -> `IncarnationIdentity` (alias, not generated)`: `int`
- `PlayerIncarnation -> `IncarnationIdentity` (alias, not generated)`: `ulong`

#### `SLF3.WARHEAD.PANEL_UNLOCK.POST` - `WarheadPanelUnlocked` - `WarheadPanelUnlockedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** `WarheadPanelUnlocked`; **EventKind:** `69`.

- `ConnectionId -> `IncarnationIdentity` (alias, not generated)`: `int`
- `IncarnationIdentity`: `SLForge.SDK.Events.PlayerIncarnationIdentity`
- `NetId -> `IncarnationIdentity` (alias, not generated)`: `uint`
- `PanelNetId`: `uint`
- `PlayerId -> `IncarnationIdentity` (alias, not generated)`: `int`
- `PlayerIncarnation -> `IncarnationIdentity` (alias, not generated)`: `ulong`

#### `SLF3.WARHEAD.START.POST` - `WarheadStarted` - `WarheadStartedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** `WarheadStarted`; **EventKind:** `32`.

- `Automatic`: `bool`
- `IsAutomatic -> `Automatic` (alias, not generated)`: `bool`
- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `SuppressSubtitles`: `bool`
- `WarheadState`: `SLForge.SDK.World.WarheadSnapshot`

#### `SLF3.WARHEAD.STOP.POST` - `WarheadStopped` - `WarheadStoppedArgs`

**Phase/mutability:** `post` / `read_only`; **cancellable:** no; **route:** none; **EventKind:** none.

- `Player`: `SLForge.SDK.Features.Players.PlayerIdentity`
- `WarheadState`: `SLForge.SDK.World.WarheadSnapshot`

- Gap: No native ingress route: `route` is null in events.v3; this payload cannot be delivered without a new route.

## Aggregate gaps and blockers

1. The contracts project is currently BCL-only and has no reference to SLForge.SDK. Reusing SDK value types in generated payloads needs a project-reference/topology decision (or generated mirrors) owned by A2.
2. No typed NextGen service exists to produce the new snapshots/refs; existing `Warhead.TryRead` is a read API only, not an event feed.
3. New DTO/enum shapes must be verified against the matching 15.0 source types; this proposal intentionally leaves their fields open.
4. Enum values for Faction, SpawnableFaction, BanType, CommandType, GeneratorColliderId, ElevatorSequence, CheckpointDoorSequenceState, ExplosionType, DecalPoolType, DoorDamageType, CandyKindId, DecontaminationState, and SpawnableRoomConnectorType are not inventoried here.
5. Mutable snapshot-valued fields need a decision between replaceable field value and a draft DTO for nested mutation; immutable snapshots do not express nested mutation.
6. 134 of 160 events have no native ingress route; two route-backed events have no EventKind.
7. Stable handle scope/reuse across world/round generations is not defined for new refs; a world-generation and round-epoch delivery context is still needed.
8. `PlayerIdentity` has no incarnation; for post/state/lifecycle payloads that could outlive a reconnect, the actor identity must use `PlayerIncarnationIdentity` or an explicit additional field.
9. The 11 post events that carry both `IncarnationIdentity` and four decomposed fields need the alias policy accepted before ABI freeze.
10. No implementation, build, or runtime check has been run for any proposal in this document; S4-01 and the runtime gates remain untouched.

## Handoff and non-actions

- No source, generated, runtime, manifest, or acceptance file was modified by this task.
- This proposal must not be implemented before the S4-01 runtime gate and the existing Stage 5 plan allow it.
- A2 (`contracts-codegen`) owns the final WP-0 schema/type decisions and the contracts-to-SDK reference/topology choice.
- Runtime labels remain NOT RUN.
