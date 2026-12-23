# SLFDEV0003 — Handle-backed SDK value stored in static state

- **Id:** `SLFDEV0003`
- **Severity:** Warning
- **Category:** Lifetime
- **Classification:** PROVEN
- **Help link:** <https://github.com/klo344343/SLRusted/blob/feature/slforge-dx/slforge/analyzers/docs/rules/SLFDEV0003.md>
- **Fixture:** [StaleHandleStorage.cs](../../SLForge.Analyzers.Tests/Fixtures/StaleHandleStorage.cs)

## What it reports

A **static** field or property whose type is:

- `SLForge.SDK.EntityHandle`, or
- an SDK facade type that exposes an `EntityHandle Handle` property (for example
  `Player`, `Item`, `Pickup`, `Door`, `GameObject`, `Room` and similar handle-backed
  structs).

```csharp
public sealed class CachePlugin : Plugin
{
    private static Player CachedPlayer;          // SLFDEV0003
    private static EntityHandle CachedHandle;    // SLFDEV0003
    private Player _instancePlayer;              // not reported
}
```

## Why it matters

An `EntityHandle` identifies a game object within a world generation. A static field can
outlive the entity, the player connection or the round. The handle is then stale: it still
has a value but `IsAssigned` no longer implies the entity exists. Re-resolve with
`Players.TryGet(handle, out var player)` or check `Player.Exists` before use; never assume
that a static cache stays valid.

This rule catches a common mistake: caching a `Player` or an `EntityHandle` in a static
dictionary or field to avoid lookups, then using it after a disconnect or round change.

## What PROVEN means here

The static storage itself is proven from syntax (`static` modifier and a handle-backed
type). The analyzer does **not** prove that the stored value is already stale.

## Limits

- Static collections, arrays, tuples, dictionaries, and fields typed as
  `IReadOnlyList<Player>`/`Task<Player>` are not reported even though they can hold stale
  handles.
- Snapshot types (`PlayerIdentity`, `PlayerLoadout`, `*Snapshot`) and plain records do not
  carry an `EntityHandle`; static fields of those types are not reported.
- Instance fields, captured locals, and static fields of non-SDK wrapper types are not
  reported.
- The diagnostic does not attempt to tell a deliberately invalidated static from a cache
  that is cleared in `OnDisabled`; both are reported.
