# Build, operations and verification

> **Current public entry point:** [Getting started](GETTING_STARTED.md), [Game data](DATA.md), and [Compatibility](COMPATIBILITY.md) describe the `06052463` PB2 runtime milestone and current operator-facing guidance. The detailed notes below include earlier qualification and internal research workflows; use their exact dates, prerequisites and evidence scopes rather than treating every historical guard as a current release blocker. The current game data includes newly authored personnel-locker and connector-clutter metadata; update the private data alongside the source.


The project remains experimental. Use the exact source SHA and matching private data for each run. See [STATUS](../STATUS.md) for candidate identity; this guide is not a proof that a command was executed in the documentation update.

## 1. Prerequisites and source snapshot

Use the pinned Rust toolchain from `rust-toolchain.toml` (1.99.1 in the current revision), a native linker/compiler, the matching .NET SDK for managed tools/SLForge, and Python with UnityPy and TypeTreeGeneratorAPI for extraction. Use a complete Git checkout, not a partial source or artifact archive. Reuse a platform-compatible Cargo target when appropriate and limit build concurrency on constrained machines. Restore missing tracked files from the actual checkout rather than editing workspace membership or versions. Windows build outputs and virtual environments are not portable Linux artifacts.

```sh
cargo build --locked --release -p slrusted --jobs 2
```

Use `--frozen` for reproducible offline checks when dependencies are already cached. `--version` identifies the actual executable. Keep Alpha 4 and 15.0 datasets/packages isolated.

### Attributing a selected Windows test in a shared target

**P0-BUILD-01.** Cargo can report the *current* manifest and `fresh: true` for the
previous worktree's library. A new test executable can link that library. The
local `CheckDepInfo` fingerprint used relative paths and `checksum: false`; an
older input timestamp need not invalidate it. Even a correct Git stamp on the
server binary says nothing about a sibling crate. A clean checkout, the Git SHA,
a `Fresh` line or the test name alone is not proof.

Use the native Windows x64 MSVC 1.99.1 toolchain and Python 3.11+ from the root of
a clean **development** worktree. Hold the exclusive build lease for the entire
command, including both phases. The wrapper below holds the shared cooperative
mutex across preparation, compile, execute and postchecks. Do not run competing
builders, change sources or replace binaries. Processes that ignore the lease
are out of scope; before/after hashes are not a lock. Use a previously reviewed,
offline exact selector. Example in PowerShell:

```powershell
$env:CARGO_TARGET_DIR = 'D:\SLRusted-build-cache\target'
$head = (git rev-parse HEAD).Trim() # compare with intended review SHA
$out = "D:\SLRusted-build-cache\metrics-$([guid]::NewGuid())"
$proof = @('-I','tools/cargo-proof.py','--head',$head,'--out',$out,
           '--exact','tests::empty_snapshot_is_zero','--','test','-p','sl-metrics','--lib')
./tools/run-locked.ps1 -Executable python -CommandArguments $proof -BuildJobs 2
if ($LASTEXITCODE) { throw 'not proven' }
```

Record the printed SHA-256 separately. For a second selector in the **same**
harness, use a new output directory and add `--reuse <first-dir>\proof.json
--reuse-sha <previously-recorded-digest>` before the separator. Never derive the
trusted digest from an unverified receipt. Repeat `--exact <full-name>` for several
names in one harness. Other supported endings: `-- test -p <package> --test <target>`
or `-- test -p <package> --bin <binary>`. An ignored offline case must be selected
explicitly with `--ignored` before the separator. This is **not** permission to
run server/client, network, managed or other integration fixtures.

- Without a prior receipt, refresh timestamps of tracked local target roots in
  the package dependency graph. This is only an invalidation hint; source bytes
  and registry dependencies are not rewritten. If an unknown workspace output
  is still Fresh, stop instead of trusting it. No cleaning or alternate target.
