# Named #40 PlayerTeleported

Use the existing pinned PB1 schema/identities/runtime and exact Named SDK binding. Build the net8 witness using `-p:SLForgeSdkPath=<built Named SDK DLL>`, stage it with plugin.json (active) or plugin-idle.json renamed to plugin.json (idle). Clear stale overrides, set SLRUSTED_STRICT_FIXTURES=1, SLRUSTED_TEST_DATA, SLFORGE_PUBLIC_API_FIXTURE, SLFORGE_NETHOST, and SLFORGE_GAMEPLAY_HOST as the existing Named controls do.

Run `slforge::tests::public_api::player_view_fixture::player_teleported_named_fixture::installed_named_teleport_is_deferred_after_position_override --exact --ignored --nocapture --test-threads=1` in two fresh processes. Select `SLFORGE_PLAYER_TELEPORTED_NAMED_CASE=active|idle` and a fresh absolute `SLFORGE_PLAYER_TELEPORTED_NAMED_LOG`. Require exit 0 and exact case marker. Ordinary FPC override, current identity, bit-exact coordinates, deferred delivery, spawn/NaN/missing-role/quiet negatives, retirement native-only. No car, alternate gameplay routes, auth, sockets or Greenfield claims.

Typed-only SDK 2.0.0.0, apiVersion 2 in both manifests. No virtual delivery. Native trajectory and scope unchanged; source prepared only.
