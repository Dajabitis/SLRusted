# SCP-079 audit — SCP:SL 14.2.9

Source of truth: decompiled Dedicated Server 14.2.9 `Assembly-CSharp.dll`
(`C:\Program Files (x86)\Steam\steamapps\common\SCP Secret Laboratory Dedicated Server`),
the extracted assets (`data/world`, regenerated locally) and `data/schema/schema.json`.
Client-side behaviour cross-checked against the 14.2.8 decompilation only where the server
classes leave the wire contract implicit. Nothing here is taken from wikis or memory.

`Scp079CameraToy` (AdminToys) is **not** the facility camera system: it is an admin-spawned
`Scp079InteractableBase` that joins the same `SyncId` space after the map's instances
(`docs/admin-toys-audit.md`). The facility cameras live inside room prefabs.

## 1. Role class

`PlayerRoles.PlayableScps.Scp079.Scp079Role : PlayerRoleBase` (not `FpcStandardScp`).

- Interfaces: `ISubroutinedRole, ISpectatableRole, ISpawnableScp, ITeslaControllerRole,
  IAdvancedCameraController, ICameraController, IVoiceRole, IAvatarRole, IHudScp,
  IAmbientLightRole, IAFKRole, IDoorPermissionProvider`. No `IFpcRole`, no `IHealthbarRole`,
  no ragdoll, no inventory.
