# Write a plugin: count aim starts

[AimCounterPlugin.cs](AimCounterPlugin.cs) is a complete example entry type. Open it first. It counts a firearm entering aim mode, not every update and not the transition out of aim mode.

## Create and install

1. Open [AimCounterPlugin.csproj](AimCounterPlugin.csproj). In the configured developer shell, `SLForgeSdkAssembly` is the full path to the matching SDK DLL and `SLForgeInstalledTargets` is the installed ManifestTool directory. The checked-in project already has the source and imports the standard [embedded targets](../../SLForge.ManifestTool/SLForge.EmbeddedManifest.targets); no project edit is needed for this example.
2. A normal build of that project requests ID `example.aim-counter` and entry type `Example.AimCounterPlugin`. Both values are set in one place in the project. Its SDK reference is not private-copied; the manifest is embedded during the build. Do not maintain a second JSON.
3. On a server configured for this experimental embedded format, deploy the resulting plugin DLL into `Plugins/`. A library that the plugin actually needs goes into `Dependencies/`, not beside the plugin as another candidate. The example needs no private library. The server supplies the SDK: do not ship a private copy.

This directory is source, not a built distribution. The same file is linked by the existing SDK test project. The example uses the experimental SDK; compatibility with an old installed SDK is not implied.

## Read the source

The public entry point is [`Plugin.OnEnabled` and `Plugin.Events`](../../SLForge.SDK/Plugin/Plugin.cs). `Events.FirearmAdsChanged` registers a normal C# method as a typed subscription. The method receives a [copied gameplay payload](../../SLForge.SDK/Events/FirearmAdsChangedEvent.cs), not a mutable game object. Registering a handler does not itself call it. Higher priority runs first; ties keep registration order.

The subscription belongs to this plugin generation. The example does **not** store or dispose its returned `IDisposable`: the host retires it at unload. Do not write `using var subscription = ...` inside `OnEnabled` for a generation-lifetime handler; that would unsubscribe when the method returned. Keep the token only when a feature must stop early.

## Generation lifetime and cleanup

The reload behavior below applies to Named. Greenfield's operator interface
currently exposes status and costs, not hot load/reload/unload commands.

Named prepares the replacement before retiring the current generation. A fresh instance starts with `AimStarts == 0`. Events from the replacement do not continue incrementing the old instance. Failure during preparation keeps the current generation live; failure during activation can reactivate the previous **code**, not its old counters or other in-memory state.

During normal retirement, pending owner work is stopped and `LifetimeToken` is cancelled before `OnDisabled`. The host clears generation-owned SDK registrations even if the hook throws. The example needs no hook. Override it to release **your** resources: file handles, subscriptions to third-party or static publishers, or anything else that can retain the old instance. Make that cleanup safe even if `OnEnabled` finished only partway. Cancel external work with `LifetimeToken`; cancellation is cooperative and does not kill a running thread. The loader requests unloading of the collectible context; that is not proof it has already been collected.
