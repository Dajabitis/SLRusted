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
- [Custom worlds](CUSTOM-WORLD.md), [unified build](UNIFIED-BUILD.md), and [engineering references](reference/README.md).
- [Roadmap](ROADMAP.md), [changelog](../CHANGELOG.md), and [status and evidence](../STATUS.md).
- [Security and responsible reporting](../SECURITY.md).

## Documentation layout and research records

| Location | Purpose |
| --- | --- |
| [docs/](README.md) | Stable public guides, current contracts and compatibility references |
| [dx/](dx/README.md) | Plugin development and migration guides |
| [dx/status/](dx/status/ACCEPTANCE.md) | Developer-experience qualification records |
| [reference/](reference/README.md) | Network and optional tooling implementation notes |
| [archive/](archive/README.md) | Dated PB1, PB2 and SLForge engineering records |
| [bench/](bench/METHODOLOGY.md) | Benchmark methodology, plans and measured evidence |
| [lab/](lab/API-COVERAGE.md) | Experimental lab coverage and runbooks |
| [nextgen/](nextgen/PROJECT-STATE.md) | NextGen design, plans and stage-specific evidence |
| [proposals/](proposals/) | Unmerged research proposals; not shipped behavior |
| [HISTORY.md](HISTORY.md) | Legacy paths, historical documents retained for source/tool references |

The root also retains established contract files, machine-readable ledgers and SDK packaging inputs. Their paths are part of existing tooling or published references; filenames alone do not establish current support. The [Alpha 5 concurrency audit](CONCURRENCY.md) is historical, not a current scheduler guarantee.

Treat dated alpha, PB1, benchmarking and NextGen design reports as historical or research-specific evidence unless current status explicitly admits them. If a guide and current code disagree, prefer the current code and verified tests; report the discrepancy.

## Maintaining the documentation

- Update the existing guide that owns a subject; start new operator or plugin documentation from the relevant section above.
- Put dated research and old candidate results under the scoped archive or existing research directory rather than the root.
- Keep generated contracts, SDK packaging inputs and evidence referenced by tools at their established paths unless their consumers are deliberately updated.
- Link to a specific source revision for historical claims and distinguish planned, source-only, tested and client-confirmed behavior.
- Do not publish private game data, credentials, raw private traces or local evidence bundles.
