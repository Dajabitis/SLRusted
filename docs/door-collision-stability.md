# Door collision and physics stabilization (14.2.9)

Scope: the door/gate colliders that "open" in the official client while the server still
blocks the player, and the stability of the blocked/open transition. All facts here come from
the decompiled 14.2.9 `Assembly-CSharp`, the extracted prefab data in `data/world/`, and the
server's own tests. **The official Unity client was not run for this change** — the acceptance
items below are marked `CLIENT_QA_REQUIRED`.

## How the original keeps a door passable

* `BasicDoor` is a `DoorVariant`. Its `BoxCollider`s live on the animated leaves:
  `DoorVariant.GetColliders` collects every `BoxCollider` under the door and
  `SetColliders` only toggles `isTrigger` while the door is closing
  (`CollisionsDisablingReasons.DoorClosing`). A fully open door keeps **solid** colliders that
  have travelled out of the doorway with the leaf. There is no code that disables a leaf when
  it is open.
* `BasicDoor.GetExactState` measures the distance between `_stateMoveable` and `_stateStator`;
  `IsConsideredOpen` is `GetExactState() > _consideredOpenThreshold` (0.7).
  `AnticheatPassageApproved` also accepts `GetExactState() > _anticheatPassableThreshold`
  (0.2) while the door is not opening.
* The server owns the pose: `FpcMotor.Position` (`MainModule.Position`) is a plain
  `Vector3`. `ReceivedPosition` (the client's `FpcFromClientMessage`) is only a *request*: the
  server moves toward it at the role's speed and answers with
  `FpcPositionOverrideMessage` when the request is too far or a sweep is blocked
  (`PositionOverrideCooldown` 0.4 s). The server never adopts the client's point.

## Reproduced defect

`Session::update_movement` used the synced `FpcState.position` — a 1/256 m fixed-point
encoding (`RelativePosition`) — as the origin of every collision sweep. The server's own pose
was therefore quantized on every frame. Pressed against a closed gate leaf, the capsule crept
toward the panel by up to one quantum (3.9 mm) per frame and ended up a few centimetres
*inside* it. `PhysicsWorld::sphere_cast` implements Unity's `Physics.SphereCast` and ignores
colliders that already overlap the sphere at the origin, so the next sweep found nothing and
the player slid through the closed gate.

That closed-gate tunnelling is the defect reproduced here. Whether it is also the reported "the
gate is open but the server still blocks me" is **not** reproduced on the two surface gates:
with the old code their open walk was already not corrected (a leaf clears the doorway by
~2.9 m, so a walk down the middle never touches one), while the closed walk failed. A capsule
that does end up overlapping a leaf has exactly the same failure mode — the sweep stops seeing
that leaf — so the quantized pose remains the most likely mechanism, but it stays a client-QA
item until the official client reproduces the symptom against this build.

Measured on seed 12345, `Outside/Root_*&*Outside Cams/GateA/Outside/Frme/Unsecured Pryable
GateDoor` (`FpcMotor` trace): the server stopped at x = 38.361, then moved 3.9 mm per frame
while the client kept sending the same walk; after 15 frames the gate stopped blocking.

The panel colliders themselves were correct: both surface gates register one panel per leaf
(`EZ_GateA/Keycard Pryable GateDoor`, `Outside/.../Unsecured Pryable GateDoor`), the closed
pose matches `colliders.json`, and a fully open gate has a clear doorway. The problem was the
server's pose, not the panel motion.

## Change

* `update_movement` takes its sweep origin from the continuous `PlayerRole.position`
  (`FpcMotor.Position` in the original) and falls back to the wire copy only when the role has
  no pose. Only `FpcState.position` is quantized for the network.
* `Session::teleport` (`ServerOverridePosition`) keeps the requested point as the server pose
  and sends its fixed-point encoding, matching the original.
* The crouch-height probe uses the same continuous pose.

Anti-desync thresholds, the override cooldown and the server's movement authority are
unchanged.

## Tests

`crates/sl-game/tests/door_physics.rs`:

* `walking_through_the_open_surface_gate_is_not_corrected` — the `Outside` Gate A pryable gate.
* `walking_through_the_open_ez_gate_is_not_corrected` — the `EZ_GateA` pryable gate.
* Both use `walk_door_scenario_in`, which opens the real door for its own `open_time`, walks a
  player through with no position override, then closes it and asserts the same walk is
  blocked before the door plane. The closed half of each test fails before the change (the
  player ends up past the closed gate) and passes after.

Run: `cargo test -p sl-game --test door_physics`.

## CLIENT_QA_REQUIRED

* Walk through both surface gates in the official client while they are **fully open** and
  while they are still **opening** (the in-between animation curve is linearized: the
  compressed `m_StreamedClip` curve is not decoded, so a mid-animation mismatch between the
  client's leaves and the server's panels is still possible even though both endpoints and
  timings are exact).
* Stand in a doorway while the gate opens and closes; no push, no position override.
* Reproduce the original complaint — the gate looks open in the client but the player is still
  pushed/blocked — and confirm it no longer happens. That symptom was not reproduced by the
  server-side walks.
* Confirm a closed gate blocks a player pushing into it for several seconds.

## Data regeneration

None. No `data/world/` file changed and no extraction was rerun: `colliders.json`,
`identities.json`, `mapgen.json`, `roles.json` and `items.json` stay as they are.

## Still out of scope

* SCP-096 prying (`PryableDoor.TryPry` / `RpcPryGate`) is not ported. The original pry is a
  separate `PryGate` trigger that does not change `TargetState`, so its collider handling must
  be modelled with the pry animation when that ability lands.
* The doors that have extracted panel travel but no colliders in their own group
  (`LCZ_173/LCZ PortallessBreakableDoor` id 34, `HCZ_Testroom/...` id 212) are duplicate
  identities; their colliders live on the sibling object (12 panels each) and move correctly.
