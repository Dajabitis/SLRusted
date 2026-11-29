# Baseline and integration comparison

These are synthetic measurements, not server-wide speedups. Each scenario used
one warmup and five measured runs per build, alternating build order. Tables show
the median of the five per-run statistics; the maximum column is the median of
the five run maxima, not the maximum across all runs. Raw compact results and all
comparison rows are in `raw/` and `benchmark-comparison.csv`.

Baseline code is `7956bc30a3e548d09522faf6d81c502e75ddd92b`. Optimized code is
`d946ab84063fb973b6a59a91ce1be0e2091b4a4a`. Both were built on this machine with
Rust 1.99.1, Cargo release profile, default features and no `RUSTFLAGS`. Baseline
used a separate target directory; optimized executables were copied out of the
normal target after building and were not rebuilt during measurements. The new
replication example was copied byte-for-byte into the baseline checkout as an
untracked source file, SHA-256
`aff9995289e1ac8d58fb41fd8478a507f402a85664e9ff6ce91f9e14fbe9da87`.
The earlier comparison before the final disconnect and config-poll fixes is
preserved under `raw/prior/`; the figures below use rebuilt final-code binaries.
Subsequent commits change only test synchronization and documentation, not the
release code used by these binaries.

| Executable | Baseline SHA-256 | Optimized SHA-256 |
|---|---|---|
| replication_compare | `7ae08d5431f475b1942f01484497341da957e25870520cda50b49f98ce55e109` | `3e03315e09897fc73ddfe0573eb4f8373611285986cbe245cd5bbfc306299a49` |
| session_bench | `f890d8480b6260e858289d1aee3199162f46fe0acf410aa3d9eed73ba4642aca` | `4fa47beb3706d864ffc53117b6b435b5fb66d2c4de9225423875d0e4c0f83fc7` |
| physics_bench | `47c46deee264044592f305a8c5b723b353f75ccf803553613a0f12a49f767227` | `013c550c1feb16af23c2d7ec58d29ce4813c444da7e27993df1ccd74dee8d5bc` |

Build times were 2026-11-29 11:31:43–11:31:53 local for optimized and
10:58:03–10:59:23 for baseline. No cargo, rustc, server or bot process was active at measurement
start. An idle MSBuild worker remained present; its recorded CPU time did not
advance during replication or session runs. Hashes of local schema/world files
were unchanged across the session measurements. Background machine activity and
OS scheduling remain possible sources of noise.

## Replication: shared owned path plus encoding

Each run uses 100 measured ticks after 20 in-process warmup ticks. The workload
creates real ready player observers, checks their membership, preflights actual
dirty messages and a following clean tick, and checks expected message counts per
tick. Counts, total encoded bytes and an order-independent checksum matched across
all ten measured runs. Exact nearest-rank tick percentiles are in microseconds.
The N objects are accompanied by O empty player objects.

| Objects / observers / dirty | p50 before → after | p95 before → after | p99 before → after | Max before → after |
|---|---:|---:|---:|---:|
| 450 / 1 / 0% | 21.4 → 10.7 | 25.4 → 11.5 | 34.6 → 11.6 | 37.4 → 15.2 |
| 450 / 1 / 10% | 59.3 → 46.9 | 70.1 → 61.7 | 78.3 → 73.1 | 81.2 → 75.8 |
| 450 / 1 / 100% | 382.1 → 377.0 | 429.9 → 429.6 | 486.6 → 530.7 | 526.6 → 598.0 |
| 950 / 40 / 0% | 325.2 → 414.2 | 393.5 → 466.3 | 419.5 → 508.0 | 468.8 → 546.3 |
| 950 / 40 / 10% | 1758.4 → 1476.8 | 2058.2 → 1674.3 | 2249.5 → 1913.7 | 2667.6 → 2082.5 |
| 950 / 40 / 100% | 10901.8 → 10844.7 | 11548.4 → 11843.0 | 12453.4 → 12299.7 | 13205.9 → 12630.8 |

The 950/40 clean p50 is about 27.4% slower; the 10%-dirty p50 is about 16.0%
faster. These results cover `entity_states` plus `Message::encode`, not the
production packed path or real UDP. The checksum is a workload consistency check,
not a proof of collision-free byte-for-byte identity.

## Simulated session

Frame times are microseconds. Percentile columns are **histogram bucket upper
bounds**, not exact percentiles. Ten players use 600 ticks; the other scenarios
use 1200 ticks. All use 60 Hz and fixed seed 12345.

| Scenario | Mean before → after | p50 bucket before → after | p95 bucket before → after | p99 bucket before → after | Max before → after |
|---|---:|---:|---:|---:|---:|
| 10 players, no physics | 90.8 → 86.8 | 90.5 → 90.5 | 128.0 → 128.0 | 181.0 → 181.0 | 224.3 → 217.3 |
| 20 players, doors and physics | 440.1 → 338.7 | 512.0 → 362.0 | 724.0 → 512.0 | 1024.0 → 724.0 | 1031.1 → 760.3 |
| 40 players, 500 pickups, physics | 1741.0 → 1265.9 | 2048.0 → 1448.0 | 2896.0 → 2048.0 | 8192.0 → 5792.0 | 11947.6 → 11329.8 |

The first two scenarios had identical total batched-byte counts in all measured
runs. In the 40-player scenario, totals varied between runs in both builds despite
the same seed, although final tracked pickup counts matched. Its results therefore
do not establish an identical workload. These sessions omit real clients, UDP and
authentication. No process/thread CPU, RSS, peak memory, allocation or real-player
comparison was measured in these runs. Physics query, process-CPU and sampled
memory results, with their limitations, are in `physics-comparison.md`.

## Tick-budget context

Nominal whole-tick budgets are 16.667 ms at 60 TPS, 7.8125 ms at 128 TPS and
3.9216 ms at 255 TPS. In the 40-player synthetic session, the optimized frame
p99 histogram upper bound is 5.792 ms: it is below the first two budgets, but
that bound alone cannot establish compliance with the 255 TPS budget. The
950-object/40-observer/100%-dirty owned-path p99 is 12.300 ms, below the 60 TPS
budget and above the other two; this is one synthetic subsystem, not a full tick.
The experimental six-worker 500-moving-body physics p99 is 1.607 ms, also only
one subsystem. None of these comparisons establishes a supported server tickrate.
