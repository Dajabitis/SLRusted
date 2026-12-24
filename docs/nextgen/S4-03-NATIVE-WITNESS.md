# S4-03 — native witness: supported-route preparation (static)

**Status:** PREPARED / STATIC. **Linux Q-05 is NOT RUN.** No Stage 4 runtime gate
has been executed. The only accepted native evidence remains the Stage 3 Windows
witness in the external `stage3-windows` archive, which used the witness-only
reflection seam and a single plugin. That history is retained unchanged.

The witness in this worktree has been migrated off its reflection seam. It now
registers through Agent 1's supported production registration API:

- `INextGenPluginRegistration` from `slforge/nextgen/SLForge.NextGen.Runtime/Hosting/NextGenPluginRegistration.cs`;
- obtained with `Context.Services.Get<INextGenPluginRegistration>()`;
- handlers installed with `RegisterBeforeDamage` / `RegisterAfterDamage`.

The fixture performs no host, bridge, event-bus, owner-map or generation discovery
by reflection. The host binds both registrations to the plugin generation it assigned
and retires them when that generation unloads. This change is static only: the
witness has not been rebuilt and no native run has exercised the new path.

## Files

| Path | Purpose |
|---|---|
| `slforge/tests/NextGenNativeWitness/NextGenNativeWitness.cs` | Single-plugin Q-05 witness. It obtains `INextGenPluginRegistration` from `Context.Services`, registers the NextGen pre/post handlers through that service, keeps the legacy `Hurting` subscriber, and emits a required `registration` marker. |
| `slforge/tests/NextGenNativeWitness/NextGenNativeWitness.csproj` | Builds against the exact SDK and sibling NextGen assemblies from the host output. Each reference is `Private=false`, so the build does not create a private runtime closure; the Q-05 verifier supplies the shared-contract copies. |
| `slforge/greenfield/tests/verify_nextgen_native_on.py` | Strict verifier. It requires the `phase=registration` marker naming `INextGenPluginRegistration`, rejects the old four-marker reflection witness, declares the two NextGen shared assemblies in the fixture package manifest, stages and pins both DLLs from the green host directory, and records those pins in `command.json`, `summary.json`, and the returned evidence row. Windows path semantics and the task-48 WSL path handling are retained. |
| `slforge/greenfield/tests/run_nextgen_native_on.py` | Platform-neutral launcher and manifest builder; no build is performed. It requires the host-pinned shared contracts, prints their hashes and the expected supported registration path, and pins the fixture hash. |
| `slforge/tests/NextGenNativeWitness/stage4-scenarios.json` | Platform-neutral scenario inventory. It records the supported-route single-plugin witness as prepared but NOT RUN, and keeps the two-owner scenario dependent on S4-01 and S4-02. |

Historical Stage 3 evidence and the historical reflection fixture are not edited.
The verifier now refuses the old witness unless it produces the new supported-
registration marker.

## Supported-registration evidence contract

After both handlers are accepted, the fixture emits one additional managed marker:

```json
{"phase":"registration","api":"SLForge.NextGen.Runtime.Hosting.INextGenPluginRegistration","before":true,"after":true,"seq":1}
```

The managed phases must be exactly `registration`, `ready`, `pre`, `legacy`, `post`
in that order with strictly increasing sequence numbers. The old reflection witness
emitted only `ready`, `pre`, `legacy`, `post`, so it cannot satisfy the verifier.
The verifier records:

- `command.json`: the required registration kind/API and that the reflection seam is
  not accepted;
- `summary.json` and the returned row: the same registration requirement,
  `witness_only_registration: false`, and the verified managed markers.

This marker proves the fixture's declared registration path, not a general property
of every plugin. The production host/runtime changes that publish the service remain
Agent 1's S4-01 scope.

## Loader shared-contract route

The witness compiles against `SLForge.NextGen.Runtime` and
`SLForge.NextGen.Contracts`, but the strict collectible load context admits those
assemblies only through the package's supported shared-contract declaration. The
verifier therefore writes this into the Q-05 `plugin.json`:

```json
"sharedAssemblies": ["SLForge.NextGen.Runtime.dll", "SLForge.NextGen.Contracts.dll"]
```

Before invoking the test binary it validates that the two source DLLs exist beside the
green host, copies them into `q05/plugins/conformance.q05/`, and checks that the staged
copies exist and have the same SHA-256 as the host-pinned sources. The loader route is
`SidecarPackages.Pin -> SharedContracts.Capture`; `CapturePrivatePins` skips declared
shared names, so these are not treated as a private dependency snapshot. The verifier
re-pins the staged copies after the witness and after the final input check.
`command.json`, `summary.json`, and the result row record the declarations, the loader
route, and the source/package hashes.

