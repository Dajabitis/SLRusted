# SCP-079 implementation report — SLRusted, 23.11.2026

Branch `feat/scp079`, base `152e9a8` (origin/main). Target: SCP:SL **14.2.9** dedicated server,
official unmodified client. The audit of the original classes is in
[scp079-audit.md](scp079-audit.md); this report records what was ported, the confirmed wire
formats, the extracted data, the test results and the known limitations.

**The role is NOT client-verified.** Everything below is server-side and covered by automated
tests against the extracted 14.2.9 data; the graphical client acceptance is pending (the owner
runs it). No push or merge to main was made.

## 1. What is implemented

### Role lifecycle (stage 1)
- `Scp079Role` spawns without an FPC body: the hub parks at `[0, 6000, 0]`
  (`Scp079Role.SpawnObject`), no motor, no health bar (`IHealthbarRole` is not implemented by the
  role; `RoleSpawnpoints` skips its stats entry), no ragdoll on death (no ragdoll prefab).
- The role is in `roles::is_supported`, so round-start assignment (`ScpSpawner` already had the
  079 chance rule: needs another SCP, never with 096) and `forcerole`/`forceclass` accept it.
- Initial state: the default camera is the map's "079 CONT CHAMBER" camera of the generated
  HCZ_079 room (`TryGetDefaultCamera`), aux starts at `_maxPerTier[0]` = 100, tier index 0,
  exp 0. Every subroutine's initial RPC goes to all ready clients; the role sync itself carries
  no payload (`Scp079Role` implements neither spawn-data writer).
- Spectators and late joiners receive the current camera/aux/tier/lock/lockdown/blackout/tesla/
  map/scanner/speaker state (`OnPlayerAdded` of the subroutines).
- Role change, disconnect and round restart release the 079 locks and clear the state; the
  camera registry and the recontainer are rebuilt per round (the Session is recreated).

### Camera network (stage 2)
- `scp079::Cameras::build` registers every active `Scp079Camera`/`Scp079Speaker` of the spawned
  room prefabs, insertion-sorted by world position (x, then y, then z, `Mathf.Approximately`),
  exactly like `Scp079InteractableBase.RegisterIds`. 286 cameras + 235 speakers across all room
  prefabs (including holiday variants); a typical seed registers ~150–200 of them.
- Camera transforms, labels, `IsMain`, axis constraints and pivot rotations come from
  `mapgen.json` (new `scp079_cameras`/`scp079_speakers` arrays). No invented coordinates.
- Admin camera toys (`Scp079CameraToy`) join the same registry after the map count, and leave it
  when destroyed.
- Switching: `GetSwitchCost` (0.16/m horizontal, 5/floor, 10/zone, 20/skipped zone, free within
  the same/adjacent cell on the same floor), errors `InvalidCamera`/`NotEnoughAux`/`SignalLost`,
  the client's room/zone switching echo goes to spectators only.
- Rotation/zoom sync: the client's 15 Hz `Scp079CameraRotationSync` command is validated against
  the current camera and rebroadcast; axes compress to u16/u16/u8 over the constraint ranges.
- The map toggler (`Scp079MapToggler`) keeps the open state and the pan/zoom `SyncVars` for
  spectators; the breach scanner menu/zones/teams sync to everyone.

### Energy and experience (stage 3)
- Aux: per-tier max `[100, 110, 125, 150, 200]` and regen `[1.9, 2.5, 4.1, 5.1, 6.9]` from the
  prefab; regen multipliers: door lock ×0, lockdown ×`_regenerationPerTier[tier]`, speaker
  ×0.5 while transmitting, scanner zones ×1/2^zones. Floored-value sync to owner+spectators only.