- `RoleTypeId.Scp079` (7), `Team.SCPs`, `RoleColor = Color.red`.
- `SpawnObject`: adds to `ActiveInstances` and parks the hub transform at `Vector3.up * 6000`
  — there is no body to simulate; the client renders through `Scp079SpectatableModule`
  (`CameraPosition`/`CameraRotation` come from the current camera's `CameraAnchor`).
- `RoleSyncInfo`: `Scp079Role` implements neither `IPublicSpawnDataWriter` nor
  `IPrivateSpawnDataWriter` → **the role sync is just netId + role byte, no payload**.
- `GetSpawnChance(alreadySpawned)`: `count != 0 && !contains(Scp096) ? count : 0`
  (already ported in `scp_spawner.rs`).
- `GetPermissions(DoorVariant) = DoorPermissionFlags.All` — 079 opens any door it can act on.
- `IsInIdleRange(TeslaGate)`: `cam.Position.CompareCoords(gate.Position)` — grid-cell
  equality (`RoomUtils.PositionToCoords`, GridScale (15, 100, 15)), not distance 0.
- AFK: current camera position unchanged between checks.
- Death: `Scp079Role` has no health; it dies only via `DealDamage` with a kill handler
  (recontainment, admin kill). `KillPlayer` → Spectator with the death screen like anyone.

## 2. Subroutines (SyncIndex = index in `SubroutineManagerModule.AllSubroutines` + 1)

All role networking goes through `PlayerRoles.Subroutines.SubroutineMessage`
(already ported: `subroutines.rs`): `[u8 syncIndex][playerId][i8 role][len u8 (+u16 if 255)][payload]`.
`SubroutineBase.ServerSendRpc(toAll)` → `SendToReady`; targeted variants send to specific hubs.
The subroutine list and every serialized field come from the role prefab (`roles.json`,
extractor `roles.py` — `Scp079Role` was missing from `SCP_ROLE_SCRIPTS`, added by this change).

Server-side classes and their command/RPC payloads (all after the base, which writes nothing):

| Class | Cmd (client→server) | RPC (server→client) |
|---|---|---|
| `Scp079CurrentCameraSync` | `byte ClientSwitchState` + `ushort camId` | `byte state`; if None: `ushort currentCamId` + `byte Scp079HudTranslation error`; else `ushort requestedCamId` |
| `Scp079CameraRotationSync` | `ushort camId` + `ushort vert16` + `ushort horiz16` + `byte zoom8` | same layout |
| `Scp079TierManager` | — | `ushort totalExp` + queued `(ushort amount, byte reason, RoleType subject)*` |
| `Scp079AuxManager` | — | `ushort aux` (floored, only when the floored value changed) |
| `Scp079DoorStateChanger` | `uint doorNetId` | empty (confirmation sound) |
| `Scp079DoorLockChanger` | `uint doorNetId` | `AbilityCooldown` (2×f64: nextUse, initialTime) + `NetworkBehaviour lockedDoor` (netId+componentIndex) |
| `Scp079DoorLockReleaser` | empty | empty |
| `Scp079LockdownRoomAbility` | empty | `f64 nextUseTime` + `bool lockdownInEffect` |
| `Scp079BlackoutRoomAbility` | empty | `NetworkBehaviour controller` + `byte count` + count×(`uint netId`, `f64 cooldownEnd`) |
| `Scp079BlackoutZoneAbility` | `byte zone` | `byte zone` + `AbilityCooldown` |
| `Scp079ElevatorStateChanger` | `byte ElevatorGroup` | empty |
| `Scp079TeslaAbility` | empty | `f64 nextUseTime` |
| `Scp079PingAbility` | `byte processorIndex` + `RelativePosition` + `Vector3 normal` | same layout |
| `Scp079LostSignalHandler` | — | `f64 recoveryTime` |
| `Scp079SpeakerAbility` | — (AltVoiceChat key is local) | `bool isUsingSpeaker` |
| `Scp079MapToggler` | `bool open` **or** `Vector3 mapSync` (pan x, pan y, zoom) while open (sent every LateUpdate) | `bool open` (+ `Vector3 mapSync` when open) |
| `Scp079ScannerMenuToggler` | `bool open` | `bool open` |
| `Scp079ScannerZoneSelector` | `bool[6]` (FacilityZone count) | `bool[6]` |
| `Scp079ScannerTeamFilterSelector` | `bool[N]` (N = `_availableFilters.Length`) | `bool[N]` |
| `Scp079ScannerTracker` | — | `byte TrackerMessage` + payload (see §8) |
| Directional/forward/overcon/map camera selectors | — (they call `CurrentCameraSync.ClientSwitchTo`) | — |

`AbilityCooldown.WriteCooldown` writes `nextUse` then `initialTime` (both f64) — matches
`subroutines.rs::AbilityCooldown::write`.

`WriteNetworkBehaviour` = `uint netId` + `byte componentIndex` (0/0 for null).

### Camera switch rules (`Scp079CurrentCameraSync`)

- Constants: `CostPerMeter 0.16`, `CostPerFloor 5`, `CostPerZone 10`, `CostPerSkippedZone 20`,
  floor height 60, same-room switch duration 0.1 s, zone switch 0.98 s (client-side pacing).
- `ZoneQueue = [Surface, Entrance, HeavyContainment, LightContainment]`.
- `GetSwitchCost(target)`: `horizontal = ceil(distIgnoreY * 0.16)`; base = horizontal, or 5
  when |Δy| ≥ 60. Same zone: 0 when same room or adjacent `MainCoords`
  (sqrMagnitude ≤ 1) and same floor; else base (+horizontal again when cross-floor
  non-adjacent). Cross-zone: base + 10 + 20 × (|zoneIndex diff| − 1).
- `ServerProcessCmd`: state != None → rebroadcast to spectators only (client pacing echo).
  Unknown cam id → error `InvalidCamera`(9); cost > aux → `NotEnoughAux`(6); lost signal →
  `SignalLost`(36); success → subtract cost, set camera, RPC to all. Default error value is
  `Zoom`(0) which means "no error".
- Default camera: first `Scp079Camera` in room `RoomName.Hcz079` with label
  `"079 CONT CHAMBER"` (case-insensitive), else the first registered camera.
- Setting a camera marks it `IsActive` (online material client-side) and calls
  `SpawnablesDistributorBase.ServerSpawnForAllDoor` for every door of the camera's room
  (deferred item/structure spawn — already handled by `Distribution` on door open; the
  camera-based trigger is an additional wake-up).
- `ReferenceHub.OnPlayerAdded` → RPC to the new hub (late join).

### Camera rotation sync

- Client sends at 15 Hz (`ClientSendRate 15`): cam id + compressed axes. Server accepts only
  when the id equals the current camera and signal is not lost, applies axes, rebroadcasts
  to all. Spectators and other clients lerp toward the target.
- Compression (`CameraAxisBase`): `round(InverseLerp(min, max, value) * 65535)` for rotation
  axes (u16), `* 255` for zoom (u8); decompression is `Lerp(min, max, v/max)`.
  `TargetValue = Clamp(value % 360, min, max)`.
- Per-camera serialized `VerticalAxis/HorizontalAxis/ZoomAxis` carry `_constraints` (Vector2)
  and the pivot initial rotation; initial axis targets come from the pivot's local Euler
  angles normalized into the constraint range (rotation axes), zoom starts at 0.

## 3. Interactable registry (`Scp079InteractableBase`)

- Facility cameras and speakers are plain MonoBehaviours inside room prefabs (verified in
  assets: 286 `Scp079Camera` + 235 `Scp079Speaker` in sharedassets2, all rooted in room
  prefabs, including holiday variants; none in connectors or elevator chambers).
- `RegisterIds` runs at `MapGenerationPhase.ParentRoomRegistration`: all active instances
  are insertion-sorted by world position, comparing x, then y, then z
  (`Mathf.Approximately` for equality; exact duplicate positions throw). `SyncId` = 1-based
  index in that order. Toys appended after (`InstancesCount` + 1...).
- `TryGetInteractable(id)`: 0 or > count or map not generated → null.
- `Scp079Camera` serialized fields: `IsMain`, `Label`, `VerticalAxis`, `HorizontalAxis`,
  `ZoomAxis`, `CameraAnchor`, `IsToy`. Position = the component's transform.
- `Scp079Speaker`: position only; `TryGetSpeaker(cam)` = nearest speaker in the camera's room.
- Room assignment: `transform.position.TryGetRoom()` (grid cell, then 15 m raycasts).

## 4. Aux power (`Scp079AuxManager`)

- Serialized `_regenerationPerTier[]`, `_maxPerTier[]` (values in the role prefab; extracted).
- `CurrentAux` clamped to `[0, MaxAux(tier)]`; spawn sets `_maxPerTier[0]`.
- Regen per frame: `Time.deltaTime * regen[tier] * Π ability.AuxRegenMultiplier`:
  - `Scp079DoorLockChanger`: 0 while a door is locked by 079, else 1.
  - `Scp079LockdownRoomAbility`: `_regenerationPerTier[min(tier, len-1)]` while lockdown
    active, else 1.
  - `Scp079SpeakerAbility`: `_regenMultiplier` while transmitting on Proximity, else 1.
  - `Scp079ScannerZoneSelector`: `1 / (1 << selectedZones)`.
- Sync: RPC only to owner + its spectators, only when the floored value changed.
- Lost signal forces aux to 0 every frame.
- On any player becoming Spectator: send current aux to that hub.

## 5. XP / tiers (`Scp079TierManager`)

- Serialized `_levelupThresholds[]` (relative); `AbsoluteThresholds` = prefix sums.
- `TotalExp` setter recomputes tier = count of thresholds passed; `AccessTierLevel` = index+1.
- `ServerGrantExperience(amount, reason, subject)` queues a notification and adds exp;
  RPC to all: `ushort totalExp` + queue of `(ushort amount, byte reason, i8 subjectRole)`.
- `OnPlayerAdded` → RPC (late join). Spawn resets `TotalExp = 0`.
- `Scp079HudTranslation` enum (byte on the wire) — full list in the decompiled
  `Scp079HudTranslation.cs`; notable: Zoom=0, NotEnoughAux=6, InvalidCamera=9, SignalLost=36,
  ExpGainAdminCommand=45, ExpGainTerminationAssist=46, Direct=47, Witness=48,
  BlockingHuman=49, TeammateProtection=50, HidStopped=51.
- RA commands: `addexperience` (`addexp`, `add079exp`, `addxp`) grants with reason
  ExpGainAdminCommand; `setexperience` (`setexp`, `set079exp`, `setxp`, `exp`) sets TotalExp.
  Both take `%player% value`, permission PlayersManagement.

## 6. Facility abilities

### Door open/close (`Scp079DoorStateChanger`, key Shoot)

- Serialized `_defaultCost`, `_doorCostsheet[] {DoorPermissionFlags Perm, int Cost}`.
- Cost = max(default, every entry whose Perm ⊆ door.RequiredPermissions); closing the door
  currently locked by 079 adds `LockClosedDoorCost − LockOpenDoorCost`.
- `ValidateAction` (shared): door must be in the camera's room (`door.Rooms` contains it);
  `INonInteractableDoor.IgnoreLockdowns` doors are invisible to 079; Warhead/Isolation locks
  block; destroyed doors block; `DoorLockUtils.GetMode`: ScpOverride (Regular079/Lockdown079)
  allows everything; else Opened needs CanOpen, Closed needs CanClose, Locked needs
  mode != FullLock and not a CheckpointDoor, Unlocked always.
- Server: `door.ServerInteract(hub, 0)` with 079's All permissions; on state change:
  `RewardManager.MarkRooms`, aux -= cost, RPC to all (confirmation sound).
- `HumanBlockingRewards` / `TeammateProtectionRewards` hook every 079 door interaction.

### Door lock (`Scp079DoorLockChanger`, key Scp079LockDoor)

- Serialized: `_costMaxAuxPercent`, `_costRounding`, `_cooldownBaseline`,
  `_cooldownPerTimeLocked`, `_lockCostPerSec`, `_lockCostPow`, `_minTierIndex`,
  `LockOpenDoorCost`.
- `LockClosedDoorCost = trunc(MaxAux * pct)` then `+ (value % rounding)` (quirk: adds the
  remainder, not rounds up).
- One locked door at a time (`Regular079` lock). Locking: tier ≥ min, ValidateAction(Locked),
  no other lock/lockdown, cooldown ready. Aux -= cost (closed door: closed cost; open door:
  `LockOpenDoorCost`). Unlock is free.
- While locked and door closed: aux drains `(elapsedClosed * _lockCostPerSec)^_lockCostPow`
  per second; aux regen × 0. At aux ≤ 0 or invalid door → auto unlock.
- Unlock cooldown: `_cooldownBaseline + closedSeconds * _cooldownPerTimeLocked`.
- RPC: AbilityCooldown + locked door NetworkBehaviour. Lost signal force-unlocks.

### Room lockdown (`Scp079LockdownRoomAbility`, key Scp079Lockdown)

- Serialized: `_minimalTierIndex`, `_regenerationPerTier[]`, `_lockdownDuration`,
  `_cooldown`, `_cost`, `_minStateToClose`.
- On trigger: tier/cooldown/aux checks + at least one valid door in the camera's room;
  aux -= cost; `nextUseTime = now + duration + cooldown`; every frame locks each valid door
  with `Lockdown079` once its animation state < `_minStateToClose` (closing first);
  releases all at duration end, then cooldown continues. Aux regen scaled per tier while
  active. Regular079 lock on the same door is released first.
- RPC: `f64 nextUseTime`, `bool inEffect` (start/end sound).

### Room blackout (`Scp079BlackoutRoomAbility`, key Scp079Blackout)

- Serialized: `_capacityPerTier[]`, `_blackoutDuration`, `_cooldown`, `_cost`, `_surfaceCost`.
- Controller = `RoomLightController` in the camera's room within |Δy| ≤ 50 of the camera.
- Checks: capacity(tier) > rooms currently on cooldown; controller exists, lights enabled,
  room not on cooldown; aux ≥ cost (surface cost when camera zone is Surface).
- Effect: `ServerFlickerLights(_blackoutDuration)`, per-room cooldown `_cooldown`,
  `MarkRoom`. RPC: controller behaviour + full cooldown map (netId → f64 end).

### Zone blackout (`Scp079BlackoutZoneAbility`, key Shoot on the map icon)

- Serialized: `_cost`, `_duration`, `_cooldown`, `_minTierIndex`, `_availableZones[]`.
- Requires map open, unlocked tier, zone in list, cooldown ready, aux. Flickers every
  controller in the zone. RPC: zone byte + AbilityCooldown.

### Elevator (`Scp079ElevatorStateChanger`, key Shoot)

- Serialized `_cost`. Cmd carries `ElevatorGroup` byte. Server: aux ≥ cost, chamber
  `IsReadyForUserInput`, at least one floor door unlocked, and a floor door of the group in
  the camera's room; `ServerSetDestination(NextLevel, allowQueueing: false)`, aux -= cost,
  MarkRooms of every floor door, RPC to owner only.

### Tesla (`Scp079TeslaAbility`, key Shoot)

- Serialized `_cost`, `_cooldown`. Gate found by `cam.Position.CompareCoords(gate.position)`
  (grid cell equality). Aux ≥ cost and cooldown ready → `RpcInstantBurst`, MarkRoom,
  aux -= cost, `nextUseTime = now + cooldown`; RPC (f64) to owner only.

### Ping (`Scp079PingAbility`, key Scp079PingLocation)

- Serialized `_cost`, `_instantCooldown`, `_groupCooldown`, `_groupSize` → `RateLimiter`
  (instant cooldown + sliding window of groupSize inputs per groupCooldown).
- Processors (index order): Generator(range 90), Projectile(60), MicroHid(60), Human(60),
  Elevator(60), Door(60), Default(60).
- Cmd/RPC: `byte index` + RelativePosition + Vector3 normal. Server validates index < 7,
  aux, rate; RPC goes to FPC SCPs within processor range of the point, all non-FPC SCPs,
  and spectators. Aux -= cost.

### Lost signal (`Scp079LostSignalHandler`)

- Serialized `_ghostlightLockoutDuration`. `Scp2176Projectile.OnServerShattered` in the
  camera's room (and not god mode) → `ServerLoseSignal(duration)` (0 when already lost).
- While lost: aux forced 0, camera inactive, all abilities refuse. RPC: f64 recoveryTime.

### Speaker (`Scp079SpeakerAbility`)

- Serialized `_regenMultiplier`. Alt voice key transmits on **Proximity** from the nearest
  speaker in the camera's room (`Scp079VoiceModule : StandardScpVoiceModule`, primary key =
  ScpChat). `CanTransmit = !lost`. While transmitting: aux regen × multiplier.
