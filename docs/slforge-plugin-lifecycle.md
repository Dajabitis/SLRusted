# Managed plugins

Build the SDK and host using .NET 8:

```powershell
dotnet build slforge/SLForge.Host/SLForge.Host.csproj -c Release
cargo build --release -p slrusted
powershell -NoProfile -File slforge/tests/run-integration.ps1
```

Set the optional `slrusted.toml` section:

```toml
[slforge]
enabled = true
host = "slforge/SLForge.Host/bin/Release/net8.0/SLForge.Host.dll"
plugins = "plugins"
event_timeout_ms = 25
lifecycle_timeout_ms = 3000
```

Each child directory under `plugins` with a `plugin.json` is loaded in directory order. Its
manifest names `id`, `entryAssembly`, `entryType`, and `apiVersion` (currently `1`). The entry
type derives from `SLForge.SDK.Plugin`, implements `OnEnabled` and `OnDisabled`, and may
override `OnPlayerAdded`, `OnPlayerJoined`, `OnPlayerLeaving` and `OnBeforeDamage`. See
`slforge/tests/FixturePlugin` for a separately built example. The DLL and its dependencies
belong beside the manifest; do not copy game DLLs into this repository.

Server console commands `slforge list`, `slforge load <directory>`, `slforge reload <id>`,
and `slforge unload <id>` use
the lifecycle deadline. Shutdown disables loaded plugins. An enable failure attempts disable;
duplicate IDs and incompatible SDK versions are rejected. Load contexts are collectible, but
requesting unload does not prove collection or stop plugin-owned threads. A host that never
responds is retired, not forcibly terminated. The integration is experimental and disabled by
default; changing its configuration takes effect after a server restart. The `load` argument is
a single direct child directory name without spaces, relative to the configured plugin root.
