# Private SCP-914 post cohort: source-only qualification inputs

The ignored native trajectory fails closed on missing assets. After a scheduled slot,
set SLRUSTED_TEST_DATA to the pinned PB1 root and SLRUSTED_STRICT_FIXTURES=1:

```text
cargo +1.99.1 test --locked --offline -p sl-game scp914_post_stock_trajectory_matches_phase_and_actor -- --ignored --nocapture --test-threads=1
```

Record one executed test, exact binary/pins, stdout/stderr and exit. The stock
Session fixture uses the real knob and key colliders, checks cooldown/duplicate
input, observes committed Coarse Medkit to Painkillers with closed doors, and
captures a second completion with the activator disconnected. No injected events.

The pinned plugin uses existing public typed and virtual APIs. Build it later
with SLForgeSdkPath; require fresh absolute SLFORGE_SCP914_POST_LOG. The offline
scorer compares an independent test catalog with actual same-run native phases,
managed log and selected witness cost rows. Do not mix independent native and
managed runs or score synthetic rows for acceptance.

## Installed single-slot qualification (not run)

Build current Named and Game C# products into isolated Release artifacts and the
witness with -p:SLForgeSdkPath=<exact current SDK DLL>. Stage the same witness DLL
and plugin.json in fresh plugins/witness.local.scp914-post/, with empty configs/
and data/ siblings. Use exact archived bcc64 Game as the separate old provider.

```text
cargo +1.99.1 test --locked --offline --no-run --message-format=json -p slrusted -p sl-bot --bin slrusted --bin sl-bot --test smoke --features greenfield-game-interop
<test EXE> slforge::tests::public_api::scp914_post_boot::installed_stock_scp914_post_cohort --ignored --exact --nocapture --test-threads=1
python -B score_scalar_trace.py --native <stdout> --stderr <stderr> --managed <log> --costs <costs.json> --case <case>
```

Per process set SLRUSTED_TEST_DATA, SLFORGE_PUBLIC_API_FIXTURE,
SLFORGE_GAMEPLAY_HOST, SLFORGE_NETHOST, SLFORGE_SCP914_POST_CASE, and fresh
absolute SLFORGE_SCP914_POST_LOG and SLFORGE_SCP914_POST_COSTS. Pin native,
SDK, Host, witness, and PB1 schema/schema.json and world/{identities,mapgen,roles,items}.json.
The PB1 items asset was read: Medkit 14 Coarse outputs [34], Painkillers=34.
The known stock generated room, registered doors and correct collider IDs are mandatory.

|Case|Provider|SCP914 flag|PlayerArrival flag|Expected|
|---|---|---|---|---|
|named|current Named|unset|unset|5 native, 10 managed rows, 5 costs|
|green|current Game|1|unset|same|
|green-arrival|current Game|1|1|same, older group also admitted at startup|
|green-idle|current Game with staged plugin-idle.json as plugin.json|1|unset|5 native, active generation, zero plugin event rows or costs|
|green-off|current Game|unset|unset|5 native, zero managed event callbacks or costs|
|old-off|pinned old Game|unset|unset|same|
|old-requested|pinned old Game|1|unset|exact startup refusal; enable/disable, zero game callbacks|

Flag names are SLFORGE_PRIVATE_SCP914_POST and SLFORGE_PRIVATE_PLAYER_ARRIVAL.
Leave other private flags unset. Capture raw exit/stdout/stderr for each arm.
The driver checks committed state, before/after managed order, per-phase cost,
redrain and genuine post-stop native-only knob movement. The refusal is
startup-only (omit --costs); the loader enables packages before native GetGameEvents
negotiation, so refusal does not imply OnEnabled never executed. No original
client, authentication or variable item-outcome claim.

For green-idle select only the idle manifest renamed to plugin.json in the fresh
scope. It loads a separate active type with no SCP914 typed subscriptions or
legacy overrides, without changing the offered cohort. Enable/disable, exact
native rows and no callback charges do not prove zero native-to-managed ingress.

Use the same Cargo graph's fresh sl-bot and ordinary slrusted executable for
PlayerArrivalWitness/arrival-loopback.toml, and keep the smoke artifact for the
installed lifecycle controls. Separately run Host.GameContracts --empty-roster
with a fresh absolute scope: retired SCP914 checks three actual copied pointers
and only their negative status, not delivery, call overhead, or a stale live
game operation.
