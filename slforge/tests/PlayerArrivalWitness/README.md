# Private player-arrival regression (source only)

Compile against exact candidate SDK with /p:SLForgeSdkPath; stage DLL plus
manifest. sl-bot run --data <pin> --binary <same-source EXE> arrival-loopback.toml.
Only isolated loopback offline server, listing/refresh false, no Central. Clear
other cohort flags. Use same probe for Named, Greenfield with opt-in on and
Greenfield off; separately Greenfield opted in without subscribers and an old
producer absent-capability arm. Each active join expects typed Added, virtual
Added, typed Joined, virtual Joined, same all identity fields, fresh incarnation
on reconnect; trace/cost and real native join must agree. Off loads probe but
delivers nothing, after disabled no deliveries. Check zero costs for no probe.
Use an exact rebuilt sl-bot for this test-only scenario action. It resends the
normal AddPlayer message reliably on the first joined bot before reconnect and
requires the actual server refusal without replacing/disconnecting the bot.
Score complete server stdout in all four real-play arms: two native admissions,
exactly one same-connection refusal between them, within-arm connection/net/player
matching for both callbacks, and no extra callbacks. Incarnation is checked
across the managed facts and reconnect (the native CLI log has no incarnation).
After the second native join the fixture sends the existing owner-thread
slforge costs command. Score kept, complete server logs (SLBOT_KEEP_SERVER_DIR=1)
with positional arguments named, green, off, no_probe, old_off, old_request.
Expect 2 calls each for witness.local.player-arrival/player_added and
player_joined in active arms, not 4 calls for typed + virtual; zero rejection
or dropped records. Off/empty/old-off need an observed snapshot and no arrival
rows. Use the same physically pinned pre-Arrival Greenfield product inventory
(e.g. verified ab9026c managed Game/Loader/SDK closure) for old-off and
old-request, the same newer native binary, and no Named fallback or other
private cohorts. Verify file hashes, bot report/exit and the complete server
logs independently; old-request refuses the managed capability before otherwise
normal native client joins, not necessarily before the game server starts.

The live CLI does not offer a Greenfield-only hot stop: its supported admin
operations are status/costs, and quit stops game and owner together. The
existing Host.GameContracts --empty-roster selector additionally checks that
both actual copied Arrival function pointers reject the retired real owner
token, without a synthetic positive delivery. This is separate managed
scope evidence, not a third live client after owner-only stop. Authenticated
success remains unverified. No runtime run or simulated happy-path bus delivery.
