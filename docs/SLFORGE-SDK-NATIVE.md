# SLForge SDK: maintaining the game boundary

This is a map for SDK maintainers, not a second API. Plugin code can use
`player.Stats.TryGetHealth(out var hp)` without interpreting a handle, status
integer, slot number or byte buffer. The public namespaces are unchanged.

## Where a change belongs

- **Game behavior:** the existing Rust owner and its resource checks. Never
  recreate a second authoritative game in the managed SDK.
- **Plugin-facing operations:** the corresponding C# feature, event, plugin or
  world facade. Keep supported type names intact, even when moving a helper.
- **Table lifetime:** `SLForge.SDK/Native/Game.cs` owns the base table and thread
  guard. `PlayerApiNative.cs`, `GameplayApiNative.cs` and `WorldApiNative.cs`
  negotiate optional tables, reject incomplete inputs before publication and
  preserve reset order. A capability flag is not an owner-thread permit.
- **Operations:** standard gameplay calls in `GameplayApi.cs`, item and effect
  calls in `CustomItems.cs` and `CustomEffects.cs`. Keep domain validation,
  tracking, ownership and generation checks with their operations.
- **Transport:** internal `GameInterop` owns game result codes and bounded
  list copies. `GameText` owns strict UTF-8 conversion. Neither defines the
  service/module result protocol.
- **Generated:** Rust `abi_records.rs` and `abi_tables.rs` drive
  `slforge-export`. Never hand-edit `SLForge.SDK/GameTables.g.cs` or
  `slforge-inprocess/src/abi_fingerprint.rs`. The managed file stays at its
  existing generator/checker path. Its table declarations, offsets and
  missing-slot diagnostics use the same Rust-to-C# name mapping.

## Two examples

A Try operation distinguishes a missing entity from host failures:

```csharp
// Before: each wrapper needed to remember the one permitted failure.
if (status == 2) return false;
Check(status);
return true;

// After: the operation still checks its thread and owns the native call.
return Accepted(status);
```

A broadcast still rejects empty input and NUL in its domain validator. The
byte limit is not a character limit:

```csharp
// Before
var bytes = new UTF8Encoding(false, true).GetBytes(text);
if (bytes.Length > 16384) throw new ArgumentOutOfRangeException(nameof(text));
return bytes;

// After
return GameText.Encode(text, 16384, nameof(text));
```

The cached codec is strict in both directions. No mutable incremental encoder
or decoder is shared. A lone UTF-16 surrogate or malformed byte sequence
still throws. Identifiers retain their distinct ArgumentException contract.

## Failure rules

| Game status | Handling |
| --- | --- |
| 0 | Success. Check returned counts and data ranges before exposing results. |
| 1 | GameApiUnavailableException (ContextRejected). Unconfigured host and wrong thread are rejected before the call. |
| 2 | Missing, stale or declined; false or zero only when the operation permits it. Required reads throw GameEntityUnavailableException. |
| 3 | GameApiArgumentException from the host. A malformed successful reply remains GameApiCallException(3). |
| 4 | Retry only a growing list copy, once. A failed probe, invalid growth or exhausted copy propagates a GameApiCallException. |
| Other | GameApiCallException retaining the original status. |

Custom item text uses a probe and a single copy, not the list retry protocol.
A zero-length probe is valid for item state, but means no type identifier.
A stale second call must not publish the first call's output.

## Rust SCP ability reads

Rust owner callbacks can use three copied observations from the live Session:

- `player.scp079_aux_power(game)` returns current auxiliary power and the
  capacity for the current tier, in game power units before rounding. A plugin
  can warn about a low charge without reading the camera or issuing commands.
- `player.scp096_state(game)` returns rage and ability phases. A cosmetic
  effect can distinguish `Scp096RagePhase::Enraged` or
  `Scp096AbilityPhase::Charging` from other phases without decoding network bytes.
