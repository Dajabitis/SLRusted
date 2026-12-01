# Round 4 gameplay: preliminary investigation

Baseline: `572d7bb1f0ab8d1851190f61cbe0ec9d6c4694cf`, branch `optimization/round4-gameplay`. This is an incomplete investigation, not a performance acceptance or a production optimization. No gameplay or runtime behavior was changed. The official client was not launched.

## Findings and scope

The Round 3 P1b bundle was rejected for p95/p99 regressions; its scratch, ground-cache, crouch and camera changes were not revived. The prior audit identifies movement/spatial queries as substantial at 100–200 Dummy, with 0.518/1.174 ms retained movement p95 respectively, but its worker paths executed no jobs and its profiler lost samples. Round 3 already addressed other gameplay paths; Simulation and Network own their respective Round 4 paths.

| Subsystem | Cadence/dependencies | Cost and opportunity |
| --- | --- | --- |
| Movement, ground and motor sweeps | Gameplay tick; ordered motors, current physics and waypoint state | Per-player capsule/ground queries plus sorted traversal. Existing speculative motor work is read-only and stamp-validated; owner applies in order. |
| Crouch | Gameplay tick, current stance and geometry | Clearance batches only when eligible; do not skip the authoritative cast when needed. |
| Hitbox motion | Gameplay tick after movement; pose assets and role state | Empty poses return immediately. Existing parallel path additionally requires `order.len() <= 128` and executor admission; 200 players cannot use that path as written. Damage and history order must remain intact. |
| Spatial queries, SCP-1853 and explosions | Effect/explosion events, current geometry and roles | Existing preparation batches require eligible inputs. Damage and callbacks remain ordered; unrelated explosions cannot be freely combined. |
| Effects, timers, inventory, weapons and SCP | Tick or event according to subsystem | Prior Round 3 work already avoids some inactive work; individual cost and safe remaining opportunities were not measured here. |
| Projectiles and Rapier | Projectile and fixed physics phases | Separate ownership and measurements in Simulation; preserve exact hit tests and event order. |

## Motor pilot

Used the prebuilt `D:/SLRusted-night/round4-runtime-artifacts/moving-baseline.exe` (SHA-256 `bb95d1ccb1e9e7fe8428a2b2de4da49ec90562e7b799f23d8d612ff1c22dbc4d`) from Runtime's recorded moving-workload overlay, built from the same base. It uses one simulated observer and 100 Dummy, no real UDP clients, and no loaded locomotion poses. `SLRUSTED_P1B_MOVING=1`, `SLRUSTED_BENCH_WALK_ONLY=1`, `SLRUSTED_BENCH_MOTOR_MIN_PLAYERS=16`, `--scenario stress --players 1 --dummies 100 --ticks 128 --settle-ticks 16 --tickrate 120 --physics`; the worker count alternated 0, 4, 4, 0, 0, 4. Threshold 16 was an explicit diagnostic to open the existing gate, not a calibrated recommendation. No production setting was changed.

| Mode | Gameplay p95, microseconds, three individual runs | Frame p95, microseconds | Worker observations |
| --- | --- | --- | --- |
| Sequential | 2048, 2727.5, 2048 | 2048, 2839.1, 2048 | no worker runtime |
| Fixed, 4 workers | 2048, 1697.6, 1919.3 | 2048, 1784.3, 2015.9 | each run: 576 executed jobs, 144 motor batches, 14,544 accepted / 14,544 prepared, zero reported fallback and rejection |

All six load fingerprints matched: state `aa43bdbb83c6e755`, geometry `d0f8fe8cbacbfed7`, FPC wire `88f856ea08f90bd5`. These cumulative fingerprints are limited to the overlay's fields and are not per-tick full-state comparisons. An earlier 32-tick pilot similarly executed 192 jobs in 48 batches, with 4,848 accepted of 4,848 prepared. The counts cover settle and load together: they do not individually enumerate every eligibility failure or prove per-tick admission. The runtime reports execution and accepted outputs, not preparation time, barrier time or per-worker CPU. `fallback batches` does not count every early gate. Histogram values are coarse. This unguarded pilot did not monitor competing CPU continuously; other Cargo processes were later observed. It does not satisfy the isolation, workload matrix, control-regression, tail, or real-client acceptance requirements. No speedup or sustainable live TPS is claimed.

Baseline/candidate comparison is unavailable: no optimization candidate was accepted or implemented. The sequential/Fixed table compares existing execution modes, not two code revisions. Auto, BoundedHybrid, crouch, realistic hitbox poses, effects, weapons, explosions, multiple network recipients, 255 TPS, 200 players, memory recovery and process CPU were not measured. In particular zero work with the old default `motor_min_players=0` is an admission decision, not a finding that parallel execution is inefficient.

## Integration and remaining work

* Runtime: integrate its branch separately; retain opt-in experiments and shared CPU budget. Add instrumentation for outer gate, each eligibility reason, submitted/executed chunks, fallback, preparation and barrier wall time; do not describe wall occupancy as CPU. Calibrate thresholds only with isolated, representative comparisons.
* Simulation: preserve its physics ownership and coordinate geometry revision semantics. Test moving doors/elevators and stale results before considering any additional preparation.
* Network: integrate its independent recipient/packing changes and rerun with multiple real transport recipients. This pilot's single in-memory observer cannot validate 100-client network behavior.
* Monitor: expose unavailable values as unavailable and use deltas of actual counters; coordinate its telemetry schema with Runtime rather than adding a second pool.
* Gameplay: load real locomotion poses in a fixture, add deterministic per-tick state and wire differential checks, measure crouch and 100/200 moving players, lifecycle changes and worker admission, then perform isolated alternating A/B comparisons before accepting a candidate. Do not copy the previously rejected P1b bundle or change tick frequency.

No local gameplay optimization commits exist at this point. Final validation status and the report commit are recorded separately below.

## Validation at the preliminary checkpoint

`cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` passed on the unchanged base with `CARGO_BUILD_JOBS=2`, `CARGO_INCREMENTAL=0` and the isolated `D:/SLRusted-night/round4-target-gameplay`. `cargo test --workspace --jobs 2` was started and was still linking at this checkpoint; no test result is asserted. Release build, server smoke and feature-flag checks remain outstanding. No game-derived data or keys are included in this report.
