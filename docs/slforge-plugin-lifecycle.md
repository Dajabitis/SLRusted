# Standalone host experiment

Build and exercise the prototype on a machine with the .NET 8 SDK:

```powershell
dotnet build slforge/SLForge.Host/SLForge.Host.csproj
dotnet build slforge/tests/FixturePlugin/FixturePlugin.csproj
python -I slforge/tests/host_smoke.py
```

The test copies its independently built DLL to a temporary directory and drives `load`,
`list`, `unload`, reload and `shutdown`. A plugin directory contains `plugin.json` with
`id`, `entryAssembly`, `entryType` and `apiVersion` (currently `1`). The entry type derives
from `SLForge.SDK.Plugin` and implements `OnEnabled` and `OnDisabled`. Each loaded plugin
uses a collectible assembly load context; its SDK type identity is shared with the host.

Disable is called before requesting context unload; a disable exception still requests unload.
Shutdown or EOF disables loaded plugins. Enable failures attempt disable and request unload.
Duplicate IDs and incompatible API versions are rejected. No guarantee of completed garbage
collection or stopping plugin-owned threads is made. The caller must impose a process timeout.
Do not put this host in production: SLRusted does not launch or communicate with it yet.
