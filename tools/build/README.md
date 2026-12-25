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

- `--self-contained false` (default) publishes a framework-dependent component.
  `auto` is accepted only as a compatibility alias for `false`; `true` is
  rejected because the native nethost/hostfxr component API does not support
  self-contained app deployment. An ordinary installed-runtime kit requires
  a matching installed .NET 8 x86-64 runtime; the optional private-root kit
  is described below. The actual framework reference and required
  runtime version from runtimeconfig are recorded in `manifest.json`.
- `--nethost PATH` — explicit `nethost.dll` / `libnethost.so` (useful for a
  cross-build). `SLFORGE_NETHOST` is also honored.
- `--allow-dirty` — local probe only. A recorded build requires a clean commit;
  a dirty build logs a warning and the recorded SHA no longer describes it.

## Output

```
<out>/
  host/        SLForge.Host.Game.dll + Loader, Packages, NextGen, SDK, deps and
               runtimeconfig (framework-dependent component)
  nethost/     nethost.dll (win-x64) or libnethost.so (linux-x64)
  sdk/         SLForge.SDK.dll + SLForge.SDK.xml, SLForge.Counter.dll,
               analyzers/SLForge.Analyzers.dll
  manifest.json
```

`manifest.json` records `product_version`, `git_commit`, `target`, `abi`
(`contract_generation`, `fingerprint`, manifest identity, checks), `host_entry`,
`nethost`, the framework-dependent deployment and required runtime reference, and every staged file with size and SHA-256.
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

### Source snapshot representation

The byte-pinned NextGen research snapshots `source/target-catalog.json` and
`source/EventKind.cs` (under `slforge/nextgen/contracts/`) have approved CRLF
provenance hashes in `events.v3.json`. Git stores normalized LF blobs, but the
path-specific `.gitattributes` rules materialize the approved CRLF bytes during a
normal Git checkout, including on an LF-default Linux machine. The validator
continues to hash the exact working-tree bytes; neither the catalog nor its
provenance digests are changed.

Build from a normal checkout of the pinned revision. A selected-file ZIP/TAR
`git archive` from the committed revision also preserved both approved hashes
under LF and CRLF defaults in the Git 2.55.0 Windows cross-configuration test.
This does not qualify every archive producer or a complete archive-only build
(on either OS). Verify the raw hashes when consuming an archive; do not
normalize the inputs inside the validator to make them pass.

## Server configuration

The kit install configures the host in the server's `slrusted.toml` under a
`[slforge]` section (the same shape shipped in
`tools/release/assets/slrusted.example.toml`). Paths are relative to the
server's working directory. The packaged layout is:

```
slforge/host/SLForge.Host.Game.dll   (+ all managed dependencies)
slforge/nethost.dll                  (linux-x64: slforge/libnethost.so)
slforge/plugins/README.md            (documentation only, not a plugin scope)
```

```toml
[slforge]
enabled = true
host = "slforge/host/SLForge.Host.Game.dll"
nethost = "slforge/nethost.dll"      # Linux: "slforge/libnethost.so"
```

`enabled` must be `true`; an unset/disabled installation does not activate the
managed host. `host` and `nethost` are required. The native boundary rejects a
host assembly whose file name is not exactly `SLForge.Host.Game.dll`.
`SLForge/slforge.toml` is the embedded runtime's separate generated config, not
the kit's server configuration.
Do not set a relative legacy `[slforge] plugins` override: the host requires
explicit legacy scopes to be local absolute paths. Without an override, the
server creates its ordinary `SLForge/plugins/global` and per-port scopes
under the effective app data directory. Both included launchers pass an
absolute kit-local `AppData` path, so install plugin packages in
`AppData/SLForge/plugins/global` or `AppData/SLForge/plugins/<port>` after
startup. The shipped `slforge/plugins/README.md` is a guide only.

For a manual deployment, place the payload as above, for example:

```
copy <out>/host/*                <kit>/slforge/host/
copy <out>/nethost/nethost.dll   <kit>/slforge/nethost.dll   # linux-x64: libnethost.so
```

The target machine needs a compatible .NET 8 runtime visible to nethost. Install
the required runtime indicated by the manifest; an ordinary FDD server kit does
not contain a private .NET installation. The optional private-root kit remains FDD.

The `sdk/` directory is an SDK-kit input for the Developer Tools/SDK packaging; it
is not required on a game server.

## Reproducibility

The script uses `cargo build --locked --offline --jobs 2` and local .NET packs or
NuGet cache only. It records the exact commit, product version, ABI fingerprint,
and per-file hashes. Run heavy builds one at a time under the team's heavy lock.
Use .NET SDK 8.0.428 exactly as selected by `slforge/global.json` (no roll-forward
or prerelease). The installed runtime is not the build SDK. Linux x86-64 system
dependencies and executable permissions must be checked on the actual target;
the local WSL build/acceptance is not a qualified minimum glibc or distro matrix.

