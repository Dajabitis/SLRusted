# Owned scene prop (C#)

This opt-in SLForge example places one public, visible-only primitive beside a
living Remote Admin caller. The prop is an authoritative server admin toy
without a collision body; it is not a private visual, a Unity object, or a
logical `SceneObject`. The source uses the current SDK's public `AdminToys`
primitive operations. Use a matching Greenfield host and game build.

## Run locally

From the repository root, build against the matching SDK and .NET 10:

```powershell
dotnet build slforge/examples/OwnedScenePropPlugin/OwnedScenePropPlugin.csproj -c Release
```

With a matching local Host/SDK/server, put the resulting
`bin/Release/net10.0/OwnedScenePropPlugin.dll` and this folder's `plugin.json`
in `<AppData>/SLForge/plugins/<port>/OwnedScenePropPlugin/`. Follow the
[installation guide](../../../docs/SLFORGE-GREENFIELD-CUTOVER.md#installed-host)
for host setup. On the local server, use `slforge load OwnedScenePropPlugin`
if it isn't already loaded. Reload with `slforge reload example.owned-scene-prop`.
The manifest `apiVersion` is 2, not the native ABI number.

From a living player with the existing `FacilityManagement` permission, use
`owned-scene-prop place` and `owned-scene-prop remove` in Remote Admin. The
immediate response only confirms queue admission. The plugin log reports when
the live operation succeeds or is rejected. The toy is shared by the plugin,
not a separate toy per administrator.

## Ownership and cleanup

- The command handler queues work; only the owner callback reads the player
  or mutates the world. `TryPostForSender` resolves the same player incarnation
  there. No worker thread, pointer, raw net ID or delayed timer is required.
- The round-restart request drops the old managed scene state before replacement
  and invalidates queued requests. The completed restart opens a new slot.
  The server removes the old scene's admin toys itself. Neither event tries
  to destroy an old handle against a new scene.
- Explicit removal targets only the saved generational handle. If the host
  refuses it (for example if an operator already removed it elsewhere), the
  sample doesn't retry by ID or place another toy until the next round or
  plugin reload. On a normal live unload/reload, the host stops pending owner
  work and sweeps objects tracked under that plugin generation.
- The comparable native Rust path is
  [`Game::spawn_primitive`](../../../crates/sl-game/src/slforge_sdk.rs):
  lend the owner callback its short-lived `Game<'_>` and spawn under the
  plugin's active scope so the runtime tracks cleanup on retirement. The
  Rust function returns a net ID, not the managed `AdminToy`; don't retain
  or use it across scenes.

For a local acceptance pass: place twice (one cube), remove twice (zero cubes),
place and restart the facility (no old cube; a new request can place one),
then reload the plugin while the cube exists (old cube gone; the next request
places one). If two stock clients are available, both should see the public
toy and walk through it. This is a sample acceptance checklist, not evidence
that original-client rendering was tested.
