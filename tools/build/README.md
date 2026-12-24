# SLForge runtime staging

`slforge_build.py` builds the managed SLForge runtime from the canonical sources
in this repository and stages it for `tools/release/package.py`. It does not
create an archive and does not modify the git index.

## Command

Run from the repository root on the target OS (use WSL for `linux-x64`):

```powershell
python tools/build/slforge_build.py --rid win-x64 `
    --out artifacts/build/win-x64/slforge
```

```bash
python3 tools/build/slforge_build.py --rid linux-x64 \
    --out artifacts/build/linux-x64/slforge
```

Optional switches:

- `--self-contained auto|true|false` — `auto` (default) uses a matching offline
  .NET runtime pack when one is installed or in the NuGet cache. Otherwise the
  host is published framework-dependent. The effective mode is always recorded
  in `manifest.json`. A framework-dependent publish (`false`) needs only the
  .NET targeting pack and the host/runtime configuration files; it does not
  need a runtime pack at publish time, for either RID. The target machine must
  then supply the .NET 8 runtime.
- `--nethost PATH` — explicit `nethost.dll` / `libnethost.so` (useful for a
  cross-build). `SLFORGE_NETHOST` is also honored.
- `--allow-dirty` — local probe only. A recorded build requires a clean commit;
  a dirty build logs a warning and the recorded SHA no longer describes it.

## Output

```
<out>/
  host/        SLForge.Host.Game.dll + Loader, Packages, NextGen, SDK, deps and
               runtimeconfig (and the runtime when self-contained)
  nethost/     nethost.dll (win-x64) or libnethost.so (linux-x64)
  sdk/         SLForge.SDK.dll + SLForge.SDK.xml, SLForge.Counter.dll,
               analyzers/SLForge.Analyzers.dll
  manifest.json
```

`manifest.json` records `product_version`, `git_commit`, `target`, `abi`
(`contract_generation`, `fingerprint`, manifest identity, checks), `host_entry`,
`nethost`, `runtime.self_contained`, and every staged file with size and SHA-256.
The build refuses `data/`, `AppData/`, `slrusted.toml`, and the generated/secret
JSON names denied by the release packaging allowlist.

On a failed build the previous `<out>` is left unchanged; the partial staging
directory is removed.

## ABI check

The script stops, with a non-zero exit, before publishing if any check fails:

1. `slforge-export --game-tables-check` (the generated `GameTables.g.cs` and
   `abi_fingerprint.rs`, including `abi_records` and required-slot validation);
2. `tools/slforge-nextgen/contract_identity_gate.py`;
3. `tools/slforge-nextgen/validate_contracts.py`;
4. source check that `PackageManifest.CurrentApiVersion` is generation 2 and
   that generated `GameTables.g.cs` contains required-slot validation.

The fingerprint is read from the generated `crates/slforge-host/src/abi_fingerprint.rs`.

## Server configuration

The kit install configures the host in the server's `slrusted.toml` under a
`[slforge]` section (the same shape shipped in
`tools/release/assets/slrusted.example.toml`). Paths are relative to the
server's working directory. The packaged layout is:

```
slforge/host/SLForge.Host.Game.dll   (+ all managed dependencies)
slforge/nethost.dll                  (linux-x64: slforge/libnethost.so)
slforge/plugins/                     (plugin directory)
```

```toml
[slforge]
enabled = true
host = "slforge/host/SLForge.Host.Game.dll"
nethost = "slforge/nethost.dll"      # Linux: "slforge/libnethost.so"
plugins = "slforge/plugins"
```

`enabled` must be `true`; an unset/disabled installation does not activate the
managed host. `host` and `nethost` are required. The native boundary rejects a
host assembly whose file name is not exactly `SLForge.Host.Game.dll`.
`SLForge/slforge.toml` is the embedded runtime's separate generated config, not
the kit's server configuration.

For a manual deployment, place the payload as above, for example:

```
copy <out>/host/*                <kit>/slforge/host/
copy <out>/nethost/nethost.dll   <kit>/slforge/nethost.dll   # linux-x64: libnethost.so
```

When `runtime.self_contained` is `false`, the target machine needs the matching
.NET 8 runtime visible to nethost. When it is `true`, the runtime travels with
`host/`.

The `sdk/` directory is an SDK-kit input for the Developer Tools/SDK packaging; it
is not required on a game server.

## Reproducibility

The script uses `cargo build --locked --offline --jobs 2` and local .NET packs or
NuGet cache only. It records the exact commit, product version, ABI fingerprint,
and per-file hashes. Run heavy builds one at a time under the team's heavy lock.
