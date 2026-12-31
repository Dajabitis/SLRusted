# Named stock AudioLogPlaybackStarted witness (SDK 2, source-only)

Current 664 exact backend/case commands: [source-only acceptance](../../greenfield/SLFORGE-FACILITY-PROPS-664.md). The reference details below describe the Named arms.

No ABI, wire, producer or managed-host source changes. The witness uses only
`Events.AudioLogPlaybackStarted` typed subscriptions and manifest API version 2.
It reuses the existing Named optional export `HostAudioLogPlaybackStartedV1`,
`AudioLogPlaybackBridge` and native Rust `Session::interact_audio_log` dispatch.

## Build and run (only after a coordinated slot)

1. Build the exact `slrusted` bin libtest with `greenfield-game-interop` and the
   exact Named SDK2 / `SLForge.InProcess` closure. Build
   `AudioLogNamedWitness.csproj` with `/p:SLForgeSdkPath=<exact SDK DLL>`.
2. Use the updated PB1 fixture data whose AudioLog prefab has real
   `_clipSkipSeconds` and `_audioDuration` (`docs/archive/pb1/PB1-AUDIO-LOG.md`). Older
   identities without those fields fail the fixture's stock timing assertion.
3. For each case (`active`, `idle`, `off`), use a fresh isolated fixture root:
   `plugins/witness.local.audio-log-named/` contains only the witness DLL and
   the selected manifest renamed `plugin.json`
   (`plugin-active.json`, `plugin-idle.json`, `plugin-off.json`), plus fresh
   `configs`, `data` and `tmp`. Set:
   `SLRUSTED_TEST_DATA`, `SLRUSTED_STRICT_FIXTURES=1`,
   `SLFORGE_PUBLIC_API_FIXTURE`, `SLFORGE_GAMEPLAY_HOST`,
   `SLFORGE_NETHOST`, `SLFORGE_AUDIO_LOG_NAMED_CASE=<case>` and a fresh
   absolute `SLFORGE_AUDIO_LOG_NAMED_LOG`. Leave all `SLFORGE_PRIVATE_*` flags
   unset (Named reference has no per-route flag).
4. Run the exact ignored selector with `--exact --ignored --nocapture
   --test-threads=1`:

       slforge::tests::public_api::audio_log_named_fixture::installed_audio_log_playback_delivers_only_new_stock_playbacks

5. Save the process `stdout`, `stderr`, integer `exit`, witness log, resource
   guard receipt and input artifact SHA-256 pins. Write a launch manifest and
   invoke the strict scorer with the actual supplied paths:

       python -I score_installed.py \
         --stdout <actual stdout path> --stderr <actual stderr path> \
         --witness <actual witness log path> --exit <actual exit file path> \
         --manifest <launch-manifest.json> --case <case> --output <score.json>

   The manifest is strict version-1 JSON with exact keys
   `version/head/selector/case/process/guard/hashes/inputs`:
   - `head`: exact clean worktree commit (40 lowercase hex; scorer verifies
     `git rev-parse HEAD` and clean `git status --porcelain`);
   - `selector`/`case`: must equal the selector above and `--case`;
   - `process.argv`: exactly `[<absolute libtest binary>, <selector>, "--exact",
     "--ignored", "--nocapture", "--test-threads=1"]`, and `process.exit: 0`;
   - `guard`: `{ "ok": true, "c_free_gib": >=25, "d_free_gib": >=50,
     "ram_percent": 0..90 }`;
   - `hashes`: SHA-256 of the actual supplied `stdout`, `stderr`, `witness` and
     `exit` files (the scorer hashes and compares those supplied paths);
   - `inputs`: non-empty map of absolute pinned input artifact paths to SHA-256
     (libtest binary `argv[0]`, nethost, Named Host.Game/InProcess/SDK,
     witness DLL, PB1 data and manifests); every listed file is re-hashed.

   The scorer reads only the explicitly supplied `--stdout`, `--stderr`,
   `--witness` and `--exit` paths (never a derived `stdout.parent/witness.log`),
   fails on any missing log, hash/process/exit/guard/selector mismatch, dirty or
   mismatched checkout, fatal `stderr` marker (`panicked at`,
   `Unhandled exception`, `test result: FAILED`), wrong phase/id/managed trace
   or terminal marker. This is a secondary trace scorer, not proof of process
   launch, timeout, exact complete artifact roles, peer quiet or guard success.
   The guarded producer must attest them independently. The v1 input map only
   requires the executable, so its successful score alone does not establish
   that the SDK2 witness, runtime, manifests, host and PB1 leaves were pinned.
   It never launches a process.

## Actual stimulus and assertions

