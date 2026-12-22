# SLForge plugin quickstart

Use C# for .NET 8 plugins or Rust for statically linked modules. C# reload commands
are currently available on the Named reference host. Plugins run **inside the process**:
install only trusted code. Load contexts, ownership checks and cleanup are not a sandbox.

This is the **current alpha contract**: one current SDK (`SLForge.SDK` assembly
`2.0.0.0`) and plugin manifest `apiVersion: 2`. Recompile old plugins and their
managed dependencies; an `apiVersion: 1` manifest is refused rather than adapted.
See [SLForge current alpha contract](../docs/SLFORGE-CURRENT.md) for the
full contract and capability matrix, and
[SLForge breaking cleanup](../docs/SLFORGE-BREAKING-CLEANUP.md) for what was removed.
SLForge is disabled by default; enabling the host or changing its settings requires
a server restart.

## Start with a working C# project

1. Start with [AimCounterPlugin](examples/AimCounterPlugin) - the minimal example
   that works on the current Greenfield host with default event offers. It uses a
   typed `Events.Firearm.FirearmAdsChanged` subscription and no live gameplay API:

   ```csharp
   using SLForge.SDK.Events;
   using SLForge.SDK.Plugin;

   namespace Example;

   public sealed class AimCounterPlugin : Plugin
   {
       public int AimStarts { get; private set; }

       public override void OnEnabled()
       {
           Events.Firearm.FirearmAdsChanged(CountAimStart);
       }

       private void CountAimStart(FirearmAdsChangedEvent change)
       {
           if (change.Aimed)
           {
               AimStarts++;
           }
       }
   }
   ```

   Its project uses the ManifestTool embedded-manifest targets (`apiVersion: 2` is
   embedded during build); see [its README](examples/AimCounterPlugin/README.md) for
   the `SLForgeSdkAssembly` / `SLForgeInstalledTargets` build settings.
