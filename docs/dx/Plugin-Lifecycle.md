# Plugin lifecycle

> **Evidence.** IMPLEMENTED contracts read from
> [`Plugin.cs`](../../slforge/SLForge.SDK/Plugin/Plugin.cs) and the managed host's
> [`ManagedNotificationSession.cs`](../../slforge/greenfield/SLForge.Host.Game/Runtime/ManagedNotificationSession.cs).
> The sequence below is STATIC VERIFIED only. The managed plugin host is not
> RUNTIME VERIFIED or ACCEPTED by this DX work.

A managed plugin is one instance of a type that derives from
`SLForge.SDK.Plugin.Plugin`. The host creates one instance for each **generation**
(a load). Reloading creates a new instance and generation; the old generation is
retired first. Lifecycle calls are serial, and all plugin callbacks run on the
server owner thread.

## Entry requirements

The host resolves the manifest's `entryType` from `entryAssembly` and requires:

- the type derives from `SLForge.SDK.Plugin.Plugin`;
- it is not abstract and has no unbound generic parameters;
- it has a public parameterless constructor;
- `entryType` is the CLR type name, including the namespace (for example
  `MyPlugin.MyPluginEntry`), not the assembly or file name.

The package layout and `plugin.json` fields are covered in
[Packaging](Packaging.md). The ID, configuration directory and data directory
are assigned by the host before enabling; before that point `Id` is empty and
`Context` throws
`InvalidOperationException("Plugin is not activated yet; ...")`.

## Choose your base class

| Base | Enable hook | Use when |
|---|---|---|
| `Plugin` | `public override void OnEnabled()` | You need full control or have no typed config. |
| `Plugin<TConfig>` | `protected abstract void OnPluginEnabled()` | You want typed JSON config loaded before your setup. `OnEnabled` is sealed and loads `Config` first. |
| `SLForgeModule : Plugin` | `public abstract void OnRegister(IModuleContext)` | You contribute services through the module context; `OnEnabled`/`OnDisabled` are sealed and delegate to register/unregister. |

`Plugin` and `Plugin<TConfig>` can override `OnDisabled`. `SLForgeModule` must
use its cleanup hook, `public virtual void OnUnregister()`; its `OnDisabled` is
sealed. The module context exposes `Services` and the plugin event/command
surfaces; see the SDK source for members beyond the core path.

## Enable sequence

For a generation that activates successfully, the host:

1. resolves and instantiates the entry type, then assigns `Id`,
   `ConfigurationDirectory` and `DataDirectory`;
2. attaches the module context;
3. invokes `OnEnabled()` (for `Plugin<TConfig>`: loads `Config`, then invokes
   `OnPluginEnabled()`);
4. marks the generation active and lets owner work drain.

Register event subscriptions, commands and any content **during enable** (or
later from owner-thread callbacks). A retired generation must not register new
work; the binding rejects registrations from inactive owners.

If enabling throws, the generation is not marked active. Because enable was
entered, retirement still runs `OnDisabled` even though setup was partial.
Write `OnDisabled` so it tolerates a half-completed `OnEnabled`.

## Disable and retirement

On unload or before a reload, the host retires the generation in this order:

1. stop the generation's owner work (the queue rejects further work);
2. cancel `LifetimeToken`;
3. call `OnDisabled()`;
4. clear generation-owned event subscriptions, commands, custom items, custom
   effects and tracked scene content, even if `OnDisabled` throws.

`OnDisabled` is therefore the right place to release **your own** resources:
files, timers you created yourself, non-SDK objects. You do not have to
manually unsubscribe SDK `Events.*` subscriptions or unregister `Commands.*`
entries for correctness — the generation owns them — but doing so explicitly is
fine and is required only for early unsubscription.

Do not start new SDK work from `OnDisabled`: the lifetime is already cancelled
and the owner queue is stopping. Logging is still available.

Cancellation of `LifetimeToken` may run callbacks that throw. The host logs those
failures and continues generation cleanup; a misbehaving callback must not stop
the retirement.

## Reload and unload

Operator commands from the plugin quickstart (`slforge load`, `slforge reload`,
`slforge unload`) act on the loaded plugin by ID or leaf name. Reload is a
retirement of the old generation followed by a new generation and instance.

Consequences to design for:

- A reload re-reads configuration. In-memory state on the old instance is lost.
- The same plugin ID can be reused by a new generation; it does not inherit old
  subscriptions or old owner-queue work.
- Work queued for the old generation is discarded; a callback that already
  started may finish.
- Unload cancels pending work and the lifetime. After unload, callbacks that
  were scheduled for that generation must not run.

## A minimal entry point

This is the structure used by
[`examples/RoundHooksPlugin`](../../slforge/examples/RoundHooksPlugin/RoundHooksPlugin.cs):

```csharp
using SLForge.SDK.Plugin;

namespace RoundHooks;

public sealed class RoundHooksPlugin : Plugin
{
    public override void OnEnabled()
    {
        Events.Server.RoundStarted(_ => Log.Info("Round started."));
        Events.Player.Died(_ => Log.Info("A player died."));
        Commands.Register("rounddeaths", _ => "See server log.");
    }

    public override void OnDisabled()
    {
        // Release resources you created yourself. The host owns SDK
        // subscriptions and command registrations for this generation.
    }
}
```

The typed-config variant uses `Plugin<TConfig>` and overrides
`OnPluginEnabled`; see [Configuration](Configuration.md).

## Operator-visible facts

- `Log` prefixes messages with the plugin ID (`[SLForge:<id>]`) and writes to
  the server error log. Messages are truncated to 4096 characters.
- `Id`, `Name`, `Description`, `Author` and `Version` are read by the host for
  listing. `Name` defaults to the entry assembly name, `Author` to the assembly
  company, and `Version` to the assembly version.
- `SLForge` is disabled by default in the host configuration. Enabling it or
  changing its settings requires a server restart; plugin load/reload/unload is
  an operator action on the running server. See the
  [plugin quickstart](../../slforge/README.md).

## Related

- [Events](Events.md) — when handlers run and how they are retired.
- [Scheduling](Scheduling.md) — timers and owner work that depend on the lifetime.
- [Thread Safety](Thread-Safety.md) — the owner-thread rules behind these steps.
