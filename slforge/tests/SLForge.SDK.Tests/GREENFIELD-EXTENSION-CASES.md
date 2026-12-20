# SDK extension casebook

These are source comparisons, not compatibility, runtime, or performance receipts. Physical Git additions/deletions include comments and blank lines. An exact handwritten addition in one component is not a measured total saving for the entire stack.

## Add an ordinary notification: committed firearm ADS

**Original route (`0a1acc6b`).** The change introduced a committed aim-state event. It did not introduce, or change, weapon behavior. Production-side and test lines inside one Rust source file are separated below.

| File | Real additions | Responsibility |
| --- | ---: | --- |
| `crates/slforge-inprocess/src/production.rs` | 15 | Register and route the Rust event. |
| `crates/slforge-inprocess/src/production/firearm_ads_event.rs` | 64 | 45 production lines before the test section; 19 test lines starting at `#[cfg(test)]`. |
| `slforge/SLForge.InProcess/FirearmAdsBridge.cs` | 65 | C# wire layout/validation, native entry, per-plugin dispatch and errors/timing. `PluginManager` changed in this partial file. |
| `slforge/SLForge.SDK/Events/FirearmAdsChangedEvent.cs` | 19 | Public gameplay payload and ownership contract. |
| `slforge/SLForge.SDK/Events/PluginEvents.cs` | 14 | Subscription, event field, Has/Dispatch and cleanup wiring. |
| `slforge/SLForge.SDK/Plugin/Plugin.cs` | 6 | Host-facing Has/Dispatch forwarders. |
| `slforge/tests/SLForge.SDK.Tests/FirearmAdsEventTests.cs`, `Program.cs` | 29 + 7 | Fixture and selector. |

**New managed extension seam (`02b4adc4`, completed catalog closure `b01d28e6`).** The existing 19-line gameplay payload is reused verbatim. The ADS-specific declaration in `PluginNotifications.cs` is **three physical lines** including its public XML summary. One constructor assignment in `PluginEvents.cs` changed to bind the **existing** named ADS channel at the **same** retirement position. This migration line is not necessary for a genuinely new event without an existing named channel. ADS deliberately does not publish native mask changes, unlike ShotFired. Its identifier is a typed key, not the payload type, diagnostic string, DLL name or Rust wire number.

The trusted game adapter can use `plugin.HasSubscribers(PluginNotifications.FirearmAdsChanged)`, build a payload only if needed, and call `plugin.PublishNotification(PluginNotifications.FirearmAdsChanged, payload)`. The plugin receives the event through [the example](../../examples/AimCounterPlugin/AimCounterPlugin.cs). There is **no ADS-specific change** to plugin discovery, DLL loading, dependency resolution, generation counters or registration clearing. The two generic SDK methods and the catalog lifetime check are one-time shared costs, not free and not charged again to each new event. Legacy named registration uses the very same channel, so priority and retirement do not depend on which spelling registered a handler.

For a **genuinely new** event, write and document its domain payload and one typed declaration, and add real Rust gameplay observation and managed/native conversion in the game layer. Neither the declaration nor the generated table proves that a game emits the event, that its payload is valid, or that its zero-subscriber path is cheap. Staged decisions, commands and policy callbacks do not use this notification route.

On the parallel narrow-wire design, `d2dcd1ec` actually changes **one** `experiments/greenfield-wire/wire.json` file (+12/−1 physical lines) to declare the optional ADS callback and its eight scalar fields. Outputs and domain behavior are not counted as handwritten savings. The common emitter in `f66c80d3` itself has 174 handwritten lines; handwritten tables remain a valid comparator. No generated output was used or measured in this SDK work.

## Add a native-backed public read: effective view position

Open [`Movement.TryGetEffectiveViewPosition`](../../SLForge.SDK/Features/Players/Movement.cs). It copies a role/view target position into a standard `System.Numerics.Vector3`; it does not expose a borrowed pointer or Unity camera. The call belongs on the permitted owner-command phase, not in an arbitrary event callback. Missing capability or stale/unready viewer returns `false` and default output. A wrong execution context or unexpected native error must not be silently translated to `false`.

| Existing implementation (`4cb18d2c`) | Actual additions |
| --- | ---: |
| Public domain facade, `SLForge.SDK/Features/Players/Movement.cs` | 13 |
| Native table and domain translation, `SLForge.SDK/Native/PlayerViewApi.cs` | 54 |
| Two lifecycle reset sites, `SLForge.SDK/Native/Game.cs` | 2 |
| Managed host binding, `SLForge.InProcess/EntryPoint.cs` | 14 |

