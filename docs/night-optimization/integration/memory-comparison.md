# Memory comparison

No comparable baseline-versus-optimized **server** RSS, peak memory, per-thread
allocation or managed-GC measurement has been collected. The synthetic physics
example did sample its own process: its no-door 100-sweep section had median
resident sets of 138.7 → 138.8 MiB, and its 500-moving-body section had
159.7 → 159.9 MiB. Process peak includes previous scenarios and cannot be
attributed to each section. Full run-level samples and limitations are in
`raw/physics-resources.csv` and `physics-comparison.md`. Do not infer a server
memory improvement from these measurements.

Known retained capacity includes gameplay scratch buffers after peak load.
TickPlan now removes a departing connection's cached vector. Profiling sample
vectors have no bound and can grow even without a configured output path when
the feature is enabled. The proposed SLForge branch's leaked context retains a
larger ownership graph than two small wrappers; that implementation is deferred.
These observations do not quantify process RSS or establish an unbounded leak in
the active production path. Collect comparable process and managed measurements
before assigning a memory delta.
