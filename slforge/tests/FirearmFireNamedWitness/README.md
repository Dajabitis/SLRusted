# Private firearm fire observations (source only)

The all-or-none cold opt-in `SLFORGE_PRIVATE_FIREARM_FIRE_POST=1` offers #21
`ShotFired` at +528 and #71 `DryFired` at +536 together after the accepted
528-byte voice table (full profile 544). Both are post-only projections of the
existing native `sl_plugin_api::ShotFired` / `DryFired` facts emitted by
`Session::process_firearms`; no producer, SDK API, authority, veto, owner
command queue, ADS path, or public default change.

Compile the v2 witness against the exact current SDK image via
`/p:SLForgeSdkPath` from a private copy of the tiny project on D: with local
.NET 8, empty NuGet sources. Keep only the witness DLL and selected v2
manifest in the package; the Host owns the SDK. No pinned release changes.

## Pinned stock stimulus

Pin PB1 `world/items.json` SHA-256
`184C24D380ACA04ADEC15A1860C9DE0E9899BDF4D21F3963850E9D4A977F8218`.
The fixture uses the real stock item 40 `GunAK` obtained from the ordinary
Chaos Conscript (`role::CHAOS_CONSCRIPT`) loadout: one `GunAK` plus 150 rounds
of 7.62 (`item::AMMO_762 = 28`). The parsed template is asserted in the test:
slot 0 `AutomaticActionModule` (`BaseFireRate=8.5`, `ChamberSize=1`,
`OpenBolt=0`, `MagLocksBolt=0`), reloader slot 1, magazine slot 12 capacity 30,
ammo type 28, so after the last live round the AK stays cocked without a bolt
lock and the next empty trigger pull reaches the native `DryFired` branch
(`automatic.rs` `equip_update`: `self.chambered > 0` false, `open_bolt` false ->
dry branch; `self.cocked = false`, `Effect::DryFired`).

`GunFSP9` (item 23) is deliberately not used: on the same pinned JSON it has
`MagLocksBolt=1`, `OpenBolt=0`, `ChamberSize=1`; after its last round with the
magazine inserted the stock `cycle` locks the bolt (`automatic.rs:329-338`) and
the next pull is rejected at the `bolt_locked` check before the DryFired
producer (`:1058` vs `:1181`). Ordinary unload after depletion is also not
available (the reloader needs positive magazine ammo). No internal state is
forced and no event is injected.

## Fixture sequence (one installed Session, three stock actors)

Three eligible Ready actors are connected through the ordinary fixture Session
(no sockets):

- `PLAYER` (conn 1): Chaos Conscript, live shooter and typed witness actor.
- `SECOND` (conn 2): stock Scientist, live opposing-faction hit target for the
  first shot only. The fixture keeps friendly fire disabled.
- `THIRD` (conn 3): second Chaos Conscript, prepared and drawn while the host
  is live, then used for the native-only controls after host retirement.

Each Chaos actor selects its own stock AK through `Session::on_select_item`;
the test ticks 60 x 0.05 s for the authored `AkAnimator` `pickup` clip
(`ServerCycleAction` frame 49/60, `Equip` frame 86/60, length 1.6667 s) and
asserts the resulting held state `(chambered=1, magazine=29, cocked=true)`,
reserve 120, and selected `(serial, GunAk)`. The live shooter position is read from its real role state;
`SECOND` is placed 1.0 m ahead along +Z and 0.275 m above the shooter role
origin using ordinary teleport, to put the stock Scientist torso in the
standing camera plane. The stock role metadata is pinned by PB1
`world/roles.json` SHA-256
`B84EFF64EF8CB479C256ED6BF9A0CF16E24E720860108653585D9B783F82ADD2`.
`THIRD` starts 50 m along +X; the target is moved away after the first shot.
Trigger pulls are ordinary `AutosyncMessage` `AutomaticActionModule` shot
commands (header 0, predicted reserve 29, correction 0, waypoint-32 origin,
identity rotation, no target) through `Session::on_autosync` and
`Session::update`; pulls are spaced 0.2 s (stock AK rate 8.5/s).

Every phase asserts exact native rows (FIFO order), the typed C# log, and
per-route managed cost deltas. Native rows:

- `shot;conn;net;player;incarnation;serial;40;28;1` (serial u32; item 40;
  ammo 28; bullets 1)
- `dry;conn;net;player;incarnation;serial;40`
- `damage;victim;attacker;victim_role;victim_incarnation;attacker_incarnation`
  recorded from a native `BeforeDamage` subscriber (never a typed witness row;
  the witness subscribes only `ShotFired` and `DryFired`).

Live phases:

1. `draw-complete`: no native rows, no charges; both AKs drawn `(1,29,true)`,
   reserves 120.
2. `first-shot-before-damage-hook`: first live shot hits `SECOND`. Native rows
   are exactly `[shot(PLAYER...), damage(2;Some(1);6;inc2;inc1)]` in that order
   in one tick; `SECOND` stays alive as Scientist and its health drops below 100.
   `ShotFired` is dispatched in `Session::process_firearms` before `self.fire()`
   resolves hitscan and the hit's `BeforeDamage` hook. This proves ordering of
   #21 before hit/damage resolution's before-damage hook only, not post-damage
   parity. Active/green adds one `typed;shot;...` line and one `shot_fired`
   cost call; idle/green-idle/green-off stay silent.