Outside that C# table, the same commit changes Rust session logic, read admission, the owner implementation, the Rust binding and fixtures. Its new code is not all FFI boilerplate. In the new wire candidate `70f3d28b`, `wire.json` changes by **+12/−1** in one authored file for `EntityHandle`, `Vec3f` and the optional read. The owner still must enforce identity, readiness, scheduling and errors. The C# side still needs the two-line public method body and its useful documentation. Its source-backed generic table reader checks extents before copying; a missing optional slot must not be dereferenced.

**Not implemented in this SDK checkout:** connecting `Movement` to that instance-owned table instead of the current static `SlForgeGame` binding. The production facade still calls the existing integration. The expected cross-language snapshots (`90213951`) explicitly contain `delegate* unmanaged[Cdecl]<nint, EntityHandle, Vec3f*, int>`. A checked-in expected file and a successful wire declaration alone are not a working public API. The target is to carry one game-instance read context through its player handles, never through plugin lifetime globals, and bind/release it with the game adapter. No honest total new end-to-end LOC, binary compatibility, or latency result is available yet.

## Lifetime and verification

- The [22-line author example](../../examples/AimCounterPlugin/AimCounterPlugin.cs) uses ordinary C# methods and `IDisposable`-backed subscriptions. No attributes, event strings, global publisher, private timer or manual cleanup framework are required.
- Current host paths are `PluginManager.Activate/UnloadCore/Reload` and `PluginManager.ReloadEmbedded` (in `PluginManager.Embedded.cs`). Assembly/type preparation precedes deactivation. Failed preparation leaves the old instance active. Failed activation may create a **new** instance of old code; application state is not copied.
- Normal unload removes the instance from the active set, stops owner work, cancels the plugin lifetime, calls `OnDisabled`, clears SDK/native resources and requests ALC unloading. The SDK cannot release an externally held token, global publisher subscription or static reference owned by plugin code.
- `DeclaredNotificationTests` uses the real example class for old/neighbor/new SDK generations, both ADS spellings, and a late declaration that must fail before addressing any array slot. Its manual SDK lifecycle calls are **not** a manifest-loading, native-host, or ALC collection test. The separate integrated gate must load the actual plugin DLL, reload it and corroborate old-context collection.
- The SDK-only fixture and the real packaged plugin are distinct scopes. Their measured results are identified below.

## Read a player's position without a process-global game API

A plugin uses its own context. The entity handle belongs to that game instance; a connection ID is not a substitute for its ID and generation.

```csharp
if (Context.PlayerViews.TryGetEffectiveViewPosition(playerHandle, out var position))
{
    // Use this copied System.Numerics.Vector3 while processing the owner's event.
}
```

The public surface is [PlayerViews](../../SLForge.SDK/Features/Players/PlayerViews.cs) and [IModuleContext.PlayerViews](../../SLForge.SDK/Plugin/Services.cs). A host without the optional slot returns `false` and a zero vector. A missing, stale or unready **player** also returns `false`; a stale **plugin generation**, a retired host, use on the wrong thread or outside the native read permit is an error. Catching all exceptions as “no position” would erase this distinction.

The trusted host constructs one [game-scoped service binding](../../greenfield/SLForge.Host.Game/NativeGameServices.cs) during startup. It copies a validated typed table, retains an opaque numeric game identity (not a pointer to a world), and supplies each plugin with its lifetime token. A supported read uses one cached managed delegate per game, one typed Cdecl call, two scalar handle fields and a temporary vector; it publishes coordinates only on status 0. No heap allocation is apparent on a successful call, which is not a benchmark claim. New calls are rejected before release via `GameHost.RevokeNativeReads()`; the native issuer must keep the callback code and token valid until that returns. A failed shutdown cannot be treated as permission to release them.

This host deliberately refuses mixed legacy-global native registrations in the same SDK component context: its lifecycle does not implement legacy native unregister for those registrations. A second isolated test component and no-socket domain fixture do not establish safe coexistence with legacy globals in one instance.

## Verified scopes

* `da77935d` on Windows: typed notification 17/17 and diagnostics 4/4. The standalone sample built with the same SDK bytes; the output was a single 5,120-byte plugin DLL, SHA-256 `082adac53b21f2acf05472fe9a0adaa8fe3c378344773b6e9db1c34a43ca2cd5`. Generation-specific SDK cleanup was not assumed from the build.
* `eb664677` on Windows: that exact package was admitted by embedded manifest, a mismatched alias was rejected before opening a context, and the plugin received ADS notifications. Reload changed generation 1 to 3 while neighbor 2 remained live. Both sample contexts and the neighbor's context were observed collected after their respective retirements. No game server, runtime security isolation or native unregister ACK was tested.
* The new read path is separate from those results. `--scoped-native-read-semantics` is a controlled interface test; actual Rust gameplay needs the no-socket domain fixture, a real issued game token, live Ready registry, original role state and the public plugin call. No timing from the previous SDK or package test measures read performance.
