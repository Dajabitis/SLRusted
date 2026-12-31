# Documentation history and evidence index

The 12 December 2026 cleanup separates durable guides and current status from historical research. The original documentation snapshot is preserved unchanged in the separate private `SLRusted-documentation-history-20261212.zip` (including `ARCHIVE-MANIFEST.json` with original paths and SHA-256). Keep it outside Git; it is not a public release or a current parity claim. The current source archive does not include that external history ZIP to avoid reintroducing bulk into the checkout.

## January 2027 layout

The dated PB1, PB2 and SLForge records from the public beta tree now live in [the archive](archive/README.md). Network and optional Windows tooling notes are grouped in [engineering references](reference/README.md). Git history preserves the original paths and contents; cross-links in the current tree follow the new locations. Existing code-linked reports, generated ledgers and package inputs intentionally stay at their established paths. No evidence bundle has been removed.

## Read first

- [Current status](../STATUS.md), [plan](../PLAN.md), [client QA](../CLIENT_QA_REQUIRED.md), [changelog](../CHANGELOG.md).
- [Architecture](ARCHITECTURE.md), [operations](OPERATIONS.md), [SLForge](SLFORGE.md).

## Original paths retained for code/tool references

These files are historical evidence, not active plans. They retain their original location so comments and tooling do not break:
- [protocol-coverage.md](protocol-coverage.md)
- [sl-bot-scenarios.md](sl-bot-scenarios.md)
- [central-server-gaps.md](central-server-gaps.md)
- [round4-simulation-report.md](round4-simulation-report.md)
- [physics-benchmark.md](physics-benchmark.md)
- [local-reference-vectors.md](local-reference-vectors.md)
- [resource-limits.md](resource-limits.md)
- [observability.md](observability.md)
- [map-geometry-findings.md](map-geometry-findings.md)
- [qa-physics-round2.md](qa-physics-round2.md)

- [round4-monitor-report.md](round4-monitor-report.md)
- [15.0-migration-map.md](15.0-migration-map.md)

## Where earlier reports went

| Topic | Original archive paths / groups |
|---|---|
| Release history | `docs/alpha*-*.md`, `docs/final-integration-report.md`, `docs/final-parity-report.md`, `docs/history/` |
| 15.0 migration | `docs/15.0-migration-map.md`, `docs/alpha5-release-notes.md` |
| 14.2.9 physics | `docs/alpha4-pickup-*.md`, `docs/alpha4-scp018-sphere-cast.md`, `docs/final-physics-report.md`, door/collider reports |
| Gameplay/network | commands/effects/items matrices, SCP-specific audits, protocol reports, voice and map reports |
| Security and operations | `docs/final-security-report.md`, `docs/server-operations.md`, `docs/vanilla-configuration.md`, `docs/release-process.md` |
| SLForge | `docs/slforge-*.md`, `docs/plugin-api.md`, `docs/qa-round2-slforge-integrated.md` |
| Performance | `docs/performance-audit/`, Round 1.5/2/2.5/3/4/5 reports, `docs/night-*` and raw CSV/text measurements |

The archive preserves original text, including stale status and old links. When reading it, use its own original relative paths and treat each run as historical. The active status incorporates the latest separately supplied December 11 reports (7df372c, 07457c4, 2b0bdd1, 021d273 and the final SCP-953 measurement); those separate handoffs and native local files remain with the owner, not silently merged into this source snapshot. Missing evidence is not PASS.

## Maintenance

Update the existing document that owns the information. Keep detailed dated experiment logs in a private evidence bundle rather than multiplying active Markdown reports. If a historical path is referenced in source, preserve it until a deliberate source change updates the reference. Never commit the external history ZIP, game-derived data or credentials. A history archive is for provenance, not permission to publish its contents.
