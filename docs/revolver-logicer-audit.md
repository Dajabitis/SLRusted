# Revolver and Logicer parity audit (SCP:SL 14.2.9)

Deep audit of the `.44 Revolver` and `Logicer` lifecycles against the decompiled
`Assembly-CSharp` (game version 14.2.9), the extracted `data/world/items.json` prefab
data and the client-side RPC parsers. Priority 1 of the firearms/items parity pass.

## How the official server actually drives firearm animations

`CustomNetworkManager` starts the dedicated server with `StartHost()`: the server is a
Mirror **host** with a local client connection. Every `AutosyncRpc` the server sends is
looped back through the local client's `AutosyncMessage.ProcessRpc` — and because the
server's item instances are registered in `AutosyncItem.Instances`, their
`ClientProcessRpcInstance` runs **on the server** with `IsServer == true`. That is how
`AnimatorReloaderModuleBase.ClientProcessRpcInstance` → `StartReloading` reaches the
server: `FirearmUtils.AnimSetTrigger` sets the trigger on `Firearm.ServerSideAnimator`,
`EventManagerModule.LateUpdate` (server branch of `OnAdded`) fires the clip's
`[ExposedFirearmEvent]`s (`ServerWithholdAmmo`, `InsertAmmoFromClip`,
`ServerRemoveMagazine`, `ServerCycleAction`, `StopReloadingAndUnloading`), and
`AnimatorReloaderModuleBase.DetectEnd` ends the reload when the animator leaves the
`Reload`-tagged state.

The SLRusted `Job`/`Sequence` model (pre-parsed animation event timelines) reproduces
the observable outcome of that pipeline; this audit verified the event semantics,
gating and wire formats against it.

## Root causes found and fixed

### 1. Revolver cylinder resync corrupted the client chamber states (wire bug)

`CylinderAmmoModule.ClientProcessRpcTemplate` reads a `ushort` from the payload **only
when the AutosyncMessage envelope serial is zero** (the new-player batch, sent from the
serial-0 template). An instance resync (`ServerResync`, sent after every shot, rotation,
unload and insert) carries the real serial in the envelope and **only the packed
chambers** in the payload — unlike `MagazineModule`, whose payload always repeats the
serial.

SLRusted wrote `[sync id][serial][chambers]` in both cases, so the official client
parsed the two serial bytes as four bogus chamber states on every instance resync:
the cylinder display desynced after every shot and the client's predicted dry-fire
logic fired against garbage. Fixed: the instance payload is now `[sync id][chambers]`;
the new-player batch entry keeps `[sync id][serial][chambers]`.

### 2. The cocking animation was not a busy state