- `player.scp106_vigor(game)` returns normalized vigor and seconds left on the
  submerge cooldown using the sinkhole's server clock. A zero cooldown does
  not imply a vigor ability can start: its other game rules still apply.

Query again for current state and resolve the player again after a role change.
A stale life returns `Error::Stale`; a current player in another role or an
absent runtime returns `Error::Unavailable`. These reads modify nothing and
do not reveal targets, positions, door or camera references, or visibility
information. They add no events, C# bindings, or ABI22 slots.

Remaining Rust gaps include SCP-049 sense/call timing, SCP-096 duration/cooldown
reads, SCP-173 Breakneck/Tantrum timing, and deliberately scoped action or
transition hooks. Establish each mechanism's clock and ownership before exposing
it; do not treat internal fields as a stable public contract.

## Rust SCP-096 phase notifications

`Registration::on_scp096_rage_phase_changed` queues a read-only observation
with the SCP-096 owner's life-scoped player handle and typed previous/current
rage phases. The owner processes it with `Plugins::drain` after game actions and
state have committed; there are no per-frame callbacks for an unchanged phase.
A long tick may traverse internal phases before committing; the notification
describes the previous committed phase and the final one, not each intermediate
phase or RPC. Initial role spawn or replacement is not a rage transition.
A queued notification keeps its old handle and snapshots even if the player
subsequently changes role or phase. Use `Player::is_current` or read the live
state again before acting on the player. No target identities are included.

There is no C# binding for this event. A future adapter can use a dedicated
optional `HostScp096RagePhaseChangedV1` export and a reserved bit in the existing
`SetEventInterestSink512` extended word (legacy word 0 is full). Publish managed
interest on subscribe, unload and reload; gate the transition before the
CoreCLR call while no managed plugin is interested. To avoid a crate dependency
cycle, a future transport record can live in `sl-plugin-api`; the Rust SDK can
still expose its typed phase and player snapshot. Version the fixed payload
(one owner life identity, two validated phase codes), ignore hosts missing
either optional capability, and verify load, delivery and reload in the real
CoreCLR fixture. No polling, legacy event-mask changes, or ABI22 game-table
slots are needed.

## SCP-914 item outcomes

`Registration::on_scp914_item_outcome` observes one successfully processed
source before the cycle-completed marker in the same world-event FIFO.
It reports the setting at processing time, a scene stamp, a copied input,
and actual outputs in commit order. Equal item types remain distinct results.
An unchanged or skipped input emits no event. A retained input keeps its
serial and, for world pickups, its net ID and committed output position.
Only observed and successfully delivered results are named; declared recipe targets or temporary never-spawned pickups are not results.

Zero outputs means completed consumption (including an SCP-244 pickup whose
fog object continues after the item is removed). An inventory overflow can
produce world and carried results in one observation. Ammo deposited into a
reserve is represented by its actual rounds with no serial or net ID; a
remaining world stack has its own identity and actual saved rounds. Failed
or partial inventory delivery and rolled-back world outputs are not reported
as completions. No player, custom-item generation or actionable pickup
handles are included; all identifiers and positions are historical copies.

## Verification

With the shared Cargo target selected and the build slot reserved, run
`cargo run --offline --locked --jobs 2 -p slforge-modules --bin slforge-export -- --game-tables-check`.
For a deliberate generator edit, first regenerate with `--game-tables`,
check the diff against the prior manifest and rerun the check. Confirm the
exporter belongs to this worktree before invoking the writing mode.

Run the Release SDK test harness normally for all managed assertions. It
removes one real fixture slot at a time (7 player, 75 gameplay, 15 world)
and checks the failing member name and exception parameter. For a focused
comparison only, set `SLFORGE_NATIVE_BENCH=1` in the test process and use
the same test assembly with each SDK. This mode checks text failures before
measuring health, nickname, broadcast and custom item reads. The medians
include fixture callbacks and are not an end-to-end server benchmark.
Use the separate real embedded CoreCLR fixture for supported wrapper
compatibility; the synthetic managed tables cannot prove host behavior.
