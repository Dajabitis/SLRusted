# SLForge SDK v10 developer kit

SDK distribution v10 corresponds to the local `integration/slforge-1.0-complete` source candidate. The managed assembly identity remains `SLForge.SDK, Version=2.0.0.0`, and plugin manifests declare `apiVersion: 2`, as required by the current managed manifest contract. Recompile plugins and their dependent assemblies against the supplied SDK.

## Projects and installation

- `slforge/SLForge.SDK` contains the public C# source. `slforge/global.json` selects .NET 10. Build from `slforge` using `dotnet build SLForge.SDK/SLForge.SDK.csproj -c Release`.
- `slforge/examples/RoundHooksPlugin` is a Greenfield sidecar example. Build it with `dotnet build examples/RoundHooksPlugin/RoundHooksPlugin.csproj -c Release`. Place the plugin DLL and the source `plugin.json` in an ordinary configured plugin directory. Use a unique manifest ID and the correct entry type in your own project. Reference the host SDK in the project and omit a private SDK copy from the plugin directory.
- `slforge/examples/AimCounterPlugin` uses the embedded manifest tool and typed ADS events. Build the tool with `dotnet build SLForge.ManifestTool/SLForge.ManifestTool.csproj -c Release`. Set `SLForgeSdkAssembly` to the built SDK DLL and `SLForgeInstalledTargets` to the directory containing the tool DLL and targets, then build the example. The embedded package is a single plugin DLL.
- The SDK test program can be built and run with `dotnet run --project tests/SLForge.SDK.Tests/SLForge.SDK.Tests.csproj -c Release`. It uses managed fixtures for the native callback table.

`RoundHooksPlugin` resets a death counter at round start, reads an optional roster snapshot through the owner queue and exposes the `rounddeaths` command. The first count after a mid-round load covers only deaths observed since activation. The installed Greenfield host enables these routes and commands automatically. The timer schedules its callback on the owner thread. The generation retires the timer, subscriptions and command on unload.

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

Each inventory insertion has a nonzero 64-bit generation issued by Rust. An `Item` is identified by its owner handle, serial and insertion generation. Removal, drop, pickup, inventory reset and serial reuse invalidate the previous carried view. `Item.Exists`, selection, drop and firearm reads or writes validate that generation in the native owner scope.

```csharp
var medkit = player.Inventory.Give(ItemTypeId.Medkit);
Log.Info($"Carried serial {medkit.Serial}, generation {medkit.Generation}");

player.Inventory.SetAmmo(ItemTypeId.Ammo9, 23);
if (player.Inventory.TryGetCurrentFirearm(out var gun, out _))
    gun.TrySetAmmo(5);
```

`Inventory.TrySetAmmo/SetAmmo` sets the exact reserve (zero clears it). Increasing above the effective inventory limit is refused. `Firearm.TrySetAmmo` sets the installed standard automatic magazine and preserves chambered rounds. Busy firearms and unavailable magazines are refused. Owner work is required for these operations. Copied event serials can be resolved into current inventory views when owner work runs.

## Subscribe and make decisions

`IPluginEvents` exposes the Player, Inventory, Firearm, Server, Facility, Scp, Communication and Effect domains. Each leaf accepts a strongly typed handler and optional priority. `Player.Joined` resolves a live player in deferred owner work. `Player.JoinedSnapshot` provides the distinct copied joining observation; the latter does not require the live player capability.

```csharp
public override void OnEnabled()
{
    Events.Inventory.ItemPickedUp(item => Log.Info($"Pickup {item.Serial}"));
    Events.Inventory.ItemUseCompleted(use => Log.Info($"Used {use.ItemType}"));
    Events.Firearm.ReloadCompleted(reload => Log.Info("Reloaded"));
    Events.Player.Hurting(damage =>
    {
        if (damage.IsAllowed && damage.Damage > 0) damage.Damage *= 0.5;
    }, priority: 10);
}
```

