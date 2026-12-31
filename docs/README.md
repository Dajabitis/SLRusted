# SLRusted documentation

Current public entry point for the `0.1.0-beta.1` / SCP:SL 15.0 PB2 development line. Start with the guide that fits what you want to do.

## Server operators and testers

1. [Getting started](GETTING_STARTED.md): prerequisites, build/artifact selection, private data, example configuration, local startup and graceful shutdown.
2. [Game data](DATA.md): same-version extraction, required files, metadata updates and safe staging.
3. [Compatibility and support](COMPATIBILITY.md): supported target, current verification, known gaps and how to interpret test results.
4. [Deployment](DEPLOYMENT.md): Windows/Linux supervision, upgrade and rollback checklist.
5. [Operations](OPERATIONS.md): deeper operator runbook, packaging and qualified online-mode considerations. This includes historical engineering procedures; check their scope and date before reuse.

## Plugin developers

- [SLForge developer guides](dx/README.md), beginning with [Getting Started](dx/Getting-Started.md).
- [Commands](dx/Commands.md), [Events](dx/Events.md), [Lifecycle](dx/Plugin-Lifecycle.md), [Scheduling](dx/Scheduling.md), [Thread Safety](dx/Thread-Safety.md), [Configuration](dx/Configuration.md), [Packaging](dx/Packaging.md).
- [Migration from EXILED](dx/Migration-EXILED.md) and [Migration from LabAPI](dx/Migration-LabAPI.md) describe concept mappings and limitations, not drop-in compatibility.
- [Current SDK/Host contract](SLFORGE-CURRENT.md) and [capability ledger](SLFORGE-PUBLIC-CAPABILITIES.md) for the exact API boundary.

## Core developers and contributors

- [Contributing](../CONTRIBUTING.md) and [architecture](ARCHITECTURE.md).
- [Concurrency](CONCURRENCY.md), [custom worlds](CUSTOM-WORLD.md), [unified build](UNIFIED-BUILD.md).
- [Roadmap](ROADMAP.md), [changelog](../CHANGELOG.md), [status and evidence](../STATUS.md), and [history](HISTORY.md).
- [Security and responsible reporting](../SECURITY.md).

Treat dated alpha, PB1, benchmarking and NextGen design reports as historical or research-specific evidence unless the current status explicitly admits them. If a guide and current code disagree, prefer the current code and verified tests; report the discrepancy.
