# SLForge — plugin SDK quickstart

SLForge is the in-process plugin platform for SLRusted (SCP:SL 15.0 dedicated server).
C# plugins run on a collectible .NET 8 host inside the server process; Rust plugins are
statically linked modules sharing the same event bus and service registry. There is one
authoritative game world (Rust `Session`/`World`, owner thread) — the SDK exposes
handle-backed facades over it, never copies of game objects.

## Write a plugin

```csharp
using SLForge.SDK;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public sealed class MyPlugin : Plugin
{
    public override void OnEnabled()
    {
        Events.PlayerJoined(e =>
        {
            Log.Info($"#{e.PlayerId} joined");
            _ = RunOnServerAsync(() =>
            {
                if (!e.TryGetPlayer(out var player)) return; // incarnation-checked
                player.Inventory.Give(ItemTypeId.Medkit);
                player.SendBroadcast("Welcome!");
            });
        });
        Commands.Register("hello", _ => "hi!", permission: "Broadcasting");
        RunEvery(TimeSpan.FromSeconds(30), () => Log.Info("tick"));
    }

    public override void OnDisabled() { }
}
```

Namespaces by area: `SLForge.SDK` (EntityHandle), `.Plugin` (Plugin, services, context),
`.Events`, `.Exceptions`, `.Features.Players`, `.Features.Roles`, `.Features.Items`,
`.Features.Effects`, `.World` (Door/Room/Round/Broadcasts/Physics), `.Native` (internal
ABI layer — do not build on it).

Key rules:

- Live SDK calls run on the server (owner) thread only. Event and command handlers are
  dispatch-time: queue work with `RunOnServerAsync`/`TryPostToOwner`, or use
  `RunEvery`/`RunOnce` (auto-cancelled on unload via `LifetimeToken`).
- Deferred work must resolve players through incarnation-checked paths
  (`PlayerEvent.TryGetPlayer`, `PluginCommandContext.TryGetPlayer`) — connection IDs are
  reused; handles are not.
- `TryX` returns false only for stale/missing entities. Argument errors throw
  `ArgumentOutOfRangeException`; wrong-thread/context/extension problems throw
  `GameApiUnavailableException`/`NotSupportedException`.
- Subscriptions, commands, services and spawned pickups/toys/visuals created during
  callbacks belong to the plugin generation and are cleaned up on unload/reload.

## Build, install, hot reload

```sh
dotnet build MyPlugin.csproj -c Release
# copy the output folder (DLL + plugin.json) into <AppData>/SLForge/plugins/<port>/<name>/
```

`plugin.json`: `{ "id": "...", "entryAssembly": "MyPlugin.dll", "entryType": "MyPlugin",
"apiVersion": 1, "dependencies": [], "sharedAssemblies": [] }`.

Server console (also under LocalAdmin): `slforge list`, `slforge info <id>`, `slforge status`,
`slforge load <directory>`, `slforge reload <id>`, `slforge unload <id>`, `slforge costs`,
`slforge drain`. `enable <directory>` / `disable <id>` are aliases for load/unload (no
persistence across restarts). Reload stages the new
package first; on activation failure the previous code is re-activated (game state is
not rolled back). Enable SLForge in `slforge.toml` (`enabled = true`); the host DLL and
`nethost` paths live there too.

See `examples/HelloPlugin` for a complete plugin and `docs/SLFORGE.md` for the full
specification (events, rules, ClientWorld, Rust modules, LocalAdmin supervision).