The four installed synchronous decision types (`BeforeDamageEvent`, `BeforeRoleChangeEvent`, `ConnectionOpeningEvent`, `BeforeCustomEffectAppliedEvent`) implement `ICancellableEvent`. `Cancel()` or `IsAllowed = false` vetoes the proposed action. Once a handler commits a veto, later handlers cannot clear it. A throwing or invalid handler rolls back its own staged changes. Informational post-events remain immutable observations. Handlers run in priority order, with registration order resolving ties.

Do not invoke live game calls inside staged decision callbacks. The repository's `InventoryLoadoutPlugin` demonstrates deferred identity re-resolution with the installed live-player capability. The Greenfield example `RoundHooksPlugin` uses scoped roster snapshots. Event subscriptions are bound to a plugin generation and are cleared on retirement. Keep the returned token to unsubscribe early. Link background or delayed work to `LifetimeToken` and use `OnDisabled` for cleanup; the token is already cancelled at that point.

### Actions, before and after

Most actions of players, SCPs and the server have a pair of events with LabAPI's names, such as `StartingWarhead` and `StartedWarhead`; `Events/Actions/ActionSubscriptions.cs` lists them. `slforge/examples/ActionHooksPlugin` is a working example.

```csharp
Events.Inventory.DroppingItem(e => e.IsAllowed = e.ItemType != ItemTypeId.Coin);
Events.Scp.Scp173Snapped(e => Log.Info($"{e.TargetNetId} was snapped"));
```

- "-ing" follows the rules of staged decisions above. The server waits for it, usually in the middle of its work, so do not call the game there. `TryGetPlayer` gives a player's name, ID and role without doing so.
- "-ed" runs in the plugin's next owner turn, when the game can be used. No plugin has refused the action, but the game may still have stopped it for a reason of its own. The event cannot be changed any more.
- The server only asks about what a plugin subscribes to. These events need the gameplay table and have no `EventKind`.
- `Events.Player.Authenticating` is about someone who has connected and is not in yet. It runs when the game can be used and works from any thread. `Hold()` keeps them waiting until what it returns is disposed, `ShowMessage` puts a text on their screen, `Reject` turns them away and `Left` tells that they are gone.
- Commands, the staff's chat, bans, objectives, influence and milestones have such pairs in `Events.Server` and `Events.Communication`, such as `ExecutingCommand` and `ExecutedCommand`, which has the answer. `IssuingBan` is about the server's files, so it also comes for an address and for somebody offline; `Player.Banning` is about a player on the server.
- `Events.Communication.SendingVoice` and `ReceivingVoice` come up to 50 times a second for each speaker, the second one also for each listener, so they have no "-ed" and must answer fast.
- `Decisions` remains for the one plugin that answers by itself, such as the LabAPI bridge. It is asked after all "-ing" handlers and only about what they allow.
- Where an older event tells the same, it stays the only one: `Player.Died` and `Escaped`, `Server.RoundEnded`, `Scp.Scp914KnobChanged` and `Scp914Activated`. `UsedItem` and `ReloadedWeapon` run when the use or the reload has finished.
- Damage and role changes keep their own events, `Player.Hurting` and `Player.ChangingRole`.

## Host capabilities

Greenfield is the sole managed architecture for SLForge 1.0. Greenfield's managed service registry accepts `IServiceAccess.Register<T>` during `OnEnabled` and permits lookup from the provider itself or a declared dependent plugin on the owner thread. Sidecar manifests can declare the same shared contract DLL so the provider and consumer use one CLR type identity. Place that DLL in a configured dependency root or directly in the sidecar package. The registry admits exact bytes for the host component lifetime and rejects updates to a previously admitted identity. Retiring a plugin releases its service registrations. Its declared consumers must retire before the provider is replaced.

The native capability table is version 3. Deploy the supplied Rust, Host.Game, Loader, Packages and SDK together. Recompile all plugins and their dependent assemblies against the updated SDK. The agreed four staged decision routes are unchanged.

Use the [cutover contract](SLFORGE-GREENFIELD-CUTOVER.md) for native changes, installation and operator commands, and the [current contract](SLFORGE-CURRENT.md) for lifecycle and event semantics.
