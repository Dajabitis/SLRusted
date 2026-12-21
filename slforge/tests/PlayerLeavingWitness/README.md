# PlayerLeaving — installed SDK 2 witness

This opt-in route uses the existing synchronous pre-removal PlayerLeaving fact.
The witness subscribes only through typed SDK 2 channels. It never requests a
live player accessor, emits the event itself, or modifies native cleanup.

In a guarded offline build, compile this witness using
`/p:PlayerLeavingSdkAssembly=<exact SDK 2 DLL>`. Use the real candidate smoke
libtest and its baked same-source CLI, built together with
`cargo +1.99.1 test --locked --offline --no-run -p slrusted --test smoke --features greenfield-game-interop`.
Stage the witness and selected API 2 manifest together in a fresh plugin-root
child, plus the exact Host closure, nethost and hash-pinned PB1 assets. Clear
inherited SLFORGE_/SLRUSTED_/SLBOT_ settings before setting the explicit
case, pins, flags, and private TEMP/TMP/TMPDIR. Required inputs:
`SLRUSTED_TEST_DATA`, `SLFORGE_PLAYER_LEAVING_HOST`,
`SLFORGE_PLAYER_LEAVING_PLUGINS`, `SLFORGE_NETHOST`, and fresh absolute logs
`SLFORGE_PLAYER_LEAVING_LOG` and `SLFORGE_PLAYER_LEAVING_SERVER_LOG`.

Run exactly
`player_leaving_witness::installed_player_leaving_orders_disconnect_and_round_replacement --exact --ignored --nocapture --test-threads=1`
in an isolated latest-case workspace. Set `SLFORGE_PLAYER_LEAVING_CASE`:

| Case | Host | Leaving flag | Arrival flag | Managed observation |
|---|---|---:|---:|---|
| named | current Named | off | off | two Joined + two Leaving |
| green | current Greenfield | 1 | 1 | same typed identities, ordering and per-plugin cost |
| green-leaving-only | current Greenfield | 1 | off | Leaving works independently of Arrival |
| green-idle | current Greenfield | 1 | off | no subscriptions; stage plugin-idle.json as plugin.json |
| green-off | current Greenfield | off | 1 | Joined only |
| old-off | pinned pre-440 SDK 2 Greenfield | off | 1 | Joined only |
| old-requested | same pinned pre-440 SDK 2 Greenfield | 1 | off | exact unsupported offer; enable then disable and acknowledged retirement; no callbacks |

Leaving = `SLFORGE_PRIVATE_PLAYER_LEAVING`; Arrival = `SLFORGE_PRIVATE_PLAYER_ARRIVAL`.
Use `plugin.json` for all non-idle arms. Do not use an SDK 1 provider:
assembly/version/load failures are not the expected old-off/requested result.
Every arm uses offline localhost, without Central listing or key refresh.
A bare transport-only peer never submits Ready/AddPlayer and disconnects
without any Leaving; the real registered peer retains the same connection
over official console roundrestart, obtains a distinct player identity and
incarnation, and then disconnects normally. Native logs and wire Spawn records
independently anchor both identities. Positive arms require exactly one
typed Leaving per old/new identity, two total event charges, no rejected/dropped
costs and clean exit. No managed observation is claimed as a native event-bus
trace; the old-requested arm only proves ordinary native game lifecycle after
the failed provider has acknowledged retirement.

Separately run exact `Host.GameContracts --empty-roster <fresh>`: capacity 439
preserves the complete 432 profile, 440 offers Leaving independently of
Arrival, invalid row/padding/connection are refused, the same valid payload
returns OK before Stop and HostError through the copied callback after Stop.
No assertion is made for visual-cleanup timing, auth, the original client,
production performance, or SDK 1 plugin compatibility.
