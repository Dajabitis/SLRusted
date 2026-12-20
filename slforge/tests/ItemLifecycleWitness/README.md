# Item lifecycle: installed source fixture, not runtime-qualified

Build exact Named, Greenfield, SDK and this witness offline into separate guarded
artifacts and supply the witness reference with SLForgeSdkPath. Compile native once:

```text
cargo +1.99.1 test --locked --offline --no-run --message-format=json -p slrusted --bin slrusted --features greenfield-game-interop
<test.exe> slforge::tests::public_api::item_lifecycle_post_boot::installed_stock_item_lifecycle_post_cohort --ignored --exact --nocapture --test-threads=1
python -B score_item_lifecycle.py --native <stdout> --stderr <stderr> --managed <log> --costs <costs.json> --case <case>
```

Per process set SLRUSTED_TEST_DATA (prior five pinned PB1 assets),
SLFORGE_PUBLIC_API_FIXTURE (fresh scope with plugins, configs and data),
SLFORGE_GAMEPLAY_HOST, SLFORGE_NETHOST, SLFORGE_ITEM_LIFECYCLE_CASE and fresh
SLFORGE_ITEM_LIFECYCLE_LOG / SLFORGE_ITEM_LIFECYCLE_COSTS. Stage witness and
selected manifest as plugins/witness.local.item-lifecycle-post/plugin.json
with ItemLifecycleWitness.dll. Current Named/Green use exact matching products;
old arms use archived 4e Greenfield managed closure. Test-only inactive manifest
plugin-idle.json must be renamed to plugin.json in the fresh idle scope.

|case|backend|item flag|SCP914 flag|expected|
|---|---|---|---|---|
|named|current Named|unset|unset|typed then virtual once/fact; one charge|
|green|current Green|1|unset|same|
|green-scp914|current Green|1|1|same, older offer also required; no SCP914 gameplay|
|green-idle|current Green, unrelated active generation|1|unset|no plugin event rows or charges|
|green-off|current Green|unset|unset|no plugin event rows or charges|
|old-off|pinned 4e Green|unset|unset|no plugin event rows or charges|
|old-requested|pinned 4e Green|1|unset|exact refusal and retirement; omit --costs|

Flags: SLFORGE_PRIVATE_ITEM_LIFECYCLE_POST, SLFORGE_PRIVATE_SCP914_POST. Clear
remaining private flags. Preserve raw exit/stdout/stderr, SDK/Host/native/witness
hashes, package manifest and data pins. Active idle proves callback and cost
absence, not absence of native-to-managed ingress. Retired pointers are a
separate test in Host.GameContracts --empty-roster <fresh absolute dir>.

The Session donor is medicines.rs + the installed public-api harness and the
in-game reloader/Autosync seam already exercised by inventory tests. No event
injection. Scope is ordinary stock Medkit and the stock game's reload/unload
state transitions, not every item variation or original client. Route 19 is not
part of the transport, although ordinary Medkit consumption still occurs.

The initial simulated unload does not seed an ammunition field or prime via an
extra reload. The stock AdminCommand inventory grant populates the authored
shotgun; stock first draw is pinned at 12 in the tube, 2 chambered and zero
Class-D reserve. The first completed unload must transfer those 14 to reserve;
subsequent load and cancel phases check conservation on the same serial.