- RPC: bool isUsingSpeaker (to all, on change).
- 079 as listener: `CheckProximity` = distance(camera position, speaker position) ≤ 110.

## 7. Rewards (`Scp079RewardManager` + static reward classes)

- `MarkRoom(s)`: room → time; interactions count for 12 s (`MarkDuration`).
- `TerminationRewards` (on any death of an IFpcRole):
  base by team: Chaos 50, ClassD 30, Scientists 40, OtherAlive 50, FoundationForces 50
  (FacilityGuard 30), Flamingos 15.
  Reason: Tesla translation → Direct; attacker on SCP team or self → Assist; other attacker
  → none; non-attacker handlers → Assist.
  Direct: needs marked room, ×2. Assist: marked room → ×1, else Witness. Witness: needs the
  camera in the death room, ×½ (integer division). Subject = victim role.
  SCP-106 pocket teleport counts as a death with ScpDamageHandler(PocketDecay).
- `HumanBlockingRewards` (on 079 door interaction closing a door): room has ≥1 SCP and ≥1
  human; SCP moving toward the door (dot ≥ 0.5) with a human within 20 m in the same
  direction → +5, global cooldown 5 s.
- `TeammateProtectionRewards` (on 079 door interaction with Regular079/Lockdown079 lock):
  tracked FPC SCP teammates that received ≥100 damage in the last 6 s from attackers on the
  opposite side of the door (local z sign) → rewards [0,10,15,25,40,60] by attacker count,
  global cooldown 10 s.
