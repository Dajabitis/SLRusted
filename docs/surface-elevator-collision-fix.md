# Surface elevator passenger collision investigation

Status: the server-side defect is reproduced and covered by tests. The reported client symptom
has **not** been verified as fixed in the official client. No particular invisible collider has
been established as the cause of that symptom without a matching client/server trace.

## Reproduction and cause

On the extracted 14.2.9 Gate A geometry, a test that leaves the real server motor in control
and sends a stationary chamber-relative position fails on the integration baseline. Soon after
departure the continuous server position is already about 0.23 m away from the same point in
the chamber. Earlier pickup tests deliberately teleported their observer to the cabin every
frame; they therefore did not exercise the passenger's server motor.

In the local 14.2.9 dedicated-server code, `ElevatorChamber.UpdateSequence` moves the chamber
and calls `ElevatorWaypoint.OnMoved`. `FirstPersonMovementModule.OnWaypointMoved` carries the
continuous player position by the change in the chamber's position and rotation. The original
server's movement tracer keeps waypoint-relative samples. SLRusted updated the chamber's
waypoint and collision body, and reconstructed the client's target in the new frame, but left
`PlayerRole.position` in the old world frame. Thus a sweep could start outside its moving cabin,
and the discontinuous switch to the other shaft could make the client's claimed point very far
from the server position. A rejected target can result in a position override. This is a proven
server defect and a plausible source of the report, not proof of the cause of the particular
client incident.

The server now moves only players whose **server-accepted** FPC waypoint is that chamber. It
applies the rigid position and rotation change to their continuous positions before movement
and collision sweeps. It also carries historical samples recorded in that waypoint frame; the
shaft change no longer appears as player velocity or expands the history across the map. The
client's last received waypoint alone cannot attach an outside player to a chamber. The
existing continuous-position sweep and duplicate-identity ownership fixes remain in place.
No position override or motor reset is issued for a normal platform move. The large shaft
change itself is part of the original chamber trajectory, not an extra network teleport.

## Investigation of collision and synchronization

| Question | Evidence and limit |
|---|---|
| Platform motion / double motion | The original callback moves a waypoint child once. The new server path carries the accepted continuous pose once, before the normal motor update. The tests send independent client position messages and check the resulting position and override packets. |
| Quantized or stale sweep position | The sweep continues to use `PlayerRole.position`, not the 1/256 m wire copy. Before this fix that continuous position was stale with respect to the moving chamber. |
| Penetration resolution | The Rust player motor uses casts and sliding, rather than a general large depenetration impulse. A particular overlap or collision behind the reported client incident has not been traced. |
| Surface and chamber collision | The generated-map test checks the extracted Gate chamber floor and walls, an actual player sweep against a wall, and the two animated floor-door groups. It checks a closed door blocks entry and an open arrival door permits exit. It does not establish which collider the reporting client hit. |
| Body pose / BVH | `pose_chambers` updates each collision body to the gameplay pose; the dynamic query instances are rebuilt at that pose. The static BVH and its door ownership are unchanged. Tested positions and surfaces follow the chamber, but every point of every shaft was not exhaustively audited. |
| Triggers and special safety objects | Player casts use `Filter::solid`; chamber collision bodies omit extracted triggers. The original `ElevatorSquish` enables its separate trigger for a specific arrival; its complete gameplay effects are not implemented by this change. No evidence links it to the reported Gate symptom. |
| Duplicate identities | The generated-map fixture includes the existing duplicate-owner mapping and animated door panels, as the server does. No duplicate identity was shown to cause this incident. |
| Client/server sequence | The Rust sequence uses the destination and floor doors to close, depart, transfer shafts, arrive and open. Tests cover these server transitions. They do not prove the actual client's timing or state matched the server during the report. |

`ElevatorManager` registers the default and group-specific chamber prefabs and spawns a chamber
for each group with floor doors. The Rust fixture exercises this arrangement for Gate A and an
LCZ group. A complete comparison of every group and its client-side panel materials remains open.

