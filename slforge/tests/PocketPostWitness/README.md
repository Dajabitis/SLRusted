# Private Pocket Dimension post events (source fixture; not run)

Build exact Named, Game and this witness against the exact SDK with
SLForgeSdkPath=<candidate SDK DLL>, in fresh external artifacts and offline.
Old arms use the archived 03fd current Game closure. Stage the same witness DLL
and selected plugin.json under plugins/witness.local.pocket-post in each fresh
scope, alongside empty configs and data folders.

```text
cargo +1.99.1 test --locked --offline --no-run --message-format=json -p slrusted --bin slrusted --features greenfield-game-interop
<test EXE> slforge::tests::public_api::pocket_post_boot::installed_stock_pocket_post_cohort --ignored --exact --nocapture --test-threads=1
python -B score_pocket.py --native <stdout> --stderr <stderr> --managed <log> --costs <costs.json> --case <case>
```

Per process set SLRUSTED_TEST_DATA, SLFORGE_PUBLIC_API_FIXTURE, SLFORGE_NETHOST,
SLFORGE_GAMEPLAY_HOST, SLFORGE_POCKET_CASE and new absolute SLFORGE_POCKET_LOG
and SLFORGE_POCKET_COSTS. Require pin hashes for schema/schema.json and
world/{identities,mapgen,roles,items,colliders}.json. The matched stock trigger
is PocketWorld/Rot/Teleport (7), room sharedassets2.assets:380854, identity
sharedassets2.assets:391505, authored sphere radius 3. Use current compiled
ordinary Session, stock two-hit SCP-106, geometry-authored real trigger entry,
non-debug branch, standard admin effect for actorless capture, timed native decay
and preserved old victim incarnation. No event injection. Separately run exact
Host.GameContracts --empty-roster <fresh absolute dir> for retired copies.

|case|backend|Pocket flag|Item flag|expected|
|---|---|---|---|---|
|named|current Named|unset|unset|4 managed typed+4 legacy, 4 costs|
|green|current Game|1|unset|same|
|green-item|current Game|1|1|same, older capability also required at startup|
|green-idle|current Game|1|unset|active idle, no managed event rows or costs|
|green-off|current Game|unset|unset|no managed event rows or costs|
|old-off|pinned 03fd Game|unset|unset|no managed event rows or costs|
|old-requested|pinned 03fd Game|1|unset|precise refusal and enable/disable, omit --costs|

Flags: SLFORGE_PRIVATE_POCKET_POST and SLFORGE_PRIVATE_ITEM_LIFECYCLE_POST; clear
all others. Idle uses plugin-idle.json renamed to plugin.json in package staging.
No idle zero-crossing claim; native facts still occurred on positive/off/idle.
Record exact raw exit/stdout/stderr, C# log, costs and hashes. The test only
registers one real authored spherical exit to avoid random selection; it does not
qualify every generated Pocket-world layout, kill portals, all stale actor
variants, authenticated client or server load.
