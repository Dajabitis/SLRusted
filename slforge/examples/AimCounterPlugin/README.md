# Write a plugin: count aim starts

[AimCounterPlugin.cs](AimCounterPlugin.cs) is a complete example entry type. Open it first. It counts a firearm entering aim mode, not every update and not the transition out of aim mode.

## Create and install

1. Use a project targeting the matching SLForge SDK. For embedded packaging, start from [the embedded project template](../../SLForge.ManifestTool/templates/EmbeddedPlugin.csproj.example), reference the matching SDK, and point the template's import at the installed ManifestTool targets. Put the example source in the project.
2. Set `SLForgePluginId` to `example.aim-counter` and `SLForgePluginEntryType` to `Example.AimCounterPlugin`. The ID belongs in the manifest settings, not in the C# class or DLL file name. The template embeds the manifest; do not maintain a second JSON.
3. On a server configured for this experimental embedded format, deploy the resulting plugin DLL into `Plugins/`. A library that the plugin actually needs goes into `Dependencies/`, not beside the plugin as another candidate. The example needs no private library. The server supplies the SDK: do not ship a private copy.

This directory is source, not a built distribution. The same file is linked by the existing SDK test project. The example uses the experimental SDK; compatibility with an old installed SDK is not implied.

## Read the source

The public entry point is [`Plugin.OnEnabled` and `Plugin.Events`](../../SLForge.SDK/Plugin/Plugin.cs). `Events.Subscribe` takes a [typed SDK notification](../../SLForge.SDK/Events/PluginNotifications.cs) and a normal C# method. The method receives a [copied gameplay payload](../../SLForge.SDK/Events/FirearmAdsChangedEvent.cs), not a mutable game object. Registering a handler does not itself call it. Higher priority runs first; ties keep registration order.

The subscription belongs to this plugin generation. The example does **not** store or dispose its returned `IDisposable`: the host retires it at unload. Do not write `using var subscription = ...` inside `OnEnabled` for a generation-lifetime handler; that would unsubscribe when the method returned. Keep the token only when a feature must stop early. Use either a named subscription or its keyed equivalent for a particular handler, not both.

## Reload and cleanup

The host prepares the replacement before retiring the current generation. A fresh instance starts with `AimStarts == 0`. Events from the replacement do not continue incrementing the old instance. Failure during preparation keeps the current generation live; failure during activation can reactivate the previous **code**, not its old counters or other in-memory state.

During normal retirement, pending owner work is stopped and `LifetimeToken` is cancelled before `OnDisabled`. The host clears generation-owned SDK registrations even if the hook throws. The example needs no hook. Override it to release **your** resources: file handles, subscriptions to third-party or static publishers, or anything else that can retain the old instance. Make that cleanup safe even if `OnEnabled` finished only partway. Cancel external work with `LifetimeToken`; cancellation is cooperative and does not kill a running thread. The loader requests unloading of the collectible context; that is not proof it has already been collected.
