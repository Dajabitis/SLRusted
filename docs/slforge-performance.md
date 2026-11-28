# SLForge performance status

## Measured

The in-process prototype/fixture benchmark (`slforge-inprocess` `ffi-bench`, exercised by
`slforge/tests/run-inprocess.ps1`) measures direct FFI call costs for Rust↔managed identity/probe
fixtures. It reports elapsed mean time and throughput; it is not a statistically stable benchmark
and does not represent gameplay workload.

## Not measured

No reproducible real-game API benchmark suite has been completed yet. Before claiming production
performance for SLForge gameplay integration, measure at minimum:

- managed event dispatch cost for connected real events (`BeforeDamage`, player/connection events)
  under representative server load;
- Game API handle lookup/get/set costs;
- service call/drain overhead for native C#↔Rust module calls;
- plugin load/unload/reload impact and memory behavior;
- tick impact with SLForge enabled vs disabled.

Report latency distributions, throughput, allocation/memory costs, hardware, OS, .NET/ Rust
versions, and workload. One-off numbers are not sufficient.