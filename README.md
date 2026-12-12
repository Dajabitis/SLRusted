# SLRusted

An experimental independent dedicated server for SCP: Secret Laboratory, written in Rust. The goal is compatibility with the original client and vanilla behaviour, while keeping an independent, maintainable owner-thread runtime. This is not a Northwood Studios product and is not ready for unrestricted production deployment.

## Current development state

The active migration targets **SCP:SL 15.0.0 Public Beta** (Unity 6000.4.11f1). The supplied source snapshot contains 15.0 schema and world data; its Cargo workspace version is still `0.1.0-alpha.4`. Alpha 5 is an unpublished development milestone, not a released version. **Phase 2 remains open.** The last reported Windows candidate is `7df372c`; later isolated source changes and native measurements are not automatically included in that binary. Original-client 15.0 QA has not been reported as complete.

The published private baseline remains [`alpha3-pre`](https://github.com/klo344343/SLRusted/releases/tag/alpha3-pre), targeting 14.2.9. Keep Alpha 4's 14.2.9 candidate separate. Do not mix its data with 15.0.

| Document | Purpose |
|---|---|
| [STATUS](STATUS.md) | Single authoritative human-maintained status, evidence, current blockers and candidate identity |
| [PLAN](PLAN.md) | Next work, release gates and post-parity scope |
| [CLIENT_QA_REQUIRED](CLIENT_QA_REQUIRED.md) | Owner's original-client acceptance checklist |
| [Architecture](docs/ARCHITECTURE.md) | Crate map, protocol, gameplay, physics, runtime and migration |
| [Operations](docs/OPERATIONS.md) | Build, extraction, configuration, local launch, testing, packaging |
| [SLForge](docs/SLFORGE.md) | Existing C# plugin host, ABI, modules, SDK and boundaries |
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

Generate private schema/world data from your own matching game installation; it is not distributed as part of public release artifacts. This supplied archive is a private working copy, not a complete Git checkout: the original workspace lists `fuzz` but the folder is absent in the supplied archive. Restore it from the real checkout before attempting a workspace build. Do not remove members or change the version to make the documentation snapshot compile.

## Design

The Rust `Session` and network `World` are authoritative. LiteNetLib and Mirror-compatible replication support the original client; collision queries and Rapier support movement and object physics. SLForge uses an optional in-process .NET 8 host for C# plugins with a versioned C ABI and explicitly exported contracts. Experimental parallel runtime modes are opt-in. No client modifications, second authoritative world or generic LabAPI/Harmony compatibility are promised.

## Project policy

Keep original DLLs, decompilations, extracted assets, private oracle captures and credentials local. Never force-add ignored game data. Central Server production use requires explicit authorization and verified vanilla-equivalent security behaviour; a local handshake or endpoint comparison is not approval. No push, main merge, tag changes or release replacement without owner authorization.
