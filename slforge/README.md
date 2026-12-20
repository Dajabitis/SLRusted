# SLForge plugin quickstart

Use C# for reloadable .NET 8 plugins or Rust for statically linked modules. Both
operate on the same server state. Plugins run **inside the process**: install only
trusted code. Load contexts, ownership checks and cleanup are not a sandbox.

## Start with a working C# project

1. From the repository root, copy [HelloPlugin](examples/HelloPlugin) to a sibling
   folder if you want to experiment. Keep its SDK project reference, target
   `net8.0`, and keep the class name, assembly name and [manifest](examples/HelloPlugin/plugin.json)
   in sync. Use a unique plugin `id`. Manifest `apiVersion` is **1**, not the host ABI.
2. Build the unchanged example with
   `dotnet build slforge/examples/HelloPlugin/HelloPlugin.csproj -c Release`.
   Put `bin/Release/net8.0/HelloPlugin.dll` and the **source folder's** `plugin.json`
   directly in `<AppData>/SLForge/plugins/<port>/HelloPlugin/`. Use matching SDK,
   host and server revisions. The [installation guide](../docs/SLFORGE.md#102-current-installation-exists)
   covers `slforge.toml`, the .NET host and startup. SLForge is off by default.
3. On an enabled local server use `slforge list`, then `slforge load HelloPlugin`
   only if not already loaded. Inspect `slforge info example.hello`. Load takes a
   **directory name**; `slforge reload example.hello` and `slforge unload example.hello`
   take the **manifest ID**. Reload does not undo gameplay changes already made.
   Unload while the server can still run owner work against its live session;
   losing the host process is not a gameplay cleanup callback.

[HelloPlugin.cs](examples/HelloPlugin/HelloPlugin.cs) derives from `Plugin<HelloConfig>`.
The host loads `settings.json` before `OnPluginEnabled`. For this layout the file is
`<AppData>/SLForge/configs/<port>/HelloPlugin/settings.json`. Defaults are written
on first use. Edit `WelcomeText` or `GiveMedkitOnJoin` and reload. Invalid settings
log an error and use defaults; `SaveConfig()` explicitly persists the current values.

Use `SLForge.SDK.Plugin` for `Plugin<TConfig>` and admin permissions,
`SLForge.SDK.Events` for event types, `SLForge.SDK.Features.Items` and
`SLForge.SDK.Features.Effects` for content, `SLForge.SDK.Features.Players`
for `Player`, and `SLForge.SDK.World` for `Map`, `Round` and `Server`.
Inside `OnPluginEnabled`, subscribe on **this plugin's** `Events`. No global
singleton, manual player-ID resolution or extra task is needed:

```csharp
Events.Player.Joined(ev =>
{
    var player = ev.Player;
    player.Broadcast(Config.WelcomeText, 5);
    if (Config.GiveMedkitOnJoin && player.IsAlive)
        player.Inventory.Add(ItemTypeId.Medkit);
});
```

`Joined` runs at the next safe server opportunity **if the same player is still
present**. This is not a guarantee of a playable role or a free inventory slot.
The example sends the greeting first and skips the medkit in the lobby.
An inventory rejection can still fail the grant. Unload removes subscriptions.
Keep the returned `IDisposable` only if you need to unsubscribe earlier.

## Choose a callback by what you need

| Need | Use | Contract |
|---|---|---|
| A live player or map | `Events.Player.Joined`, `OnServerReady`, `RunOnce` or `RunEvery` | Runs in scheduled owner work. `OnServerReady` queues initialization once; it is not a recurring round event. |
| Observe a completed pickup or actual health gain | `Events.Subscribe` with `PluginNotifications.ItemPickedUp` or `PluginNotifications.PlayerHealed` | Read-only observation after the change. |
| Change or cancel pending damage | `Events.Player.Hurting` | Synchronous. Read the captured player view, modify `ev.Damage` or set `ev.IsAllowed = false`. No nested gameplay calls. |
| A reply to an admin | `Commands.RegisterAdmin` with an `AdminPermission` | Check arguments before queueing work. `TryPostToOwner` reports admission, **not** completion; do not claim delivery in the immediate reply. |
| Keep an existing named integration | `Events.PlayerJoined`, `Events.BeforeDamage` or other named subscriptions | No migration is required. Do not subscribe to both forms for the same action. |

Use `SLForge.SDK.Events` for the event keys. In `OnEnabled` (or
`OnPluginEnabled` for a configured plugin), register one handler for each
action:

```csharp
Events.Subscribe(PluginNotifications.ItemPickedUp,
    item => Log.Debug($"Picked up item {item.Serial}."));
Events.Subscribe(PluginNotifications.PlayerHealed,
    heal => Log.Debug($"Gained {heal.Amount} health."));
```

A pickup is a completed transfer, not every inventory insertion. Admin grants
and role loadouts are not pickups, and `PickupNetId` can be zero when the source
pickup is unknown. A heal's `Amount` is the actual gain after clamping. The SDK
key lets you subscribe; the selected server backend still has to emit the event.

`Events.ItemPickedUp` and `Events.PlayerHealed` are equivalent named
registrations on those same channels. Use them if your SDK lacks the key
or the event provider supports only named registrations. A legacy
`OnItemPickedUp`, `OnPlayerHealed` or
`OnBeforeDamage` override runs after its plugin's typed handlers. Don't put
the same behavior in both a subscription and an override, or register it
under both names.

Higher priorities run first within one plugin; equal priorities keep
registration order. Keep the returned `IDisposable` to remove that one
registration early from ordinary owner work, outside the event callback.
Don't put a lifetime subscription in a local `using` inside `OnEnabled`:
that disposes it when the method returns. The host clears subscriptions
when it retires the plugin generation.

Damage is a staged decision, not a notification. `Events.Player.Hurting`
and `Events.BeforeDamage` both accept `Action<BeforeDamageEvent>` and the
optional `priority`; they register on the same staged channel. There is no
`PluginNotifications.BeforeDamage` key. Read the captured state and decide
synchronously; don't keep the event args or call live gameplay APIs from
this handler. `Cancel()` and `IsAllowed = false` veto the attempt. A throwing
handler loses its own changes, not earlier accepted decisions. Once accepted,
cancellation is sticky; setting `IsAllowed = true` can't undo it.

The example halves ordinary damage while preserving zero and the host's
instant-kill sentinel. God mode returns before the damage hook: a protected
hit never reaches `Hurting`.

```csharp
Events.Player.Hurting(ev =>
{
    if (ev.IsAllowed && ev.Damage > 0) ev.Damage *= 0.5;
}, priority: 10);
```

Use `Player.Get(int)` for a **player ID**, not a connection. With `Player.Get(text)`,
a numeric player ID takes precedence over a unique exact nickname, then a
unique prefix (case-insensitive). `Get` throws on failure. Prefer `Player.Find`
(nullable) or `Player.TryGet` for user input. An empty query has no match.
Read `Player.List` once per loop. Listings include the host and may include
players who are not yet authenticated or ready, but omit dummies.
Use `player.Role.Read()` to get several role fields in one host read.
In live callbacks use
`player.Heal(amount)` or `player.Damage(amount)` for gameplay, not
`player.Health = value` (a direct stat assignment). `Damage` reports whether
the target died, not whether the operation was accepted. `player.Teleport` takes
a `System.Numerics.Vector3`.

For everyone on the server, call `Server.Broadcast("Round starts soon", 5)`
or `Server.TryBroadcast` to handle rejection. `Server.Players` takes the same
snapshot as `Player.List`. `Server.PlayerCount` asks the host for the count
without building a list. A count is **not** the number of active players.

## Six examples, one set of rules

These are test plugins, **not** a production bundle. The
[managed fixture](tests/run-public-api.ps1) gives each entry type its own
manifest. Its short log files are test receipts, not an instruction to perform
file I/O on the game thread.

| C# source | What to adapt |
|---|---|
| [WelcomePlugin](tests/FixturePlugin/WelcomePlugin.cs) | Register a named join handler, send a personal broadcast and add a medkit for a living player. |
| [DamageModifier](tests/FixturePlugin/DamageModifier.cs) | Read `ev.Player.Role.Type`; cancel the fixture value 99, halve ordinary damage for Scientists. |
| [MedicalInjector](tests/FixturePlugin/MedicalInjector.cs) | Derive `CustomItem`, set `Id`, `Name` and a vanilla `Appearance`. Use `OnServerReady(() => CustomItems.Register<MedicalInjector>())`. Give `player.Inventory.Add<MedicalInjector>("dose:7")`. Read `ev.State` in `OnUsed`, not mutable fields shared by the definition. |
| [Bleeding](tests/FixturePlugin/Bleeding.cs) | Derive `CustomEffect` with a stable `Id` and `TickInterval`. Register with `CustomEffects.Register<Bleeding>()` inside `OnServerReady`. `OnItemUsed<MedicalInjector>` calls `ev.Player.Effects.Apply<Bleeding>(duration: 1.25f, intensity: 2)` independently of the dose. The plugin decides what a tick does. |
| [AdminCommands](tests/FixturePlugin/AdminCommands.cs) | Register `rp-notice` and alias `rp-msg` with `AdminPermission.Broadcasting`. Validate `command.Args` and queue only the live broadcast. |
| [WorldInteraction](tests/FixturePlugin/WorldInteraction.cs) | Read `Map.Doors`, `Map.Rooms` and `Map.Pickups`. Resolve a door's optional assigned room, spawn a pickup and destroy only that pickup. These collections are snapshots. |

For a custom item or effect give the class a public parameterless constructor
and keep its ID stable and unique. A consumed item's state is captured before
removal. Each effect application creates a separate stack with its own behavior
object. Use `player.Effects.Has<Bleeding>()` to check for any, `Remove<Bleeding>()`
to remove **all** matching stacks, or keep the returned instance to remove one.
Use `TryGetPlayer` in `OnRemoved`; the player and live effect state may be gone.
These callbacks run on a bounded queue. If the stack expires before its first
delivery, no behavior starts. For a started stack, a final tick can coincide
with expiry: use the captured `Intensity`, not live `State`. Manual removal
or a role change invalidates pending ticks. No custom client ID or asset is
created.

The standalone [Owned scene prop](examples/OwnedScenePropPlugin) sample places
one noncolliding primitive on the owner thread and cleans it up on scene
replacement or plugin reload.

## Write the same behavior in Rust

[All six Rust examples](../crates/sl-game/tests/slforge_sdk/plugins.rs) implement
the [safe SDK](../crates/sl-game/src/slforge_sdk.rs). A plugin registers typed
callbacks and returns `Result`. The owner lends a game context for live operations:

```rust
use sl_game::slforge_sdk::*;

pub struct WelcomePlugin;

impl Plugin for WelcomePlugin {
    const ID: &'static str = "welcome";

    fn register(&self, cx: &mut Registration<'_>) -> Result {
        cx.on_joined(|game, player| {
            player.broadcast(game, "Welcome!", 5)?;
            if player.is_alive(game) {
                player.inventory().add(game, ItemType::MEDKIT)?;
            }
            Ok(())
        })
    }
}
```

Rust is opt-in and statically linked, not a second DLL loader. The
[host fixture](../crates/sl-game/tests/custom_items.rs) shows where to load
plugins, drain pending callbacks at a safe owner boundary, and unload them
while the session still exists. Do not copy this host plumbing into each plugin.
Use `cx.on_hurting` for staged decisions and `cx.custom_item` / `cx.custom_effect`
for registration against the same authoritative registries used by C#.

## Background work and advanced access

Keep the normal callback synchronous. For slow external computation, copy only
the values you need, observe `LifetimeToken` and work off-thread. Await
`RunOnServerAsync` **from the worker** to apply a result after checking that the
target still exists. Do not retarget a replacement player by name or connection.
After an incomplete `await` you are not back in an owner callback. Do not block
the owner with `.Wait()` or `.Result`. The owner queue is bounded and unload
cancels pending work; handle rejection and cancellation.

For immutable snapshots, services, scheduling, compatibility limits and
measurements, use [the reference](../docs/SLFORGE.md). Native tables and raw
handles are for the host, not ordinary plugins. [Validation status](../STATUS.md)
separates SDK checks from server round trips and original-client QA.