## Optional private .NET runtime in the server kit

The default native pipeline still emits an FDD component requiring an installed
.NET runtime. For a fresh, isolated output directory, optionally supply both a
verified Microsoft runtime archive for this exact native RID and its local
publisher receipt:

```powershell
.\build.ps1 -PrivateRuntimeArchive C:\verified\dotnet-runtime-8.0.34-win-x64.zip `
    -PrivateRuntimeReceipt C:\verified\dotnet-runtime-8.0.34-win-x64.zip.receipt.json
```

```sh
./build.sh --private-runtime-archive /verified/dotnet-runtime-8.0.34-linux-x64.tar.gz \
    --private-runtime-receipt /verified/dotnet-runtime-8.0.34-linux-x64.tar.gz.receipt.json
```

Packaging does not fetch files. Obtain and validate the official SHA-512 using
Microsoft's publisher checksum before creating the local receipt (`version`,
`name`, `bytes`, `source`, `publisher_checksum`, `expected_sha512`,
`actual_sha512`, `sha256`). Both package preflight and staging validate archive
bytes against that pin. The server kit records a separate immutable private
runtime manifest and licenses without changing the existing SLForge build
manifest, SDK or runtime ABI. Private mode writes an explicit
`dotnet_root = "slforge/dotnet"` into the example configuration; it requires the
native host's explicit-root support and should not be used until private-root
positive/negative witnesses and clean-install E2E pass on the target RID. The
build machine still needs a compatible SDK; the private runtime is not an SDK.
For a private kit, the normal plugin E2E verifies the copied manifest and explicit
configuration, then inspects only its owned server process for actual hostfxr,
hostpolicy and CoreCLR module paths. All three must be the exact versioned files
inside that clean copy; the installed SDK remains available to build the plugin
but must not supply the game server's CLR. The E2E additionally starts one fresh
copy with the private runtime omitted (same binary and explicit configuration):
SLForge must report the missing-root refusal, no CLR modules may be loaded, and
the owned server must quit normally. Evidence is in results.json and
private-missing-root.log. The normal FDD lifecycle gate remains unchanged.
Existing server archives are never overwritten, so preserve installed-runtime
and private-runtime packages in different output directories. Microsoft ended
.NET 8 support on 10 November 2026 ([official lifecycle](https://learn.microsoft.com/en-us/lifecycle/products/microsoft-net-and-net-core),
[.NET 8 download status](https://dotnet.microsoft.com/en-us/download/dotnet/8.0));
this pinned interim compatibility runtime is not a supported production
deployment claim. A supported newer runtime requires separate qualification.

### Portable managed kit inputs (clean builds)

The clean SDK and Analyzer builds and ManifestTool/Inventory publishes use fresh, temporary,
Git-blob-verified source trees containing only the four admitted portable project graphs.
The original checkout, Host.Game, native server, runtime and RID-published Counter build
paths remain unchanged. The internal opt-in `slforge/build/ReproduciblePortable.targets`
sets process-local English CLI culture via its Python caller, normalizes CRLF only in
standard generated C# inputs before CoreCompile, and orders the original Compile items
by ordinal POSIX source path while checking identities and custom metadata. No binaries
or published PDBs are modified. `PathMap` maps the snapshot to `/_/src`; the actual
source revision is passed explicitly. New tracked ordinary source files are included
without maintaining a historical static roster. Dirty development builds keep the
existing path and are not represented as reproducible release builds.

The runtime manifest records the portable SDK input receipt (Git commit, generated
input raw/canonical SHA256, exact ordered Compile source list and hashes, text output
hashes). Developer Tools sidecars record the corresponding receipts. Only the known
produced SDK XML and tool deps/runtimeconfig JSON are canonicalized to LF before their
inventory hashes are computed; DLL/PDB bytes remain untouched. Existing archive and
source verification stays in force. The Analyzer receipt preserves all four ordered release-file
occurrences (the explicit project pair and the auto-included package pair), pins the qualified
Microsoft.CodeAnalysis.Analyzers 3.3.4 target before and after compilation, and records DLL/PDB
obj/bin hashes; only the unchanged DLL is staged, as before. Generated Counter remains on its
separate RID-published path. ManifestTool's host MSBuild references remain per-RID; whole-kit
cross-RID equality is not claimed.

Acceptance: fresh Windows/Linux portable builds, actual Csc/source-graph and PDB
verification, SDK/ManifestTool/Inventory/Analyzer tests, independent nested Counter
qualification, both native package clean-install E2E and functional regression
of all 82 routes. The source-only tests do not establish this acceptance.
