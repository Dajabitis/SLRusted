# Interaction collider routing and container doors (14.2.9)

Scope: how a client interaction finds its `IInteractable` on the server, why the SCP-330 chamber's
panel did nothing, why the bulk door's extracted motion was partly invented, and what still keeps a
container's flap solid after it visibly opens. Facts come from the decompiled 14.2.9
`Assembly-CSharp` (`D:\SLRusted\Assembly-CSharp.decompiled`, `GameCore/Version.cs:88-92`:
`Major = 14; Minor = 2; Revision = 9;`), the extracted data on this machine
(`data/world/identities.json`, `colliders.json`, `mapgen.json`) and UnityPy probes of the
dedicated server's own assets. **The official Unity client was not run**; client items below are
marked `CLIENT_QA_REQUIRED`.

## 1. What the original does

Client (`Interactables/InteractionCoordinator.cs:84-114`):

* `ClientInteract` casts `MainCameraController.LastForwardRay` 50 m through
  `Default, Player, InteractableNoPlayerCollision, Hitbox, Glass, Door, Fence` (`:129`).
* The hit collider, or its parent, must carry an `InteractableCollider` (`:90-94`).
* `GetSafeRule(interactable).ClientCanInteract(component, hitInfo)` - the default rule is
  `hit.distance < 2.42` (`Interactables.Verification/StandardDistanceVerification.cs:30`).
* The command carries **the interactable's identity**, not the object that holds the collider:
  `if (component.Target is NetworkBehaviour nb) CmdServerInteract(nb.netIdentity, component.ColliderId)`.

Server (`InteractionCoordinator.cs:139-147`):

```
_hub.IsAlive()
&& targetInteractable.TryGetComponent<IServerInteractable>(out component)
&& InteractableCollider.TryGetCollider(component, colId, out res)
&& GetSafeRule(component).ServerCanInteract(_hub, res)
→ component.ServerInteract(_hub, colId)
```

`InteractableCollider.Awake` registers every collider in
`AllInstances[target][ColliderId] = this` (`Interactables/InteractableCollider.cs:25-37`), so the
registry is keyed by **the interactive object**. A later collider with the same id overwrites an
earlier one. `ServerCanInteract` measures
`Vector3.Distance(fpcRole.FpcModule.Position, collider.transform.position + collider.transform.TransformDirection(collider.VerificationOffset))`,
i.e. to the collider **where it is now**, and refuses above `2.42 * 1.4` m
(`StandardDistanceVerification.cs:36-56`).

Consequences that matter for this port:

1. A collider may sit on a different `NetworkIdentity` than the door/locker it opens, and the client
   still addresses the door.
2. A nested door is its own `NetworkIdentity`: its colliders can be listed under an ancestor's
   template while the client names the child.
3. The verification point follows the animated transform (a swinging leaf moves its own button).

## 2. Defect: colliders were keyed by the identity that carries them

`Doors::add` (`crates/sl-game/src/doors.rs`) stored a collider as
`(id, component, world_point)` on the object that owns the template, and `Doors::interact` looked it
up on the identity the client named, requiring that identity to have a door on its own path. Both
halves break the original's model.

### 2.1 The SCP-330 chamber's panel

`mapgen.json` room `sharedassets2.assets:291737` (`LCZ_330`) has two door nametags, `330`
(`All/Keycard BreakableDoor`, permissions 16 = `ContainmentLevelOne`) and `330_CHAMBER`
(`All/LCZ PortallessBreakableDoor`, permissions 0). The inner door differs from a stock door in
three ways (`identities.json#/nested`, root `LCZ_330`):

* `permissions: 0`, so `DoorPermissionsPolicy.CheckPermissions` accepts anyone.
* its own identity entry has `"colliders": []` - no interact collider at all;
* the only collider that targets it is **id 22** on
  `All/Props/Control Desk/monitor/TouchScreenPanel`, verification point
  `(3.1991, 0.5139, 0.7030)`, while the door's room-local origin is
  `(-2.2523, -0.0449, -2.0012)` - about 6.1 m apart.

In the original this is ordinary: the desk panel is a button, the door answers it. In SLRusted the
interaction was dropped twice over: the child identity has no colliders to look up, and the parent
identity that does list id 22 has no door of its own (`b.path.contains('/')`).

