# SLRusted server archive: installation checklist

This archive contains the native server executable, the matching SLForge managed
runtime, example configuration, launcher, notices and release metadata. It is not
evidence that a specific game version has passed installed acceptance.

1. Choose the archive for your operating system and x86-64 architecture. Compare
   its SHA-256, source commit, target and build method with the accompanying
   release manifest. An explicitly unverified binary is not a qualified release.
2. Extract into a fresh directory. Review the included example configuration and
   copy it to a local configuration file. Supply the matching, complete trusted
   local game data listed in REQUIRED-LOCAL-FILES.txt. The archive intentionally
   does not distribute proprietary game data or local configuration. Do not mix
   versions, use partial extraction output as full data, or substitute guessed
   metadata. Stop if the matching data is unavailable or validation fails.
3. For local checks, keep the example loopback-only configuration, Central
   Server disabled, and public listing disabled. Use the included platform launcher only after all
   prerequisites are satisfied, and stop the server normally before reusing its
   working directory. Running a binary or getting a successful version response
   does not establish original-client or full gameplay acceptance.

## Included SLForge managed runtime

The archive embeds the matching managed payload under `slforge/`:
`slforge/host/SLForge.Host.Game.dll`, `SLForge.SDK.dll`, `SLForge.Host.Loader.dll`,
`SLForge.Host.Packages.dll`, the managed dependency and runtime configuration
files, and the platform x86-64 nethost library (`slforge/nethost.dll` on Windows,
`slforge/libnethost.so` on Linux). The example configuration enables the host
with relative paths. This is a framework-dependent native-host component, not a
self-contained executable. By default, install a matching .NET 8 x86-64 runtime
before starting the server. If this kit includes `slforge/dotnet/` and its
`slforge/dotnet-manifest.json`, it instead ships an explicitly selected official
private runtime: preserve `dotnet_root = "slforge/dotnet"` when copying the
example configuration. The host must refuse a missing or invalid selected root,
not silently use a globally installed runtime. The release manifest records the
required framework and, in private mode, the publisher archive SHA-512, RID,
version and exact file inventory receipt; keep the accompanying runtime licenses.
The private mode is still FDD and does not include a .NET SDK for building plugins.

Plugin projects must build against the exported SLForge SDK from the matching
kit and manifest apiVersion 2. Do not install a private SDK copy with a plugin
and do not mix assemblies produced from different revisions. The included
launchers use an absolute kit-local AppData directory. After first startup,
install plugin packages in `AppData/SLForge/plugins/global` or the chosen
port scope (`AppData/SLForge/plugins/7777` for the example port). A custom
app data directory uses the same SLForge layout under that directory. The
shipped `slforge/plugins/README.md` is documentation only, not a plugin root.

Enable the host only after its complete payload and the game data have passed
validation. The installed host must register the complete expected event
profile and command provider. Verify plugin discovery, load, reload, unload and
cleanup on the target operating system. Local SDK or loader-only test fixtures
are not deployable server packages or proof of the complete installed host.

Release publication, installed acceptance and original-client validation are
separate owner decisions.
