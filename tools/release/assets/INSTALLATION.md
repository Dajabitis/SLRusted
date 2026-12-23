# SLRusted core archive: installation checklist

This archive contains the native server executable, example configuration, launcher,
notices and release metadata. It is not a complete managed SLForge distribution
or evidence that a specific game version has passed installed acceptance.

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

## Optional SLForge managed host

The managed host is not included in this core archive. Obtain the matching
separately built and verified Greenfield payload: SLForge.Host.Game.dll,
SLForge.SDK.dll, SLForge.Host.Loader.dll, SLForge.Host.Packages.dll, the matching
managed dependency and runtime configuration files, platform x86-64 nethost and
.NET 10 runtime. Use the corresponding SDK v10 developer kit and manifest
apiVersion 2; do not install a private SDK copy with a plugin. Do not mix
assemblies produced from different revisions.

Enable the optional host only after its complete payload and the game data have
passed validation. The installed host must register the complete expected event
profile and command provider. Verify plugin discovery, load, reload, unload and
cleanup on the target operating system. Local SDK or loader-only test fixtures
are not deployable server packages or proof of the complete installed host.

Release publication, installed acceptance and original-client validation are
separate owner decisions.