3. `SECOND` is moved 100 m along +X.
4. `stale-timed-out-request`: a queued shot held 0.3 s exceeds the stock 0.22 s
   `SHOT_TIMEOUT`; zero rows/charges, state stays `(1,28,true)`.
5. `idle-ticks-after-shot`: 0.2 s + 0.5 s idle ticks; zero rows/charges.
6. `stale-foreign-serial`: a shot envelope for an unowned serial; zero
   rows/charges.
7. `committed-shot-2` .. `committed-shot-30` (derived from drawn
   `chambered + magazine = 30`): each live shot yields exactly one `shot` row
   (+ typed/cost in active/green). After the last round state is
   `(0,0,true)` (cocked, unlocked) and reserve stays 120.
8. `live-empty-dry-fired`: live empty trigger pull yields exactly one `dry`
   row (no `shot` row), state `(0,0,false)`, magazine/chamber zero and reserve
   still 120 (no ammunition change). Active/green adds one `typed;dry;...` line
   and one `dry_fired` cost call; idle/green-idle/green-off stay silent.
9. `uncocked-empty-trigger-rejected`: a second empty pull while uncocked is
   rejected by the stock `!cocked` path; zero native/typed/cost rows and state
   stays `(0,0,false)` (not a second DryFired).

Host retirement and separate native-only controls:

10. `Runtime::shutdown_with_bus` retires the provider; witness log gains
    `disable`; no native fact occurs during shutdown.
11. `THIRD` (untouched drawn AK) fires `retired-native-shot-1` ..
    `retired-native-shot-30` (`retired_rounds` derived from its drawn state;
    rows use conn 3/its serial), then `retired-native-dry` (`dry` row only,
    `(0,0,false)`, reserve 120), then `retired-uncocked-trigger-rejected` and
    `retired-idle-tick` (zero rows). No retired fact reaches C# or costs;
    pre/post counters prove typed and cost totals are unchanged.

Terminal counters are derived from observed phase counters (`Counters` in the
test), not hardcoded: the marker
`FIREARM_FIRE_PASS case=<case> live_actor=... live_serial=... live_shots=...
live_dry=... live_damage_hooks=... retired_actor=... retired_serial=...
retired_shots=... retired_dry=... typed=... costs=... phases=...` prints the
observed counts. Active/green expect 30 live typed shots + 1 live typed dry and
30/1 costs; idle/green-idle/green-off expect zero typed/cost rows with the same
real native positive triggers.

Idle asserts no typed call or charge, not zero Greenfield FFI crossings.
Shotgun per-dry-barrel / mixed-pull ordering and other firearm archetypes are
not exercised by this AK fixture; the native outbox FIFO keeps its existing
order and is documented as untested here.

## Cases and selectors

Run the exact local bin-libtest selector:

    slforge::tests::public_api::firearm_fire_named_fixture::installed_firearm_fire_delivers_committed_shots_and_dry_fires --exact --ignored --nocapture --test-threads=1

Use a fresh private work directory per case; pin the current managed Named and
Greenfield closures, SDK/nethost, native libtest built from this exact source
and PB1. Clear inherited `SLFORGE_` settings. Required
`SLRUSTED_STRICT_FIXTURES=1`, `SLRUSTED_TEST_DATA`, `SLFORGE_NETHOST`,
`SLFORGE_GAMEPLAY_HOST`, `SLFORGE_PUBLIC_API_FIXTURE` (fresh absolute root with
plugins/configs/data), `SLFORGE_FIREARM_FIRE_LOG` (fresh absolute nonexistent
file) and `SLFORGE_FIREARM_FIRE_CASE`. Choose:

| Case | Host | New flag | Manifest | Live typed | Retired typed |
| --- | --- | --- | --- | --- | --- |
| active | Named | off | plugin.json | 30 shot / 1 dry | none |
| idle | Named | off | plugin-idle.json | none | none |
| green | Greenfield | on | plugin.json | 30 shot / 1 dry | none |
| green-idle | Greenfield | on | plugin-idle.json | none | none |
| green-off | Greenfield | off | plugin.json | none | none |

Stage the chosen manifest as `plugin.json`. Require exit 0, one exact passed
libtest, the exact `FIREARM_FIRE_PASS` case marker, `live_shots=30 live_dry=1
live_damage_hooks=1`, `retired_shots=30 retired_dry=1`, and `typed=31 costs=31`
only in active/green (0/0 otherwise), plus full native/phase rows.

## Old-prefix proof (future physical admission)

See `OLD-PREFIX-PROOF.md` in this folder for the exact old d153 Host gates,
selectors, raw stdout markers, hashes and expected observations required before
merge: genuine old 528 offer, attributable unsupported-prefix diagnostic,
retirement ACK, old-off control, caller-owned buffer margin, and normalized
delegate-presence/header comparison against the actual old provider. Selectors:

    slforge::tests::public_api::firearm_fire_named_fixture::old_firearm_fire_post_offer_is_refused --exact --ignored --nocapture --test-threads=1
    slforge::tests::public_api::firearm_fire_named_fixture::old_host_off_control_without_firearm_flag_starts --exact --ignored --nocapture --test-threads=1

No build or runtime proof from this source document.
