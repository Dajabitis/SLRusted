# Private firearm fire observations (source only)

The all-or-none cold opt-in `SLFORGE_PRIVATE_FIREARM_FIRE_POST=1` offers #21
`ShotFired` at +528 and #71 `DryFired` at +536 together after the accepted
528-byte voice table (full profile 544). Both are post-only projections of the
existing native `sl_plugin_api::ShotFired` / `DryFired` facts emitted by
`Session::process_firearms`; no producer, SDK API, authority, veto, owner
command queue, ADS path or public default changes.

Compile the v2 witness against the exact current SDK image via
/p:SLForgeSdkPath from a private copy of the tiny project on D: with local
.NET 8, empty NuGet sources. Keep only the witness DLL and selected v2
manifest in the package; the Host owns the SDK. No pinned release changes.

Run the exact local bin-libtest selector:

    slforge::tests::public_api::firearm_fire_named_fixture::installed_firearm_fire_delivers_committed_shots_and_dry_fires --exact --ignored --nocapture --test-threads=1

Use a fresh private work directory per case; pin the current managed Named and
Greenfield closures, SDK/nethost, native libtest built from this exact source
and PB1. Clear inherited `SLFORGE_` settings. Required
`SLRUSTED_STRICT_FIXTURES=1`, `SLRUSTED_TEST_DATA`, `SLFORGE_NETHOST`,
`SLFORGE_GAMEPLAY_HOST`, `SLFORGE_PUBLIC_API_FIXTURE` (fresh absolute root with
plugins/configs/data), `SLFORGE_FIREARM_FIRE_LOG` (fresh absolute nonexistent
file) and `SLFORGE_FIREARM_FIRE_CASE`. Choose:

| Case | Host | New flag | Manifest | Typed deliveries |
| --- | --- | --- | --- | --- |
| active | Named | off | plugin.json | 30 shot / 2 dry |
| idle | Named | off | plugin-idle.json | none |
| green | Greenfield | on | plugin.json | 30 shot / 2 dry |
| green-idle | Greenfield | on | plugin-idle.json | none |
| green-off | Greenfield | off | plugin.json | none |

Stage the chosen manifest as plugin.json. Require exit 0, one exact passed
libtest, the exact `FIREARM_FIRE_PASS` case marker and the full native/managed
phase evidence.

## Stock stimulus and exact facts

A real Facility Guard loadout supplies one stock FSP-9 and 60 rounds of 9 mm
reserve; the player selects it through the ordinary `Session::on_select_item`
path and ticks the stock draw (one chambered round, 29 in the magazine, 30 in
reserve). Every trigger pull is an ordinary `AutosyncMessage` shot command
(`AutomaticActionModule` header `CmdShoot`, waypoint 32 at the origin, identity
rotation, no target, zero correction) delivered through `Session::on_autosync`
and committed by `Session::update`:

- Shots 1..29 commit one after another at the real 0.2 s cadence. Each one
  yields exactly one native `ShotFired` row `shot;conn;net;player;incarnation;
  serial;item_type;ammo_type;bullets` with connection 1, the live Facility
  Guard net/player/incarnation, the actual FSP-9 serial, item type 23
  (`GunFsp9`), ammo type 29 (`Ammo9`) and `bullets=1`. In active/green each row is delivered once through the typed
  SDK2 `Events.ShotFired` subscription and charged one `shot_fired` call; in
  idle/green-idle/green-off the native row still occurs but C# and costs stay
  silent.
- Duplicate/no-op controls: after shot 1, a queued shot request held 0.3 s
  exceeds `AutomaticActionModule`'s 0.22 s timeout and is rejected without a
  `ShotFired` row, typed call or charge; later idle ticks produce nothing; a
  shot envelope for a foreign serial produces nothing. The stock chamber and
  magazine counts stay unchanged.
- After shot 29 the FSP-9 holds one chambered round with an empty magazine.
  `Runtime::shutdown_with_bus` retires the host (witness writes `disable`);
  the genuine 30th shot then emits a native-only `ShotFired` row, and the next
  empty trigger pull emits a native-only `DryFired` row
  `dry;conn;net;player;incarnation;serial;item_type` (no shot committed,
  hammer falls). Neither retired fact reaches C#, and no cost is charged. An
  additional retired idle tick stays silent.

Idle asserts no typed call or charge, not zero Greenfield FFI crossings.
`DryFired` is a separate native event and typed channel: live pulls never emit
it, and empty pulls never emit `ShotFired`. The shotgun per-dry-barrel and
mixed-pull ordering (aggregated `ShotFired` then each `DryFired` from the same
outbox) is preserved by the native FIFO and is not exercised by this FSP-9
fixture.

For old capability refusal run the distinct selector:

    slforge::tests::public_api::firearm_fire_named_fixture::old_firearm_fire_post_offer_is_refused --exact --ignored --nocapture --test-threads=1

Use a previously verified full-528 Greenfield closure with matching SDK 2, the
active current v2 witness, fresh log, and only `SLFORGE_PRIVATE_FIREARM_FIRE_POST=1`.
Require the exact unsupported full-prefix diagnostic, Greenfield shutdown ACK,
`enable`/`disable` only, and `FIREARM_FIRE_OLD_REFUSED_AND_RETIRED`; a generic
failure is not proof.

Direct `Host.GameContracts --empty-roster` checks the managed pointer profile:
capacities 528/536/543 never expose a partial tail (with the voice offer off the
profile stays 56 bytes; with voice+round on the 528 profile is unchanged and
both new slots stay null), 544 with voice off keeps +504/+512/+520 null, 544
with all three on exposes every slot, gate-off at capacity 528 and 544 returns
byte-identical 528 profiles, and malformed/null/dirty-padding/range/retired
payloads are refused while Named-permitted raw values are accepted. No build
or runtime proof from this source document.
