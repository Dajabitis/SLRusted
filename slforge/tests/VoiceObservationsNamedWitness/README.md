# Named voice observations baseline (source only)

The two cases use the actual Named CLR with SDK 2 and a local in-memory game session.
Compile this witness against the exact current SDK image via /p:SLForgeSdkPath, from a
private copy of the tiny project on D: with local .NET 8.0.419 and empty NuGet sources.
Keep only the witness DLL and selected v2 manifest in the package; the Host owns the SDK.
Use one fresh private work directory per case, real pinned Named/SDK/nethost and PB1 data,
and clear inherited SLFORGE_* settings. Do not copy pinned release binaries.

Run the exact bin-libtest selector:
    slforge::tests::public_api::voice_observations_named_fixture::installed_named_voice_observes_accepted_bursts_and_mute_changes --exact --ignored --nocapture --test-threads=1

Required: SLRUSTED_STRICT_FIXTURES=1, SLRUSTED_TEST_DATA, SLFORGE_NETHOST,
SLFORGE_GAMEPLAY_HOST, SLFORGE_PUBLIC_API_FIXTURE (fresh absolute root with plugins,
configs, and data), SLFORGE_VOICE_OBSERVATIONS_LOG (fresh absolute nonexistent file), and
SLFORGE_VOICE_OBSERVATIONS_CASE=active or idle. In idle stage plugin-idle.json as
plugin.json. Require exit 0, exactly one PASS test, exact VOICE_OBSERVATIONS_NAMED_PASS
with the case, and retain its native phase log and managed witness file.

Native observer and typed witness bind channel/start rows to the same registered live
player/incarnation and preserve FIFO at the pending drain. Proximity frame is stock codec,
with opaque local bytes, not a microphone. Not-ready/denied/short-burst/muted input is
silent; all subsequent accepted edges and current mute masks are exact. After stopping
the runtime, the same Rust sources still produce all three facts, and C# stays silent.
For the mute fact the ordinary Session setter is the authority; the fixture also checks the
one-byte SyncMute message in the local Mirror queue. No RA command, authentication check,
client connection, audio relay, radio channel-switch case, or original-client parity is
claimed. No Greenfield route or ABI is added. Not built/run yet.
