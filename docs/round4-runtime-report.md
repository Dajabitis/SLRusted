# Round 4 runtime implementation — validation in progress

Baseline `572d7bb1f0ab8d1851190f61cbe0ec9d6c4694cf`, branch `optimization/round4-runtime`, worktree `D:/SLRusted-night/round4-runtime`. The worktree was clean at the start. Local `data/world` exists; this investigation did not consume or commit extracted data. No client was launched.

## Implementation and status

Experimental candidates implement owner assistance within the existing scoped pool, an allocation-avoiding pool credit check, and a measured-cost choice in Auto/BoundedHybrid modes. Owner assistance and cost choice require the non-default `slrusted/round4-runtime-experiment` feature; the pool candidate requires the separate `slrusted/round4-pool-experiment` feature. Both remain disabled until isolated performance acceptance. A successful worker submission is required before the owner processes one admitted disjoint chunk. The owner has its own existing reservation, the scope drains before commit, and the original result validation and sequential fallback remain in force. Fixed mode does not use the cost choice. The choice compares full parallel batch wall time with summed per-chunk wall time for the same preparation and input count, updates with actual serial timings on fallback, and probes periodically. Summed wall time is an imperfect serial estimate and neither performance nor production thresholds are accepted without real-workload comparison.

The monitor snapshot now reports owner assistance, fallback categories, pool queue state, worker/inline execution wall totals, scoped join wall time, and cumulative occupied wall time per worker including active intervals. Nested work on the same worker is not double counted in the occupancy signal, but a worker holding a job while waiting is still occupied. `CpuCapacity::after_reserving` provides a checked common calculation for owner and Rapier reservations, which the runtime uses at startup. With both runtimes enabled Rapier is capped so the owner and two preparation workers retain capacity; on a six-core host a request for four Rapier workers becomes two, with the additional stable Rapier thread reserved separately. This is a conservative capacity rule, not a measured optimal Rapier setting: the `D:/SLRusted-night/round4-simulation/docs/round4-simulation-report.md` observed small 4-to-6-worker gains at several populations but also reported competing builds. The runtime does **not** yet measure per-worker CPU utilization, live Rapier CPU, or dynamically rebalance Rapier's separate existing executor. Pool and task wall durations can overlap and are not CPU totals. See [the contract](round4-runtime-contract.md) for units and limitations.

The second `cargo test --workspace --offline` passed, including local offline server smoke tests. The first run failed at the handoff's known random-sensitive `guard_shoots_class_d` test (three hits rather than shots blocked by glass); an isolated rerun and the full second run passed. The pool suite passed both normally and with `round4-runtime-experiment`; twelve `TickRuntime` tests passed with both experimental features. They cover owner panic, scope drain, byte-budget rejection, access rejection and the non-experimental dispatch path. Strict workspace Clippy and Clippy with both features passed. All Cargo commands used `CARGO_BUILD_JOBS=2` and `D:/SLRusted-night/round4-target-runtime`. Baseline release build completed; a concurrently running physics benchmark was observed during that build. `tools/round4-runtime-bench.py` can run the simulated-session matrix using prebuilt baseline and candidate binaries, recording process competition and an estimate of background CPU; it still cannot establish per-worker CPU or full game-state equivalence. The machine was occupied by repeated physics benchmark processes when the candidate was ready for validation.

A guarded pilot at 60 TPS / 20 simulated players was stopped after its first warmup: estimated unrelated system CPU averaged 2.85 cores over the run, exceeding the harness limit of 0.25 cores. Its timings were discarded. The estimate includes benchmark monitor and OS activity, uses system-wide time minus process CPU, and does not identify a particular competing process. The candidate must be rebuilt with `--features round4-runtime-experiment` before further measurement; the earlier diagnostic candidate predates the feature gate. No production performance claim is made from the pilot.

After the full workspace pass, fifteen `TickRuntime` tests also passed with `rapier-parallel` and both experimental features. This includes a real Rapier executor and checks that a four-worker Rapier request on a six-core budget is capped at two when the preparation runtime is enabled, leaving two preparation workers plus the owner. A controlled ordered-output test covers 2/4/6 workers, three batch sizes and 60/120/255 TPS settings; it does not simulate full game state or establish performance. Strict workspace Clippy and Clippy on that feature combination passed. The cost-model tests also cover quota changes and unknown task kinds.

