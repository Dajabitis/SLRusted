# SLForge validation

The proposed safety branch was merged into history but its code changes were
deferred. Validation here therefore applies to the pre-existing SLForge source,
not to the proposed safety implementation. It is not a proof of memory safety.

On 2026-11-29 `slforge/tests/run-inprocess.ps1` was run with the installed .NET
8.0.25 `nethost.dll`. It rebuilt the managed host and fixture in Release with no
warnings or errors, set the required fixture environment variables and ran the
Rust tests: 4 passed, 0 failed, 0 ignored. The managed lifecycle and real event
bus fixture executed (0.56 s); expected error-path exceptions were printed by
the test. The script also ran the release FFI microbenchmark; that single run is
not a baseline/optimized comparison and does not measure native allocations.

With those fixture variables and local data available, the separate
`managed_plugin_changes_real_session_damage` test also passed (one test). This
exercises a real `Session` damage path under a fixture, not client-originated damage.
Release smoke with SLForge disabled and the unified module smoke with embedded CLR
both passed on the rebuilt final-code binary. A separate fixture smoke passed on
retry with two bot connections, PlayerAdded/Joined/Leaving, stale player and object
handles after reconnect, reload, unload, load and shutdown. The first attempt failed
because it supplied an absolute plugin directory where the command requires a single
directory name; its reconnect checks passed, but its lifecycle result was a failure.
The retry used `plugin` as the load argument. Neither reconnect check tests an
object destroyed and recreated with the same ID without an intervening lookup.
Nested callback cases, repeated runtime start and complete wrong-thread and
reentrancy safety still need verification.
`BeforeDamage` is synchronous. See
`source-review.md` for the issues preventing a safety acceptance.
