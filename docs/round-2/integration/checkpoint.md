# Round 2 checkpoint

Phases A through G reached a testable integration. The baseline is
`8543b9b3852277b30321ed0a0b20803c8413e80c` on `integration/round-2`. The pinned histories for
01–08 and 10 are ancestors of this branch. The [matrix](integration-matrix.md) records their
exact source revisions and the worktrees were kept read-only. Adaptive Physics 09 is held while
its final audited revision is still being prepared.

Worker hardening from `a6e73d92c6da18c6340dd284f3a25aca6a4c036e` landed as `d739976`. Reliable
transport admission from `80cbec7206ec99f4df60bbd41977e986e4eb63ea` landed as `66c1606`.
SCP-1853 linecast preparation and its synthetic differential test landed as `854231f` and
`2320fd4` from `a638d0d` and `9466c6c`.

One persistent opt-in worker pool prepares disjoint packed-state slices and stamped independent
linecasts. The owner applies all results. Network and gameplay cadence stay with the existing
call sites. Transport limits reliable bytes and explicitly disconnects on failed admission.
SLForge commands use the owner scope and the original phase gate; callbacks remain synchronous.
See [architecture](architecture.md).

Validation so far: locked workspace check after import and strict targeted Clippy passed.
Baseline release examples and server built at the pinned SHA. Fixture and host compiled from
the current managed sources with .NET 8. The 33 extracted local input files match the baseline
by SHA-256. Full workspace tests are running against those inputs and the CLR fixture.

Next: finish the workspace tests, handle the committed Physics 09 audit if available, verify
feature combinations and the release server, then run paired comparisons on the quiet host.
See [remaining work](remaining-backlog.md) for the pending publication and physics contracts.
