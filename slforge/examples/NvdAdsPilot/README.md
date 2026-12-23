# AnacondaFullRP NVD: passive ADS migration pilot

NVD is the source's shield item, not night vision. This clean-room pilot takes
only the held-item ADS gate from local AnacondaFullRP
`CustomItems/NVD.cs` (lines 169–177) and the lifecycle intent from lines
104–118 and 185–205. Source SHA-256:
`ab964f88d6b112d5186c6928c213956d50d7b477ef876bb247bdcf21a0b2974d`.
The source checks its custom item, records ADS-in/out and then rotates a
shield. This pilot stops at a transient observational state. It creates no
shield, player or custom item, target, collider, visual, or weapon behavior.
It does not replace the original item and does not change aim, inventory,
visibility, damage or permissions.

The sample uses one explicitly opted-in, held COM-18 serial as a local stand-in
for the original item. It does not treat every COM-18 as an NVD. Build against
the matching .NET 10 Greenfield Host, SDK v10 and native runtime. The sample
uses the public typed `Events.Firearm.FirearmAdsChanged` subscription and
manifest `apiVersion: 2`. A loaded plugin does not by itself prove delivery.
The original source or assets are not needed to build or test this example.

With the matching local installation, a living player holding the stand-in
uses `nvd-ads-pilot enroll`, then `nvd-ads-pilot status`. Enrollment is
deferred to the owner thread and the command acknowledges only queue admission.
Status is waiting until the first matching committed edge; an already-held aim
does not synthesize a starting state. Repeated input does not add transitions.
Holster, select another item, lose the item, change life, leave, restart, or
retire the plugin to clear the binding. The sample holds one binding per
plugin instance; it never stores a live player/item handle.

## Acceptance (pending on this revision)

Run `slforge/tests/run-nvd-ads-pilot.ps1 -Nethost <local-net8-nethost.dll> -Data <matching-trusted-game-data>`
when the local game data is complete, the candidate is qualified for testing
and the shared build slot is available. Partial PB2 extraction is not an
installed fixture. The selector is
`slforge::tests::public_api::nvd_ads_fixture::csharp_nvd_ads_pilot_observes_committed_edges_and_retires`
(explicit ignored test). It starts only an embedded CoreCLR and an in-memory
Session/Mirror bus. The native fixture grants ordinary items locally and
drives the existing held-item input and subsequent gameplay ticks. The pilot
does not grant these items or write their state.

PASS is `SLFORGE_NVD_ADS_PILOT_VERIFIED=1`: native commit and C# agree on
rising/falling edges, no edge occurs for unenrolled items, queued input alone
or held input repeats, a holster/role change retires the binding, reload
starts clean even with the native ADS active, and unload leaves the native
item and ADS functioning. No server, client, socket or external package feed
is used. No new runtime behavior is implied until this gate runs.
