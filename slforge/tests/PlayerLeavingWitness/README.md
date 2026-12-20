# Stock PlayerLeaving observation (source only, no ABI change)

Build this witness against the exact SDK with /p:PlayerLeavingSdkAssembly=<DLL>.
Stage the manifest and DLL together under one plugin-root child. In a fresh
isolated scope set SLRUSTED_TEST_DATA, SLFORGE_PLAYER_LEAVING_HOST,
SLFORGE_PLAYER_LEAVING_PLUGINS, SLFORGE_NETHOST, and fresh absolute paths
SLFORGE_PLAYER_LEAVING_LOG and SLFORGE_PLAYER_LEAVING_SERVER_LOG.
Use a fresh private TEMP/TMP/TMPDIR. Compile the exact smoke target and its
baked same-source CLI offline; select
installed_player_leaving_orders_disconnect_and_round_replacement
with --exact --ignored --nocapture --test-threads=1.

Named is the current positive. Its real loopback client registers, a second
transport-only peer never submits Ready/AddPlayer and disconnects, same first
peer survives official console roundrestart and re-registers with fresh
identity, then ordinary disconnect. Assert typed->virtual once each against
both native joins and packet-local net identities, no third Leaving, and the
owner-thread cost receipt. No new packets outside the existing stock fixture.

Greenfield #4 is not installed in this source. Future green/green-off arms
require the already existing PlayerArrival opt-in to retain Joined receipts;
enable any future Leaving opt-in only after its contract is approved and
implemented. green-idle uses plugin-idle.json and no Joined callback; it still
checks native protocol, replacement and disconnect sequence. Never infer
availability from backend selection or skip the positive if current Host lacks it.
This test does not qualify exact native within-dispatch object cleanup stage,
private visual cleanup, inline lookup, auth or the original client.