- `cargo test --no-run` records JSON artifacts and verbose rustc invocations. Check
  workspace path/HEAD, all tracked file bytes, recipe, toolchain, actual dep-info
  inputs, direct Rust extern paths and hashes. Reuse requires the exact pinned
  receipt and matching current bytes including library and executable. Each
  cached local unit also has to match its recorded dependency path **and bytes**
  at every direct link; the check covers all such units in the closure. A rebuilt
  child at the same path cannot authenticate a cached ancestor. Old proof schema
  versions are not reusable. Unexpected workspace generators, foreign package
  roots or unsupported overrides are refused.
- Native link-search directories must be declared by a locked registry package.
  The Windows import libraries must match files from the exact Cargo.lock-pinned
  cached archive, without extracting anything into the cache. Known ring native
  build outputs are hashed in their reported target directory; this does not
  independently rebuild or certify the registry build tools. Other native paths
  are unsupported.
- The second Cargo phase must run the same harness with the requested names,
  matching bytes, no rebuild and nonzero exact results. A visible skip marker
  invalidates the run. Only a successful exit **and** `TEST_RUN_PROVEN` in the
  new directory count; keep logs private. To test the validator without Cargo,
  run `python -I -B tools/test_cargo_proof.py -v`.
- Scope: local workspace libtest artifacts, default test profile, standard paths
  without spaces. Not a signed supply-chain attestation. External crates, linker,
  OS and rustup installation are trusted; unrecognized command formats can fail
  closed. No coverage of silent fixture early returns, actual DLL loads, managed
  SDK/Host, Release EXE, live sockets, isolation or game behavior beyond the
  selected assertions. Inspect fixture requirements separately; strict mode
  alone does not establish that inputs were consumed. Never infer workspace or
  RC acceptance from a targeted receipt.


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

The normal `identities` target now reads enabled explosion/death alarm triggers
from each alarm identity's own object. For the PB1 death-alarm candidate, run
`python -I tools/asset-extract/test_alarm_identity.py`, extract identities into a
private staging data root with the matching schema, and verify the resulting
markers against the matching Dedicated prefab before installing the staged data.
The older hash-pinned `pb1_explosion_alarm_overlay.py` is an alternative for its
two explicitly accepted input snapshots, not a general replacement for fresh
extraction. The Rust PB1 alarm fixture additionally requires
`SLRUSTED_PB1_ALARM_TEST_DATA` and `SLRUSTED_PB1_ALARM_TEST_IDENTITIES` and is
explicitly ignored until selected. Do not copy its game-derived JSON into Git.



### PB2 27538155: reviewed ordinary export and local admission

For this exact beta, the historic broad two-argument schema invocation above is not a
qualified PB2 runtime producer. The completed ordinary PB2 procedures are deliberately
separate. Use an existing verified private reference inventory and prior exact receipts;
do not change the game installation, copy PB1 data, or name a partial report schema.json.

1. With the verified same-build ordinary metadata and item-rule projections, run
   [ordinary-fragment](../tools/schema-extract/ORDINARY-FRAGMENT.md). This converts the
   12 verified enums, item rules and effect metadata into the corresponding ordinary
   Rust DTOs, explicitly incomplete. It preserves seasonal rules. The fully qualified
   build label is provenance, not an assumed numeric runtime version.
2. Follow [qualified ordinary batch](../tools/asset-extract/BATCH-EXTRACT.md) for the
   seven actual supported stages and verification/adoption of the existing geometry
   receipt. Do not copy the resulting scoped schema or local identities to the stock
   data directory. Exact source data stay private.
3. [World46](../tools/asset-extract/ORDINARY-WORLD46.md) and
   [Room.Shape](../tools/schema-extract/PUBLIC-ROOM-SHAPES.md) extend the actual
   owner-bound ordinary authored data using reviewed ordinary component names and the
   public LabAPI contract. Neither supplies full runtime templates or stock behavior
   measurements. The [Weight observer](../tools/pb2-weight-observer/README.md) is a
   separately admitted passive stock measurement, not a prerequisite for calculating
   the existing model from real item data; its compile/test receipts are not gameplay.
