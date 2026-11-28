# SLForge managed plugin lifecycle

SLForge loads managed plugins in-process through `nethost`/hostfxr. It is opt-in and disabled by
default.

## Build

```powershell
dotnet build slforge/SLForge.SDK/SLForge.SDK.csproj -c Release
dotnet build slforge/SLForge.InProcess/SLForge.InProcess.csproj -c Release
cargo build --release -p slrusted
```

For generated native service SDKs:

```powershell
cargo run -p slforge-modules --bin slforge-export -- target/slforge-generated slforge/SLForge.SDK/SLForge.SDK.csproj
```

## Configuration

`slrusted.toml`:

```toml
[slforge]
enabled = true
host = "slforge/SLForge.InProcess/bin/Release/net8.0/SLForge.InProcess.dll"
nethost = "nethost.dll" # or libnethost.so on Linux
plugins = "plugins"
```

`host` points to `SLForge.InProcess.dll`. `nethost` points to the platform `nethost` library.
`plugins` is a directory containing plugin subdirectories.

## Plugin layout

Each direct child directory under `plugins` with `plugin.json` is discovered on startup. Discovery
order is directory-name order; load providers before consumers.

`plugin.json` fields:

- `id` - unique plugin ID.
- `entryAssembly` - assembly file name inside the plugin directory.
- `entryType` - type deriving from `SLForge.SDK.Plugin`.
- `apiVersion` - currently `1`.
- `dependencies` - optional array of plugin IDs that must already be loaded.
- `sharedAssemblies` - optional array of contract DLL file names loaded in the default context.

The entry type may derive from `SLForge.SDK.SLForgeModule` to register managed services during
startup. Shared contract assemblies must have identical identity and bytes across plugins; they
are not unloaded separately.

## Commands

Server console:

```text
slforge list
slforge load <directory>
slforge reload <id>
slforge unload <id>
```

`load` accepts a single direct child directory name under the configured plugin root.

## Behavior and limits

- Plugin callbacks run synchronously on the server thread.
- Lifecycle operations are rejected during callback dispatch.
- Plugin exceptions are caught and logged; a throwing handler does not unload the host.
- `BeforeDamage` and `ConnectionOpening` can mutate/cancel event data through the ABI.
- Game API calls are available only in contexts where Rust has explicitly enabled them; during
  `BeforeDamage` reentrancy, game API calls are rejected.
- Unload removes the plugin from dispatch and requests collectible ALC unload. Collection is not
  guaranteed if managed references remain.
- The host is trusted code, not a sandbox. No timeout can safely interrupt arbitrary in-process
  managed code.