- `HidStoppedReward`: MicroHID wind-down (or death) at ≥75% charge, SCP teammate within
  √600 m, room marked → +50, once per 079 life; disabled for 10 s after any MicroHID damage.

## 8. Breach scanner

- `Scp079ScannerMenuToggler` (`_minimalTierIndex`), zone selector (6 bools), team filter
  (`_availableFilters` Team array), tracker.
- `Scp079ScannerTracker` serialized: `_sequenceTime` (20), `_warningTime`, `_maxCampingTime`,
  `_areaBaselineRadius`, `_areaAdditiveRadius`, `_addZonesPenalty` (4), `_scannedEffectDuration`
  (7.5), `_alarmHeight`, `_alarmRange`.
- Sequence (server): countdown 20 s (adding a zone during countdown adds 4 s, capped at
  now+20); scan 3.2 s; pick a random camping human in selected zones/teams; enable `Scanned`
  effect 7.5 s; TrackerMessage RPC: None=0, ScannerDisabled=1, ScanTimeSync=2 (f64 nextScan),
  ScanNoResults=3 (byte nextScanIn), ScanSuccessful=4 (ReferenceHub + byte 20 +
  RelativePosition of room-center x/z at player y).
- Camping: player stays within `baseline + additive/max(enemiesWithin150,1)` radius for
  `_maxCampingTime`; one tracked player refreshed per frame.

