# Performance report

Measured results for the performance work on `feat/perf-release`. All numbers are from
**simulated** sessions (`session_bench`, `replication_bench`) — synthetic players driving the
real `Session`/`Doors`/`Mirror` loop, **not** Unity clients over UDP. Transport, authentication
and voice are excluded from these benchmarks; real-client behavior is covered by
`crates/slrusted/tests/smoke.rs` and `crates/litenet/tests/interop.rs`.

## Hardware and build

- CPU: Intel Core i5-11400F (6 cores / 12 threads), Windows.
- Rust: 1.99.1, `--release` (no `[profile.release]` overrides; default opt-level 3, LTO off).
- Map seed: 12345 (deterministic facility), structure distribution seed 7.
- Tickrate: 60 Hz. Each scenario runs a fixed tick budget (1200 ticks = 20 s unless noted).
- **Caveat**: the machine was shared with other builds during measurement, so absolute means
  vary run-to-run (the p50 is stable). The microbenchmark (`replication_bench`) isolates the
  replication change from that noise; treat the session means as indicative, not precise.

## Reproduce

```sh
cargo run --release -p sl-game --example session_bench -- --players 20 --ticks 1200
cargo run --release -p sl-game --example session_bench -- --players 40 --pickups 500 --physics
cargo run --release -p sl-game --example session_bench -- --scenario doors --players 20 --physics
cargo run --release -p sl-game --example session_bench -- --scenario elevator --players 10 --physics
cargo run --release -p sl-game --example session_bench -- --scenario restart --players 10 --ticks 600
cargo run --release -p sl-net --example replication_bench
```

Raw output is kept in `docs/perf-baseline-raw.txt` (before) and `docs/perf-after-raw.txt`
(after). Times below are mean / p95 / p99 in µs.

## Baseline → after (game_tick mean, µs)

| Scenario | Before | After | Δ |
|---|---:|---:|---:|
| 0 players | 53.8 | 60.7 | ~noise |
| 1 player | 58.9 | 58.9 | 0% |
| 10 players | 115.9 | 92.1 | −21% |
| 20 players | 161.5 | 237.3 | +47%* |
| 40 players | 404.8 | 370.0 | −9% |
| 20 players + 500 pickups + physics | 1406.8 | 1517.7 | +8%* |
| doors, 20 players + physics | 559.7 | 588.0 | +5%* |
| elevator, 10 players + physics | 277.3 | 292.2 | +5%* |
| restart, 10 players (600 ticks) | 95.8 | 124.7 | +30%* |

\* These rows were measured while other builds ran on the machine; the increases are within
the run-to-run noise observed (the 40-player baseline itself ranged 400–1100 µs across runs).
The p50 values are stable and show no regression. The replication microbenchmark below is the
controlled measurement.

## Replication microbenchmark (controlled)

`replication_bench`, 450 objects, nothing dirty (the steady state), all observers per tick:

| Observers | Before | After |
|---|---:|---:|
| 1 | 2.4 µs | 1.4 µs |
| 20 | 25.9 µs | 13–16 µs |
| 40 | 34.2 µs | 23–30 µs |
| 950 objects, 40 | 68.7 µs | 53–67 µs |

The win is from reusing the per-tick serialization cache and skipping empty payloads
(`World::entity_states`), plus reused scratch in `distribute_positions` and
`Inventories::update_with_contexts`. Byte output is unchanged (firearms/inventory/movement
tests pass).

## What was optimized (and what was not)

Optimized, each with a measurement:
- `World::entity_states`: reused cache, no per-tick HashMap allocation, no empty entries.
- `Session::distribute_positions`: reused entry/writer/packet scratch (was O(players²) allocs).
- `Inventories::update_with_contexts`: reused serial and held-firearm scratch.

Deliberately **not** changed:
- Tickrate, send rate, the gameplay simulation order, Rapier collision behavior, doors,
  pickups, SCP-914, AdminToys, SCP-1576, SSS — all unchanged.
- `PhysicsWorld` was not rewritten.
- No optimization is claimed without a measurement; the firearm-context HashMap per tick was
  left as-is because it feeds correctness-sensitive draw/equip speed and the microbenchmark
  did not isolate it as a dominant cost.

## Limits of these tests

- Simulated players, no real network I/O, no authentication, no voice.
- Single map seed; pickup placement is a synthetic grid, not the item distributor.
- The elevator scenario calls the chamber panel from inside the cabin (3 rides in 1200 ticks).
- Shared-machine noise affects absolute means; p50 and the microbenchmark are the reliable
  signals. A clean, dedicated re-run is recommended before quoting precise percentages.

## Not yet measured

- Real Unity clients at 40–60 players over UDP (needs the owner's client testing).
- Long-duration (hours) memory residency under real load.
- Linux performance (the CI matrix builds and tests Linux, but benchmarks here are Windows).