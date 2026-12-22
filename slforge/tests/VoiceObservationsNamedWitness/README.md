# Private voice observations (source only)

The all-or-none cold opt-in SLFORGE_PRIVATE_VOICE_OBSERVATIONS=1 offers #60,
#61 and #70 together after the existing 504-byte table. This is post-only
projection of the existing native facts: the shared world FIFO owns order,
native actor materialization and teardown. No additional producer, SDK API,
authority, veto, owner-command queue, or public default change.

Compile the v2 witness against the exact current SDK image via /p:SLForgeSdkPath
from a private copy of the tiny project on D: with local .NET 8.0.419 and empty
NuGet sources. Keep only the witness DLL and selected v2 manifest in the package;
the Host owns the SDK. No pinned release changes.

Run the exact local bin-libtest selector:
    slforge::tests::public_api::voice_observations_named_fixture::installed_voice_observes_accepted_bursts_and_mute_changes --exact --ignored --nocapture --test-threads=1

Use a fresh private work directory per case; pin the current managed Named and
Greenfield closures, SDK/nethost, native libtest built from this exact source and
PB1. Clear inherited SLFORGE_ settings. Required SLRUSTED_STRICT_FIXTURES=1,
SLRUSTED_TEST_DATA, SLFORGE_NETHOST, SLFORGE_GAMEPLAY_HOST,
SLFORGE_PUBLIC_API_FIXTURE (fresh absolute root with plugins/configs/data),
SLFORGE_VOICE_OBSERVATIONS_LOG (fresh absolute nonexistent file), and
SLFORGE_VOICE_OBSERVATIONS_CASE. Choose:

| Case | Host | New flag | Manifest | Typed deliveries |
| --- | --- | --- | --- | --- |
| active | Named | off | plugin.json | 3 / 2 / 3 |
| idle | Named | off | plugin-idle.json | none |
| green | Greenfield | on | plugin.json | 3 / 2 / 3 |
| green-idle | Greenfield | on | plugin-idle.json | none |
| green-off | Greenfield | off | plugin.json | none |

Stage the chosen manifest as plugin.json. Require exit 0, one exact passed
libtest, the exact VOICE_OBSERVATIONS_PASS case marker and full native/managed
phase evidence. Rust observers see identical facts even in idle/off, and genuine
native facts continue after retirement while C# and costs stay silent. Idle
asserts no typed call or charge, not zero Greenfield FFI crossings.

Actor identity is copied from the committed fact as materialized by the Rust
drain. A stock Proximity frame uses the existing codec and opaque local bytes.
The parser's consumed result does not prove acceptance; only expected native
and typed rows, ordering and cost count do. Before-ready/denied/short-burst/muted
cases are separate from accepted bursts. Native mute setter is the existing
authority; verify normalized flags, old mask duplicate suppression and the local
one-byte SyncMute message. No RA command, authentication check, client connection,
speaker/audio relay, switch among other accepted channels, or original-client
coverage is claimed. Native disconnect purging is unchanged; this fixture does
not simulate reusing a connection before a queued row drains.

For old capability refusal run the distinct selector:
    slforge::tests::public_api::voice_observations_named_fixture::old_voice_observations_offer_is_refused --exact --ignored --nocapture --test-threads=1
Use a previously verified full-504 Greenfield closure with matching SDK 2,
active current v2 witness, fresh log, and only the new voice flag. Require the exact
unsupported full-prefix diagnostic, Greenfield shutdown ACK, enable/disable only,
and VOICE_OBSERVATIONS_OLD_REFUSED_AND_RETIRED; a generic failure is not proof.

Direct Host.GameContracts --empty-roster uses a nonexistent absolute scope.
Capacities 504/512/520/527 retain the 504 cohort and expose none of these three
pointers. Exact 528 exposes all; range/padding/null failures and the same valid
copied callback pointers after owner retirement are separate managed evidence.
No build or runtime proof from this source document.