## 9. Generators / recontainment (`Scp079Recontainer`, scene object in HCZ_079)

- Scene component (per-room, incl. holiday variants) with serialized:
  `_containmentGates` (DoorVariant refs), `_lockdownDuration` (10), `_activatorButton`,
  `_activatorGlass` (BreakableWindow), `_activatorPos`, `_activatorLerpSpeed`,
  announcements: progress `"{0} outof {1} generators activated"`, allActivated
  `" . allgeneratorsengaged"`, countdown `"overcharge in 3 2 1"` (with spacing/jam tokens),
  success `"scp 0 7 9 containedsuccessfully"`, failure `"facility is back in operational mode"`.
- Start: containment gates closed + `SpecialDoorFeature` locked.
- Every engaged generator (rising edge) → CASSIE progress (subtitles GeneratorsActivated);
  at all engaged → gates open (locked iff a 079 is alive), CASSIE allActivated, SCP-106
  passable. Skipped when the warhead has detonated.
- Last non-079 SCP dies (to Spectator) while 079 alive → gates open+locked, all generators
  Engaged, countdown announcement with 3 s delay.
- Activator glass broken → countdown announcement (no delay); after the announcement
  finishes playing (+3 s min when delayed) → `BeginOvercharge`:
  kill every 079 (`RecontainmentDamageHandler(glass.LastAttacker)` or
  `UniversalDamageHandler(-1, Recontained)`), lock every permissionless HCZ BasicDoor with
  `NoPower` (closed unless warhead in progress), flicker HCZ lights `_lockdownDuration`,
  open+unlock containment gates. After `_lockdownDuration`: unlock NoPower doors (elevator
  destination doors reopen), failure announcement if no 079 was killed.
