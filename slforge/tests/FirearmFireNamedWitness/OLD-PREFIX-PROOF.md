# Old-prefix proof recipe for #21/#71 544 admission (test-only, not yet run)

This is the admission recipe required by Pixel Inbox `1448Z-pixel-deepseek2-544-prefix-proof-supplement.md`.
It encodes what a future physical run must demonstrate against the **genuine
old d153 Host**; it does not rewrite old releases, add ABI, or claim any runtime
result. No build, launch, or WSL/game run has been performed by this source-only
daughter.

## Pinned anchors

- Common parent: `d1538b7c0259348f0317cde529fe89bacbbf98e7`, tree
  `d4ddcb8983c3d6b185dba610308de0a883a47610`. The old Host.Game must be built
  from this exact source/tree (or its non-doc-equivalent accepted build) and
  its `SLForge.Host.Game.dll` SHA-256 plus full closure recorded in the raw
  evidence. Do not substitute the new 544 Host.Game for the old-provider proof.
- Old source hashes (SHA-256 of exact `d1538b7c:<path>` bytes):
  - `experiments/greenfield-wire/wire.json` =
    `33A15063AE4E094533BA71F001040A59BEBC8181AD0B47E084A1911D507AEF2D`
  - `crates/slrusted/src/slforge/greenfield/wire.rs` =
    `4DF799CED91705C00A3E3C99A7812E9F0C353ADD02F25BF27FFF2775185E17E9`
    (`size_of::<Events>() == 528`, no `shot_fired`/`dry_fired` slots)
  - `slforge/greenfield/SLForge.Host.Game/Interop/EventProvider.g.cs` =
    `035572D4FBF523ECF593BDD9B13B2DDBE1EE9ED8C174C70B5058E1736D242585`
  - `slforge/greenfield/SLForge.Host.Game/Interop/Wire.g.cs` =
    `D0EBBE0DBE471DE5A6F289ED3D7566F31639C47789C6FD9770EBF198024C938E`
  - `slforge/greenfield/SLForge.Host.Game/GetGameEvents.cs` =
    `1DA8F9F0246ADE2CD85E10F9A035827F79DF17B20CEDB1795D8A9D3A52D6C569`
  - `slforge/greenfield/SLForge.Host.Game/GameHost.cs` =
    `8267B8C667F0572DDA666DEEC2A068586B1EB09F15E645C25CFB05DDED2ACBE3`
  - `crates/slrusted/src/slforge/greenfield/startup.rs` =
    `71EAA4741A3AE4B5B6F09166BB2AD34A5AC4C1C98F96FA9E23650C6A62556DEB`
- PB1 `world/items.json` SHA-256 =
  `184C24D380ACA04ADEC15A1860C9DE0E9899BDF4D21F3963850E9D4A977F8218`.
- New side under test: the daughter commit of `da7b8c9a` on this branch
  (`slrusted` bin libtest with `--features greenfield-game-interop`, v2 witness
  `FirearmFireNamedWitness` built via `/p:SLForgeSdkPath`).
- Clear all inherited `SLFORGE_*` variables before each case; stage only the
  witness DLL and active `plugin.json` (id `witness.local.firearm-fire-named`,
  entry `FirearmFireNamedWitness`) in a fresh fixture root with
  `plugins/configs/data`.

## 1. Genuine old Host offering full 528 with old option gates

The old d153 Host's `GetGameEvents` bound is the max of enabled offers; with
only the new flag set on old code the old Host would offer only the default 56
bytes and a refusal would not be attributable to the 544 prefix. The old-on
run therefore enables the old gates that make the old provider advertise its
full 528-byte profile:

- `SLFORGE_PRIVATE_ROUND_OBSERVATIONS=1` (round slots +480/+488/+496, bound 504)
- `SLFORGE_PRIVATE_VOICE_OBSERVATIONS=1` (voice slots +504/+512/+520, bound 528)
- `SLFORGE_PRIVATE_FIREARM_FIRE_POST=1` (new request, unsupported by old Host)
- all other `SLFORGE_PRIVATE_*` unset

`old_firearm_fire_post_offer_is_refused` asserts those three values, so a run
with missing old gates fails before `Runtime::start`.

### Raw old-provider table capture (required admission observation)

Before the refusal run (or in the same custody session), capture the actual old
d153 Host provider table into a caller-owned canary buffer at capacities 528,
543 and 544. Record the raw capture output and the old Host DLL SHA-256. The
capture must report (semantic presence only; never compare addresses across
binaries/processes):

- header `bytes == 528`, `major == 1` for capacities 528, 543 and 544 (old
  provider never writes a partial tail and never reports 544);
- normalized delegate presence at old offsets: the set of present slot
  names/offsets equals the old d153 `EventProvider.Create()` plus its old
  `Offer*` gate results (with round+voice gates on: `WaveSpawned@480`,
  `RoundRestartRequested@488`, `WaitingForPlayersEntered@496`,
  `VoiceChannelChanged@504`, `MuteFlagsChanged@512`,
  `VoiceStartedTransmitting@520` present; default/required slot presence
  unchanged); `ShotFired@528` and `DryFired@536` are **absent** (out of range
  of the 528-byte old table; no delegate at those offsets);
