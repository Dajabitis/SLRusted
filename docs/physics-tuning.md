# Rapier tuning after client testing

This pass follows 12 successful manual checks out of 18 in the official SCP:SL 14.2.9 client.
The data and reference fixtures come from the installed 14.2.9 dedicated server. The older
14.2.8 and 14.1.3 sources are historical references for the affected pickup and throwable paths.

## Parameter audit

| Parameter | 14.2.9 source and server behavior |
| --- | --- |
| Effective mass | All 43 extracted prefab bodies start at 1 kg. `PickupStandardPhysics.UpdateWeight` replaces that value with `max(0.001, Info.WeightKg)`. Firearm drops use the inventory weight including attachments. COM-15 and Logicer have extracted base weights of 0.65 and 9.70 kg. The same 1 N·s impulse gives about 1.54 and 0.103 m/s respectively at those base weights. |
| Linear and angular damping | Extracted linear/angular pairs are 0/0.05, 0/0, 1/3 and 0.1/0.6. Rapier coefficients are converted once at spawn to match the Unity per-step velocity multiplier. Integration order can still differ during contact. |
| Center of mass and inertia | The 43 prefabs use automatic center and inertia. Rapier computes them from the compound collision geometry and the effective mass. The importer can preserve explicit values when serialized. `ThrowableItem.PropelBody` overrides the center to the local origin for a live throw. |
| Gravity and timestep | PhysicsManager gravity is `[0, -9.81, 0]`, with the prefab's Use Gravity flag. TimeManager sets a fixed step of approximately 20 ms. Catch-up remains capped at four steps. |
| Collider material | All 82 explicit collider placements in the export have equal static and dynamic coefficients. Friction varies between materials. Unity has no project-level replacement for its default material. Pair combine precedence agrees with Rapier after mapping Unity's serialized enum. |
| Restitution | The project suppresses bounces below 2 m/s. The contact hook applies that cutoff to the closing normal velocity. The regression verifies a slow bounce is suppressed and a fast rebound is retained. |
| Solver and sleeping | PhysX has 6 position and 1 velocity iterations, 1 cm contact offset, 10 m/s max depenetration, 7 rad/s default angular cap, and a mass-normalized sleep energy of 0.005. Rapier runs 4 outer iterations with its native internal stabilization and sleeping rules. Its 2 cm contact prediction distance is numerically equal to the sum of two default Unity offsets. The algorithms differ. The angular limit and PhysX energy criterion still need direct behavioral mapping. |
| Throws and blast impulses | Throw velocity and torque still use the item's existing rules. Normal impulses use mass and inertia. HE uses the original velocity-change mode with its mass attenuation curve, cover and the point on the body nearest the explosion. Numerical angular response from a blast still depends on the solver and compound inertia. |

