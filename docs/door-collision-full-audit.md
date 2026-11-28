# Door collider audit (SCP:SL 14.2.9)

Scope: every door-like collider the server animates, with the alpha-warhead blast doors as the
priority. Facts come from the decompiled 14.2.9 `Assembly-CSharp`, the extracted prefab data in
`data/world/`, and the server's own tests. **The official Unity client was not run for this
change**; the acceptance items below are marked `CLIENT_QA_REQUIRED`.

The door *passability* mechanism and the movement quantization fix are described in
`docs/door-collision-stability.md`. This document covers what changed for the blast doors, how
the rest of the door families hold up, and what remains.

## What the original does

* `DoorVariant.GetColliders` collects every `BoxCollider` under the door (minus
  `IgnoredColliders` and button colliders). `SetColliders` only sets `isTrigger` while a
  disabling reason is active — `DoorClosing`, and while destroyed. A fully open door keeps
  **solid** colliders; they are out of the doorway because the leaf that carries them moved.
* The leaf pose is driven by the Animator (`BasicDoor.Update` passes `TargetState` into an
  animator bool, `MainAnimator.SetBool`). The extracted clips give the endpoint poses and the
  clip lengths, which the server interpolates linearly.
* `BlastDoor` is **not** a `DoorVariant`. It is a `NetworkBehaviour` with `[SyncVar] bool
  _isOpen = true` and its own `ServerSetTargetState` → `SetDoorState`, which sets `_isOpen`
  and the Animator bool `IsOpen`. `AlphaWarheadController.ServerUpdateDetonationTime` calls
  `BlastDoor.ServerSetTargetState(false)` on every instance once, when
  `TimeUntilDetonation < 2 s`. Because it does not derive from `DoorVariant` it has no
  `SetColliders` phase and no `CollisionsDisablingReasons`: its leaves are solid for the whole
  travel.
* The blast-door prefab animates its two leaves along the prefab-local X: the closed clip
  (`blastdoor2`, 2.1833 s) slides them shut, the open clip (`blastdoor`, 0.2167 s) slides them
  into their pockets. The prefab spawns open (`_isOpen = true`, progress 1) and the colliders
  are authored at the closed pose, exactly like every other door.

## Blast doors: the P0

`warhead::Panels::close_blast_doors` wrote `_isOpen = false` on every blast door's identity but
nothing moved the server-side colliders, so a closed gate never blocked and an open one still
carried its leaves where the map had authored them. The gate was simply static in physics.

Fix (commit "animate blast door colliders on warhead detonation"):

* `tools/asset-extract/door_anim.py` learns `blast_door_animation` (`IsOpen` bool, both clips,
  the leaves and their local travel) and `identities.py` stores it under the behaviour's
  `blast` key; `sl-proto` gains `BlastDoorAnimation` and `RawBehaviour::blast` /
  `BehaviourTemplate::blast`.
* `doors::Doors` keeps a `BlastDoor` record per identity (open flag, progress, panel motions)
  and drives `update` for blast doors as well. `physics_state` returns
  `enabled: true, trigger: false, progress` for them, so the leaves are solid throughout the
  travel, and `panel_motions` registers the leaves with base 0 (authored closed pose).
* `session::warhead` calls `Doors::close_blast_doors` next to the existing SyncVar writes, so
  the server animation and the client animation start from the same event. The SyncVar writes
  stay for every copy (late joiners and the client rely on them).
* `main.rs` runs `session.sync_door_physics` once the collision world is loaded (the blast
  doors spawn open, and `sync_doors` would have disabled their groups).
* A round restart is a process restart, so no in-game reopen path is needed;
  `Doors::set_blast_doors_open` exists for the tests and for symmetry.

## Duplicate identities

Several prefabs contain siblings with identical names (`Outside/.../GateA/BlastDoor` twice,
`LCZ_173/LCZ PortallessBreakableDoor` twice, `HCZ_Nuke`, `HCZ_Testroom`...). The map data keys
a door by `(prefab instance, identity path)`, so those placements collapse onto one key:

* `mapgen.json` lists both placements, `identities.json` keeps one template,
* `colliders.json` merges both placements' colliders under one identity,
* the spawn loop's `owners` map keeps the last spawn only.

For the surface gates that put both gate leaves under net id 305 with the rotation of one gate
and left net id 304 without panels — the "open door, invisible wall" class of bug, and the
reason the two gates first failed the new blast test.

Fix: `collision::Extras::duplicate_owners` records every spawn of a duplicated identity, and
`group_of` attributes each collider to the **nearest placement** (collider world centre vs the
spawn positions) instead of the last spawn. Colliders that coincide, and tests that do not
build the map, fall back to `owners` unchanged.

