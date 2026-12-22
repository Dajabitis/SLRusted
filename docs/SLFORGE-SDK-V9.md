# SLForge SDK v9 developer kit

SDK distribution v9 corresponds to the local `integration/slforge-1.0-complete` source candidate. The managed assembly identity remains `SLForge.SDK, Version=2.0.0.0`, and plugin manifests declare `apiVersion: 2`, as required by the frozen host contract. Recompile plugins and their dependent assemblies against the supplied SDK.

## Projects and installation

- `slforge/SLForge.SDK` contains the public C# source. `slforge/global.json` selects .NET 8. Build from `slforge` using `dotnet build SLForge.SDK/SLForge.SDK.csproj -c Release`.
- `slforge/examples/HelloPlugin` and `slforge/examples/InventoryLoadoutPlugin` provide sidecar-manifest projects. Build an example with `dotnet build examples/InventoryLoadoutPlugin/InventoryLoadoutPlugin.csproj -c Release`, then install the DLL and its source `plugin.json` in an ordinary Named plugin directory. Use a unique manifest ID and the correct entry type. The plugin package must reference the host's SDK assembly rather than include a private SDK copy.
- `slforge/examples/AimCounterPlugin` uses the embedded manifest tool and typed ADS events. Build the tool with `dotnet build SLForge.ManifestTool/SLForge.ManifestTool.csproj -c Release`. Set `SLForgeSdkAssembly` to the built SDK DLL and `SLForgeInstalledTargets` to the directory containing the tool DLL and targets, then build the example. The embedded package is a single plugin DLL.
- The SDK test program can be built and run with `dotnet run --project tests/SLForge.SDK.Tests/SLForge.SDK.Tests.csproj -c Release`. It uses managed fixtures for the native callback table.

## Public code layout

| Source area | Public namespace and responsibility |
| --- | --- |
| `Features/Players`, `Features/Roles` | `SLForge.SDK.Features.Players`, `.Roles` — player identities and state, role snapshots and queries |
| `Features/Items`, `Features/Inventory`, `Features/Firearms`, `Features/Pickups` | `SLForge.SDK.Features.Items` — inventory, carried items, firearm state, pickup handles and copied stock categories |
| `Features/Effects` | `SLForge.SDK.Features.Effects` — stock and custom effects |
| `Events/Player`, `Inventory`, `Firearms`, `Facility`, `Scp`, `Server`, `Subscriptions` | `SLForge.SDK.Events` — typed event payloads, `IPluginEvents`, scoped subscription groups, staged decisions |
| `Events/Internal` | Generation-owned channels and staged/ordinary dispatch |
| `World/Facility`, `Scene`, `Server`, `Physics` | `SLForge.SDK.World` — map, room, scene, round, server and physics surfaces |
| `Plugin` | `SLForge.SDK.Plugin` — plugin lifecycle, configuration, commands, services, owner work and custom content |

Use the public namespaces shown above. The source layout groups implementation by the responsibility of each type, while related partial classes retain their shared namespace and type identity.

## Player and inventory workflows

```csharp
using SLForge.SDK.Features.Items;
using SLForge.SDK.Features.Players;

var livingHumans = Players.WhereRole(role => role.IsAlive && !role.IsScp);
if (player.TryReadLoadout(out var gear) &&
    gear.Inventory.TryGetByCategory(ItemCategory.Firearm, out var slot))
{
    Log.Info($"Captured firearm: {slot.Type}");
}
if (player.TryGetCurrentFirearm(out _, out var firearm))
    Log.Info($"Loaded rounds: {firearm.LoadedRounds}");
```

`Players.WhereRole` reads each role once and skips a player who left after capturing the roster. `RoleSnapshot.IsSpectator` checks the specific spectator role. `TryReadLoadout` reads player state followed by a copied inventory within the owner phase. A selected serial missing from the inventory produces `false`; an empty selection produces a loadout with no current item. `Inventory.Capture()` takes one inventory read; the resulting `InventorySnapshot` supports serial, type and category queries without further native calls. `Item.TryAsFirearm(out firearm, out state)` resolves the firearm and copies its state in the same firearm call. `LoadedRounds` includes magazine and chamber; inventory reserve ammo is separate.

The current Named wire provides player-generation-scoped item serials. These serials can be reused within one player incarnation. Capture the facade again in a later owner callback. Greenfield's scoped player/map reads use their own offered capabilities; the live Named inventory API is unavailable until a corresponding native capability is installed.

## Subscribe and make decisions

```csharp
public override void OnEnabled()
{
    Events.ItemPickedUp(item => Log.Info($"Pickup {item.Serial}"));
    Events.ItemUse.Completed(use => Log.Info($"Used {use.ItemType}"));
    Events.Reload.Completed(reload => Log.Info("Reloaded"));
    Events.BeforeDamage(damage =>
    {
        if (damage.IsAllowed && damage.Damage > 0) damage.Damage *= 0.5;
    }, priority: 10);
}
```

The four installed synchronous decision types (`BeforeDamageEvent`, `BeforeRoleChangeEvent`, `ConnectionOpeningEvent`, `BeforeCustomEffectAppliedEvent`) implement `ICancellableEvent`. `Cancel()` or `IsAllowed = false` vetoes the proposed action. Once a handler commits a veto, later handlers cannot clear it. A throwing or invalid handler rolls back its own staged changes. Informational post-events remain immutable observations. Handlers run in priority order, with registration order resolving ties.

Do not invoke live game calls inside staged decision callbacks. For an informational event that carries a complete player-incarnation identity, the sample `InventoryLoadoutPlugin` posts an owner command and re-resolves the identity there. Event subscriptions are bound to a plugin generation and are cleared on retirement. Keep the returned token to unsubscribe early. Link background or delayed work to `LifetimeToken` and use `OnDisabled` for cleanup; the token is already cancelled at that point.

## Host capabilities and remaining integration

Named is the configured reference host with live gameplay and operator lifecycle. Greenfield's current managed service registry accepts `IServiceAccess.Register<T>` only during `OnEnabled` and permits lookup from the provider itself or a declared dependent plugin, on the owner thread. Registered types must have the same CLR type identity. Retirement and failed activation release registrations; a dependent prevents replacement of its provider until it retires. Greenfield still refuses declared shared-package contracts and ABI-callable service registration. The installed operator reload and unload exports require the separately reviewed [lifecycle proposal](SLFORGE-GREENFIELD-CUTOVER.md).

The v8 distribution also includes the experimental Features V1 table, generation-qualified carried items, reserve-ammo writes and cancellable inventory pre-actions. Those require native ABI/table and event admission changes. The current integration retains the agreed freeze and therefore exposes the supported read helpers and the four existing staged decision channels without advertising those experimental native capabilities. The v8 virtual event overrides, generic notification keys and compatibility event aliases are superseded by the candidate's typed-only subscription API.

See [the current alpha contract](SLFORGE-CURRENT.md) for existing host capability details and [STATUS](../STATUS.md) for verification of this candidate.
