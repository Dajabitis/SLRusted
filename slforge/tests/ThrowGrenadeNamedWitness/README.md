# Installed #49 ThrowableThrown and #65 GrenadeExploded witness

Source-only until the coordinated build/runtime slot. No producer, SDK, ABI,
Generator, wire or Host changes are part of this donor. Named remains default.
Rebased donor base: `d1538b7c0259348f0317cde529fe89bacbbf98e7` (Voice 528 full).

One small SDK2 witness assembly (`ThrowGrenadeNamedWitness.dll`) with two entry
types in one manifest id:

- `plugin.json` -> `ThrowGrenadeNamedWitness`: typed `Events.ThrowableThrown` and
  `Events.GrenadeExploded` subscriptions, `enable`/`disable` lifecycle rows.
- `plugin-idle.json` -> `ThrowGrenadeIdleWitness`: same lifecycle rows, no
  event subscriptions (no managed interest bits, no callbacks, no cost).

Build the witness against the same exact SDK2 assembly for both hosts with
`-p:ThrowGrenadeNamedSdkAssembly=<path to SLForge.SDK.dll>`. Stage only the
fixture DLL and exactly one manifest (renamed `plugin.json`) in a direct child
of the isolated Harness plugins root, e.g. `plugins/witness.local.throw-grenade-named`.
Bind `SLRUSTED_STRICT_FIXTURES=1`, `SLRUSTED_TEST_DATA`, `SLFORGE_PUBLIC_API_FIXTURE`,
`SLFORGE_GAMEPLAY_HOST`, `SLFORGE_NETHOST`, `SLFORGE_THROW_GRENADE_CASE`
and a fresh absolute `SLFORGE_THROW_GRENADE_NAMED_LOG`.
Use the exact ignored selector:

    slforge::tests::public_api::throw_grenade_named_fixture::installed_throw_and_grenade_deliver_stock_facts --exact --ignored --nocapture --test-threads=1

| Case | Backend | `SLFORGE_PRIVATE_THROWN_GRENADE_POST` | Package |
|---|---|---|---|
| `active` | Named | unset | active |
| `idle` | Named | unset | idle |
| `off` | Named | unset | active, then unload via Named before stimulus |
| `green` | Greenfield | `1` | active |
| `green-idle` | Greenfield | `1` | idle |
| `green-off` | Greenfield | unset | active, stays loaded until stop |

Greenfield rows are admission tests for the future transport, not evidence that
the transport exists yet. The gate spelling follows the proposed contract; no
wire slots are allocated by this fixture. All six cases need separate guarded
processes. Test output uses `THROW_GRENADE_PHASE`, `THROW_GRENADE_NATIVE`, and
one exact `THROW_GRENADE_PASS` terminal with the real cost totals.

The fixture test is `crates/slrusted/src/slforge/tests/public_api/throw_grenade_named_fixture.rs`.
It drives genuine stock PB1 Session paths (no event injection): inventory
`give`/`select`, real `on_throwable` Begin/Full/Weak/Cancel requests, real
`on_drop` of a primed grenade, and real fuse expiry through `Session::update`.
Pinned stock items required: `GrenadeHe` (25), `Snowball` (56) and `Medkit`
control item (native-only fixture).

## Strict PB1 pin

`SLRUSTED_STRICT_FIXTURES=1` and an absolute `SLRUSTED_TEST_DATA` are required
by the Named fixture; it asserts all five required files exist as non-empty
files and never treats missing data as a pass. Before any arm/run, verify the
five files against the exact PB1 SHA-256 pins in `PB1-PINS.json`:

| Data path | SHA-256 |
|---|---|
| `schema/schema.json` | `07f8d82b084e9a84fae4d08c60473715ff00b0fb885cefa1880ba0b0bff92eff` |
| `world/identities.json` | `2ce6546ace20bca2e183f24ecd4fae0130ae9563d050dcd136e99bfd672db9c5` |
| `world/mapgen.json` | `0e71cb2351fca1732bc044b50f1699fec59e8452468b519f7e6c2589b7a43cc7` |
| `world/roles.json` | `b84eff64ef8cb479c256ed6bf9a0cf16e24e720860108653585d9b783f82add2` |
| `world/items.json` | `184c24d380aca04adec15a1860c9de0e9899bdf4d21f3963850e9d4a977f8218` |

The native integration fixture (`crates/sl-game/tests/throw_grenade_events.rs`)
embeds these same five SHA-256 constants and verifies them in-process. Its
eight cases are ignored in the ordinary data-free workspace suite. Explicitly
request them with `cargo test -p sl-game --test throw_grenade_events -- --ignored`
and the strict environment above; missing or mismatched PB1 is a hard failure.
The installed witness checks the raw absent-attacker tuple before normalizing
it to the public nullable SDK result.

## Expected trace

Native Rust test subscribers on the same `EventBus` format raw rows; the C#
witness emits the same rows prefixed with `typed;`:

- `49;conn;net;player;incarnation;serial;item_type;projectile_net_id;full;cooked`
- `65;connection;attacker;Xbits;Ybits;Zbits` where `attacker` is
  `connection;net;player;incarnation` for a live attacker, or `-` when
  `AttackerIdentity` is null (`connection` is `-1`). Position is exact IEEE-754
  hex of `SingleToInt32Bits` / `f32::to_bits()`.