Fix (commit `cc81611`):

* `Doors::interact_colliders` keeps every identity's interact colliders in world space at `add`
  time, with the `Target` script and object name;
* `Doors::rebuild_collider_owners` (called from `initialize_links`) re-keys them onto the door they
  name, resolving nested identities through `mirrors`; the door's own recorded copy wins over an
  ancestor's, so a real spawn keeps its own point;
* `Doors::interact` resolves `(net_id, collider_id)` through that registry and verifies the
  distance to the recorded point;
* the extracted point is scaled by the identity's `local_scale` before the rotation, matching
  `InteractableCollider.transform.position` (LCZ doors are scaled 0.727).

Tests: `crates/sl-game/tests/container_doors.rs` - the SCP-330 panel toggles the inner door through
the child identity, a sibling-object panel in general does too, a door's own collider still works,
10 m away is refused, and the nested door still animates on its own object.

## 3. Defect: clip curve values indexed three per binding

`door_anim._panels` read binding `i` at `m_ValueArrayDelta[i * 3 + k]`. The array holds one
start/stop pair per **curve**, in binding order, and a `m_LocalRotation` binding owns four curves
(`m_LocalScale` and `localEulerAnglesRaw` three, scalars one). Any clip that animates a rotation
before a position therefore shifted every later value.

Measured on `HCZ BulkDoor` (`BulkDoorAnimator`, 14 position bindings, then 18 quaternion bindings,
then more positions): the old data contained 20 panels, including `hcz_bulkdoor` with a 1 m vertical
lift and `Door root` with `(0, 0.448, -0.259)`, and `state.drive_delta` `(1.510, 1.448, -0.259)`
instead of `(1.510, 0, 0)`. Its colliders sit under `Door L`/`Door R` (2.05 m tall boxes,
`Default` layer, solid), which were already correct, so the defect was latent - but every consumer of
`drive_delta` and of panel paths trusted invented values.

Fix (commit `4ec0033`): `door_anim._curve_start` sums each binding's curve count by attribute and
both readers use it. `data/world/identities.json` was regenerated with
`extract.py <SCPSL_Data> data/world identities`; the diff against the previous file is four values,
all in `HCZ BulkDoor` (panels 20 -> 14, `drive_delta` Y/Z -> ~0). `roles.json` is unchanged.

## 4. Container flaps and the SCP-268 pickup

### 4.1 The original

`LockerChamber._animator` plays an `isOpen` bool (`MapGeneration.Distributors/LockerChamber.cs:113-141`).
The clips animate the chamber's door transform, and its colliders ride along: the chamber's own
`InteractableCollider` sits on that transform, so both the collision shape and the verification point
follow the flap. `Locker.ServerInteract` never touches colliders
(`MapGeneration.Distributors/Locker.cs:70-101`); it only flips `SetDoor` and the `OpenedChambers`
SyncVar.

Measured with `tools/asset-extract`'s loader plus a UnityPy probe (`probe_anim.py`, method in
section 6) on `SCPSL_Data`:

| Prefab | Controller | Closed -> open motion | Colliders under the flap |
| --- | --- | --- | --- |
| `MiscLocker` `LockerLODs/DoorA`/`DoorB` | `StdLockerA` | `m_LocalEuler` Y `0 -> -149.996` over 0.833 s, position unchanged; the clip also animates the `BoxCollider` center (`1.04346 -> 1.01614`) | `DoorA` box `0.609 x 2.282 x 0.104` on layer 9 (solid, no player collision) **and** `DoorA/DefaultCollider` box on `Default` (solid, blocks players) |
| `LargeGunLockerStructure` `<chamber>/Door` | `Drawer 1` | `m_LocalEuler` Z `0 -> -62.61` (open), `-62.61 -> 0` (close), 1 s | `<chamber>/Door` box on `Default`, solid |
| `Scp268PedestalStructure Variant` `Pedestal/Cube.001` | `Pedestal` | `m_LocalEuler` Z `0 -> -120.76` over 1 s | `Pedestal/Cube.001/Collider Door` box + sphere on `Glass`, solid; `Collider Cage` mesh on `Glass`, solid |
| `Experimental Weapon Locker` `GFX` | - | 3.1 s `_animationTime` | `EWL_CenterDoor` mesh, `EWL_Innter_Glass_Door` boxes, `EWL_OuterDoor_Left/Right` convex meshes, all solid |
| `SCP_127_Container` `Container_Transform/Container` | - | 3 s | 12 colliders including `Colliders/Bottom`, `Colliders/Lid`, `Lifter`, `Pistons` |

