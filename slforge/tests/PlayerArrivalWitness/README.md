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
No runtime/duplicate request or authenticated success coverage yet; no synthetic
bus delivery. Runtime comparison and scorer still need exact pinned receipts.