The locally extracted `ElevatorChamber Gates` contains solid side, back, ceiling and floor
colliders, including side colliders on `InvisibleCollider`. In a separate controlled wall test,
`SLRUSTED_MOTOR_TRACE` recorded a sweep contact with
`ElevatorChamber Gates/Colliders/Left Side (Facing Backwall)` (group 0); this was the expected
wall stop during an intentional move, not evidence that it caused the original report. The
same run logged chamber and passenger deltas and animated floor-door state. The animated internal `MovingPart`
of that Gate prefab has no collider in its hierarchy; the separate floor doors have their own
animated collision groups. This observation does not prove that leaving the cabin during a
trip is impossible in the official game. The internal door colliders of other chamber types
are not animated by the current server; this remains a known limitation.

## Client panel exceptions

The local previous `Player.log` contains the reported `ElevatorPanel.RefreshPanel` exceptions
through `AssignChamber`. In 14.2.9 the stationary refresh accesses the assigned chamber,
destination door, material array and target renderer; a bad level or uninitialized reference
can therefore be relevant. The log does not include enough state to identify which value was
wrong or to connect those exceptions to passenger collision. They are not treated as the
root cause of this fix.

## Tests and diagnostics

- The original failing test is in `crates/sl-game/tests/elevator_physics.rs`. The updated
  fixture registers animated door panels and duplicate owners just as the server does.
- Tests drive movement through the FPC message path, with no per-frame passenger teleport:
  entry and exit, closed floor door, cabin walls and floor, surface arrival, a passenger near
  the door, jump and movement, two passengers, disconnect, three trips at 24/60/120 Hz, two
  LCZ trips, a forged waypoint and a new session after discarding a moving round.
- The round test constructs a fresh session; it does not exercise the full network fast-restart
  handshake. The history unit test checks a shaft transfer preserves local sample distances and
  leaves samples in other frames untouched. Existing pickup and grenade tests remain in place.
- Validation on 26 November 2026, using the local extracted 14.2.9 data:

  | Check | Result |
  |---|---|
  | `cargo fmt --all --check` | Passed. |
  | `cargo clippy --workspace --all-targets -- -D warnings` | Passed with no warnings. |
  | `cargo test -p sl-game --no-fail-fast` | 740 passed. |
  | `cargo test -p sl-physics --no-fail-fast` | 28 passed. |
  | `cargo test -p sl-mapgen --no-fail-fast` | 14 passed. |
  | `cargo test --workspace --no-fail-fast` | 1,038 passed, none failed, one ignored (`live_central_server_token_key`, which contacts the real Central Server). No Query-port failure occurred in this run. |
  | `cargo build --release -p slrusted` | Passed. |
  | Gate wall and door scenario with elevator, motor and door tracing enabled | Passed; the intentionally requested wall contact was logged. |

Set `SLRUSTED_ELEVATOR_TRACE=1` to log chamber id, group, waypoint, sequence, destination,
old/new poses, platform displacement and passenger displacement. `SLRUSTED_MOTOR_TRACE=1`
adds motor rejections, overrides and sweep contact group/path; `SLRUSTED_DOOR_TRACE=1` adds
floor-door collision state. These are off by default. Save matching server and `Player.log`
traces around departure and arrival before attributing the reported push to a collider.

## Changed files and commits

- `crates/sl-game/src/elevators.rs`: expose chamber frames to the session.
- `crates/sl-game/src/session.rs`: move accepted passengers, rebase movement history and trace
  chamber motion.
- `crates/sl-game/tests/elevator_physics.rs`: regression and generated-geometry scenarios.
- `README.md`, `PLAN.md`, and this report: behavior, limitations and validation status.
- `c0d5c04`: regression test, verified to fail before the fix.
- `30702d9`: passenger frame fix, broader tests and initial report. The validation results are
  recorded by the subsequent documentation commit.

No extractor changed and no local game-derived data needs regeneration for this change. Game
assets, decompiled files, logs and cached keys must remain outside Git.

## Official-client acceptance still required

With a 14.2.9 client, record the seed and travel Gate A and Gate B in both directions, standing
in the center and near each door. Walk and jump during travel, repeat trips with two players,
and verify closed doors, the cabin floor, arrival and exit, including a disconnect and round
restart. Check other elevator types and whether walking into the shaft is possible in the
original game. Compare matching traces for passenger deltas, floor-door state, contact group and
any override. Only a successful client test can confirm the reported symptom is resolved.