4. Run [private local data admission](../tools/private-data-admission/README.md)
   against the exact inventory and the five existing ordinary receipt-backed files.
   It verifies bytes and explicitly reports missing same-build runtime schema and
   identities rather than staging a runnable-looking partial directory. Only an
   independently reviewed authoritative complete pair can be enrolled; then all seven
   files are staged together at a new private destination with provenance and hashes.
   This is independent of the positive server startup and original-client QA.

The historical scoped receipts in this section did not themselves establish a complete,
authorized PB2 schema and identity source. They must not be used as complete runtime
data. The later operator-admitted same-build data set was used for local PB2 gameplay
qualification, including the current milestone. That does not distribute the files or
make the historical fragments complete. Do not claim readiness based on a report, parser
acceptance or source-only classification.

## 3. Local startup and configuration

An explicit `--config PATH` or `--config=PATH` must name an existing TOML file. A missing named profile stops startup before network setup; only the implicit first-start `slrusted.toml` may be created automatically. Listing and Central key refresh are separate settings.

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

Linux: `./slrusted` with the same flags. Use `quit`; Linux SIGINT/SIGTERM and Windows Ctrl+C/Ctrl+Break route to graceful shutdown. Windows console close is best-effort; hard kills cannot guarantee client notification. The source launcher `Start-SLRusted.ps1` includes historical profile-specific binary paths; when using it pass explicit `-BinaryPath`, `-ConfigPath`, `-DataPath`, `-AppDataPath`, `-Offline`, `-Tickrate 120` and `-Port` rather than assuming old Round45/52/53 binaries exist. Do not accidentally enable public listing. Online tests need separately authorized scope; offline smoke cannot demonstrate online authentication. Default source bind/online mode may be broader than loopback.

If restricted Query roles are needed, set `query_hardened_delegation: true` in the gameplay config before starting the Query listener. The missing setting or explicit `false`/`default` retains legacy delegation. Any other parsed value leaves the protection on. The running listener keeps this choice until the next server start; it is independent of `query_permissions_extended`, which controls how live Query masks react to reload. Hardened delegation uses only permissions shared by the issuing and acting roles and caps kick power at the lower value. It refuses missing or unshared authority and does not inherit a signed moderation identity. Query remains disabled by default; enabling this policy does not start the listener or replace network isolation.

AppData follows shared/per-port vanilla-style stores and configuration. See `sl-config` for `KNOWN_KEYS` versus the actually applied `supported()` subset. Configuration reload validates a candidate then applies live changes; restart-required changes include bind, port, online, data and AppData location. A malformed config must leave running settings intact. Query is separately configured; bind it locally and protect credentials. Never expose passwords in logs. Historical supported-key specifics and query behaviour were documented in `server-operations.md` (archived). SLForge configuration is described in [SLForge](SLFORGE.md).

Treat the optional Central listing verification file `verkey.txt` as a credential. Keep AppData and its ancestors under trusted filesystem ownership and use a local filesystem with atomic replacement. New cache files are staged exclusively with owner-only permissions on Unix before replacement. Windows inherits the configured directory ACL; the server does not set or audit Windows ACLs. Existing cache files are still read for compatibility; verify restrictions on earlier files separately instead of assuming they were hardened. Do not copy this credential into releases, fixtures or logs.

### PB2 Online Mode

Provision the PB2 Central Server master public key from the matching Northwood Dedicated Server build. Build 27538155 contains the P-521 public PEM in `Northwood.SCPSL.dll`, at `CentralServerKeyCache.MasterPublicKey`. Set `central_server.master_key_file` to the local PEM. Relative paths resolve beside the selected TOML. Protect the file, TOML and AppData directory from modification by untrusted users. The player-token key downloaded from Central is subordinate to this master key.

