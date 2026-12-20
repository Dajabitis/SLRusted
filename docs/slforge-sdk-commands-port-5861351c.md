# Commands port on current 586, source only

Direct base 5861351c3c46e662107200ba7f9b93c346a4187c; private donor 4686067bde1fb08376e153f4060dba371c6f3ac0.
Commands.cs/AdminCommands.cs shared identical base blobs with v9. Copied only
their candidate and CommandsV2Tests.cs, reconstructed the regular Plugin owner
queue relay and one separate Program entry-point call. No GameplayTests.cs,
Named/Greenfield Host, Rust/FFI, old v9 Host source mirror, or defaults imported.

New queued registration requires an explicit built-in permission or deliberate
null and uses the existing bounded generation owner queue. Prefer
RegisterQueuedAdmin / RegisterPublicQueued. Custom IPluginCommands implementations
must implement the two new queued methods truthfully; no inline fallback. Legacy
string registration preserves explicit custom permissions verbatim, not public
downgrade. Queue admission gives only a queued reply, not the later callback's
result. Generation shutdown discards unstarted admitted work.

On this base the real Named path is admin/mod.rs built-in miss -> query attempt ->
effective permission gate (including native custom permission bit) -> execute
attempt -> slforge-inprocess production HostPluginCommand binding -> EntryPoint
HostPluginCommand -> PluginManager first-loaded by Sequence under GenerationTag
-> Plugin.TryDispatchCommand -> TryPostToOwner -> existing command owner drain.
The query phase never calls the handler. Greenfield only stops the existing
queue here; there is no corresponding PluginCommand handler/ABI subscription in
Host.Game. Do not infer Greenfield parity from SDK or Named acceptance.

Boundary witness to add/run separately: real registered C# command invoked at the
production native admin/console entry after a built-in miss, repeated with a
denied and granted sender, alias collision across two generations loaded in a
known order (deny must not fall through), no owner callback before normal drain,
one later callback with exact argument/incarnation markers, and no late work
or name claim after unloading. A hand-emitted PluginCommandAttempt bypasses
native permission admission and is not sufficient. Use only Named and fixed
local fixture inputs, no network/ABI alteration.

Later replay: offline build the SDK test project with .NET 8.0.419 and clean
artifacts; run exact SLForge.SDK.Tests.dll. Full/stop/atomicity/regression tests
are registered in Program. No builds or tests have run on this port yet.
