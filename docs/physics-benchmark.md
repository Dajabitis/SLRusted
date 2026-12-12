> **Historical reference — not current acceptance.** Kept at this path because source code or tooling refers to it. Version-specific claims and measurements apply only to the original recorded run. See [current status](../STATUS.md) and [documentation index](HISTORY.md).

# Facility rigid-body physics

`PhysicsWorld` keeps the existing Facility BVH and its query indices. Rapier has its own
broad phase for rigid-body contacts and local pickup queries. The importer keeps the solid
Facility layers that can contact an extracted pickup. It shares converted mesh shapes across
placements and uses a full-resolution heightfield for terrain contacts. The legacy queries
continue to use their original sampled terrain. Door and window groups use the same open or
broken state in both worlds. Elevator chambers feed their pose to position-based kinematic
bodies.

Each pickup or projectile is associated with its Mirror net id and Rapier body handle.
Firearm world models contribute the collider parts selected by their attachment code.
Normal throws and grenades request CCD. A physics update reads only awake bodies and bodies
that went to sleep during that update. The game owns registration, pickup, damage and despawn.
HE uses the extracted detection mask, line of sight, the original mass curve and the surface
point nearest the blast. Rapier applies the resulting velocity change as an impulse at that
point. [Unity Rigidbody.AddExplosionForce](https://docs.unity3d.com/6000.0/Documentation/ScriptReference/Rigidbody.AddExplosionForce.html)

## Reproduce

Generate the game data per the README, then refresh the colliders with
`extract.py ... colliders`. That command also writes the matching `mapgen.json`. The
benchmark runs each case against Facility seed 12345, a deterministic structure distribution
and geometry extracted from 14.2.9. Rapier runs on one thread.

```sh
cargo run --release -p sl-game --features physics-profiler --example physics_bench -- legacy
cargo run --release -p sl-game --features physics-profiler --example physics_bench -- hybrid
```

The legacy mode exercises the original map queries and 100 legacy-style sphere sweeps. Its
pickup scenarios exercise the existing Mirror observation path. They have no rigid-body
simulation or blast impulse. Both modes time the same BVH query loop. The hybrid mode settles
the pickup set before sampling, keeps 100 bodies active by relaunching them periodically,
and wakes another 100 with local sphere queries and velocity changes. The elevator check
moves an extracted chamber with a pickup on its floor while toggling a Facility door group.

The program reports mean, p95 and p99 in microseconds. Rapier's counters split collision
detection and solver cost. The Mirror measurement includes batching for one simulated ready
observer and excludes I/O. Windows CPU and resident memory figures are process measurements.
Sub-millisecond CPU intervals can round to zero. Release build times for the collision world
exclude JSON decoding. Each run is a microbenchmark, with no players, authentication, voice
or live transport.

## Recorded run

Windows, Core i5-11400F, Rust 1.99.1, release build with `physics-profiler`. Times in
the tables are mean / p95 / p99 in µs. The benchmark uses five representative pickup
types with a uniform test mass of 1 kg.

| Map workload | Legacy | Hybrid |
| --- | ---: | ---: |
| 20 rays + 20 sphere checks, door state and chamber pose | 71.05 / 111.50 / 131.10 | 67.85 / 86.90 / 112.20 |
| Same workload + 100 legacy sphere sweeps | 608.02 / 826.50 / 1135.40 | 557.70 / 623.50 / 721.50 |
| Build wall / CPU time, ms | 61.5 / 62 | 298.1 / 297 |
| Resident increase across build, MiB | 19.5 | 93.8 |
| Process peak during build, MiB | 61.2 | 132.9 |

| Pickup workload | Legacy physics | Hybrid physics | Legacy Mirror | Hybrid Mirror | Hybrid active peak → final |
| --- | ---: | ---: | ---: | ---: | ---: |
| 0 | 0.02 / 0.10 / 0.10 | 0.03 / 0.10 / 0.10 | 0.41 / 0.40 / 0.80 | 0.42 / 0.40 / 0.70 | 0 → 0 |
| 50 sleeping | 0.02 / 0.10 / 0.10 | 0.03 / 0.10 / 0.10 | 5.52 / 5.70 / 7.30 | 5.70 / 6.20 / 10.10 | 0 → 0 |
| 200 sleeping | 0.03 / 0.10 / 0.10 | 0.03 / 0.10 / 0.10 | 20.30 / 22.90 / 33.10 | 20.08 / 22.40 / 33.00 | 0 → 0 |
| 500 sleeping | 0.02 / 0.10 / 0.10 | 0.04 / 0.10 / 0.20 | 54.34 / 64.70 / 79.60 | 55.17 / 66.60 / 81.20 | 0 → 0 |
| 100 moving | — | 524.28 / 753.40 / 954.00 | — | 27.59 / 139.20 / 159.10 | 100 → 100 |
| Impulse to 100 sleepers | — | 175.26 / 568.80 / 984.80 | — | 18.28 / 29.20 / 147.20 | 100 → 1 |

The impulse's first step cost 984.8 µs. Collision detection and the solver averaged
263.5 µs and 39.0 µs with 100 moving bodies, and 73.9 µs and 51.3 µs across the burst
scenario. A moving Facility chamber carried the pickup 5 m while the door toggled.
That workload took 25.39 / 27.70 / 36.50 µs per step.

The process spent 0.547 CPU seconds across 1,000 steps with 100 moving bodies, including
the measured Mirror workload. At 50 Hz this workload would consume about 2.7% of one core.
At 500 sleeping pickups, the legacy and hybrid windows used 0.062 and 0.047 CPU seconds
respectively. Both sent 11,099 Mirror batch bytes, including time snapshots and pings.
The corresponding resident sizes were 65.7 MiB and 152.8 MiB. The 100-moving case
produced 302,691 batch bytes over 1,000 steps with one observer.

The main tradeoff is map import. The hybrid retained about 74 MiB more after building
the collision world. It imports 7,984 eligible collider instances using 492 shared mesh
variants and a separate broad phase. Experiments seeding that broad phase in batches
of 512 produced a comparable 94.2 MiB resident increase. Further memory work should
measure allocation by shape and BVH, then assess sharing converted map geometry across
rounds and tighter collider residency around occupied regions.

## Re-run after the throw-frame fix

The same machine and seed were measured again after the `rot_h` waypoint conversion. The
conversion runs on the spawn path only and does not touch the solver loop. Build CPU was
0.312 s, the resident delta +93.2 MiB and the peak 132.1 MiB. Times are mean / p95 / p99 in
us.

| Workload | Physics | Mirror | CPU, s | Resident, MiB |
| --- | ---: | ---: | ---: | ---: |
| 50 moving | 263.9 / 368.3 / 479.8 | 14.0 / 68.9 / 84.4 | 0.266 | 152.8 |
| 200 moving | 1216.1 / 1690.3 / 1955.8 | 59.6 / 269.8 / 356.5 | 1.281 | 152.8 |
| 500 moving | 2676.1 / 3471.5 / 4369.3 | 175.0 / 710.2 / 842.4 | 2.844 | 153.2 |
| 100 impulse burst | 226.6 / 790.6 / 1247.6 | 19.7 / 52.2 / 147.8 | 0.031 | 152.8 |
| 500 sleeping | 0.03 / 0.10 / 0.10 | 52.2 / 64.9 / 77.7 | 0.062 | 152.7 |
| Moving chamber and door toggles | 18.3 / 25.0 / 30.3 | — | — | — |

The first step after the impulse burst took 1433.8 us. Collision detection and the solver
cost 285.2 and 40.7 us per tick with 100 moving bodies, 616.4 and 88.8 with 200, and 1110.9
and 209.1 with 500. Queries plus the kinematic chamber pose took 69.5 / 91.5 / 119.3 us
without legacy sweeps and 569.4 / 637.0 / 799.1 us with 100 of them.

## PhysX comparison

Build the LabAPI oracle from `tools/oracle-plugin` against the official 14.2.9 dedicated server.
In an isolated server directory, install SLOracle with the regular LabAPI plugins layout.
Use `hoster_policy.txt` with `gamedir_for_configs: true` to give LabAPI an isolated plugin root.
Disable idle mode for the fixed-step fixture. Set `SLORACLE_PHYSICS=1`,
`SLORACLE_OUT=<checkout>/data/research/physics` and `SLORACLE_QUIT=1` before starting the
dedicated server. The probe writes `physics.json` and then asks the server to exit.

```sh
cargo test -p sl-physics compares_drop_rest_and_wake_with_the_official_server
```

The probe and Rust test use the same sphere, floor, gravity and upward impulse. They compare
selected heights during free fall, at rest and after impact, and verify sleeping before the
impulse and waking after it. The test skips when the local oracle file is absent. The fixture
uses a tolerance of 5.5 cm, including differences in when the fixed-update callback samples
the pose. It establishes a controlled comparison against PhysX. Live Facility trajectories
and PhysX throughput still need comparable workloads.

## Remaining compatibility work

- The graphical client still needs a pass for drop, throw, retrieval, pickup motion on a
  moving elevator, closed doors, broken windows, Surface terrain and joining while pickups
  are in flight or asleep.
- Contact manifold generation, sleep timing, static friction, inertia and CCD differ
  between Rapier and PhysX. The HE conversion uses Rapier's inertia response and needs
  per-item trajectory measurements.
- Door panels switch contact by door state. Animated panel sweeps and the brief vanilla
  distribution freeze for locker contents need their own reference scenarios.
- SCP-018 needs its distinct active physics module and hit registration. SCP-2176 requires
  its collision-triggered shatter, door, lighting and Tesla effects. The trajectory-driven
  seasonal projectiles also need separate gameplay work.