## Baseline findings

The existing scoped pool is bounded, drains accepted work and has sequential execution. Pool metadata does not enforce dependencies: the graph owner must do so. In `TickRuntime::run_batch`, a non-worker owner waits for the scope, then processes uncompleted chunks. Thus independent owner work could potentially overlap worker work, but any change needs to preserve partial-failure semantics and account for the owner in the shared CPU budget. The current scheduler uses prior frame pressure and conservative worker wall time; the input reports zero lock wait and assumes an empty pool at scoped entry. Existing aggregate pool execution time includes inline execution and does not establish worker CPU utilization. Existing fallback count does not explain reasons. Rapier is not accounted by actual per-thread CPU measurements.

The user accepted the [contract](round4-runtime-contract.md) as the implementation basis. Sequential remains the default; the experimental parallel candidate still lacks the required proof of benefit.

## Diagnostic synthetic comparison

Command: `CARGO_TARGET_DIR=D:/SLRusted-night/round4-target-runtime CARGO_BUILD_JOBS=2 cargo run --release -p sl-worker-pool --example round4_matrix --offline` (equivalent PowerShell environment assignments). Intel i5-11400F, 6 physical/12 logical cores. The harness computes 192 independent integer chains, 20 warmups plus 500 samples per row, verifies every output against sequential, and measures wall time around direct sequential work or scoped submission plus barrier. Values below are microseconds, nearest-rank percentiles. Queue wait and execution counters are averages per submitted task including warmup, not CPU utilization or separate barrier time.

| rounds | mode / workers | p50 | p95 | p99 | mean queue wait | mean task wall |
| ---: | :--- | ---: | ---: | ---: | ---: | ---: |
| 16 | sequential | 1.7 | 3.9 | 4.0 | — | — |
| 16 | parallel / 2 | 4.4 | 5.2 | 20.3 | 2.068 | 1.063 |
| 16 | parallel / 4 | 10.5 | 19.5 | 35.7 | 2.894 | 0.709 |
| 16 | parallel / 6 | 30.7 | 55.0 | 72.8 | 3.893 | 0.643 |
| 512 | sequential | 115.1 | 118.7 | 132.8 | — | — |
| 512 | parallel / 2 | 56.4 | 73.5 | 103.6 | 6.725 | 44.555 |
| 512 | parallel / 4 | 31.0 | 50.7 | 111.7 | 2.714 | 22.958 |
| 512 | parallel / 6 | 40.5 | 58.5 | 114.4 | 3.055 | 16.030 |
| 8192 | sequential | 1917.6 | 2066.5 | 2293.9 | — | — |
| 8192 | parallel / 2 | 772.1 | 910.4 | 1021.1 | 10.349 | 752.034 |
| 8192 | parallel / 4 | 419.0 | 561.0 | 664.5 | 10.805 | 381.614 |
| 8192 | parallel / 6 | 297.0 | 438.0 | 481.3 | 4.845 | 257.499 |

No cargo, rustc or server process was observed immediately before the run, but continuous host-load monitoring and coordination of an exclusive window were not established. A competing physics release build was later observed; subsequent measurements were deferred. Therefore none of these numbers is an acceptance measurement. The test does not run ticks at 60/120/255 TPS, include scheduler or Rapier, measure CPU utilization or isolate barrier cost; its equality checks cover only this synthetic output. One fixed-order pass is susceptible to thermal, scheduling and background noise. It cannot justify a production crossover threshold. After this pass the harness gained an owner-assist experimental mode, which has not been measured.

## Verification and remaining work

`cargo fmt --all` completed. With the specified target and two build jobs, `cargo test --offline -p sl-worker-pool -p sl-scheduler -p sl-dependencies -p sl-multirate` and `cargo clippy --workspace --all-targets --offline -- -D warnings` passed. Clippy overlapped another physics build; it is a correctness check, not a timing result. The harness was edited while workspace Clippy was running, then checked separately with `cargo clippy --offline -p sl-worker-pool --example round4_matrix -- -D warnings`.

Still required: build separate release executables for the current independent candidate features; establish isolated repeated paired tests for real small/medium/high workloads at all requested rates and worker counts; verify actual CPU utilization, determinism and tail latency; independently validate dynamic allocation including Rapier. Do not accept an optimization from the synthetic pass above.
