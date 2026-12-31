# SLRusted 0.1.0-beta.1

The active public `beta` branch targets SCP: Secret Laboratory **15.0 Public Beta 2**, Dedicated build `27538155` (version `78f82a89`). The project is independently maintained and is not an official Northwood Studios server product.

- Source milestone: `06052463f7a1279068f609dc6b10f164e59a7553` (31 December 2026). Later documentation commits may have identical runtime code.
- This milestone includes 56 commits after the preceding public beta revision `a25fea32`, covering gameplay, physics, glass, lockers, decorative collision conflicts, audio and orderly shutdown.
- Windows and Linux were checked on the milestone. See [Compatibility](docs/COMPATIBILITY.md) for precise scope; a targeted PASS is not a full gameplay or load-test acceptance.
- Public source contains no private game data. Release archives, if used, must be matched to the exact source SHA and local data set. See [Getting started](docs/GETTING_STARTED.md) and [Game data](docs/DATA.md).

Start with offline loopback. Online Mode/public listing are a distinct operational and authorization boundary; use only authorized credentials, trust material and approved configuration. See [Operations](docs/OPERATIONS.md#pb2-online-mode).

This is a testing release. Report reproducible regressions through ordinary issues, and sensitive vulnerabilities through [Security](SECURITY.md). Do not publish proprietary assets, credentials, private logs, or crash/exploitation recipes.
