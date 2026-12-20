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
The scorer does not infer a zero cost from missing callbacks; exact cost rows need
an independent installed test sink. Old-provider refusal, post-stop delivery on a
still-running process and authenticated success remain separate, not covered here.
No runtime run or synthetic bus delivery.