- Lost signal (Ghostlight shatter in the camera's room, god-mode immune) forces aux to 0 and
  releases the door lock; recovery after `_ghostlightLockoutDuration` = 10 s.
- Tiers: relative thresholds `[80, 130, 250, 500]` (absolute 80/210/460/960), exp notifications
  queued with reason+subject, `AccessTierLevel` = index+1.
- Rewards: termination (base by team: Chaos 50, ClassD 30, Scientists 40, MTF 50, Guard 30,
  OtherAlive 50, Flamingos 15; Tesla direct ×2 in a marked room, assist ×1, witness ×½ in the
  camera's room), human-blocking (+5, 5 s cooldown, dot/distance checks), teammate protection
  ([0,10,15,25,40,60] by separated attacker count, 10 s cooldown, ≥100 damage in 6 s).
  Room marks last 12 s (`MarkDuration`).
- RA: `addexperience` (`addexp`, `add079exp`, `addxp`) and `setexperience` (`setexp`,
  `set079exp`, `setxp`, `exp`), permission PlayersManagement, the game's texts and log lines.

### Facility control (stage 4)
All actions go through the existing systems; nothing is duplicated:
- Doors: `Doors::scp079_interact` runs `DoorVariant.ServerInteract` with All permissions (no
  distance check — the camera is the viewpoint); the cost sheet (default 5, checkpoints 10,
  exit gates 80, intercom 30, containment 50/40/110, armory 50/60/70) is paid only when the
  state changed. Validation: camera-room visibility, Warhead/Isolation locks, destroyed doors,
  `IgnoreLockdowns`, `DoorLockUtils.GetMode`.
- Door lock: one door (`Regular079`), tier index ≥2, closed cost = trunc(MaxAux×0.2) + remainder
  of 5 (the native quirk), open cost 10; regen pauses; a closed locked door drains
  `(closedSeconds × 1.0)^1.6` per second; auto-unlock at 0 aux or invalid door; cooldown
  3 + 0.5×closedSeconds. `Scp079DoorLockReleaser` releases it.
- Lockdown: tier index ≥3, cost 100, duration 7 s + cooldown 10 s; closes each valid door as its
  animation passes `_minStateToClose` = 0.7, locks with `Lockdown079`, releases after the
  duration; regen ×0 at tiers 0–3, ×0.5 at tier 4.
- Blackout room: capacity per tier [0,1,2,3], cost 40 (surface 80), duration 10 s, per-room
  cooldown 17 s; the controller is the room's `RoomLightController` within 50 m of the camera.
- Blackout zone: tier index 4, cost 200, duration 60 s, cooldown 120 s, zones LCZ/HCZ/EZ.
- Elevator: cost 15, chamber ready, a floor door of the group in the camera's room, at least one
  unlocked; `ServerSetDestination(NextLevel, allowQueueing: false)` through `Elevators`.
- Tesla: cost 40, cooldown 5 s; the gate is found by grid-cell equality (`CompareCoords`,
  GridScale 15/100/15) with the camera; `TeslaGates::scp079_burst` → `RpcInstantBurst`. The idle
  check (`Scp079Role.IsInIdleRange`) now compares grid cells too (was exact-position equality).
- Ping: cost 0, instant cooldown 0.5 s, window 3 per 8 s (`RateLimiter`); processors
  Generator(90 m)/Projectile/MicroHid/Human/Elevator/Door/Default(60 m); recipients: FPC SCPs in
  range, non-FPC SCPs and spectators always.
- Speaker: alt voice key transmits Proximity from the nearest speaker of the camera's room;
  primary is ScpChat; blocked while the signal is lost. 079 hears proximity within 110 m of its
  camera (`StandardScpVoiceModule.CheckProximity`).

### Generators and recontainment (stage 5)
- `Generators::engaged_count`/`engage_all` added; the existing activation machine is unchanged.
- `Scp079Recontainer` (HCZ_079 scene component, extracted into `mapgen.json`): containment gates
  closed+locked at start; progress CASSIE on each new engaged generator; all-engaged opens the
  gates (locked iff a 079 lives) and announces; the last non-079 SCP death forces all generators
  engaged and starts the delayed countdown; the broken activator glass starts the countdown
  immediately. After the countdown the overcharge kills every 079 (`RecontainmentDamageHandler`
  crediting the glass's `LastAttacker`, else `UniversalDamageHandler(-1, Recontained)`), locks
  every permissionless HCZ BasicDoor with `NoPower` (closed unless the warhead is in progress),
  flickers HCZ lights for 10 s, opens+unlocks the gates; after the duration the power returns
  and ready elevator destination doors reopen. Failure announcement when nothing was killed.
- CASSIE lines are the prefab's serialized strings with translated subtitle parts
  (GeneratorsActivated, AllGeneratorsEngaged, OverchargeIn, OperationalMode).

### Remaining abilities (stage 6)
- Breach scanner: tier index ≥3, zone/team selectors, 20 s countdown (+4 s per added zone,
  capped), 3.2 s scan, camping detection (10 + 40/enemies radius, 15 s), `Scanned` effect 7 s,
  result with the room-center position. The `Scanned` effect was added to the effects table.
- The HID-stopped reward (`hid_stopped_reward`, 50 exp, ≥75% charge, SCP teammate within
  √600 m, 10 s damage cooldown) is wired to both native hooks: `CycleController.OnPhaseChanged`
  with `MicroHidPhase.WindingDown` (one event per transition, carrying the wind-up progress at
  that moment) and the holder's death while the wound-up Micro-HID is their current item.

## 2. Confirmed network messages

All subroutine traffic is `PlayerRoles.Subroutines.SubroutineMessage` (already ported):
`[u8 syncIndex][playerId][i8 role][len u8 (+u16 if 255)][payload]`. The sync indices come from
the role prefab's `AllSubroutines` order (roles.json): TierManager 1, AuxManager 2,
RewardManager 3, LostSignalHandler 4, CameraRotationSync 5, CurrentCameraSync 6,
ForwardCameraSelector 7, DirectionalCameraSelector 8–10, MapToggler 11, ScannerMenuToggler 12,
ScannerTeamFilterSelector 13, ScannerZoneSelector 14, ScannerTracker 15, OverconCameraSelector
16, SelectRoomMapAbility 17, PingAbility 18, SpeakerAbility 19, BlackoutRoomAbility 20,
BlackoutZoneAbility 21, LockdownRoomAbility 22, DoorLockReleaser 23, DoorStateChanger 24,
DoorLockChanger 25, ElevatorStateChanger 26, TeslaAbility 27.

Payloads (server RPC unless noted), verified against the decompiled 14.2.9 writers:
- CurrentCameraSync: cmd `byte state + ushort camId`; rpc `byte state` + (None: `ushort camId +
  byte error`; else `ushort requestedId`).
- CameraRotationSync: `ushort camId + ushort vert + ushort horiz + byte zoom` (both ways).
- TierManager: `ushort totalExp` + n×(`ushort amount + byte reason + i8 subject`).
- AuxManager: `ushort aux`.
- DoorStateChanger: cmd `uint doorNetId`; rpc empty.
- DoorLockChanger: cmd `uint doorNetId`; rpc `f64 nextUse + f64 initialTime + uint doorNetId +
  byte componentIndex` (WriteNetworkBehaviour).
- LockdownRoomAbility: rpc `f64 nextUseTime + bool inEffect`.
- BlackoutRoomAbility: rpc `uint controllerNetId + byte componentIndex + byte count` +
  n×(`uint netId + f64 cooldownEnd`).
- BlackoutZoneAbility: cmd `byte zone`; rpc `byte zone + AbilityCooldown`.
- ElevatorStateChanger: cmd `byte group`; rpc empty (owner only).
- TeslaAbility: rpc `f64 nextUseTime` (owner only).
- PingAbility: `byte processor + RelativePosition + Vector3 normal` (both ways).
- LostSignalHandler: rpc `f64 recoveryTime`.
- SpeakerAbility: rpc `bool using`.
- MapToggler: cmd `bool open` or `Vector3 panZoom`; rpc `bool open` (+ `Vector3` when open).
- ScannerMenuToggler: `bool open`; ScannerZoneSelector: packed bool[6]; ScannerTeamFilterSelector:
  packed bool[4]; ScannerTracker: `byte message` + (TimeSync: `f64 nextScan`; NoResults: `byte
  nextIn`; Successful: `playerId + byte 20 + RelativePosition`).

Facility RPCs reused unchanged: `TeslaGate::RpcInstantBurst`, door denial beeps,
`RoomLightController` SyncVars (`LightsEnabled`, `OverrideColor`), `Scp079Generator` SyncVars
(`_flags`, `_syncTime`), elevator `_syncDestinationLevel`. CASSIE: `Cassie.CassieTtsPayload`
with FromTranslation subtitles. Death: `RecontainmentDamageHandler` (DefinedConstructors id 0)
and `UniversalDamageHandler` with `DeathTranslations.Recontained` (id 0).

## 3. Extracted Unity data (regenerate locally, never committed)

- `roles.py`: `Scp079Role` added to `SCP_ROLE_SCRIPTS`; its `_roleTypeId` is not serialized (the
  property is overridden), so the value comes from the schema's `RoleTypeId` enum; no
  health/armor/hume fields. All 27 subroutines with their serialized settings are in
  `data/world/roles.json` (thresholds, aux arrays, cost sheets, cooldowns, scanner timings).
- `mapgen.py`: per-room `scp079_cameras` (path, local pose, label, IsMain, axis constraints +
  pivot rotation) and `scp079_speakers`; `scp079_recontainer` (gates/glass by hierarchy path,
  lockdown duration, the five CASSIE strings). `data/world/mapgen.json` + `colliders.json`
  regenerated with `extract.py ... colliders`.
- `identities.json` unchanged (the recontainer is not a NetworkBehaviour; it lives in the room
  prefab and is extracted through mapgen).
- The schema must include the Unity enums (`UnityEngine.LightType` etc.) — the local
  `data/schema/schema.json` was refreshed from the main checkout's schema-extract output.

Regeneration commands:
```powershell
$SL = 'C:\Program Files (x86)\Steam\steamapps\common\SCP Secret Laboratory Dedicated Server'
tools/asset-extract/.venv/Scripts/python -I tools/asset-extract/extract.py "$SL/SCPSL_Data" data/world roles
tools/asset-extract/.venv/Scripts/python -I tools/asset-extract/extract.py "$SL/SCPSL_Data" data/world colliders
```

## 4. Tests

Unit (in-module, no data needed): switch costs, tier thresholds, aux clamp/regen pause, lock
cost quirk, door cost sheet, door validation lock modes, bool-array packing, initial RPC
payloads, camera axis compression, position sort, recontainer progress/overcharge/last-SCP
paths, Tesla grid-cell idle.

Integration (`crates/sl-game/tests/scp079.rs`, skipped without the extracted data): nine
scenarios on seed 12345 plus three more seeds for the registry —
1. spawn without a body, initial state payload (camera/aux/tier), no health bar;
2. camera switch costs aux, moves the viewpoint, invalid id refused with InvalidCamera;
3. rotation sync round-trip and wrong-camera rejection;
4. door toggle/lock/blackout on the real doors and lights, tier gate, regen pause, cooldown;
5. lockdown closes and locks the room, then releases;
6. Tesla burst from the gate's camera cell (`RpcInstantBurst` on the wire), cooldown refusal;
7. recontainer overcharge kills 079, cuts HCZ power, restores it;
8. late join gets the current camera; role change releases the lock;
9. different seeds register their own cameras (every camera in a real room).

Full workspace run (23.11.2026): **all suites pass** (`cargo test --workspace --no-fail-fast`),
including the 237 sl-game unit tests and the 9 new integration tests; data-dependent oracle
tests skip when their fixtures are absent. `cargo fmt --all --check` and
`cargo clippy --workspace --all-targets -- -D warnings` are clean; `cargo build --release -p
slrusted` succeeds.

## 5. Commits (branch feat/scp079)

1. `d7b7920` Audit SCP-079 against the 14.2.9 server (docs/scp079-audit.md).
2. `45e396f` Extract the SCP-079 role prefab and facility cameras (roles.py, mapgen.py, sl-mapgen).
3. `e9db4bf` Add the SCP-079 state module: cameras, aux, tiers, abilities, rewards.
4. `64aaba5` Wire SCP-079 into the session: spawn, commands, facility actions, recontainer.
5. `37745f4` Add SCP-079 integration tests over a generated facility.
6. (this commit) Regression tests and documentation (README, STATUS, PLAN, this report).

## 6. Known limitations

- **Not client-verified.** The camera GUI, map, overcons, sounds and the exact client pacing
  need the owner's graphical-client pass (checklist below).
- **Overcharge timing.** The game begins the overcharge when the countdown announcement
  finishes playing on the client (`Cassie079RecontainAnnouncement.OnFinishedPlaying`); the
  server cannot observe that. The port waits a fixed 6 s speaking-time estimate (+3 s for the
  delayed last-SCP variant). The exact line length depends on the client's TTS.
- **HID-stopped reward** follows the server's phase transition and death hooks; the client-side
  indicator (the HUD translation) is sent as the ordinary experience RPC.
- **Scanner camping refresh** refreshes one tracked player per frame like the native tracker,
  but the port's frame is the server tick, not Unity's render frame; camping detection is
  slightly coarser at low tickrates.
- **Camera toys** join the registry, but their axis pivots are not animated server-side (the
  toy's own client handles its visuals); switching to a toy works through the same cost rules.
- **No server-side overcon rendering** (the client draws overcons from its own camera list);
  the server only validates the resulting commands.
- The `_announcementSuccess` string is serialized in the prefab but never played by the
  original `Scp079Recontainer` either (verified: no reference outside the field declaration);
  the port keeps it extracted but unused, matching the original.
- Door destruction by SCP-079 and airlock lockdown control are not 14.2.9 abilities of the role
  (the audit found no such subroutine); they remain out of scope.

## 7. Running

```powershell
cd D:\SLRusted-079
cargo build --release -p slrusted
.\start.cmd            # or: cargo run --release -p slrusted -- --offline
```
Connect with the official 14.2.9 client (Direct Connect `127.0.0.1:7777`; offline mode needs
`--offline` and the client's offline mode). Regenerate the data first (section 3).

Console/RA commands to exercise the role:
```
forcestart
forceclass 1 Scp079          # or: forcerole 1 7
addexperience 1 210          # tier 3 (index 2): door lock
setexperience 1 460          # tier 4 (index 3): lockdown + scanner
setexperience 1 960          # tier 5 (index 4): zone blackout
```

## 8. Manual client verification checklist (owner)

Cameras and GUI:
- [ ] SCP-079 spawns with the intro cutscene and the "079 CONT CHAMBER" view of HCZ_079; no
      body, no health bar; the HUD shows aux 100 and tier 1.
- [ ] Mouse look pans/tilts within the camera's constraints; scroll zooms; the camera name
      label matches the room.
- [ ] WASD/arrow camera switching moves to the neighbouring room's camera; the aux cost
      matches the distance; switching across zones shows the zone-switch animation.
- [ ] The map (Tab) opens, shows the rooms of the current zone, and clicking a room switches
      to its main camera; the map pan/zoom is visible to spectators.
- [ ] The breach scanner (tier 4) opens from the map, zone/team filters work, a camping human
      is detected after ~20 s with the alarm and the Scanned effect.
- [ ] Spectators watching SCP-079 see the same camera, map and aux; a late joiner spectating
      gets the current state.

Abilities:
- [ ] Clicking a door opens/closes it (aux drops by the cost sheet); the confirmation sound
      plays; a door needing a higher permission costs more.
- [ ] Lock (tier 3) locks one door; aux regen pauses; a closed locked door drains aux; the
      lock releases at 0 aux; the release key unlocks it; the cooldown applies.
- [ ] Lockdown (tier 4) closes and locks the room's doors for 7 s, then releases.
- [ ] Blackout (tier 2+) darkens the room for 10 s; the capacity and per-room cooldown apply;
      zone blackout (tier 5) darkens LCZ/HCZ/EZ for 60 s.
- [ ] Elevator use sends the chamber to the next floor; Tesla fires from the gate's camera.
- [ ] Ping shows the indicator to nearby SCPs and spectators; the rate limit applies.
- [ ] Alt voice speaks through the room speaker (humans near the speaker hear it); primary
      voice is SCP chat; a Ghostlight in the room loses the signal for 10 s (aux 0, abilities
      refuse).

Recontainment:
- [ ] Engaging generators announces "N outof 3 generators activated"; all three open the
      containment gates and announce allgeneratorsengaged.
- [ ] Shooting the activator glass plays "overcharge in 3 2 1", then SCP-079 dies
      ("Recontained"), HCZ doors lock and the lights flicker for 10 s, then power returns.
- [ ] The last other SCP dying while 079 lives forces the generators engaged and runs the
      delayed overcharge.
- [ ] Round restart clears the cameras, locks and recontainer; a new 079 starts fresh.