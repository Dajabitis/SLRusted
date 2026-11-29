# Remaining acceptance work

This integration is not ready for Resource Architecture or multicore runtime work.

1. Resolve the SLForge event-dispatch and nested callback borrowing hazards, then prove the
   resulting ownership and lifecycle model with targeted regressions and managed fixtures.
2. Define unambiguous retry identity for service calls and event drains; reproduce and fix the
   lost drain response and test nested requests, shutdown, reload and reconnect.
3. Bound every profiling structure across thread churn, active spans and collection restarts;
   test exit, nested spans, unwind, losses and CPU/wall accounting.
4. Complete the independent dirty-tracking, replication, physics and runtime source reviews,
   including their cross-subsystem interactions and tiny transport MTUs.
5. Complete the requested feature test matrix, CLR server lifecycle, reconnect and restart
   smoke tests, and record all conditional skips. Owner-run game-client acceptance remains open.
6. Build equivalent baseline and integrated workloads in isolated target directories and perform
   the requested alternating paired measurements only when no competing heavy tasks are running.
   Collect the requested metrics and investigate regressions; existing agent numbers are not an
   isolated comparison of these two versions.
7. Complete the integration documents and architecture readiness audit. No new scheduler,
   resource architecture, work stealing or native patching is implemented by this checkpoint.
