# Roadmap to the first stable release

SLRusted is currently a public beta. The roadmap is a set of readiness goals, not a guaranteed calendar or a commitment to implement every vanilla feature before 1.0.

## Beta priorities

- Fix reproducible gameplay and synchronization regressions, especially player movement, ordinary physics, facility interaction, round transitions and late joins.
- Keep data extraction reproducible and versioned. Verify actual same-build inputs and native behavior rather than inferring parity from static names alone.
- Strengthen deterministic owner-thread behavior, long-running stability and controlled load/performance evidence on Windows and Linux.
- Maintain clear setup, update, reporting and plugin-author guides. Improve SDK contracts and tooling without suggesting arbitrary features are already implemented.
- Preserve ordinary authentication, authorization, global bans and lifecycle safety; qualify public hosting independently of a successful local test.

## Before a release candidate

- Freeze new features and document known limitations.
- Select an exact source SHA and matching data/SDK revisions, and run scoped plus broader regression gates, recording failed, ignored and missing tests honestly.
- Verify native packages on the intended Windows and Linux targets, including platform library requirements, startup, normal shutdown and rollback.
- Run original-client acceptance for priority gameplay and representative use cases, and separate controlled performance/load acceptance from correctness tests.
- Resolve licensing/distribution decisions before representing the project as having a finalized release license. Publish no proprietary game data or private operator configuration.

A stable release is a maintainer decision based on demonstrated readiness and clear support boundaries. Later releases can extend compatibility and SLForge capabilities without making the first release an unbounded parity project.
