# Build, operations and verification

The project remains experimental. Use the exact source SHA and matching private data for each run. See [STATUS](../STATUS.md) for candidate identity; this guide is not a proof that a command was executed in the documentation update.

## 1. Prerequisites and source snapshot

Pinned Rust toolchain from `rust-toolchain.toml` (archive says 1.99.1), native linker/compiler, .NET 8 SDK for managed tools/SLForge, Python with UnityPy and TypeTreeGeneratorAPI for extraction. Reuse an existing platform-compatible Cargo target with `--jobs 2`; check D: space. Do not create ten caches for ten agents. The received RAR is not a full Git checkout: its `.git` points outside the archive, and workspace member `fuzz` is missing. Restore missing tracked files from the actual checkout; do not edit Cargo membership or bump version to work around an incomplete copy. Existing Windows build outputs/venvs in the private archive are not portable Linux artifacts.

```sh
cargo build --locked --release -p slrusted --jobs 2
```

Use `--frozen` for reproducible offline checks when dependencies are already cached. `--version` identifies the actual executable. Keep Alpha 4 and 15.0 datasets/packages isolated.

## 2. Private data generation

Choose matching original Dedicated Server installation. 15.0 uses Northwood.SCPSL and related assemblies, older versions use Assembly-CSharp. Never commit generated schema, world, assets, private vectors, original translations, DLLs or decompilations. The supplied archive contains private extracted data; the ZIP is a local handoff only, not a publication.

PowerShell example, adjust the real path and stage output privately:

```powershell
$slData = 'C:/Program Files (x86)/Steam/steamapps/common/SCP Secret Laboratory Dedicated Server/SCPSL_Data'
$stage = Join-Path $PWD 'AppData/development/data-stage-15'
New-Item -ItemType Directory -Force "$stage/schema", "$stage/world" | Out-Null
dotnet run -c Release --project tools/schema-extract -- "$slData/Managed" "$stage/schema/schema.json"
# Reuse the existing working venv. If missing, create it locally first.
python -I -m venv tools/asset-extract/.venv
$py = './tools/asset-extract/.venv/Scripts/python.exe'
& $py -I -m pip install UnityPy TypeTreeGeneratorAPI
& $py -I tools/asset-extract/extract.py $slData "$stage/world"
foreach ($set in 'lockers','seasonal','chopper','colliders','roles') {
    & $py -I tools/asset-extract/extract.py $slData "$stage/world" $set
    if ($LASTEXITCODE -ne 0) { throw "Extraction failed: $set" }
}
```

Check actual extractor CLI before running; the full extraction and targeted commands must cover the current required schema/world files (including 15.0 disguises, elevators, roles and warhead data). The listed targeted commands are the established extraction paths, not a guarantee that every release fixture is produced by them. On Linux use the venv's `bin/python`. Validate version, templates, asset IDs, references and completeness before replacing the local data root atomically. Retain the previous version separately. Never silently mix files from 14.2.9 and 15.0. Native hitbox/physics/animation/elevator/decontamination traces are captured separately by Oracle, not generated from Rust.

## 3. Local startup and configuration

Create a minimal loopback profile (`slrusted.toml`):

```toml
[network]
bind = "127.0.0.1"
port = 7777
online = false
tickrate = 120

[world]
data = "data"
seed = 12345

[central_server]
listing = false
refresh_keys = false
```

```powershell
.\slrusted.exe --version
.\slrusted.exe --offline --bind 127.0.0.1 --port 7777 --tickrate 120 --config slrusted.toml --data data -appdatapath AppData
```

Linux: `./slrusted` with the same flags. Use `quit` (Linux also SIGINT/SIGTERM). The source launcher `Start-SLRusted.ps1` includes historical profile-specific binary paths; when using it pass explicit `-BinaryPath`, `-ConfigPath`, `-DataPath`, `-AppDataPath`, `-Offline`, `-Tickrate 120` and `-Port` rather than assuming old Round45/52/53 binaries exist. Do not accidentally enable public listing. Online tests need separately authorized scope; offline smoke cannot demonstrate online authentication. Default source bind/online mode may be broader than loopback.

If restricted Query roles are needed, set `query_hardened_delegation: true` in the gameplay config before starting the Query listener. The missing setting or explicit `false`/`default` retains legacy delegation. Any other parsed value leaves the protection on. The running listener keeps this choice until the next server start; it is independent of `query_permissions_extended`, which controls how live Query masks react to reload. Hardened delegation uses only permissions shared by the issuing and acting roles and caps kick power at the lower value. It refuses missing or unshared authority and does not inherit a signed moderation identity. Query remains disabled by default; enabling this policy does not start the listener or replace network isolation.

