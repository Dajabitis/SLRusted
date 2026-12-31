# SLRusted

An independent dedicated server implementation for **SCP: Secret Laboratory**, written in Rust. SLRusted aims to work with the original game client, reproduce vanilla gameplay, and provide a maintainable, extensible server without a Unity Dedicated Server process.

**Current development:** `0.1.0-beta.1` · SCP:SL 15.0 Public Beta 2 · Windows x86-64 / Linux x86-64.

[Releases](https://github.com/klo344343/SLRusted/releases) · [Beta source](https://github.com/klo344343/SLRusted/tree/beta) · [Documentation](docs/README.md) · [Report a bug](https://github.com/klo344343/SLRusted/issues)

> SLRusted is a community project, not a Northwood Studios product. Beta builds are intended for testing. Compatibility is still being developed; the project does not claim complete vanilla parity or unrestricted production readiness.

## What the project provides

- An independent Rust server core with an owner-thread gameplay model, LiteNetLib-compatible transport and Mirror-compatible replication.
- Seeded facility generation, roles, items, SCP abilities, Remote Admin, round logic and a hybrid collision/Rapier physics implementation.
- **SLForge**, the extension layer for managed C# plugins and statically linked Rust modules. The current managed host is Greenfield.
- Native Windows and Linux builds, local regression tools and versioned data extraction from a matching game installation.

The implementation is substantial, but not every individual behavior has been validated against the original client. See the [compatibility and testing status](docs/COMPATIBILITY.md) before deploying or planning a plugin.

## Getting started

1. Read the [installation and local test guide](docs/GETTING_STARTED.md).
2. Obtain a matching, verified server build **and** the required private game data. The repository does not distribute proprietary game assemblies, extracted runtime assets or operator profiles.
3. Begin with the loopback-only/offline configuration. Confirm the exact binary version before testing.

From a complete checkout, the ordinary native build is:

```sh
cargo build --locked --release -p slrusted --jobs 2
```

This builds the server, not a complete deployable kit with the required data and optional managed host. For a minimal local run, see the [quickstart](docs/GETTING_STARTED.md#4-start-and-stop-the-server).

## Documentation

| Guide | Purpose |
| --- | --- |
| [Documentation index](docs/README.md) | Choose a guide by role |
| [Getting started](docs/GETTING_STARTED.md) | Requirements, local setup, first run and shutdown |
| [Game data](docs/DATA.md) | Matching source data, extraction, updates and privacy |
| [Compatibility](docs/COMPATIBILITY.md) | Supported target, verified results and known limitations |
| [Architecture](docs/ARCHITECTURE.md) | Runtime, crate map, physics and extension design |
| [SLForge plugin guides](docs/dx/README.md) | C# SDK, events, commands, packaging and migration |
| [Deployment](docs/DEPLOYMENT.md) | Windows/Linux operation, upgrades and rollback |
| [Operations](docs/OPERATIONS.md) | Deeper maintainer and operator runbooks |
| [Roadmap](docs/ROADMAP.md) | Priorities and stable-release gates |
| [Changelog](CHANGELOG.md) | Development history and fixes |
| [Contributing](CONTRIBUTING.md) | Development setup, testing and pull requests |
| [Security](SECURITY.md) | Responsible reporting |

## Branches and releases

`beta` is the active public beta integration branch. Published release artifacts are tied to the source revision recorded in their release manifest; do not assume an older release contains the latest beta commits. [Status](STATUS.md) distinguishes current results from historical qualification.

The current Cargo workspace declares `MIT OR Apache-2.0`; there is not yet a separate project license text in this checkout. See the [existing distribution license notice](tools/release/assets/LICENSE-NOTICE.txt). This documentation update does not change licensing terms. SCP: Secret Laboratory and its assets remain the property of their respective rights holders.