The fixture registers the real PB1 `Audio Log` prefab (asset `3172166739`,
timing/collider read from `world/identities.json`) through the ordinary
facility registration, joins ready hubs through the ordinary AddPlayer order,
assigns a living `CLASS_D` FPC and places it at the prefab collider's world
point. Every playback fact comes from `Session::interact_audio_log`; no
`AudioLogPlaybackStarted` value is constructed or dispatched by the test.
Native Rust subscription rows and the stock `RpcPlayLog` wire envelope
(`function_hash` for `System.Void MapGeneration.Spawnables.AudioLog::RpcPlayLog(System.Single)`,
component index, `RELIABLE`, f32 skip/elapsed payload) are checked per phase.

Expected plan counts:
- `active`: **4 native facts** (first playback, second playback, fresh-log
  playback after reload, native-only post-stop playback) and **3 typed
  deliveries** (first, second, fresh-log; post-stop has none), with 3
  `audio_log_playback_started` cost calls in total.
- `idle` and disposed `off`: **3 native facts** (first, second, native-only
  post-stop) and **0 typed deliveries / 0 route costs**.

Phases:
- Initial 3 s cooldown: interaction at 2.9 s is rejected (no RPC/event/cost).
- Leave cooldown open at 3.0 s for far-position and unknown-collider negatives, then return to the exact registered position and use the real collider at the very same time. Neither negative produces RPC, typed rows or costs. Initial and rebuilt World objects spawn with the same position/rotation used by facility registration.
- First new playback at 3.0 s: one RPC with the prefab skip to the ready
  observer, one native `AudioLogPlaybackStarted { audio_log_net_id }`, one
  typed managed row in `active`, one `audio_log_playback_started` cost call;
  synchronous inside the interaction call.
- Duplicate presses during the clip are rejected with no extra fact.
- Mid-clip real hub join sends only stock elapsed replay RPCs to old and new
  observers (`RELIABLE`, `RpcPlayLog(elapsed)`), with zero native, managed or
  cost rows.
- Join after the clip ended during the cooldown tail gets spawn only: no replay
  RPC, no history event, no managed row or cost.
- Cooldown tail press at `ends_at + 3.0 - 0.1` is rejected; exact
  `ends_at + 3.0` starts one new playback for all three observers with a single
  native/managed fact and a single cost call.
- An owner update tick does not duplicate any row or cost.
- `active` only:
  - `slforge reload` retires the old plugin generation (`disable`) and enables a
    fresh subscribed generation (`enable`) with no fact/cost during reload.
  - A **partial in-process World rebuild on the same `Session`** (`begin_scene_reload`/
    `clear_scene`, same facility registry retained; **not a server restart**)
    gives a fresh stock log a new monotonic net id. The drain observes **both**
    old and new ids together, so a replay/spawn on the stale old id cannot be
    filtered away.
  - The old World identity is absent while the old id remains in the retained
    Session registry. The stale press targets the **old id after its own
    reopened cooldown deadline** (`old_ends_at + 3.0`, not while cooling down),
    so only stale World removal can reject it. Observing both ids together
    asserts no old-id `RpcPlayLog`, no spawn/RPC on either id, no native fact,
    no typed row and no audio-log cost.
  - The fresh log then plays once through the fresh generation, again observing
    both ids together.
  - Generation evidence is the complete ordered managed witness log (`disable`
    old, `enable` fresh, then one fresh `typed` row) and the exact native fact
    order. `CostSnapshot` exposes only string `plugin_id`/operation/call
    counters and **no generation tag**; `plugin_id == witness.local.audio-log-named`
    attributes the witness plugin but is not a generation identifier.
- Post-stop: `shutdown_with_bus` logs `disable`; later stock playback at the
  next open cooldown emits the native fact and RPC but no managed row or cost
  (included in the 4-native/3-typed active and 3-native/0-typed idle/off counts).
- `idle`: enabled witness without any subscription; same native/RPC phases, no
  typed rows or cost. `off`: witness subscribes then immediately disposes before
  the stimulus, logs `enable`/`disposed`/`disable`; no typed rows or cost.

## Limits / not yet proved

Source-only: nothing here is compiled, installed or run yet. Named has no
Greenfield `SLFORGE_PRIVATE_*` flag, so `off` means no live managed
subscription (explicitly disposed), not a legacy host lacking the optional
`HostAudioLogPlaybackStartedV1` export; the absent-export path in
`crates/slforge-inprocess/src/production.rs` remains static-only. The partial
World rebuild retains the same `Session` facility registry and is not a server
restart; it does not prove fresh-Session/server-restart discard behavior (the
existing native offline `session/facility.rs` test separately rebuilds a fresh
Session and proves reset identity). The fixture does not prove original-client
audibility, other AudioLog prefab variants, special door/rail variants,
Greenfield delivery or performance. Only one fixed PB1 AudioLog prefab identity
is exercised; mapgen-placed HCZ variants remain for the future Greenfield
paired witness.