This is still **NOT RUN**. The first runtime gate must confirm that the blob loader
accepts the `SLForge.NextGen.Runtime -> SLForge.NextGen.Contracts` reference identity
and the platform BCL references; those are runtime-only risks. No production loader
behavior was changed, and no historical Stage 3 evidence was modified.

## Build and run prerequisites (not executed)

The witness build still needs the pinned `SLForge.Host.Game` product directory with
`SLForge.SDK.dll`, `SLForge.NextGen.Runtime.dll`, and `SLForge.NextGen.Contracts.dll`
side by side. The project derives the two NextGen paths from the supplied SDK path:

```sh
dotnet build slforge/tests/NextGenNativeWitness/NextGenNativeWitness.csproj -c Release \
  -p:WitnessSdkAssembly="$PWD/slforge/greenfield/SLForge.Host.Game/bin/Release/net8.0/SLForge.SDK.dll"
```

The witness project sets `Private=false` for all three pinned references, so its own
build output contains no private runtime closure. The Q-05 verifier stages the two
shared contracts from the green host directory into the fixture package and declares
them through `sharedAssemblies`; production loader behavior is not changed. The
assemblies must be byte-identical to the host output used for the run.

The runner checks the inputs and the host-pinned shared contracts, hashes the inputs
into the Stage 3-compatible `input-manifest.json`, and invokes the strict verifier.
The input manifest keeps the existing shape: `version`, `native.test_bin`,
`native.nethost`, `managed.green`, and the five `data` provenance files; the shared
contracts are already pinned by `managed.green`. On WSL/Linux the runner accepts POSIX
paths, Windows drive paths (`D:\...` mapped to `/mnt/d/...`), and
`\\wsl$\<distro>\...` paths. On Windows the original path resolution remains valid. A
rerun must use a new evidence directory and must not overwrite Stage 3 evidence.

Future prerequisites, also **NOT RUN**:

- a Linux `slrusted` test binary containing
  `slforge::tests::public_api::nextgen_native_on::nextgen_native_on_applies_pre_and_posts_once`;
- Linux .NET 8 Release builds of `SLForge.Host.Game` and `NextGenNativeWitness`, with
  `SLForge.NextGen.Runtime.dll` and `SLForge.NextGen.Contracts.dll` beside the host;
- real Linux `libnethost.so`;
- the pinned five-file game-data root.

## Exact future Linux gate command (NOT RUN)

Run from the repository root on WSL/Linux. The `.NET` path below is the official
`linux-x64` 8.0.25 host pack used to build the host; use the actual installed copy if
the patch version differs. `DATA` is the pinned game-data root containing
`schema/schema.json`, `world/identities.json`, `world/mapgen.json`,
`world/roles.json`, and `world/items.json`.

```sh
cd /mnt/d/SLRusted-Coordination/SLForge-NextGen
TEST_BIN="$(find target/debug/deps -maxdepth 1 -type f -name 'slrusted-*' \
  ! -name '*.d' -perm -u+x -printf '%T@ %p\n' | sort -n | tail -1 | cut -d' ' -f2-)"
NETHOST="${DOTNET_ROOT:-/usr/share/dotnet}/packs/Microsoft.NETCore.App.Host.linux-x64/8.0.25/runtimes/linux-x64/native/libnethost.so"
DATA=/path/to/pinned-data
OUT=/mnt/d/SLRusted-Coordination/SLForge-Acceptance-2026-12-23/stage4-linux/q05-run-1

# The verifier checks and stages the two shared NextGen contract DLLs from the
# green host directory into q05/plugins/conformance.q05 and declares them in
# plugin.json sharedAssemblies. No extra flag is needed.
python3 -I -B slforge/greenfield/tests/run_nextgen_native_on.py \
  --test-bin "$TEST_BIN" \
  --nethost "$NETHOST" \
  --data "$DATA" \
  --green-host slforge/greenfield/SLForge.Host.Game/bin/Release/net8.0/SLForge.Host.Game.dll \
  --fixture slforge/tests/NextGenNativeWitness/bin/Release/net8.0/NextGenNativeWitness.dll \
  --output "$OUT"
```

A pass on this command would prove only the single-plugin supported-registration
scenario for S4-01/S4-03. The two-owner, two-plugin scenario in
`stage4-scenarios.json` is required for S4-02 multi-plugin dispatch and needs
separate runtime evidence. Neither platform has Stage 4 runtime evidence yet.
