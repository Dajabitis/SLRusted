# Benchmarks — night operation

Status: **no comparative benchmark run by the supervisor**.

Agents were explicitly told not to run timed benchmarks during concurrent activity. They
may prepare reproducible harnesses and commands. Comparative measurements will start only
when other builds/tests have stopped, using the shared build lock
(`tools/run-locked.ps1`, mutex `Local\SLRustedNightBuild`, target
`D:/SLRusted-night/shared-target`) and identical workloads, seeds and tick counts.

## Instruments identified in the baseline

- `crates/sl-worker-pool/benches/runtime.rs` — worker pool overhead.
- `crates/sl-scheduler` audit/simulation harnesses (10–1000 systems, virtual clocks).
- `tools/calibrate-runtime.py` — worker-stage budgets and tail checks; writes a TOML
  fragment, never changes live policy.
- `sl-net/examples/replication_audit.rs` — late-join replication, 800–2000 objects.
- `crates/slrusted` runtime session example and session benchmark (strict mode rejects
  cross-process byte-count comparisons with extracted physics).

## Required before publishing any number

1. Record exact commit, workload (players/objects/ticks/seed), build flags and worker count.
2. Verify both sides ran the same workload and that no other build/test overlapped.
3. Report p50/p95/p99 and variance; label short local runs as synthetic, not client results.
4. Never claim acceleration without a measured A/B on an equal workload.