2. For a sidecar `plugin.json` project, copy [HelloPlugin](examples/HelloPlugin) to a
   sibling folder. Keep its SDK project reference, target `net8.0`, and keep the
   class name, assembly name and [manifest](examples/HelloPlugin/plugin.json) in sync.
   Use a unique plugin `id` and manifest `"apiVersion": 2` (`apiVersion` is the
   managed contract version, not the native host ABI). Build the unchanged example
   with `dotnet build slforge/examples/HelloPlugin/HelloPlugin.csproj -c Release`.
   Put `bin/Release/net8.0/HelloPlugin.dll` and the **source folder's** `plugin.json`
   directly in `<AppData>/SLForge/plugins/<port>/HelloPlugin/`. Use matching SDK,
   host and server revisions. The
   [installation guide](../docs/SLFORGE.md#102-current-installation-exists) covers
   `slforge.toml`, the .NET host and startup. Do not ship a private copy of
   `SLForge.SDK.dll` with a plugin.
3. Operator commands depend on the host backend:
   - **Named reference host** (`SLForge.InProcess`): `slforge list`, then
     `slforge load HelloPlugin` if not already loaded; inspect
     `slforge info example.hello`. Load takes a **directory name**;
     `slforge reload example.hello` and `slforge unload example.hello` take the
     **manifest ID**.
   - **Greenfield host** (`SLForge.Host.Game`): currently only `slforge status` and
     `slforge costs` are exposed; other `slforge` subcommands report that the
     backend only exposes status and costs.

   Reload does not undo gameplay changes already made. Unload while the server can
   still run owner work against its live session; losing the host process is not a
   gameplay cleanup callback.

[HelloPlugin.cs](examples/HelloPlugin/HelloPlugin.cs) derives from `Plugin<HelloConfig>`.
The host loads `settings.json` before `OnPluginEnabled`. For this layout the file is
`<AppData>/SLForge/configs/<port>/HelloPlugin/settings.json`. Defaults are written
on first use. Edit `WelcomeText` or `GiveMedkitOnJoin` and reload. Invalid settings
log an error and use defaults; `SaveConfig()` explicitly persists the current values.

HelloPlugin uses Named's live `Events.Player.Joined`, `Broadcast`, `IsAlive`,
`Inventory.Add`, `Player.List`, `Role.Read` and `Heal`; run the example on
**Named**. Greenfield's opt-in command dispatch does not make those gameplay calls
available.

## Typed-only event subscriptions

Inside `OnEnabled` (or `OnPluginEnabled` for a configured plugin), subscribe on
**this plugin's** `Events`. No global singleton, manual player-ID resolution or extra
task is needed. Events are subscribed **only** through typed `Events.*` methods:

```csharp
Events.Inventory.ItemPickedUp(item => Log.Debug($"Picked up item {item.Serial}."));
Events.Player.Healed(heal => Log.Debug($"Gained {heal.Amount} health."));

Events.Inventory.ItemUseStarted(use => Log.Debug($"Started using {use.ItemType}."));
Events.Inventory.ItemUseCompleted(use => Log.Debug($"Completed use of {use.ItemType}."));
Events.Firearm.ReloadCompleted(reload => Log.Debug("Reload completed."));
```

- Direct typed methods exist for every supported event (`Events.Player.RoleChanged`,
  `Events.Player.Healed`, `Events.Effect.EffectStateChanged`, `Events.Server.ConnectionOpened`,
  `Events.Server.ConnectionClosed`, `Events.Player.Handcuffed`, `Events.Communication.IntercomUsageStarted`,
  `Events.Effect.CustomEffectApplied`, `Events.Server.RoundStarted`, `Events.Firearm.FirearmAdsChanged`, ...).
- Item use is grouped under `Events.Inventory.ItemUseStarted/Activated/Completed/Cancelled`;
  reloads under `Events.Firearm.ReloadStarted/Completed/Cancelled`.
- On **Named**, `Events.Player.Joined` can deliver a live `Player` at the next safe
  owner phase if the same player is still present. It does not guarantee a playable
  role or free inventory slot. On Greenfield, the optional `Events.Player.JoinedSnapshot`
  notification carries identity data, not a live `Player`. Unload removes subscriptions.
- Higher priorities run first within one plugin; equal priorities keep registration
  order. Keep the returned `IDisposable` only to remove that one registration early
  from ordinary owner work, outside the event callback. Do not put a lifetime
  subscription in a local `using` inside `OnEnabled`: that disposes it when the method
  returns. The host clears subscriptions when it retires the plugin generation.
- There are no `On<Event>` virtual hooks, `Legacy*` delegates, `PluginNotifications`
  keys, generic `Events.Subscribe<T>` or flat `Events.ItemUseCompleted` /
  `Events.ReloadCompleted` aliases anymore. Rebuild plugins that used them.

### Staged decision events

Damage (and role-change, connection-opening and custom-effect application) are staged
decisions, not notifications. `Events.Player.Hurting` accepts `Action<BeforeDamageEvent>`
and an optional `priority`.

```csharp
Events.Player.Hurting(ev =>
{
    if (ev.IsAllowed && ev.Damage > 0) ev.Damage *= 0.5;
}, priority: 10);
```

Read the captured state and decide synchronously; do not keep the event args or call
live gameplay APIs from this handler. `Cancel()` and `IsAllowed = false` veto the
attempt. A throwing handler - or one leaving invalid state - loses only its own
changes, not earlier accepted decisions. Once accepted, cancellation is sticky;
setting `IsAllowed = true` cannot undo it. The example halves ordinary damage while
preserving zero and the host's instant-kill sentinel. God mode returns before the
damage hook: a protected hit never reaches `Hurting`.

## Choose a callback by what you need

| Need | Use | Contract |
|---|---|---|
| Observe ADS, pickups, drops or healing without live APIs | `Events.Firearm.FirearmAdsChanged`, `Events.Inventory.ItemPickedUp`, `Events.Inventory.ItemDropped`, `Events.Player.Healed` | Delivered by default on both Named and Greenfield. Read-only observation after the committed change. A pickup is a completed transfer, not every inventory insertion; a heal's `Amount` is the actual gain after clamping. |
| Observe item use, reload, round, warhead, effect/connection state, handcuff, intercom or custom-effect post events | Typed `Events.*` / grouped `Events.Inventory.ItemUse*`, `Events.Firearm.Reload*` | Named reference host delivers its supported events; Greenfield offers these cohorts only when the matching `SLFORGE_PRIVATE_*` flag is enabled on both sides (see [capability matrix](../docs/SLFORGE-CURRENT.md#5-host-capability-matrix)). |
| Read world state on current Greenfield | `Context.GameReads.ReadPlayerRoster()`, `Context.GameReads.CaptureMap()`, `Context.PlayerViews.TryGetEffectiveViewPosition(...)` | Owner work callbacks only (`OnServerReady`, `RunOnce`/`RunEvery`, `RunOnServerAsync`, `TryPostToOwner`); check `HasPlayerRoster` / `HasMap` first; reads during `OnEnabled` are rejected. Values are copied snapshots. |
| A live player or map mutation | `Events.Player.Joined`, `Player.List`, `player.Broadcast`, `player.Inventory`, `Server.Broadcast`, `Map.*`, custom items/effects, patches | **Named reference host only today.** Greenfield does not yet provide live-player resolution or mutating gameplay APIs. |
| Change or cancel pending damage | `Events.Player.Hurting` | Synchronous staged decision; Named always, Greenfield only with `SLFORGE_PRIVATE_BEFORE_DAMAGE=1`. |
| A reply to an admin or player command | `Commands.RegisterAdmin` / queued registrations | Named; Greenfield only with `SLFORGE_PRIVATE_GREENFIELD_COMMANDS=1`. Check arguments before queueing work. `TryPostToOwner` reports admission, **not** completion. On Greenfield use `ctx.TryGetScopedSenderIdentity` for a copied sender identity; `TryGetPlayer`/`TryPostForSender` resolve a live player and are Named-only. |

### Greenfield owner-scoped reads

When the Greenfield host offers roster and map reads, use them from owner work:

```csharp
public override void OnEnabled()
{
    var reads = Context.GameReads;
    if (!reads.HasPlayerRoster || !reads.HasMap)
        return; // Not offered, not an empty world.

    if (!TryPostToOwner(() =>
    {
        var roster = reads.ReadPlayerRoster();
        var map = reads.CaptureMap();
        Log.Info($"players={roster.Count} rooms={map.Rooms.Count} doors={map.Doors.Count}");
    }))
        Log.Warn("Snapshot work was not queued.");
}
```

Direct reads in `OnEnabled` are rejected. If delivered, the callback runs in an
admitted owner scope. Keep copied values, not assumptions that their entities are still live:
`CaptureMap()` reads the facility lists consecutively, not as one atomic world state,
and their Named-style mutators are unavailable on Greenfield.

For a **player-issued** Greenfield command, register a queued handler in `OnEnabled`
when the server enables `SLFORGE_PRIVATE_GREENFIELD_COMMANDS=1`:

```csharp
Commands.RegisterQueuedAdmin("checksender", AdminPermission.GameplayData, command =>
{
    if (!command.TryGetScopedSenderIdentity(out var sender))
        return; // No player, no offered resolver, or that incarnation is gone.

    Log.Info($"Current sender has handle {sender.Handle}.");
});
```

The setting enables dispatch, not extra permissions. "Queued." acknowledges admission;
it does not promise execution. A later owner callback checks the same incarnation,
and generation retirement cancels pending work. Copied identity is not a live player:
use these scoped reads rather than `GetPlayer()` or `TryPostForSender` on Greenfield.

Existing verification: the [scoped read witness](tests/ScopedReadWitness/ScopedReadWitness.cs)
and its [installed Rust case](../crates/slrusted/src/slforge/tests/public_api/scoped_game_reads_fixture.rs)
check actual roster/map reads and activation-time refusal. The
[command witness](tests/CommandPhaseWitness/CommandPhaseWitness.cs) and its
[installed Greenfield cases](../crates/slrusted/src/slforge/tests/public_api/command_queue_fixture.rs)
check permission, deferred execution, reconnect and retirement. These fixtures
do not establish live mutation support.

### Named live API notes (reference host)

On the Named reference host, typed handlers can observe live gameplay; for example
`player.Role.Read()` returns several role fields in one host read, and
`Player.Get(int)` takes a **player ID**, not a connection. With `Player.Get(text)`, a
numeric player ID takes precedence over a unique exact nickname, then a unique prefix
(case-insensitive). `Get` throws on failure; prefer `Player.Find` (nullable) or
`Player.TryGet` for user input. An empty query has no match. Read `Player.List` once
per loop; listings include the host and may include players who are not yet
authenticated or ready, but omit dummies. `player.Heal(amount)` / `player.Damage(amount)`
are gameplay operations, not direct `player.Health = value` assignment; `Damage`
reports whether the target died. `Server.Broadcast("Round starts soon", 5)` or
`Server.TryBroadcast` reaches everyone; `Server.Players` takes the same snapshot as
`Player.List` and `Server.PlayerCount` is **not** the number of active players.
Remember that these APIs are unavailable on the current Greenfield host.

## Examples and test fixtures

[AimCounterPlugin](examples/AimCounterPlugin) is the minimal typed-only example and
the only checked-in example that works on default Greenfield offers.
[HelloPlugin](examples/HelloPlugin) and
[RoundHooksPlugin](examples/RoundHooksPlugin) are typed-only examples that exercise the
Named reference host's live gameplay APIs (`Player.List`, broadcasts, role reads,
inventory, commands). They compile against the current SDK, but the live calls
require Named (and some event cohorts require matching Greenfield-style flags only
where applicable); `RoundHooksPlugin` defers its live broadcast with `TryPostToOwner`.

These test fixtures are **Named reference test plugins**, not a production bundle or a
Greenfield bundle. The [managed fixture](tests/run-public-api.ps1) gives each entry
type its own `apiVersion: 2` manifest. Its short log files are test receipts, not an
instruction to perform file I/O on the game thread.

| C# source | What to adapt |
|---|---|
| [WelcomePlugin](tests/FixturePlugin/WelcomePlugin.cs) | Register a typed join subscription, send a personal broadcast and add a medkit for a living player. |
| [DamageModifier](tests/FixturePlugin/DamageModifier.cs) | Read `ev.Player.Role.Type`; cancel the fixture value 99, halve ordinary damage for Scientists. |
| [MedicalInjector](tests/FixturePlugin/MedicalInjector.cs) | Derive `CustomItem`, set `Id`, `Name` and a vanilla `Appearance`. Use `OnServerReady(() => CustomItems.Register<MedicalInjector>())`. Give `player.Inventory.Add<MedicalInjector>("dose:7")`. Read `ev.State` in `OnUsed`, not mutable fields shared by the definition. |
| [Bleeding](tests/FixturePlugin/Bleeding.cs) | Derive `CustomEffect` with a stable `Id` and `TickInterval`. Register with `CustomEffects.Register<Bleeding>()` inside `OnServerReady`. `OnItemUsed<MedicalInjector>` calls `ev.Player.Effects.Apply<Bleeding>(duration: 1.25f, intensity: 2)` independently of the dose. The plugin decides what a tick does. |
| [AdminCommands](tests/FixturePlugin/AdminCommands.cs) | Register `rp-notice` and alias `rp-msg` with `AdminPermission.Broadcasting`. Validate `command.Args` and queue only the live broadcast. |
| [WorldInteraction](tests/FixturePlugin/WorldInteraction.cs) | Read `Map.Doors`, `Map.Rooms` and `Map.Pickups`. Resolve a door's optional assigned room, spawn a pickup and destroy only that pickup. These collections are snapshots. |

For a custom item or effect give the class a public parameterless constructor and keep
its ID stable and unique. A consumed item's state is captured before removal. Each
effect application creates a separate stack with its own behavior object. Use
`player.Effects.Has<Bleeding>()` to check for any, `Remove<Bleeding>()` to remove
**all** matching stacks, or keep the returned instance to remove one. Use
`TryGetPlayer` in `OnRemoved`; the player and live effect state may be gone. These
callbacks run on a bounded queue. If the stack expires before its first delivery, no
behavior starts. For a started stack, a final tick can coincide with expiry: use the
captured `Intensity`, not live `State`. Manual removal or a role change invalidates
pending ticks. No custom client ID or asset is created. Custom content and its hooks
are currently Named-only.

The standalone [Owned scene prop](examples/OwnedScenePropPlugin) sample places one
noncolliding primitive on the owner thread and cleans it up on scene replacement or
plugin reload; its `AdminToys` APIs are Named-only.
[ScopedReadWitness](tests/ScopedReadWitness) is a typed-only Greenfield fixture for
owner-scoped roster and map reads.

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

Rust is opt-in and statically linked, not a second DLL loader, and is independent of
the managed `plugin.json` manifest version. The
[host fixture](../crates/sl-game/tests/custom_items.rs) shows where to load
plugins, drain pending callbacks at a safe owner boundary, and unload them
while the session still exists. Do not copy this host plumbing into each plugin.
Use `cx.on_hurting` for staged decisions and `cx.custom_item` / `cx.custom_effect`
for registration against the same authoritative registries used by C#.

## Background work and owner-thread rules

Keep the normal callback synchronous and run on the owner thread. For slow external
computation, copy only the values you need, observe `LifetimeToken` and work
off-thread. Await `RunOnServerAsync` **from the worker** to apply a result after
checking that the target still exists. Do not retarget a replacement player by name or
connection. After an incomplete `await` you are not back in an owner callback. Do not
block the owner with `.Wait()` or `.Result`. The owner queue is bounded (64 pending)
and unload cancels pending work; handle rejection and cancellation.

On retirement the host stops owner work and cancels `LifetimeToken` before
`OnDisabled`, then clears generation-owned subscriptions, commands and content
registrations even if `OnDisabled` throws. `OnDisabled` should release only
plugin-owned external resources and be safe after a partial `OnEnabled`.

For the full capability matrix, Greenfield event cohort flags, staged-event rules,
and verification evidence levels, use the
[current alpha contract](../docs/SLFORGE-CURRENT.md). For historical native ABI and
modules detail, see [the long-form reference](../docs/SLFORGE.md). Native tables and
raw handles are for the host, not ordinary plugins.
[Validation status](../STATUS.md) separates SDK checks from server round trips and
original-client QA.