- caller-owned buffer margin untouched: buffer filled with a fixed canary
  (e.g. `0xA5`) over at least 600 bytes; after calling `GetGameEvents` with
  capacity 528 the bytes from offset 528 onward remain canary; with capacity
  544 the bytes from offset 528 onward also remain canary (returned header
  bytes stays 528 for both);
- comparison is normalized delegate presence/header, not pointer equality
  between old and new binaries or processes.

Expected raw capture observations (schema to preserve verbatim in the raw log):

    OLD_PROVIDER old_host_sha256=<sha256>
    OLD_PROVIDER capacity=528 status=0 header_bytes=528 major=1 canary_tail_intact=true present=... absent=ShotFired@528,DryFired@536
    OLD_PROVIDER capacity=543 status=0 header_bytes=528 major=1 canary_tail_intact=true present=... absent=ShotFired@528,DryFired@536
    OLD_PROVIDER capacity=544 status=0 header_bytes=528 major=1 canary_tail_intact=true present=... absent=ShotFired@528,DryFired@536

## 2. Old-on refusal: attributable diagnostic and retirement ACK

Command (exact selector, `--nocapture` required so `crate::log` raw stdout and
markers are captured):

    <NEW_SLRUSTED_BIN_LIBTEST> --exact --ignored --nocapture --test-threads=1 \
      slforge::tests::public_api::firearm_fire_named_fixture::old_firearm_fire_post_offer_is_refused

Environment: `SLRUSTED_STRICT_FIXTURES=1`, `SLRUSTED_TEST_DATA=<PB1 data>`,
`SLFORGE_NETHOST=<pinned nethost>`,
`SLFORGE_GAMEPLAY_HOST=<old d153 SLForge.Host.Game.dll>`,
`SLFORGE_PUBLIC_API_FIXTURE=<fresh absolute fixture root>`,
`SLFORGE_FIREARM_FIRE_LOG=<fresh absolute nonexistent log>`,
`SLFORGE_PRIVATE_ROUND_OBSERVATIONS=1`,
`SLFORGE_PRIVATE_VOICE_OBSERVATIONS=1`,
`SLFORGE_PRIVATE_FIREARM_FIRE_POST=1`.

Expected observations (all required):

- raw stdout contains the exact attributable diagnostic line:
  `SLForge disabled: private Greenfield firearm fire post requested but its full event prefix is unsupported`
- raw stdout contains the real managed retirement acknowledgement:
  `SLForge: greenfield shutdown acknowledged`
- raw stdout does **not** contain `SLForge: greenfield startup complete`
  (startup was refused after managed start/offer inspection);
- test stdout markers in order:
  `FIREARM_FIRE_OLD_ON_ATTEMPT old_gates=round,voice new_flag=1`
  then `FIREARM_FIRE_OLD_REFUSED_AND_RETIRED`;
- witness log exactly `enable\ndisable\n` (no typed delivery);
- libtest terminal `test result: ok. 1 passed` and exit 0;
- keep raw stdout/stderr, witness log, old Host DLL closure hashes, witness
  DLL hash, manifests, PB1 items.json hash and process exit.

## 3. Old-off control (same old Host and old gates, new flag absent)

Command:

    <NEW_SLRUSTED_BIN_LIBTEST> --exact --ignored --nocapture --test-threads=1 \
      slforge::tests::public_api::firearm_fire_named_fixture::old_host_off_control_without_firearm_flag_starts

Environment: identical to the old-on run except
`SLFORGE_PRIVATE_FIREARM_FIRE_POST` is unset (the selector asserts it is not
`1`).

Expected observations:

- raw stdout contains `SLForge: greenfield startup complete; managed routes:`
  and `SLForge: greenfield shutdown acknowledged`, and does **not** contain
  `SLForge disabled: private Greenfield firearm fire post requested but its full event prefix is unsupported`;
- test marker `FIREARM_FIRE_OLD_OFF_CONTROL_PASS`;
- witness log exactly `enable\ndisable\n`;
- libtest `test result: ok. 1 passed`, exit 0.

This pairs with the old-on refusal to show the failure is attributable to the
new 544 offer request and not to the old d153 Host with its old gates.

## 4. Additional independent admission gates (not replaced by this recipe)

- New-provider pointer-profile checks in `Host.GameContracts`
  (`FirearmFireContracts.cs`) cover capacities 528/536/543/544, voice-off tail
  +504/+512/+520 null, gate-off byte-identical 528 profile and malformed /
  retired callbacks.
- Live paired fixture on Windows and Linux (`installed_firearm_fire_delivers_committed_shots_and_dry_fires`,
  cases active/idle/green/green-idle/green-off) must produce the derived
  `FIREARM_FIRE_PASS` counters and exact phase rows described in `README.md`.
- No build/runtime claim from this document; all raw outputs remain to be
  produced under a separately granted physical claim.
