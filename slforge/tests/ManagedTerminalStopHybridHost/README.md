# Local embedded terminal stop proof

This test HostCase compiles the corrected in-process host sources with a private test-only symbol. It references the previously verified `SLForge.SDK.dll` (`-p:PinnedSdk=<absolute path>`); compare its hash before and after staging. Never distribution-package this host. It inserts one ordinary throwing cleanup callback after real plugin disposal and records the outcome of every actual teardown stage. The first stop injects the error; the fresh host's stop does not. No test export, public API, ABI table, network driver, game executable, or client is involved.

In a fresh private staging root:

- Put the HostCase output DLL, runtimeconfig, deps file, and exact SDK under `host`. Verify they are separate from the unchanged, non-instrumented release host.
- Put the existing, unmodified `SLForge.SDK.Tests.dll` (LifecycleProbe), `SLForge.Fixture.StrictMethods.dll` and `SLForge.Fixture.WireShapes.dll` under `plugins/negotiation`. Manifest: `{"id":"negotiation","entryAssembly":"SLForge.SDK.Tests.dll","entryType":"LifecycleProbe","apiVersion":1}`.
- Set `SLFORGE_TERMINAL_STOP_HYBRID_ROOT` to that root, `SLFORGE_TERMINAL_STOP_TRACE` to its unused `terminal-stages.log`, `SLFORGE_NEGOTIATION_FIXTURE_LOG` to its unused `lifecycle.log`, and `SLFORGE_NETHOST` to the verified local nethost. Leave `SLFORGE_NEGOTIATION_WRONG_HASH_FILE` **unset**: only the ordinary typed probe path is used.
- Use the existing shared `CARGO_TARGET_DIR` and run exactly:

      cargo +1.99.1 test --locked --offline --jobs 2 -p slrusted --bin slrusted slforge::tests::managed_terminal_stop::hybrid_terminal_stop_continues_after_local_cleanup_error -- --exact --ignored --test-threads 1 --nocapture

The receipt should show `SLFORGE_HYBRID_TERMINAL_STOP=ok`, exact cleanup stage order, and two `strict-ok` / `stale_epoch` pairs. This checks an ordinary controlled failure in the corrected terminal cleanup sequence, not arbitrary plugin disposal, the frozen Host DLL, complete resource reclamation, or production network/client behavior.