`DoubleActionModule.IsBusy` is `OnCooldown || IsCocking || TriggerPull.IsPulling`, and
the cocking/decocking animations set `_cockingBusy` server-side (via the host
loop-back of the server's own `StartCocking` RPC). SLRusted's `busy()` excluded `Cock`
jobs, so while the hammer animation ran:

- a second `StartCocking` was re-broadcast and restarted the job (the official server
  silently ignores it: `!AnyModuleBusy(this) && !Cocked && !_cockingBusy`), and
- reload/unload/roulette/inspect requests were accepted while the official server
  rejects them (`AnyModuleBusy()`).

Fixed: `busy()` now counts every action job, matching the command/inspection gating.

### 3. `StartCocking` was rejected during the post-shot cooldown

The cocking gate uses `AnyModuleBusy(this)` — which **excludes** the action module's
own cooldown. A lagging client whose shot raced the server cooldown had its cocking
silently dropped by SLRusted while the official server accepts it; the cocked state
then diverged and the next shot rotated the cylinder when it should not have (ammo
desync). Fixed: the gate is `job.is_none() && !cocked`, with no cooldown term.

### 4. ADS was blocked by the shot cooldown and cocking

`LinearAdsModule.AllowAds` only consults `IEquipperModule.IsEquipped` (the draw),
`IReloaderModule.IsReloadingOrUnloading` and `IAdsPreventerModule` (the roulette spin).
The shot cooldown and the cocking animation never block aiming. SLRusted fed
`!busy()` into the ADS target, so holding aim through a burst flipped the target on
every shot (visible stutter, wrong transition spread). Fixed: `ads_blocking()` for the
revolver is "a reload/unload/spin job is running"; the other archetypes keep their
current behaviour pending the same audit.

### 5. Missing quiet clips and a missing STOP on holster

`DoubleActionModule` broadcasts `AudioModule.PlayQuiet` clips server-side: the trigger
ratchet (`_doubleActionClip`) on `StartPulling`, the cocking click on
`TriggerCocking`, the decock click on `TriggerDecocking`. None were sent. Also,
`AnimatorReloaderModuleBase.OnHolstered` sends `Stop` whenever the reload was accepted
— including while the decock chain (reload accepted on a cocked hammer) is still
playing; SLRusted only sent it once the reload animation proper had started. Both
fixed.

## Logicer (and the automatics) — verified, no changes required

The full `AutomaticActionModule` server flow was diffed against the decompiled source:

- `CmdShoot` enqueues without validation; `UpdateServer` dequeues through
  `FullAutoShotsQueue` (age < 0.22 s, timed-out requests answer `RpcResponse` +
  rejection 1.0) and the `FullAutoRateLimiter` (`lastWasReady` accumulate semantics) —
  matches, including `SHOT_TIMEOUT` and the `cooldown += between` catch-up.
- Rejection reasons and order (3 `NotCocked`, 4 `BoltLocked`, 2 `ModuleBusy` with the
  busy module's sync id) and the owner-only `RpcResponse`
  (`correction version, cocked, predicted − actual` short) — matches.
- `ServerShoot` (chamber drain or open-bolt magazine draw, `RpcFire` to all but the
  owner with the fired count, `ServerCycleAction` chamber refill and bolt lock,
  dry-fire with `RpcPublicSync` + `RpcDryFire`) — matches.
- `MagazineModule` payloads (instance `[serial][ammo]`, new-player batch under a zero
  envelope), `OnAdded` per `ItemAddReason`, capacity change refund, map distribution —
  match. `AnimationTriggerReloaderModule` only sets the Reload/Unload animator
  trigger; SLRusted's parsed sequences carry the same events.
- The reload/unload command gating (`ValidateReload`/`ValidateUnload` + full
  `AnyModuleBusy`, rejection with `RequestRejected` and the follow-up `Stop`) —
  matches, including the action queue counting as busy.

## Round two: clip audio and the shotgun ADS gate

### 6. Animation-event audio was never broadcast

The official server's `EventManagerModule` fires the clips' `PlayQuiet`/`PlayNormal`
calls on the `ServerSideAnimator` and `AudioModule.ProcessEvent` broadcasts them
(`sync: true`, DefaultSfx, 5 m / 12 m, pitched by `EventInvocationDetails.ParamSpeed`
— the state's speed multiplier). SLRusted dropped those calls, so other players never
heard the reload ratchets, the Logicer's lid and box sounds or the shotgun's pump.
The `Op::Audio` variant now carries the clip's asset path id through the parsed
sequences, and the revolver, automatic (SCP-127 included) and shotgun runners emit
`Effect::Audio` when the event fires. `PlayClientside` stays local by design and is
skipped. The prefab audio registries already contained every event clip.

### 7. The shotgun blocked ADS while pumping

`LinearAdsModule.AllowAds` only consults `IEquipperModule.IsEquipped`,
`IReloaderModule.IsReloadingOrUnloading` and `IAdsPreventerModule`. The shotgun's
`PumpActionModule` is neither an ads preventer nor a reloader, so the pump cycle and
the shot cooldown never block aiming; only the toggleable reloader's reload/unload
does. `shotgun::State::ads_blocking` now reports exactly that.

### Findings that need no code change

- The disruptor's `SetAdsLock`/`ReleaseAdsLock` clip events target methods that do
  not exist in Assembly-CSharp 14.2.9 — `FirearmEvent.InvokeSafe` swallows them, so
  they are dead prefab data. `ForceExitAds` (break clips only) sets
  `DisruptorAdsModule._preventAds`, which the decompile never resets; the Rust
  disruptor's coarser "no ADS while firing or reload-required" matches the practical
  outcome. Flag for oracle verification.
- `Scp127AdsModule` does not override `AllowAds`; the embedded automatic's
  reloader-busy gating matches.
- The SCP-127 `Play` clip calls target `Scp127AnimEventVoiceTrigger` (voice lines) —
  a voice system that is not ported yet.
- The draw/pickup clip sounds of weapons whose draw is modelled by `DrawPlayback`
  (no event replay, e.g. the revolver's `rev_draw`) are still silent; the draw model
  would need event support.

## Remaining gaps (follow-ups, not regressions)

- Animation-event audio: clips call `PlayQuiet`/`PlayNormal` through animation events
  (reload ratchets, spin clicks) on the server animator; SLRusted does not emit them,
  so other players miss those nearby sounds. `AudioTemplate.by_path` already resolves
  the clip indices; the animator `Op` set needs an audio variant.
- Shotgun ADS: `PumpActionModule` is busy through the pump cycle, but
  `LinearAdsModule.AllowAds` does not consult `AnyModuleBusy` — SLRusted still blocks
  ADS while pumping (same family as fixed cause 4, left for the shotgun pass).
- The `RpcFire`-before-`ServerCycleAction` ordering on the wire (cosmetic; the client
  applies both in the same frame).

## Tests

`crates/sl-game/tests/revolver_shotgun.rs`:

- `revolver_chamber_sync_payload_matches_the_client_parser` — the instance resync
  payload has no embedded serial and decodes as the post-shot chamber states; the
  new-player entry carries it (would fail before cause 1).
- `revolver_cocking_blocks_other_actions_but_not_the_cooldown` — a second cocking is
  ignored and a reload rejected while cocking, a reload is accepted once idle, and a
  cocking that races the shot cooldown goes through (would fail before causes 2–3).
- `revolver_aim_survives_the_shot_cooldown` — holding aim through the post-shot
  cooldown emits no ADS flip RPC (would fail before cause 4).
- `revolver_double_action_and_cocking_play_quiet_clips` — the ratchet and cocking
  clicks are broadcast at the 5 m quiet range (would fail before cause 5).
- `revolver_holster_during_the_reload_decock_sends_stop` — the decock click plays and
  holstering during the decock chain sends `Stop` (would fail before cause 5).
- `revolver_reload_plays_the_clip_event_sounds` — the reload clip's `PlayNormal`
  ratchets broadcast while a plain (uncocked) reload runs.
- `shotgun_clip_audio_follows_the_animation_events` — the pickup clip's pump sounds
  broadcast at the normal range.
- `shotgun_aim_survives_the_pump_and_cooldown` — aiming held through two shots and
  the scheduled pump emits no ads flip-off RPC (would fail before cause 7).

`crates/sl-game/tests/firearms.rs`:

- `logicer_reload_plays_the_clip_event_sounds` — the unload and load clips' lid and
  box sounds broadcast at the normal range (would fail before cause 6).

Baseline before the change: the whole workspace passes except
`scp079::microhid_wind_down_pays_079_once_with_an_scp_nearby` (a pre-existing
MicroHID/079 EXP failure, unrelated to firearms; reproduced before any edit).