`refresh_keys` defaults to `false`. Enable it only once Northwood confirms the supported endpoints and integration scope and the server owner authorizes access. The existing transport uses HTTPS. Public listing has its own setting and approval process. The [Northwood verification guide](https://techwiki.scpslgame.com/books/server-guides/page/4-how-do-i-verify-my-server-a-step-by-step-guide) documents public-list verification, and the [Community Server Guidelines](https://scpslgame.com/CSG.pdf) require enforcement of global bans. Online Mode requires `authentication.use_global_bans = true`.

Online startup requires a verified token key before binding the game socket. With refresh enabled, an absent or invalid cache triggers a fetch. PB2 uses `internal/KeyCache` and `internal/KeySignatureCache` under AppData. Cache reads first verify the original PEM bytes against the configured master key, preserving either LF or CRLF and any final newline. On signature mismatch the reader also checks the trimmed CRLF form used by the native PB2 cache reader. HTTP replies are verified over the exact PEM field. An unchanged key or a failed fetch leaves the valid cache in place. The cache has no independent age limit, and player tokens retain their signed expiry checks. The directory uses `internal/CentralServers`, with a two-minute refresh interval and a ten-second retry delay. Token-key refresh runs every six minutes, and listing can request a one-shot refresh.

The verification credential is read from the configured AppData's `verkey.txt` at startup and on the PB2 heartbeat schedule. SLRusted waits for a successful Central response before applying verified permissions. An unregistered server reports initially and then on the fifteenth heartbeat iteration, including when Central has requested a full update. The `!verify` command prints the Central Server reply for the operator. A transport success and an appearance in the Verified Server List are separate checks. Northwood's public onboarding requires an externally reachable server, contact email, server info, and acceptance of the Community Server Guidelines by the owner. The loopback lifecycle regression uses a test-only endpoint. The [Linux PB2 handoff](archive/pb2/PB2-ONLINE-LINUX-HANDOFF.md) records real Central registration and public in-game listing with an existing verified credential. First-time verification remains a separate operator check.

For listing metadata, `config_gameplay.txt` supplies `serverinfo_pastebin_id`, `transparently_modded_server` and `server_access_restriction`. An explicit `central_server.pastebin` overrides the game file. `server_list_port_override` sets the advertised UDP port at startup unless `central_server.port` is set. Zero uses the game socket port. These options describe the published listing. Changing them does not alter the game socket or admission rules. Listing uses the configured title as text. Vanilla's command interpolation in titles remains unimplemented.

## 4. Tests and fixture policy

Use actual matching local data; check fixture availability before claiming pass. Tests are grouped by crate and integration scenario. `SLRUSTED_STRICT_FIXTURES=1` enables strict guards where implemented; required fixture absence must fail, optional skips must be recorded. A successful process exit does not prove a skipped test executed.

### Release acceptance levels

GitHub CI is intended to qualify self-contained synthetic tests, formatting, Clippy,
builds and managed SDK checks without proprietary game data. Until every discovered
test has a reviewed classification, the existing workspace test step remains
unchanged. The separate CI inventory captures the default Cargo harness listing
with the actual source revision, tool versions and exit status; it is not a test
result or an exhaustive all-targets/doctest classification. Unclassified or
unlisted cases must remain pending, not silently excluded.

Full Parity is a separate mandatory release gate in a controlled local environment
with the complete trusted dataset for the exact game build. Run the existing full
workspace command with `SLRUSTED_STRICT_FIXTURES=1`:

```text
cargo test --locked --workspace --jobs 2 --no-fail-fast
```

Record source, toolchain, platform, matching data provenance and actual test
results independently for Windows and Linux. Required fixture absence is BLOCKED,
not PASS; genuine test failures remain failures. Record ignored and internally
skipped tests separately and execute any required explicit installed scenarios.
No synthetic CI result replaces Full Parity or authorizes a release.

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

`tools/ci/strict_fixtures.py` wraps that strict run. It validates the required fixture inputs first and exits BLOCKED (2) without running tests when any is missing; it reports passed/failed/ignored results and any `skipped:` marker separately, and it fails on skip markers. `tools/ci/evidence_run.py` binds every invocation's raw stdout/stderr logs to the commit SHA, tree SHA, command, environment markers and log SHA-256 so runtime evidence cannot be detached from the source revision. `tools/ci/fixture_gate_inventory.py` lists fixture-gated test functions; the data-free CI job requires every such file to have a strict-aware guard. In the hosted tag workflow the packager is invoked with `SLRUSTED_RELEASE_FIXTURE_PREFLIGHT=hosted-data-free`, which writes `strict_release_workspace_fixtures: NOT RUN` into the release manifest; the strict preflight in `require_release_fixtures` is selected only with `SLRUSTED_RELEASE_FIXTURE_PREFLIGHT=strict` in the controlled fixture environment.

Generate reference vectors locally with `tools/litenet-harness` (see [historical vector guide](local-reference-vectors.md), adjust version). Oracle must run isolated on loopback with real 15.0 assemblies and reference data. Preserve raw capture and normalized trace, fixture version, seed, native timestamp and exact input. Never synthesize expected values from Rust, use 14.2.9 traces for 15.0 or relax a tolerance to hide a failure. The Oracle build by itself is not a native measurement. The last reports identify role spawn, elevators and decontamination as missing; see STATUS.

## 5. Diagnostics and performance

Telemetry, metric histograms and resource budgets are documented by code and [observability](observability.md), [resource limits](resource-limits.md). Compare equivalent tickrate, seed, clients, runtime profile, hardware, duration and build flags. Collect tick percentiles, missed deadlines, queue sizes, physics activity and replication bytes. Old measured thresholds in [physics benchmark](physics-benchmark.md) and [Round 4 simulation](round4-simulation-report.md) are historical; don't treat them as new acceptance. Keep worker/physics experiments opt-in and separate from validated behaviour.

## 6. Packaging and release

Use a clean real checkout, matching private data, same source SHA on both platforms and native compatible toolchain/cache. Do not change GIT_SHA after docs-only commits. Windows executable and Linux ELF are separate builds; record exact commands, compiler, artifact sizes, archive and binary SHA-256, native startup/shutdown and fixture coverage. Linux `file`, `readelf`, `ldd` verify format/dependencies, not gameplay. The historical Alpha 3 package format differs from the current `tools/release` contract; do not rewrite old manifest to pretend compatibility. Verify its existing published hashes separately.

```sh
python -I tools/release/tests/test_package.py
python -I tools/release/package.py --out dist
python -I tools/release/verify.py smoke dist/ARCHIVE dist/PLATFORM.json --data /path/to/private/data --profile /path/to/smoke-profile.json
python -I tools/release/verify.py combine dist --version VERSION --commit COMMIT_SHA
```

A data-backed smoke requires an explicit local JSON profile, consisting of
`game_version` (label), `game_build` (Steam build integer), `seed` (positive i32),
`rooms`, `map_objects` (exact expected generated counts), `data_receipt_sha256`
(lowercase SHA-256 of `local-receipt.json` in the input data root), and `files`.
The `files` object must enumerate **every** copied file under `schema/` and
`world/` by relative path, with `size` (bytes) and `sha256` (lowercase hex).
The receipt must state `build`, `independent_pair_admission` and a pinned `files`
map whose entries agree with the profile. Obtain expected counts from reviewed
same-build evidence; never infer or reuse a previous game's count. Keep the
private receipt and profile outside the repository and release archive.
Without `--data` and `--profile`, only binary identity is verified, not runtime.
A local diagnostic with `independent_pair_admission=false` does not establish
PB2 admission or Full Parity.

Replace placeholders with actual files/version/SHA, inspect CLI and allowlist. `--skip-build` is not a fresh validated binary. Exclude original game files, local data, credentials, operator configs, caches and private captures. Hash is integrity metadata, not build provenance or signature. Review exact branch and staged paths, publish only after owner authorization. No main merge, tag changes or replacement of earlier pre-releases by default. Client QA has its own gate in [CLIENT_QA_REQUIRED](../CLIENT_QA_REQUIRED.md).