[Unity damping](https://docs.unity3d.com/6000.0/Documentation/ScriptReference/Rigidbody-linearDamping.html),
[Unity Physics settings](https://docs.unity3d.com/6000.0/Documentation/Manual/class-PhysicsManager.html),
[Unity combine precedence](https://docs.unity3d.com/6000.0/Documentation/Manual/collider-surfaces-combine.html)

## Sliding

The official server's test box with a 2 m/s initial sideways velocity traveled **0.4868 m**
on a level box floor. Rapier's native contact model traveled **1.0141 m**. The compatibility
adjustment traveled **0.5046 m**, within **1.8 cm** of the reference. The same test fixtures
held a stationary box on a 25-degree incline with static friction 0.8 and dynamic friction 0.2.

The installed game uses patch friction with improved patch friction disabled. The original
model can apply the full normal force to two friction anchors. The adaptation applies this
effect only to cuboid pairs with at least two solver contacts. The branch for materials with
distinct static and dynamic values estimates whether tangential motion can stop within one
step of the available kinetic friction budget. Both behaviors have regression tests. Meshes,
terrain and compound weapon trajectories still need reference cases before extending the
patch adjustment to those shapes.

[Unity collider friction](https://docs.unity3d.com/6000.0/Documentation/Manual/collider-surface-friction.html),
[PhysX material flags](https://github.com/NVIDIAGameWorks/PhysX/blob/4.1/physx/include/PxMaterial.h)

## Jitter and diagnostics

The old chamber code sent each gameplay frame's endpoint directly to the next physics step.
At a 60 Hz game update and 50 Hz solver that produced uneven kinematic velocities even for
constant gameplay velocity. The new code samples successive chamber poses at each fixed
tick, accounting for carried fractional time. A regression uses a mixed 45/60/75 Hz schedule.
This confirms a server-side cause for moving platforms in the test fixture.

For contacts with restitution, low-speed bounce was another server-side discrepancy. The
oracle confirms sliding and grip in controlled scenes. The owner's visible jitter still
needs a synchronized official-client capture to identify which part comes from solver motion,
the client correcting an awake pose, or interpolation after a frozen snapshot.

`PickupStandardPhysics` sends active corrections every 250 ms, and the client may apply the
awake pose immediately. A frozen update uses client interpolation. Waypoint-relative position
truncates at 1/256 m and the quaternion uses four signed bytes. This pass keeps the existing
cadence, packet encoding and sleep/wake snapshot types.

The medkit integration trace showed the server position changing by roughly 0.4 mm between
the first frozen RPC and its terminal SyncList. Both packets used the same packed coordinates.
That fixture showed sub-millimeter settling and no transmitted position jump in this interval.

Set `SLRUSTED_PHYSICS_TRACE=<net_id>` before launching SLRusted to record one item. The
`physics trace step` lines record raw server poses, velocities, sleep state and substeps.
The `physics trace wire` lines record the sequence, wall time, packed waypoint/coordinates,
quaternion bytes and whether velocity is present. Remove the variable and restart to turn
the trace off. Use the same throw with one standing observer and one late joiner, and
compare the capture with both traces.

## Elevator regression

The original 14.2.9 `ElevatorChamber.UpdateMovement` runs a departure curve in one shaft
and an arrival curve in another. A Gate chamber on seed 12345 changed origin by about 480 m.
SLRusted fed this discontinuity to `set_next_kinematic_position`. Rapier derives contact
velocity from that pose change over a fixed step. The original real-map test left the COM-15
more than 450 m from the cabin. Handling the shaft change alone still failed. On descent the
floor accelerated away from the item, which reached about 46 m/s downward before the shaft
change and passed below the receiving cabin floor. Both failures were visible in Rapier.
[Rapier rigid-body guide](https://rapier.rs/docs/user_guides/rust/rigid_bodies/)

Facility places the extracted solid chamber colliders on a Rapier position-based kinematic
body. The session initializes it at the selected floor door's target pose. Subsequent
gameplay poses are sampled at the fixed ticks, including elapsed time carried across frame
boundaries.

The dedicated-server DLL's `PickupStandardPhysics.OnWaypointChanged` parents the pickup to
the chamber transform. `OnWaypointMoved` rotates its relative linear velocity. SLRusted now
expresses the chamber and its contents in the sampled waypoint frame before solving
collisions, and applies the shaft offset as a separate origin change. This preserves relative
pose and velocity through the shaft transfer. The solver still applies gravity, contacts,
inertia, damping and impulses. The BVH uses the gameplay pose, which may be ahead of the
fixed physics sample. A pickup or projectile spawned during travel is transformed from the
gameplay frame to the sampled frame. Replication uses the matching physics frame for
waypoint selection and compression, then projects the pose to gameplay space for world
queries. The existing Mirror messages, cadence and freeze rules are used.

`real_elevator_round_trips_keep_pickups_and_grenade_in_their_waypoint` uses the game session,
the generated map and the extracted 14.2.9 chamber, doors, weapon and projectile prefabs.
It exercises two directions and a repeated trip at game update rates of 24, 60 and 120 Hz
with the extracted fixed step of about 20 ms. The test checks the cabin floor against room
geometry, drop requests for medkits in both directions, the COM-15 and Logicer together,
the destination floor doors, bounded local motion and decoded pickup RPC positions.
The HE goes through the throw request and wall impact, stays live through the shaft transfer,
detonates during arrival, damages the player and produces one stock
`GrenadeExplosionMessage` at the cabin waypoint. The test verifies the server's outgoing
Mirror batch. The dedicated DLL sends the effect event in `EffectGrenade.ServerFuseEnd`.
The original report described a disappearing grenade without sound. In SLRusted,
an out-of-range removal bypasses sending the effect event. The reported throw has no
matching server trace to establish its actual exit reason or whether its client received
the event.

In the traced run the maximum cabin-local displacement of the pickups per game frame was
0.0664 m at 60 Hz, 0.1328 m at 24 Hz and 0.0039 m at 120 Hz before the explosion. The first two
rides included drops from hand height. At the third ride's shaft change, the HE's local
height stayed within 0.1 mm and its relative linear speed stayed near 1.9 m/s across the
surrounding ticks. Its deepest contact penetration was 5.9 mm. The fuse expired 3.500 s
after the throw and the next game update enqueued the effect for one ready observer.

```powershell
cargo test -p sl-game --test elevators -- --nocapture
$env:SLRUSTED_PHYSICS_TRACE = '<pickup or projectile net id>'
$env:SLRUSTED_ELEVATOR_TRACE = '1'
```

Set the variables before starting the server to enable detailed traces. Each selected
fixed step includes the tick, actual step duration, chamber pose before and after,
derived chamber speed, item world and cabin-local poses, velocities, sleep transition,
active contact pairs, contact points and the deepest penetration. The wire trace includes
packed position, rotation and optional velocities. For a selected grenade there are separate lines for the
launch, removal reason, fuse and number of ready recipients of the effect message. Remove the
variables and restart to disable the trace.

### Throws from inside a chamber

`FpcMouseLook.GetSyncValues` encodes the player's horizontal look angle relative to the
player's current waypoint (`FpcState.rot_h`); inside a chamber that waypoint is the
`ElevatorWaypoint`. The server used to decode it as a world yaw, so every server-derived
direction inside a cabin was rotated by the chamber yaw. Cabin 0 of seed 12345 sits at about
206.6 degrees: a view that is 153.4 degrees relative to the cabin decoded as 153.4 degrees
world instead of -53.2 degrees. `Session::view_yaw` and `camera` now pass the synced angle
through `Waypoints::world_yaw`, and the server writes it back through `relative_yaw`. The
vertical angle stays absolute. Normal grenade throws never took this path:
`ThrowableItemRequestMessage.CameraRotation` is the absolute world rotation of
`PlayerCameraReference`, which is why their flight was correct while internal drops were
not.

`t_drop_inside_a_rotated_cabin_follows_the_world_view` drops a medkit towards four world
directions, standing and during travel, and fails without the conversion with a decoded yaw
rotated by the chamber yaw.

`SLRUSTED_ELEVATOR_TRACE` and `SLRUSTED_PHYSICS_TRACE` now also log a `trace_spawn` line for
every drop and every thrown projectile: the moment, the request kind, the view yaw and
pitch, the view direction in world and waypoint space, and the gameplay and fixed-step
chamber motion. A moving cabin therefore shows whether the spawn frame or the direction is
wrong, separately.

### Grenades and items in a moving chamber

`grenade_throws_from_a_cabin_follow_the_camera` checks four world directions inside the
cabin and the inheritance of the client's `PlayerVelocity` in the spawned velocity.
`grenade_detonates_before_during_and_after_the_shaft_change` ends the 3.5 s fuse before the
trip, during the shaft transfer and in the destination cabin. The rigid body stays with the
chamber across the transfer, and the decoded `GrenadeExplosionMessage` resolves to the
projectile's own last pose. The client does not use that message for sound or visuals:
`ExplosionUtils.Init` installs an empty `NetworkClient.ReplaceHandler`, and `EffectGrenade`
schedules its own `PlayDelayed` from `TargetTime` on the live object. A projectile that is
destroyed before its fuse therefore disappears silently, without touching the wire format
or the fuse time.

`nine_items_of_mixed_mass_ride_the_cabin_twice` keeps nine pickups between 0.25 and 15 kg in
one cabin for two rides across a shaft change at 60 Hz. The largest horizontal drift was
0.008 m, the largest cabin-local step 0.0055 m and the peak speed 0.021 m/s; 675 decoded
pickup RPCs carried the chamber waypoint. The waypoint bounds matter: a pose outside the
`ElevatorWaypoint` box is not an elevator-relative position at all, and the game then assigns
the nearest static waypoint, which puts that pickup in the wrong frame for every client.

### Elevator fix performance

These are medians of three paired release runs on seed 12345 with one simulated Mirror
observer. Each step entry is mean / p95 / p99 in µs, listed before and after the elevator
fix. CPU is process time over the sample window, including replication. The last row
times the moving chamber with one pickup and the same door state updates on both builds.
The new build configures the chamber waypoint using the extracted bounds.

| Workload | Step before, µs | Step after, µs | CPU, s before → after | Resident MiB before → after | Active, peak → end |
| --- | ---: | ---: | ---: | ---: | ---: |
| 50 sleeping | 0.03 / 0.10 / 0.10 | 0.03 / 0.10 / 0.10 | 0.000 → 0.000 | 141.7 → 141.5 | 0 → 0 |
| 200 sleeping | 0.03 / 0.10 / 0.10 | 0.04 / 0.10 / 0.10 | 0.016 → 0.016 | 146.8 → 146.7 | 0 → 0 |
| 500 sleeping | 0.03 / 0.10 / 0.10 | 0.04 / 0.10 / 0.20 | 0.062 → 0.062 | 152.7 → 152.4 | 0 → 0 |
| 50 moving | 265 / 368 / 460 | 268 / 386 / 474 | 0.281 → 0.281 | 152.8 → 152.5 | 50 → 50 |
| 200 moving | 1261 / 1767 / 2124 | 1230 / 1681 / 2007 | 1.328 → 1.297 | 152.8 → 152.5 | 200 → 200 |
| 500 moving | 2790 / 3578 / 4361 | 2787 / 3640 / 4546 | 2.969 → 2.969 | 152.9 → 152.9 | 500 → 500 |
| Wake 100 by impulse | 234 / 798 / 1499 | 221 / 715 / 1289 | 0.047 → 0.047 | 152.8 → 152.5 | 100 → 1 |
| Moving chamber and door updates | 28.74 / 36.20 / 48.40 | 17.75 / 23.40 / 28.50 | — | — | — |

A later run on the same machine after the throw-frame fix reproduced the "after" column
within run-to-run noise: it is a scalar conversion on the spawn path and does not touch the
solver loop. That run measured 50/200/500 moving bodies at 263.9 / 368.3 / 479.8,
1216.1 / 1690.3 / 1955.8 and 2676.1 / 3471.5 / 4369.3 us, process CPU
0.266 / 1.281 / 2.844 s at 152.8 MiB resident, the impulse burst at
226.6 / 790.6 / 1247.6 us and the moving chamber with door updates at
18.3 / 25.0 / 30.3 us.

For 500 moving bodies the mean and CPU time held steady and p99 rose about 4%.
The isolated moving-chamber sample measures continuous travel. The gameplay regression
above tests the shaft relocation separately.

## Reproduce

Refresh `colliders.json` and its paired `mapgen.json` with `extract.py ... colliders`.
Run the isolated LabAPI probe from [the benchmark instructions](physics-benchmark.md).
The probe now generates `sliding.json` alongside `physics.json`.

```sh
cargo test -p sl-physics with_official_server -- --nocapture
cargo run --release -p sl-game --features physics-profiler --example physics_bench -- native
cargo run --release -p sl-game --features physics-profiler --example physics_bench -- hybrid
```

The `native` mode uses the current harness with the pre-tuning Rapier contact and damping
behavior. Both modes use the same kinematic sampler for the separate elevator case.
The previous release harness was also run before modifying source.

## Performance

Same Facility seed 12345, Windows and Core i5-11400F, release build, one solver thread, one
simulated ready Mirror observer. Each entry is mean / p95 / p99 physics time in µs. CPU is
process CPU seconds over the measurement window, including Mirror. A short idle window
can round to zero on Windows.

| Workload | Native | Tuned | CPU s, native → tuned | Resident MiB, native → tuned | Active peak → final |
| --- | ---: | ---: | ---: | ---: | ---: |
| 50 sleeping | 0.04 / 0.10 / 0.10 | 0.03 / 0.10 / 0.10 | 0.000 → 0.000 | 141.5 → 141.5 | 0 → 0 |
| 200 sleeping | 0.05 / 0.10 / 0.20 | 0.03 / 0.10 / 0.10 | 0.031 → 0.031 | 146.8 → 146.8 | 0 → 0 |
| 500 sleeping | 0.06 / 0.10 / 0.20 | 0.05 / 0.10 / 0.10 | 0.062 → 0.062 | 152.7 → 152.7 | 0 → 0 |
| 50 moving | 282 / 429 / 530 | 294 / 477 / 672 | 0.297 → 0.297 | 152.7 → 152.7 | 50 → 50 |
| 200 moving | 1454 / 2291 / 3090 | 1293 / 1883 / 2269 | 1.438 → 1.359 | 152.8 → 152.7 | 200 → 200 |
| 500 moving | 2912 / 3755 / 4743 | 2937 / 3971 / 5073 | 3.125 → 3.109 | 153.1 → 153.2 | 500 → 500 |
| 100 moving | 554 / 831 / 1024 | 551 / 804 / 995 | 0.594 → 0.578 | 152.7 → 152.7 | 100 → 100 |
| Wake 100 by impulse | 206 / 736 / 1124 | 239 / 810 / 1329 | 0.031 → 0.047 | 152.7 → 152.7 | 100 → 1 |

The original executable measured 672 / 1051 / 1299 µs with 100 moving before code changes.
The same-harness native run shows the variation between process runs. The tuned run held
memory steady and produced higher tail times in the 50/500 moving and mass-wake cases.
Map import cost 0.328 CPU seconds in both same-harness runs. Raw logs are under the local
ignored `data/research/physics` directory.

## Client checks still open

Repeat all six elevator scenarios in the official client. Verify HE audio and effects from
inside the cabin and as a second observer, then join during travel and compare the cached
pickup pose. The automated fixture exercises one Gate chamber with a throw toward a side wall.
The animated inner cabin panels are currently outside the collision port. Test the other
chamber variants and throws toward the doorway separately.
