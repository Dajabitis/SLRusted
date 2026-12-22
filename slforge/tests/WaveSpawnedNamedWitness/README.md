# Named #31 WaveSpawned control

Source-only until the coordinated build and test slot. Compile
WaveSpawnedNamedWitness.csproj with /p:WaveSpawnedNamedSdkAssembly set to the
exact Named SDK DLL. Stage only the fixture DLL and plugin.json together in
a direct child of the isolated Harness plugins root. Pin SLRUSTED_TEST_DATA,
SLFORGE_GAMEPLAY_HOST, SLFORGE_NETHOST, SLFORGE_PUBLIC_API_FIXTURE and a fresh
absolute SLFORGE_WAVE_SPAWNED_LOG. Retain raw native stdout, managed rows,
artifact hashes and process exit. Run the exact ignored selector:

    slforge::tests::public_api::wave_spawned_named_fixture::installed_named_wave_counts_only_committed_roles --exact --ignored --nocapture --test-threads=1

The no-socket Harness admits a real player, establishes a real spectator via
Session roles, then runs the actual console-authorized wave commands.
It proves living NTF Private and its fresh incarnation before Ntf/1 in the
notification trace, actual post-command wave ledger, and a real Chaos/0
without another role commit. Both facts have exact single typed
delivery and one charge each. It does not claim natural timer/animation
proof, Greenfield support, or any SDK actor lookup inside the aggregate event.