- `Cassie079RecontainAnnouncement`: kills the current announcement queue entry, min delay 3 s,
  callback after the line finishes. Client plays the sound; the server must time the
  callback (announcement length is client-side; the port approximates with the payload's
  speaking time or a fixed delay — documented in the implementation notes).
- `Scp079Generator` itself is already ported (`generators.rs`); missing: the engaged-count
  announcements, the recontainer sequence, `Engaged` force-set.

## 10. What the port must not do

- No FPC body, no motor, no health bar, no ragdoll for 079 (Team.SCPs still counts for the
  round outcome; `deadman.rs` already excludes it from healthbar SCPs).
- No invented camera coordinates: every camera comes from the room prefab transforms of the
  current seed, sorted by world position exactly like `RegisterIds`.
- Toy camera ids continue after the map count (`admin_toys.rs` already does this).
- Door/elevator/tesla/light actions go through the existing `Doors`/`Elevators`/`TeslaGates`/
  `FacilityObjects` APIs, never a second copy.

## 11. Extraction gaps closed by this change

- `roles.py`: `Scp079Role` added to `SCP_ROLE_SCRIPTS`; its non-FPC shape handled
  (no movement/ragdoll/hume shield; subroutines extracted the same way).
- `mapgen.py`: room `scp079_interactables` count kept; new `scp079_cameras` /
  `scp079_speakers` arrays per room with local transform, label, IsMain, axis constraints
  and initial pivot rotation (from the prefab type trees).
- `identities.py`: `Scp079Recontainer` settings (gates by object path, glass path, durations,
  announcement strings) added to the scene/nested extraction.
- Regenerate: `roles.json` (roles mode), `mapgen.json` + `colliders.json` (colliders mode),
  `identities.json` (identities mode).