### 4.2 What the port does (fixed)

* `tools/asset-extract/locker_anim.py`, a `lockers` target of `extract.py`, writes the new additive
  `data/world/locker_anim.json` (32 animated chambers in 21 prefabs on 14.2.9; nothing shared is
  rewritten; old checkouts keep working - missing data means the flap stays closed). Per locker
  prefab and chamber path it records `open_time`, `close_time` and, for the clip that runs
  closed -> open, every animated `m_LocalPosition`, `m_LocalRotation` (quaternion) /
  `localEulerAnglesRaw`, `m_Center` curve bound to a `Transform` or `BoxCollider`; `m_Size` curves are counted for binding order but not applied; the
  curve indexing follows Unity's per-binding curve counts (`door_anim._curve_start`, including a
  clip-root binding `path == 0`); reverse-playing open states are negated. Paths and motions are in
  identity-root space. See "remaining limits".
  `LockerChamber` is not a `NetworkBehaviour`, so `identities.json`/`mapgen.json` still do not
  carry it.
* `Lockers` keeps per-chamber `progress`, target and durations (`LockerChamber.SetDoor`; the
  animator's `isOpen`; `LockerAnim` reverses at the end). `Lockers::update` advances it and
  `chamber_point` returns the interact point at the current progress on the moving flap.
* `sl-physics` (`PanelMotion`): a panel carries `(delta, base, rotation, pivot)` in world space;
  `set_group_progress` composes `closed * m_Center-shift * motions`, outermost first, with
  `rotate_about(pivot, slerp(identity, rotation, progress))`, re-poses both the BVH instance and
  the matching Rapier map colliders (translation + rotation), and a `BoxCollider.m_Center`
  animation is applied. Bounds cover the swept arc (8 samples per panel), so a rotating leaf never
  escapes the hierarchy and is never rebuilt. The collider is never disabled while open - it is
  solid where the flap is.
* `sl-game::collision::build_collisions` groups each flap collider with its chamber; a locker has
  no net id when the world is built, so `LockerPanelSet` numbers chamber groups from `0x8000_0000`
  (cannot collide with net ids or `wall_panel_group`s) and `Extras::locker_panels` hands them in.
* `Session::sync_locker_physics`, called next to `sync_door_physics`, drives `set_group_progress`
  per chamber, only for groups whose progress changed; `set_locker_panels` clears applied state on
  a new round.

### 4.2.1 Container instance identity (the bug that stopped the previous change)

A map can hold several copies of one locker prefab, several lockers in one room, several chambers
in one locker, duplicate room prefabs and identically placed structures. A chamber is **not** keyed
by `(prefab, chamber)`. `LockerPanelSet` keys every animated chamber by a unique locker **instance**
string, matching `Distribution` exactly:

* room locker: `room:<room key>/<path inside prefab>#<room index in Facility::rooms>`;
* structure: `structure:<prefab>#<structure index in the round's structure list>`;

and numbers each chamber's own group from `0x8000_0000`. `collision::build_collisions` filters
panels by `(prefab key, placement)`, where `placement` is the room instance index or
`STRUCTURE_PLACEMENT_BASE + structure index` (`usize::MAX` for connectors). Opening one flap
re-poses only its own group's colliders. The instance strings are rebuilt from scratch every round
(`LockerPanelSet::build`); no global constant, no reliance on a not-yet-spawned net id.
Tests: `lockers::tests::room_lockers_keep_a_chamber_each`,
`lockers::tests::identical_structure_prefabs_get_independent_groups`, and
`locker_physics::two_pedestals_of_one_prefab_keep_their_own_flaps`,
`locker_physics::chambers_of_one_locker_have_separate_flaps`,
`locker_physics::room_lockers_in_one_room_have_separate_flaps` (two identical SCP-268 pedestals, a
ten-chamber gun locker, two medkits in one room: opening one group never clears another's collider).

### 4.3 What is not the cause

* `door panels: 185/202 door groups animated` is not 17 broken doors. On seed 12345 the 205 door
  objects include 17 whose group has no panel colliders of its own, and every one is legitimate:
  6 checkpoint/airlock controllers whose leaves are separate door objects (`LCZ_ChkpA`,
  `LCZ_ChkpB`, `HCZ_EZ_Checkpoint Part` x2, `HCZ_106_Rework` x2), 2 airlock parent identities
  (`LCZ_Airlock/Airlock Doors`) whose leaves are child identities, 1 decorative `DummyDoor`
  (`HCZ_939/Props/CryoChamber/BlastDoor`), 6 dummy elevator doors whose only collider is the button
  panel (`HCZ_ServerRoom`, `HCZ_Nuke`), and 2 parent identities that carry room props as well as
  nested doors (`LCZ_330/All`, `HCZ_Testroom/All`).
* `DoorVariant` leaves really do slide: `LC_Opened` moves `Door_Left_Group` by -0.57 m and
  `Door_Right_Group` by +1.04 m. Their rotation is a 5.7/6.95 degree tilt, so the translation-only
  panel model is an approximation within a few centimetres, not the reported blocker.
* `open_time`/`close_time` add the transition's fixed duration (0.25 s) to the clip length. The
  animator blends into a clip that is already running, so the client reaches the pose up to 0.25 s
  before the server. That is a timing skew, documented here, not a permanent block.
* `HCZ_096/Map_HC_096CR/Keycard BreakableDoor` keeps its left leaf's colliders outside the animated
  group (`Frame/Door_Left_Col (1)`, 3.6 m boxes). Whether the official game moves them is unknown;
  `CLIENT_QA_REQUIRED`, see `docs/door-collision-full-audit.md`.

### 4.4 The pickup gate: SCP-268 could be unlocked but never collected (fixed)

`Inventories::is_supported_slot_item` (`crates/sl-game/src/inventory.rs`) decides whether the
inventory can hold an item, and `can_collect` refuses anything it rejects. Its list of SCP items
was hand-written: `MICRO_HID`, `JAILBIRD`, `SCP1509`, `SCP1576`, `SCP330`, `SCP1344` - and no
`SCP268`. The rest of the chain worked: the pedestal opened, `OnFirstTimeOpen` cleared the
pickup's `Locked` flag, and the client showed the search prompt, but `Searches::valid` called
`can_collect`, got `false`, and cancelled the search without a message.

SCP-268 is not special here: `SCP500`, `SCP207`, `ANTI_SCP207`, `SCP018`, `SCP2176`, `SCP244A/B`
and `SCP1853` were missing from the same list, i.e. most of the pedestal loot could not be picked
up. The list now contains every item the pedestals hold.

Test: `crates/sl-game/tests/lockers.rs` sweeps the loot of every
`MapGeneration.Distributors.PedestalScpLocker` template in `mapgen.json` (SCP-268 included) and
asserts `can_collect` for each. Before the fix it failed with
`SCP item 32 from a pedestal cannot be collected`.

## 5. Implementation notes (this change)

The original plan in this section is obsolete; the shipped design is in section 4.2/4.2.1. What
changed from that plan:

* Group ids come from `LockerPanelSet` (`0x8000_0000 + n`), **not** from a net id. The collision
  world is built from the same facility/structure list as the distributor, so locker placements
  are known before spawn; no runtime registration or net-id-derived id is needed.
* An instance key (`room:<room>/<path>#<room index>` or `structure:<prefab>#<index>`) identifies
  each locker, and its `placement` matches `collision.rs` exactly. This was the identity hole that
  made two copies of one prefab share one flap.
* The server interpolates linearly between the extracted start and stop poses; Unity's
  `m_StreamedClip` keyframes are not decoded, and `BoxCollider.m_Size` animation is not applied
  (see section 9).
* Tests cover both physics worlds, per-instance independence, SCP-268 and the existing
  door/elevator suites.

## 6. Diagnostics

All off by default, documented in `docs/observability.md`:

| Variable | What it prints |
| --- | --- |
| `SLRUSTED_INTERACT_TRACE=1` | every refused interaction: no template, no door of its own, no collider with that id, out of reach (with the measured distance, the point and the player), door busy (kind, destroyed, cooldown, locks), or the airlock members' locks/cooldowns |
| `SLRUSTED_DOOR_TRACE=1` / `=<net-id>` | door collision state changes; with a net id, every panel collider's world pose per progress |
| `SLRUSTED_MOTOR_TRACE=1` | movement decisions and the sweep contact that stopped a player |
| `SLRUSTED_PHYSICS_TRACE=<item>` | one physical item's spawn inputs, solver motion and wire snapshots; `=<locker group>` dumps a flap's panel collider poses |

The UnityPy probe used for section 4.1 is `D:\Temp\slrusted-lockers\scratch\probe_anim.py`; it reads
any `MainAnimator` (`MainAnimator`) or chamber animator (`_animator`) and prints the controller's
states, transitions and every clip binding with its start/stop values. Keep it outside the repository:
it is a local investigation tool, not part of the build.

## 7. Client QA checklist (SCP:SL 14.2.9, unmodified client)

`CLIENT_QA_REQUIRED` unless marked done:

1. SCP-330: with no keycard, use the control-desk monitor; the inner door opens and closes again
   (the desk panel is the door's only button). Walk in, take a candy, walk out.
2. SCP-330: the outer `330` door still needs `ContainmentLevelOne`; the keycard behind it spawns on
   first opening.
3. Every SCP pedestal (207/244/268/500/1853/2176/1576/1344/1509/018): open with a card holding
   `Checkpoints + ContainmentLevelTwo`, then close it; the keypad and the glass both respond.
4. SCP-268: open the pedestal, pick the hat up; the client must show the search prompt the whole
   time the glass is open, and the server must not push the player away from the pedestal.
5. Weapon lockers and wall medkits: open, take an item, close; the flap must not block the player
   after it opens, and closing must make it solid again (`CLIENT_QA_REQUIRED`).
6. Checkpoint gates (`LCZ_ChkpA`, `LCZ_ChkpB`, `HCZ_EZ_Checkpoint`, `HCZ_106_Rework`): the gate
   opens from its keycard screens, the gate leaves part, the sequence closes it after the open loop
   and the warning.
7. Airlocks: the alarm button locks both leaves; they reopen after the lockdown.
8. Ordinary doors, blast doors and the surface gates: unchanged from
   `docs/door-collision-stability.md` / `docs/door-collision-full-audit.md` checks.
9. Elevators: ride a chamber with a passenger; the cabin colliders carry them.

## 8. Regenerating data

`data/world/identities.json` changed with section 3 and must be regenerated for any checkout that
predates commit `4ec0033`:

```
tools/asset-extract/.venv/Scripts/python -I tools/asset-extract/extract.py \
    "<SCPSL_Data>" data/world identities
```

Add `locker_anim.json` as a new file; `colliders.json`, `mapgen.json`, `identities.json` and door
animation are untouched by this change:

```
tools/asset-extract/.venv/Scripts/python -I tools/asset-extract/extract.py \
    "<SCPSL_Data>" data/world lockers
```

`locker_anim.json` lives in `data/` (a junction in this checkout) and is git-ignored; it is never
committed. Missing or old data degrades to closed, solid flaps.


## 9. Remaining limits

* A locker clip is interpolated **linearly** between its extracted start and stop poses; Unity's
  `m_StreamedClip` keyframes are not decoded. Endpoints and durations match; mid-animation samples
  can differ slightly.
* `BoxCollider.m_Center` animation is applied; `m_Size` animation is observed in `StdLockerA`
  (2.7%, under a centimetre) and counted for binding order, but **not applied** to collision size.
* Locker `animation_time` (1 s) bounds re-interaction; the flap's own `open_time`/`close_time` may
  differ slightly from it.
* Flap geometry follows the server's animation clock, not a byte-for-byte copy of the client's
  Unity Animator blending (`CLIENT_QA_REQUIRED`).
* Official-client QA is required (section 7); the game client was not run.
