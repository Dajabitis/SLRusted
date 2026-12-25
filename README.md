# SLRusted

## Alpha 5 unified local candidate

The Windows x64 package pairs the December 15.0 Public Beta server with SLForge ABI 22. Install the .NET 10 x64 runtime for managed plugins. From the package directory run `start-off.cmd` for the baseline or `start-on.cmd` for RoundHooksPlugin. Use `quit` between runs. Both launchers use offline loopback, seed 424242 and the extended late-join window for [client QA](CLIENT_QA_REQUIRED.md). Compare `slrusted.exe --version` with BUILD.txt and check SHA256SUMS.txt before testing. Keep extracted data local.

Rebuild plugins with the bundled SDK. The current alpha SLForge contract requires SDK assembly `2.0.0.0` and manifest `apiVersion: 2`; start with the [SLForge current alpha contract](docs/SLFORGE-CURRENT.md) and [breaking cleanup](docs/SLFORGE-BREAKING-CLEANUP.md), then use [SLForge](docs/SLFORGE.md) for long-form native ABI detail. [STATUS](STATUS.md) distinguishes automated results from owner acceptance.

The December 12 public beta uses a 14.1 s primary NTF arrival and a 17.95 s miniwave. Primary reinforcements wait for successive rope deployments. The server sends dummy RPCs, updates Rappelling and starts departure after the last dummy returns to idle. The original client renders the animation. Exact native landing times still need a paired capture. Regenerate the schema and run the identities and colliders extractors with SL_SCHEMA pointing to that schema. The identities target now includes rope motion, attachment points and dummy timing.

An experimental independent dedicated server for SCP: Secret Laboratory, written in Rust. The goal is compatibility with the original client and vanilla behaviour, while keeping an independent, maintainable owner-thread runtime. This is not a Northwood Studios product and is not ready for unrestricted production deployment.

## Current development state

The integration branch targets **SCP:SL 15.0.0 Public Beta** (Unity 6000.4.11f1), Cargo version `0.1.0-alpha.5`. It combines SCP-096/106, landlines, Phase 2 server fixes, opt-in SLForge managed ABI 3 and the sequential runtime. Generate private data locally with `tools/asset-extract`. **Phase 2 remains open.** Original-client QA is pending. See [STATUS](STATUS.md) before testing.

Regenerate `data/world/items.json` and `data/world/mapgen.json` with the `items` and `colliders` extractor targets. The latter also refreshes colliders, elevators and chopper data. The 15.0 map exposes nested Surface identifiers through `Facility::room_identifiers` while keeping one prefab owner. Historical elevator and decontamination tests need the matching private 14.2.9 `schema/schema.json` and `world/{identities,mapgen,elevators}.json` under `data/research/14.2.9/`. Never use that directory as the live server data root.

The published private baseline remains [`alpha3-pre`](https://github.com/klo344343/SLRusted/releases/tag/alpha3-pre), targeting 14.2.9. Keep Alpha 4's 14.2.9 candidate separate. Do not mix its data with 15.0.

| Document | Purpose |
|---|---|
| [STATUS](STATUS.md) | Single authoritative human-maintained status, evidence, current blockers and candidate identity |
| [PLAN](PLAN.md) | Next work, release gates and post-parity scope |
| [CLIENT_QA_REQUIRED](CLIENT_QA_REQUIRED.md) | Owner's original-client acceptance checklist |
| [Architecture](docs/ARCHITECTURE.md) | Crate map, protocol, gameplay, physics, runtime and migration |
| [Operations](docs/OPERATIONS.md) | Build, extraction, configuration, local launch, testing, packaging |
| [SLForge current alpha contract](docs/SLFORGE-CURRENT.md) | Typed-only SDK/Host contract, manifest `apiVersion: 2`, capability matrix, evidence levels and roadmap |
| [SLForge breaking cleanup](docs/SLFORGE-BREAKING-CLEANUP.md) | Removed compatibility mechanisms, before/after plugin code and preserved semantics |
| [SLForge](docs/SLFORGE.md) | Long-form SLForge reference (native ABI, modules, historical detail) |
| [History](docs/HISTORY.md) | Evidence index and archived documentation |
| [CHANGELOG](CHANGELOG.md) | Release/milestone summaries |
| [AGENTS](AGENTS.md) | Mandatory working and validation rules |

## Run locally

Use a binary and generated data from the same game version. For an explicit local-only test, from the package or source root, with the actual executable path:

```powershell
.\slrusted.exe --offline --bind 127.0.0.1 --port 7777 --tickrate 120 --config slrusted.toml --data data -appdatapath AppData
```

On Linux use `./slrusted` with the same arguments. The default configuration is not a local-only safety profile: use `--offline`, loopback binding and disable Central listing/key refresh in the TOML. `quit` stops the server. 120 TPS is a requested rate, not a guarantee under load. See [Operations](docs/OPERATIONS.md) for a minimal config and the version-specific launcher caveats.

## Build

Use the pinned toolchain and the existing compatible Cargo cache:

```sh
cargo build --locked --release -p slrusted --jobs 2
```

With [rust-script](https://rust-script.org), `./slrusted.rs build-run --release` builds and starts it; see `./slrusted.rs help`. [EGG](docs/EGG.md) is about game panels such as Pterodactyl. `./slrusted.rs clean` deletes what tests and debug builds leave in `target/debug`.

Generate private schema/world data from your own matching game installation; it is not distributed as part of public release artifacts. This supplied archive is a private working copy, not a complete Git checkout: the original workspace lists `fuzz` but the folder is absent in the supplied archive. Restore it from the real checkout before attempting a workspace build. Do not remove members or change the version to make the documentation snapshot compile.

## Design

The Rust `Session` and network `World` are authoritative. LiteNetLib and Mirror-compatible replication support the original client; collision queries and Rapier support movement and object physics. SLForge uses an optional in-process .NET 10 host for C# plugins with a versioned C ABI and explicitly exported contracts. Experimental parallel runtime modes are opt-in. No client modifications, second authoritative world or generic LabAPI/Harmony compatibility are promised.

## Project policy

Keep original DLLs, decompilations, extracted assets, private oracle captures and credentials local. Never force-add ignored game data. Central Server production use requires explicit authorization and verified vanilla-equivalent security behaviour; a local handshake or endpoint comparison is not approval. No push, main merge, tag changes or release replacement without owner authorization.
