# Round 4.5 integration and adaptive runtime

## Status

**PARTIAL_INTEGRATION; PERFORMANCE ACCEPTANCE OPEN.** Gameplay and Network are integrated,
the scheduler unit error is corrected and the experimental configuration is testable. This is
not a production or 100-real-player acceptance. The requested isolated comparison of all five
policies, budget distributions and mixed 20/100/200 UDP workloads is not complete. Measured
background activity prevented acceptance of the pilot timings below. No process was killed and
no official game client was launched.

The common base was `0139a9ad4de67efc4ae74797023452fbeb876fd6`, Gameplay
`89292cce59aea0fe6be6636b7f0db97984eeebdb`, and Network
`65cea866544c0504948bf08886e08383e6e40769`. The clean, pre-scheduler integration baseline
is merge commit `1fa69fefaa396546794c0a5c80ad21302262ce7c`; the source worktrees were not
modified. Its first parent incorporates Gameplay and its second Network. Histories and prior
measurements remain in [Gameplay](round4-final-gameplay-report.md),
[Network](round4-final-network-report.md), [Runtime](round4-runtime-report.md) and
[Simulation](round4-simulation-report.md).

## Architecture and decisions

Session, World, MirrorServer, authoritative mutations and synchronous plugin events stay on the
owner. Existing scoped preparation uses one persistent worker pool and validates batch stamps,
generations and revisions before ordered owner commit. The optional Network Thread owns the UDP
host, transport timers and ACK/retransmission state; handoff queues are bounded and reliable
backlog is subject to existing budgets. Graceful shutdown is deadline bounded. Existing Rapier
executor and runtime worker pool retain their separate, already established implementations;
no new pool or affinity policy was introduced.

The adaptive controller previously treated microcores as whole cores when converting budget
fraction to worker count. On four cores at a 50% budget it selected the maximum four, instead
of two. A regression test fails before the fix and passes afterwards. The correction rounds
up from millionths of a core and is a correctness fix for Auto/BoundedHybrid; Fixed retains its
configured quota and Sequential is unchanged. Controller hysteresis, per-kind costs, mandatory
work and fallback remain in place.

**Adaptive Fixed: EXPERIMENTAL_WITH_LIMITATIONS, not performance accepted.** The feature
`adaptive-fixed-experiment` and explicit environment setting `SLRUSTED_ADAPTIVE_FIXED=1`
constrain the existing BoundedHybrid worker bounds to the startup worker count. Admission,
fraction and cost fallback remain adaptive. The experiment is off by default and creates no
new scheduler. Fixed, Auto and BoundedHybrid remain compatible. Isolated performance evidence
is missing; the experiment must not become a production default on this evidence.

**Network Thread: EXPERIMENTAL_WITH_LIMITATIONS.** Voice cache alternative was rejected in
Round 4; the sequential voice path is retained. The accepted SCP-1853 visibility batching is
integrated, with worker execution requiring an explicit nonzero `physics_min_queries` and pool.
Recipient-parallel replication remains unchanged. Rapier parallel is still opt-in. The measured
hitreg and ballistics alternatives were not accepted; see the original Gameplay report.

## CPU budget and clocks

On the tested i5-11400F, Windows detects 12 logical processors and conservatively estimates six
core equivalents. With network-thread feature on, one is reserved before allocating Owner,
Rapier and preparation capacity. A combined-feature test verifies the six-core case: one
network, one owner, one sequential Rapier executor slot and three preparation workers. A
request for three parallel Rapier workers is reduced to one in this case to preserve preparation
capacity. This is conservative reservation accounting, not affinity or a measured optimum.
It does not dynamically share CPU between the phases or measure Rapier/worker per-thread CPU.
Parallel Rapier and scoped batches execute in different phases but persistent threads can still
be scheduled independently; phase-aware overcommit needs independent measurement and is not
accepted here. Unknown Windows topology uses the existing conservative SMT assumption.

Timeline tests cover event ordering, deferred mandatory steps and replay. A new virtual-clock
test runs Gameplay grids at 60/120/255 Hz while keeping independent Network 30 Hz and Physics
60 Hz simulation grids unchanged for one simulated second. The earlier property tests cover
backlog and simulation-clock independence. The values in this virtual fixture are test inputs,
not changes to production frequencies; they do not prove complete server-wide time behavior.

## Measurements and integrity

All timings below are **rejected for performance acceptance**. The guarded sampler checked for
build processes and sampled `GetSystemTimes` and benchmark process CPU every 250 ms. It reports
system-wide busy time minus the benchmark process, including the monitoring shell and OS; it is
not a per-process attribution. Three alternating pairs with 100 moving Dummy, 20 SCP-1853
owners, 64 settle and 128 measured ticks, 120 TPS, sequential Rapier and four requested workers
had 1.80–3.36 estimated background core equivalents on average and peaks 2.45–4.69. Every case
had the same partial state/geometry/FPC fingerprints and 106,132 Mirror bytes; those fingerprints
do not include all gameplay state or delivered UDP messages. Values are measured phase wall time,
not full round throughput:

A separate five-second idle sample, without the benchmark or named compiler/server/bot
processes, measured 1.44, 1.34, 2.09, 2.82 and 2.00 occupied core equivalents. It includes
the shell and OS, but confirms that host noise is not confined to the benchmark process. No
contending process was stopped.

