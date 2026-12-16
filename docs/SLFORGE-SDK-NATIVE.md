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

In a Rust owner callback, `player.scp096_state(game)` returns a copy of the
current SCP-096 rage and ability phases. For example, a cosmetic effect can run
only during `Scp096RagePhase::Enraged`, or distinguish
`Scp096AbilityPhase::Charging` from idle without interpreting a network byte.
Keep the copy only as an observation; query again for current state. Resolve
the player again after a role change. A stale life returns `Error::Stale`;
a current non-SCP-096 role or absent runtime returns `Error::Unavailable`.

This read does not modify abilities or expose targets, positions, door
references, or visibility information. It adds no event, C# binding, or ABI22
slot. Remaining Rust gaps include SCP-096 duration/cooldown reads and action
or transition hooks, SCP-049 sense/call timing, SCP-079 auxiliary-power state,
SCP-106 vigor and SCP-173 Breakneck/Tantrum timing. Check each mechanism's
clock and ownership before exposing it; do not treat game internal fields as
a stable public contract.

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
