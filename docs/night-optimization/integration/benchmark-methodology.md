# Benchmark methodology and current limitations

Baseline is `7956bc30a3e548d09522faf6d81c502e75ddd92b`; optimized is the
integration commit being measured. Build sequentially in the same checkout into
separate target directories on D:, record the full commit, Rust version, features,
profile, flags, build date and SHA-256 of each executable, then run the binaries
directly. Use the same ignored data in the main checkout; do not copy it into git.
Measure only after all builds and other heavy jobs finish. Warm up both binaries,
alternate their order, and take at least five measured runs when resources permit.

The original `D:/SLRusted-night/run-locked.ps1` accepts remaining arguments in a
form that can lose `--`, and points every worktree at one target directory. The
integration checkout provides `tools/run-locked.ps1` with an explicit argument
array and optional target directory; a literal `--` was verified with Python and
`dotnet --version` was invoked successfully. The wrapper also passed Cargo's `--`
and `-D warnings` to feature-specific Clippy. A config polling example received
its argument `20` through Cargo's separator. Measurements must use isolated
target directories even when the mutex is used.

The original replication benchmark is invalid for observer fan-out because it
never registers players. `replication_compare` is a common owned-message workload
that creates real players, asserts observer counts and dirty-message fan-out,
encodes messages and reports counts, bytes and an order-independent checksum. It
must be compiled from the identical example source for both revisions. It measures
the shared owned path, not the optimized server's packed broadcast path; those
paths still need a separate byte-equivalent comparison. Old ratios are not substitutes.

Session benchmark percentiles are upper bounds of histogram buckets, not exact
nearest-rank percentiles. Physics benchmark's process CPU includes work outside
the reported step interval, and its peak working set spans the process lifetime.
Its chamber hash is a pickup fingerprint and cannot prove chamber equivalence.
The profiling harness's process wall-minus-CPU value is not a multithreaded wait
measurement, and its polling interval is not a guaranteed error bound. Rust
allocator counters do not count managed or all native allocations.

Synthetic bots and examples are not active human players. Compare frame budgets
of 16.667 ms, 7.8125 ms and 3.9216 ms only as budgets for 60, 128 and 255 TPS;
they do not establish supported server tick rates. Record unavailable CPU, RSS,
percentiles and workload dimensions as not measured, never as zero.
