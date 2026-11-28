# Status effects: network parity (14.2.9)

This document describes how status effects reach the game client and what the Rust server
actually sends. All indices were read from the locally generated `data/world/identities.json`
and `data/schema/schema.json`; game-derived files are not committed.

## Transport surface

| Path | Wire shape | Source |
|---|---|---|
| Intensity | `PlayerEffectsController._syncEffectsIntensity`, a `SyncList<byte>` on the player prefab | `PlayerEffectsController.Awake`, prefab field order |
| Pulse | `TargetRpcReceivePulse(Mirror.NetworkConnection, byte)`, payload = effect index | `PlayerEffectsController.ServerSendPulse<T>()` |
| Spawn/late join | `SyncList.serialize_all`: count, one byte per effect, count of pending changes | `mirror-proto/src/component.rs` |
| Delta | dirty bit on the effects component, then `ListChange::Set(index, [intensity])` entries | `mirror-proto/src/component.rs`, `sl-net/src/world.rs` |

`crates/sl-game/src/player.rs` builds the effect list once from the active behaviours of the
`PlayerEffectsController` prefab, filtered by `IHolidayEffect.IsAvailable` for the configured
holiday. `PlayerFactory::effect_index(script)` is the only source of those indices, so SyncList
writes and pulse payloads use identical indices. The former `Effect::id(active_holiday)` helper
was removed: it could disagree with the factory for effects whose script name differs from the
prefab GameObject name.

`PlayerFactory::set_effect` writes only when the byte actually changes:
`ListChange::Set(index, vec![intensity])` is applied to the object's SyncList, which sets the
component dirty bit. Entity-state deltas are emitted once per send tick and clear the dirty bits
after serialization. The initial spawn state is all zeros (`instantiate` calls
`lists[0].reset(vec![vec![0]; effect_count])`), and a late joiner receives the full current list
from the server's spawn snapshot rather than replaying old deltas.

## Availability and indices

Stock 14.2.9 is compiled with `HolidayType.None`. The prefab order (IDs) and availability come
from `identities.json`; effects behind an inactive holiday are absent from `AllEffects` and no
server path can enable them. A full per-effect ID table for all four holidays is in
`docs/effects-full-parity-matrix.md` (`ID (N/C/H/A)`).

| Holiday | Config value | Available effects | Special IDs |
|---|---|---:|---|
| None (stock) | `0` | 56 | `Scp1853` = 0, `AnomalousTarget` = 55 |
| Christmas | `1` | 62 | `Scp559Effect` = 49, `Scp956Target` = 50, `Snowed` = 51 |
| Halloween | `2` | 69 | Halloween candy effects occupy 52..63, `Scp1509Resurrected` = 64 |
| April Fools | `3` | 60 | `Scp559Effect` = 48, `Snowed` = 50, `AnomalousTarget` = 59 |

The active holiday comes from `config.gameplay.active_holiday` and is passed into
`PlayerFactory` from `crates/slrusted/src/main.rs`. Changing it requires a restart/round rebuild:
the effect list, the SyncList length and all indices are fixed when the factory is created.

## Lifecycle invariants visible on the wire

- Raising intensity is gated by `StatusEffectBase.AllowEnabling` (negative effects are blocked by
  `SpawnProtected`/`Vitality` unless overridden); lowering always succeeds. `ForceIntensity`
  bypasses the gate but still clamps to `MaxIntensity` (`FogControl` 13, `Scp1853` 20).
- `EnableEffect(duration)` replaces both `Duration` and `TimeLeft`;
  `EnableEffect(..., addDuration: true)` extends the remaining time. The Rust call sites that
  match the vanilla `addDuration: true` behaviour use `Effects::extend_state`.
- A duration of zero means "on until disabled"; expiry writes intensity 0 before the effect's
  update runs for that frame.
- Ticking effects advance at most once per simulation frame regardless of how much wall time
  elapsed; `CardiacArrest` takes its first tick on the enable frame.
- On role change/disconnect `Session` resets every effect to 0 (SyncList writes) and drops the
  server-side timers, except `BecomingFlamingo` when the new role is `Scp1507Role`. On
  forget/disconnect the state is removed without extra writes because the object is destroyed.
- The 0→nonzero transition is the only point where conflicts run: `Blindness`/`Flashed`, the
  three colas, and `OrangeCandy`/`WhiteCandy`/`Metal`. Extending an active duration does not
  re-trigger `Enabled()` conflicts.

## Pulses

`Effects::send_pulse` builds one `RemoteCall` carrying the effect's SyncList index, then sends
it to the effect owner and to every connection currently spectating that player, on the reliable
channel. Spectators are resolved through `Session::send_effect_pulse` from the spectator
tracker (`observers_of(player.net_id)`), so a pulse follows the current spectator target rather
than a stored list.

Wired pulse sources:

| Effect | Trigger | Owner + spectators |
|---|---|---|
| `Bleeding` | every damage tick | yes |
| `Poisoned` | every damage tick (2/4/8/16/20 curve) | yes |
| `SpawnProtected` | enabling and expiry | yes |
| `Metal` | fall and nearby-area damage (`ServerSendPulse<Metal>`) | yes |

`AmnesiaItems` also pulses in 14.2.9, but `_blockedUsableItems` and `_blockDelay` are not in the
extracted `identities.json`, so that pulse is still absent and the row stays PARTIAL. `Metal`'s
fall and area damage parameters are C# constants, so its pulse is emitted; the row stays PARTIAL
only for the Unity-side gravity and medical-use speed overrides.

## Client QA checklist

The following cannot be verified by Rust tests without the official client:

1. Join with `HolidayType.None` and inspect the `PlayerEffectsController` SyncList length (56)
   and a few indices (`Scp1853` 0, `AnomalousTarget` 55).
2. Enable/clear Bleeding, Poisoned, SpawnProtected and Metal; confirm owner pulse, spectator
   pulse and that a spectator joining mid-effect sees the intensity via the spawn snapshot.
3. Confirm one pulse per tick (no batching duplicates) and that the pulse uses the same index as
   the SyncList byte.
4. Confirm flashbang/HE/Jailbird/candy durations accumulate instead of replacing, and that
   re-adding an active Halloween candy does not re-run conflict `Enabled()`.
5. With `active_holiday = Halloween`, eat each candy and check the exact effect and duration:
   green `SugarHigh` 20 s (+200 max HP), purple `SlowMetabolism` 40 s, red `Spicy` 10 s and
   `SugarRush` 15 s, blue `SugarCrave`, rainbow `Prismatic` 3 s plus the 30 s cloud, orange
   `OrangeCandy` 20 s, white `WhiteCandy` 25 s, gray `Metal` 30 s, brown tantrum and evil
   SCP-021-J. Verify orange/white/gray replace each other and white grants `TemporaryBypass`
   intensity 2 for 3 s on expiry.
6. Confirm `TemporaryBypass` intensity 1 opens SCP doors and intensity 2 opens all doors; with
   lethal damage check `Prismatic`'s one-HP save, the 0.25 s hit and 2 s tesla immunities and
   the break message. Falling with `Metal` should zero damage below 35 and pulse nearby players.
7. Check visual/audio-only effects listed as `CLIENT_QA_REQUIRED` in the matrix: AmnesiaVision,
   Blurred, Fade, NightVision, FocusedVision, AnomalousTarget.
8. Repeat checks 1–4 and the Christmas subset on Christmas/AprilFools configs if those holidays
   are enabled; confirm Halloween-only effects are absent outside Halloween.
