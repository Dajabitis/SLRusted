# One private fire light (source-migration example)

This original example takes one behavior from CEA's `FireLight`: create one
dynamic shadowless point light, move it and change its intensity/color, then
retire it. It does not import CEA, Unity objects, Mirror APIs or its global
effect budget. The example uses its own simple waveform, not Unity's Perlin
noise.

Run `fire-light start`, `fire-light move` and `fire-light stop` as a living
player in a trusted local installation. One explicitly selected viewer
receives the light. The range is illumination only. The sample does not
create colliders, subscribe spectators, handle viewer radius, restore on
reconnect, or supply a timer/pool. A command reply means queued, not drawn.

Capability absent: `ClientWorld.SupportsPrivatePointLights` is false and
`TrySpawnPointLight` returns false, with no global light or other visual
fallback. This describes the current SDK with the optional native handshake
missing; it does not claim that a new plugin loads against an old SDK DLL.
No owner budget is spent when creation fails. The host retires the light
before the owner's disabled callback, even if the plugin never disposes it.

For the isolated packet/lease proof, use [run-private-point-light.ps1](../../tests/run-private-point-light.ps1).
Successful serialization does not establish stock-client appearance.

For a separate source-derived example of a fixed-position light and its one-time audience, see [Stationary PuddleFire light](STATIONARY-PUDDLE.md).

## Verified offline gate

Windows source `04cfb3df49cab2a158bc2653e7c73ef62f48ea78` on
`b585fe14c7f8179892fd26684f74eaf3565e0a53`. With the existing shared
`CARGO_TARGET_DIR`, run the linked script with local .NET 10 x64 `nethost.dll`
and the five extracted 15.0 fixture files (`schema/schema.json` and
`world/{identities,mapgen,roles,items}.json`). Managed restore used an empty
local source only; SDK, Host, example and both test projects built in Release
with zero errors/warnings and the same source revision in assembly metadata.

* `PASS: 8 private point-light capability assertions`: the current SDK with
  the existing world table but **without the optional light handshake**,
  including no primitive fallback. This is not a historical DLL load test.
* `SLFORGE_MANAGED_PRIVATE_POINT_LIGHT_VERIFIED=1`: exact
  `slforge::tests::public_api::light_fixture::private_point_light_managed_round_trip`,
  1 passed / 0 failed / 0 ignored / 63 filtered (2.01 s). Cargo compiled
  `sl-game`, `slforge-inprocess` and `slrusted` from the candidate
  checkout with `--offline --locked --jobs 2`. The embedded probe links the
  example's exact lease helper, not the original CEA library or the example command wrapper.
* The decoder checked one viewer's actual 15.0 LightSourceToy spawn fields and
  changed fields in the move/flicker delta, no collider, an invalid update
  leaving state unchanged, and one destroy despite duplicate disposal. A same
  role change kept connection/net ID but changed incarnation; the old light
  could no longer update. Reconnect separately retired the old observer state
  without sending an old spawn. On unload the queued callback did not run,
  OnDisabled could neither spawn nor manipulate that scope's light, and the
  independent owner's light remained usable.
* ABI22 manifest, `WorldApiV1` slots/gen bindings and `Cargo.lock` were
  unchanged. No server, original client, sockets, external restore,
  broad tests or Clippy run for this leaf. Server envelopes are distinct
  from observed client rendering.

SHA-256 of the precise managed artifacts (not the mutable shared Rust binary):

| DLL | SHA-256 |
|---|---|
| SDK | `21BC5BF7257FF8FC9CA539C7C7F64BCE15C64C98D0738D57E236F29FA32A3B46` |
| InProcess Host | `EBA36AF6C5BA0CABDC269F9EFBA901031C0349F60CC2766AEC249719991BDA9D` |
| FireLightPlugin | `48048662F2661CCD8A7F1E69BEBDF374A777C7F9618CA0CD90A11CB7C5FCCE1C` |
| FireLightProbe | `AC983DDE3BCA3AA1FDD77E29FF8FA6ECDA7E19F7997FD8B4A2BBB5CC5F5C2FE3` |
| SDK.Tests | `A21256724AF1D44F08BDF6A014B4A5CE01AB894DF50A60578B574B2712015D22` |