## Coverage in the seed-12345 facility

`data/world/identities.json` holds these door behaviours (14.2.9):

| script | behaviours | animated | with panel travel |
| --- | --- | --- | --- |
| `BreakableDoor` | 155 | 155 | 155 |
| `ElevatorDoor` | 53 | 53 | 38 |
| `PryableDoor` | 24 | 24 | 24 |
| `CheckpointDoor` | 12 | 0 | 0 (controller; leaves are `BreakableDoor`s) |
| `BasicNonInteractableDoor` | 4 | 4 | 4 |
| `BlastDoor` | 4 | 4 | 4 (new) |
| `DummyDoor` | 3 | 0 | 0 (decorative) |
| `Timed173PryableDoor` | 2 | 2 | 2 |
| `AirlockController` | 2 | 0 | 0 (controller; leaves are `BreakableDoor`s) |
| `EmergencyDoorRelease` | 16 | 0 | 0 (buttons) |
| `BreakableWindow` | 84 | 0 | 0 (glass, separate system) |

The generated facility exposes 202 door objects. The audit registers each one in the collision
world and checks, per door: the open pose moves the leaf colliders out of their authored
position, the closed pose blocks, the group is not a trigger (except the closing phase), and
the gate walk in `door_physics` / `integration_doors_mapgeo` / `pickup_door_physics` passes.

Result: **every door with extracted panel travel keeps its colliders out of the authored
closed pose when open** (no static leftover at a leaf's closed centre); the per-family
regressions pass for breakable and pryable doors, checkpoints (including the portalless
variants), the SCP-914 doors, airlocks, glass, and the surface gates.

Thirteen door objects have no panel travel of their own, all accounted for:

* the six `Dummy Elevator` doors (`HCZ_ServerRoom` `Cargo Elevator Door` ×2 and `HCZ_Nuke`
  ×4 — the hallway door is placed twice by a duplicated identity): their only collider is the
  20 cm button panel (`.../ElevatorPanelRoot/Panel`); the leaves are visual, the elevator
  chamber carries the collision;
* the six `CheckpointDoor`/checkpoint-gate controllers (`LCZ_ChkpA`, `LCZ_ChkpB`,
  `HCZ_EZ_Checkpoint Part` ×2, `HCZ_106_Rework` ×2): the controller itself has no colliders,
  its `BreakableDoor` leaves are separate door objects with resolved travel;
* `HCZ_939/Props/CryoChamber/BlastDoor` (`DummyDoor`): non-interactive prop, never opens.

Sixty-six of the 422 extracted animation panels do not resolve to a collider. They all belong
to inactive duplicate siblings of a door (the `LCZ PortallessBreakableDoor (n)` copies under
checkpoint gates and airlocks, whose `Door_Left_Group` is disabled in the prefab). The active
sibling carries the colliders *and* resolves its own panels, so nothing is left static.

## Open items

* `CLIENT_QA_REQUIRED` — `HCZ_096/Map_HC_096CR/Keycard BreakableDoor` (net id 180 on seed
  12345) is the one prefab whose active left-leaf group is disabled: the room variant reparents
  `Door_Left_Group` (inactive) under a stray `Door_Left_Col (1)` child of `Frame`, and only the
  right group (`Door_Right_Group`) has colliders in `colliders.json`. The server moves the
  right leaf and leaves the stray collider where the prefab authored it. Its boxes are 3.6 m
  tall — wall/frame geometry, not a 2.07 m leaf — and the door's own frame colliders cover the
  whole probe grid around the pivot even when open, so the automated audit cannot prove a
  walkable gap. Walk through the open SCP-096 containment door in the client to confirm.
* The surface blast doors are verified in physics (`crates/sl-game/tests/blast_doors.rs`) but
  the client's own animator must still be compared against the server's 2.1833 s / 0.2167 s
  travel: `CLIENT_QA_REQUIRED` for the visual shut and the passage test with a real player.
* SCP-096 prying (`PryableDoor.TryPry`/`RpcPryGate`) is still not ported; the pry animation
  and its colliders come with that ability (same note as `docs/door-collision-stability.md`).

## Data

`data/world/identities.json` must be regenerated for the blast-door animation:

```sh
tools/asset-extract/.venv/Scripts/python -I tools/asset-extract/extract.py \
    "<SCPSL_Data>" data/world identities
```

`data/` is not committed; a build that skips this step spawns blast doors as open but cannot
animate them (`Doors::blast_doors` stays empty and `blast_doors.rs` skips with a message).
The other files in `data/world/` are unchanged by this audit.