| Pair | baseline BoundedHybrid ms | Adaptive Fixed ms | baseline / candidate background cores |
| --- | ---: | ---: | ---: |
| 1 | 338.871 | 325.879 | 2.67 / 1.80 |
| 2 | 357.015 | 351.686 | 1.98 / 2.59 |
| 3 | 379.236 | 331.186 | 3.36 / 2.98 |

These numbers do not establish an improvement: background load differs between adjacent runs,
and the short windows do not reproduce the target 100-player round. Raw local data is under
`D:/SLRusted-night/18-round45-final-target/pilots/checked-*`. Earlier network and simulation
figures must not be added as independent speedups. No new uncontaminated policy or CPU-budget
comparison is claimed.

Guarded local UDP **correctness smokes**, not accepted performance comparisons, used four lobby
voice speakers and 15 seconds after a five-second settle. Network Thread + BoundedHybrid +
Adaptive Fixed received 10,640/10,640 voice copies at 20, 56,628/56,628 at 100 and
109,848/109,848 at 200 connections: zero missing, duplicates, unexpected frames or tracker
overflows. The 200-client run used target 255 TPS; 20/100 used 120. It is not a codec,
arrival-order, live-client or in-round proximity/radio test. The tracker performs a two-second
drain; its histogram window includes that drain, so histogram counts must not be divided by
the nominal 15 seconds as though that were the measured interval. Background estimates for
these runs averaged approximately 2.6–3.1 core equivalents before correction of the shell
sampler's integer rounding; they are not accepted as performance results.

Actual-round smoke: both Sequential and combined transport kept 200/200 local clients connected
at configured 255 TPS; combined kept 100/100 at configured 120 TPS. One 20-client combined run
completed three reconnects and two round restarts, zero bot failures/poll errors and graceful
shutdown. This is static bot and role-change traffic, not the requested full mixed workload.
The bot does not prove complete message delivery, successful hit registration, physical load,
worker CPU, network end-to-end latency or post-load RSS recovery. Reports and raw stdout are
under `D:/SLRusted-night/18-round45-final-target/pilots/`. Do not infer the 120 TPS project goal
or 255 TPS capability from them.

## Monitor and checks

The existing Monitor receives the network thread's actual CPU and sample time separately from
wall work/wait, handoff queue messages/bytes, in-flight, reliability backlog, stale commands,
overflow and reservation. Structured and Prometheus smoke passed in Sequential and combined
threaded modes; old snapshot compatibility and both UI languages are covered by prior tests.
ACK/retransmission counts, verified client delivery, per-worker CPU and Rapier CPU remain N/A.
Queue latency is a lifetime mean to dequeue, not end-to-end latency. The existing display of
Scheduler decision and quota describes the bounded-hybrid mode; it does not explicitly identify
the opt-in fixed-quota experiment. Prometheus does not export every runtime measurement, and
clock/decision coverage is not a complete implementation of the requested Monitor contract.

`cargo fmt --all --check`, strict workspace Clippy, strict Clippy with Network Thread, runtime,
pool, Rapier, profiling and adaptive-fixed features, `cargo test --workspace --jobs 2`,
Scheduler/Multi-rate tests, 37 combined-feature server tests and threaded sl-net tests passed.
The workspace test ran with 7 local fixture files; asset-dependent tests without their inputs
may skip or use fallback. Additional local fixture files were added only after that run. Changes
to the bot and the final clock test were individually tested afterwards; the entire workspace
was not rerun after those test-harness-only additions. Release server, Monitor and bot builds
and loopback server/Monitor smokes passed. One manual UDP stress test remains ignored.

## Configuration and manual acceptance

Safe default: ordinary release build, `[runtime] mode = "sequential"`, no network-thread
feature and `rapier_workers = 0`. A 120 TPS validation profile may set `[network] tickrate = 120`
on the existing sequential path. A 255 TPS profile is experimental only. There is no validated
recommendation for a worker or Rapier count on six cores or other hosts; start with conservative
sequential settings and use measured budgets before enabling parallelism. Experimental combined
build: `cargo build --release -p slrusted --features network-thread-experiment,round4-runtime-experiment,round4-pool-experiment,rapier-parallel,adaptive-fixed-experiment`.
Then explicitly configure bounded_hybrid, workers and `physics_min_queries` and set
`SLRUSTED_ADAPTIVE_FIXED=1` only for an experiment. Revert by unsetting the variable, setting
sequential mode and deploying the ordinary binary; the network-thread choice is build-time.
Set `SLRUSTED_MONITOR_TELEMETRY=127.0.0.1:9700` for the read-only local endpoint and run
`sl-monitor --telemetry http://127.0.0.1:9700/v1/snapshot --lang ru`. Prometheus fallback
requires the existing metrics configuration and `--metrics` URL.

Owner-led client acceptance must verify joins, roles, voice channels, movement and teleport,
combat and actual hits, physics, replication, disconnect/reconnect, map restart, plugin event
ordering and graceful shutdown. Then conduct an isolated full 100-real-player round, record
input events and acknowledged deliveries, TPS, deadline distribution, owner/network CPU,
queue/reliable backlog and RSS recovery, and repeat promising configurations in alternating
order. Establish capacity on other machines from physical cores and actual reservations, not
logical-thread counts. The requested multi-configuration, 100/200-client mixed load, validated
CPU-budget calibration, and real-client/100-player acceptance remain open.