Active cases (`active` and `green`, the only cases with typed and cost rows):

1. Full HE throw: one #49 `full=1 cooked=0`, projectile net id > 0; then one
   #65 with the same live actor identity and finite position; projectile is gone;
   extra owner ticks emit nothing. Costs: 1 `throwable_thrown`, 1 `grenade_exploded`.
2. Weak HE throw: one #49 `full=0 cooked=0`; one #65 with live actor. Costs 1/1.
3. Primed snowball (>4 s) full throw: one #49 `item_type=56 full=1 cooked=1`;
   8 s of owner ticks observe no #65 in the window and cost 1/0. This is an
   observed-quiet window only; it does not independently prove snowball
   completion/despawn (flyby has no #65 producer in source).
4. Primed HE drop (`on_drop` while priming): one #49 `full=0 cooked=0`; item is
   consumed; one #65 with live actor. Cost 1/1.
5. Throw queued and then disconnected before owner drain: no #49 native or
   managed row; the in-flight projectile later detonates once with exact absent
   sentinel `65;-1;-;...` (managed `AttackerConnectionId == null`,
   `AttackerIdentity == null`). Cost 0/1. The connection is still absent at
   the first drain in this control.
6. Repeat a real throw and connect a replacement before the first drain.
   Require the same connection with distinct current net id and incarnation,
   zero #49 from the pending old throw, and one later #65 absent-sentinel
   detonation from that old projectile. Then perform a fresh actual throw
   with the replacement, proving the new #49 actor and serial. Disconnect
   that generation only after its #49 drained but before the fuse: the old
   projectile again gives one absent-sentinel #65. A fresh throw and explosion
   by the latest player carry the latest identity. Costs 0/1 + 1/1 + 1/1.
7. Host shutdown emits `disable`; a further real HE throw and explosion are
   still observed on the native bus as #49 and #65 raw rows, the witness log is
   unchanged and no cost rows are recorded.

Idle case (`plugin-idle.json`): every phase produces the same native rows, zero
typed rows and zero costs; only `enable`/`disable` lifecycle rows exist.

Named `off` loads the active entry and disables it before any stimulus.
Greenfield `green-off` instead keeps the active generation loaded but does not
request the event transport. It must remain silent while native facts continue
and produce `disable` only when the host stops. This is separate from
`green-idle` (transport on, no listeners) and from the native-only post-stop
activity, which is checked in all arms. Idle proves no typed delivery or
managed charge; it does not prove zero Rust-to-CLR crossings.

## Scope limits / native-only controls

- Position bits compare the managed event with the same native event's bits
  only (`f32` finite + exact hex round-trip). They are **not** independently
  compared against projectile world state.
- Flashbang detonation, invalid/unknown/non-human/early/cancel controls,
  queued-disconnect and both-actor/FIFO ordering are verified in the native
  integration fixture only; they are **not** installed Named witness claims.
- Snowball quiet is observed-tick quiet only; completion/flight end is not
  independently proven.
- The installed queued-#49 first-drain reuse check is distinct from the #65
  replacement-before-fuse check after an old #49 already drained.
- Native producer expectations, order/independence and no-duplicate observations
  are also encoded in the strict-pinned source-only integration test
  `crates/sl-game/tests/throw_grenade_events.rs`.

## Installed old-provider control

Run the exact older 544 Host and its pinned managed closure in two fresh
processes, with round, voice and firearm gates on in both:

    slforge::tests::public_api::throw_grenade_named_fixture::installed_previous_544_thrown_grenade_request_is_attributable --exact --ignored --nocapture --test-threads=1

Use the active manifest. Set the case to old-on plus the new gate to 1, or
old-off with that gate absent. Both must produce exactly enable/disable and
exit zero. For old-on, require the exact runtime diagnostic
"SLForge disabled: private Greenfield thrown/grenade post requested but its full event prefix is unsupported",
real "SLForge: greenfield shutdown acknowledged", no startup-complete line,
and exact THROW_GRENADE_OLD_PASS for old-on. For old-off, require the same
earlier closure to reach startup-complete and acknowledge shutdown. A generic
Rust startup refusal is not an admission result. Host.GameContracts covers
new-provider short capacities, canaries and direct callbacks separately.
Pin old/new providers, SDK, witness, selector, process outcome and the raw logs.
The two earlier closures and this new runtime remain distinct proof subjects.

## Remaining gaps

- Not compiled or executed in this source-only pass. No socket, Central,
  original client, Greenfield parity, throughput or default-switch claim.
- The witness copies SDK2 typed fields only. It deliberately does not call
  `TryGetAttacker`/`TryGetPlayer` inside an event callback: Named event dispatch
  during `Session::update` is outside owner-command publication, and Greenfield
  has no live resolver. Identity fields are asserted directly.
- #49 producers covered: full, weak, cooked snowball, primed drop (Named);
  cancel, early/unknown/non-human/wrong-serial/non-throwable/disconnect controls
  (native only).
- #65 producers covered: HE fuse, flashbang fuse (native only), absent/replaced
  actor sentinel. SCP-018 and SCP-2176 #65 push sites are inspected in source;
  chain reactions and SCP paths are not driven by these fixtures.
