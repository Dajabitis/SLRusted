# Physics comparison

Five measured runs per build followed one warmup each, alternating order. Both
used the `hybrid` workload and the default sequential production feature set;
door animation was tested separately. Values below are medians of per-run
statistics in microseconds. The benchmark's p95 and p99 are nearest-rank sample
values; p50 and maximum are not provided by this example. `raw/physics.csv` and
`benchmark-comparison.csv` contain all measured scenarios and run-level values.

| Scenario | Mean before → after | p95 before → after | p99 before → after |
|---|---:|---:|---:|
| No doors, 0 sweeps | 74.30 → 72.13 | 104.8 → 87.0 | 124.7 → 105.1 |
| No doors, 100 sweeps | 537.29 → 354.56 | 622.1 → 411.2 | 760.3 → 503.2 |
| Animated doors, 0 sweeps | 247.60 → 241.80 | 283.5 → 274.2 | 350.5 → 327.5 |
| Animated doors, 100 sweeps | 746.10 → 555.18 | 891.4 → 683.6 | 1095.8 → 851.4 |
| No doors, 50 moving bodies | 273.94 → 275.17 | 374.3 → 383.1 | 479.0 → 487.9 |
| No doors, 100 moving bodies | 545.76 → 551.89 | 762.8 → 769.1 | 912.0 → 931.3 |
| No doors, 200 moving bodies | 1103.24 → 1093.44 | 1513.1 → 1488.6 | 1798.9 → 1818.5 |
| No doors, 500 moving bodies | 2432.68 → 2433.85 | 3280.2 → 3182.0 | 4184.6 → 3892.7 |

The 100-sweep mean decreased about 34% without animated doors and 26% with
them; this does not imply the same change in a whole server tick. The benchmark
also includes settled bodies, impulses, door toggles and an elevator scenario.
It does not independently prove broad-phase correctness for all boundary cases.

For context, the example's process CPU deltas for the no-door 100-sweep section
had medians 1.141 → 0.734 s and its observed resident set was 138.7 → 138.8 MiB.
For 500 moving bodies the corresponding figures were 2.562 → 2.516 s and
159.7 → 159.9 MiB. Process CPU covers a broader interval than the timed step,
is obtained through PowerShell and is quantized; memory is sampled per process,
and peak working set accumulates across earlier scenarios. These are not isolated
per-thread CPU or server-memory measurements. Additional data are in
`raw/physics-resources.csv`. The optimized example's chamber-labelled hash is a
pickup fingerprint, not a complete chamber or door state comparison.

## Experimental Rapier parallel mode

The following compares runtime modes of one separate optimized binary built with
`physics-profiler,sl-physics/rapier-parallel`; even `seq` uses the compiled
parallel paths and a dedicated one-worker pool. It is not the default production
binary. The final-code executable was built 2026-11-29 11:32:43 local; SHA-256:
`68072c6035459317b50290e399c335e9c0a016147973ce3002aefc132610d2ce`.
Each mode has one warmup and five measured runs; mode order alternated each round.
Values are medians of per-run means in microseconds. Process CPU is summed over
the process's threads and covers a broader interval than the timed physics step.

| Mode | 50 moving | 100 moving | 200 moving | 500 moving | 500 moving process CPU s | 500 settled |
|---|---:|---:|---:|---:|---:|---:|
| Sequential | 334.94 | 608.54 | 1184.14 | 2502.14 | 2.609 | 14.24 |
| 2 workers | 310.60 | 469.83 | 836.84 | 1623.12 | 2.812 | 13.71 |
| 4 workers | 310.78 | 400.70 | 645.10 | 1163.78 | 3.094 | 15.21 |
| 6 workers | 320.60 | 386.69 | 606.90 | 1038.80 | 3.938 | 16.77 |
| 12 workers | 361.57 | 456.66 | 666.12 | 1082.08 | 7.109 | 19.27 |

For 500 moving bodies, six workers reduced the mean step wall time by about
58% while process CPU increased about 51%. Twelve workers used still more CPU
and were slower than six. The 500-settled case regressed with larger pools.
Per-run p95, p99, CPU, working set, peak and active-body counts are in
`raw/rapier.csv`; per-thread CPU was not measured. The sampled item fingerprints
were identical across the measured modes and runs for the listed scenarios, and
the elevator pickup fingerprint also matched. Hash equality does not establish
complete bitwise or physical equivalence; the labelled chamber hash is not the
chamber state. The worker experiment does not justify enabling parallel physics
in the production server. No official client was run.
