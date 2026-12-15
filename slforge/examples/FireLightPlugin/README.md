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