AppData follows shared/per-port vanilla-style stores and configuration. See `sl-config` for `KNOWN_KEYS` versus the actually applied `supported()` subset. Configuration reload validates a candidate then applies live changes; restart-required changes include bind, port, online, data and AppData location. A malformed config must leave running settings intact. Query is separately configured; bind it locally and protect credentials. Never expose passwords in logs. Historical supported-key specifics and query behaviour were documented in `server-operations.md` (archived). SLForge configuration is described in [SLForge](SLFORGE.md).

Treat the optional Central listing verification file `verkey.txt` as a credential. Keep AppData and its ancestors under trusted filesystem ownership and use a local filesystem with atomic replacement. New cache files are staged exclusively with owner-only permissions on Unix before replacement. Windows inherits the configured directory ACL; the server does not set or audit Windows ACLs. Existing cache files are still read for compatibility; verify restrictions on earlier files separately instead of assuming they were hardened. Do not copy this credential into releases, fixtures or logs.

## 4. Tests and fixture policy

Use actual matching local data; check fixture availability before claiming pass. Tests are grouped by crate and integration scenario. `SLRUSTED_STRICT_FIXTURES=1` enables strict guards where implemented; required fixture absence must fail, optional skips must be recorded. A successful process exit does not prove a skipped test executed.

```powershell
$env:SLRUSTED_STRICT_FIXTURES = '1'
$env:SLRUSTED_TEST_DATA = (Resolve-Path .\data).Path
$env:SL_MANAGED = 'D:/path/to/matching/SCPSL_Data/Managed'
cargo fmt --all -- --check
git diff --check
cargo clippy --locked --workspace --all-targets --jobs 2 -- -D warnings
cargo test --locked --workspace --jobs 2 --no-fail-fast -- --test-threads=2 --nocapture
```

Use the existing target rather than overriding to a new one. `SL_MANAGED` points to matching original DLLs for interop, not another version. Managed strict tests additionally need installed host/nethost/fixtures; consult actual harness environment variables. Examples of targeted test files include `scp953`, `scp173`, `loadout_commands`, `elevator_physics`, `integration_doors_mapgeo`, `scp_throwables`, `scp1576_drop` and physics unit regressions. Use targeted checks during development; full release gate only after integration.

Generate reference vectors locally with `tools/litenet-harness` (see [historical vector guide](local-reference-vectors.md), adjust version). Oracle must run isolated on loopback with real 15.0 assemblies and reference data. Preserve raw capture and normalized trace, fixture version, seed, native timestamp and exact input. Never synthesize expected values from Rust, use 14.2.9 traces for 15.0 or relax a tolerance to hide a failure. The Oracle build by itself is not a native measurement. The last reports identify role spawn, elevators and decontamination as missing; see STATUS.

## 5. Diagnostics and performance

Telemetry, metric histograms and resource budgets are documented by code and [observability](observability.md), [resource limits](resource-limits.md). Compare equivalent tickrate, seed, clients, runtime profile, hardware, duration and build flags. Collect tick percentiles, missed deadlines, queue sizes, physics activity and replication bytes. Old measured thresholds in [physics benchmark](physics-benchmark.md) and [Round 4 simulation](round4-simulation-report.md) are historical; don't treat them as new acceptance. Keep worker/physics experiments opt-in and separate from validated behaviour.

## 6. Packaging and release

Use a clean real checkout, matching private data, same source SHA on both platforms and native compatible toolchain/cache. Do not change GIT_SHA after docs-only commits. Windows executable and Linux ELF are separate builds; record exact commands, compiler, artifact sizes, archive and binary SHA-256, native startup/shutdown and fixture coverage. Linux `file`, `readelf`, `ldd` verify format/dependencies, not gameplay. The historical Alpha 3 package format differs from the current `tools/release` contract; do not rewrite old manifest to pretend compatibility. Verify its existing published hashes separately.

```sh
python -I tools/release/tests/test_package.py
python -I tools/release/package.py --out dist
python -I tools/release/verify.py smoke dist/ARCHIVE dist/PLATFORM.json --data /path/to/private/data
python -I tools/release/verify.py combine dist --version VERSION --commit COMMIT_SHA
```

Replace placeholders with actual files/version/SHA, inspect CLI and allowlist. `--skip-build` is not a fresh validated binary. Exclude original game files, local data, credentials, operator configs, caches and private captures. Hash is integrity metadata, not build provenance or signature. Review exact branch and staged paths, publish only after owner authorization. No main merge, tag changes or replacement of earlier pre-releases by default. Client QA has its own gate in [CLIENT_QA_REQUIRED](../CLIENT_QA_REQUIRED.md).
