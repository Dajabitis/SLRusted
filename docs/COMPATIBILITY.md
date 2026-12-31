# Compatibility and verification

Current runtime milestone: `06052463f7a1279068f609dc6b10f164e59a7553`, published on the `beta` branch on 31 December 2026. Documentation-only commits can follow it without changing executable behavior. This is a scoped beta status, not a full parity claim.

## Target and platform

| Area | Current status |
| --- | --- |
| Game | SCP:SL 15.0 Public Beta 2, Dedicated build `27538155`, version `78f82a89` (Unity 6000.4.11f1 reference) |
| Windows | x86-64 native release built for the milestone; selected server/physics/gameplay regressions checked |
| Linux | x86-64 native WSL Ubuntu 22.04 release and shutdown tests checked; that artifact requires glibc 2.35 |
| Original client | Ordinary integration and selected owner-operated local scenarios have passed; not all gameplay is accepted |
| Online Mode | Previously qualified with an existing authorized verified server credential; new-server verification and current-release production qualification remain separate |
| SLForge | Greenfield managed host, current SDK assembly `2.0.0.0`, plugin manifest API `2`; see [contract](SLFORGE-CURRENT.md) |

The earlier public prerelease archive was produced from a different source revision. Verify its manifest before use. A build on one Linux distribution is not an assurance of compatibility with an older glibc or with every distribution.

## Selected verification at this milestone

- The Windows and Linux milestone release executables were built and their embedded Git revisions checked.
- Windows scoped checks on the integration path included 156 physics-library passes (3 ignored), strict ordinary glass regression, SCP-1507 and SCP-1509 feedback, personnel-locker fixture, restored A/B checkpoint naming and MicroHID markers. The exact shutdown notification and Windows console-event tests passed. These were selected staged gates, not a single new full-workspace acceptance run.
- Native Unity/Rust differential fixtures and strict map fixtures exposed differences in item settling and generated decorative colliders. The connector clutter correction passed 4 Rust tests (including five generated map seeds) and 4 extractor tests. The operator then confirmed ordinary wall movement improved in the client.
- The operator confirmed the corrected shotgun behavior, ordinary item behavior and removal of duplicated SCP-1509 owner audio in the respective local candidates. Original Dedicated comparison also showed that some Surface panes do not break from SCP-1509 and that the current MicroHID stand unplug sound is absent in vanilla PB2. Those observations were not used to invent new server-side effects.
- Linux `SIGINT` and `SIGTERM` handling was exercised inside an isolated native witness, and the common graceful-shutdown message regression passed in a native Linux Cargo test. The exact shutdown notification passed on Windows as well. The original-client shutdown dialog was not independently recorded before the owner authorized publication.

See the [changelog](../CHANGELOG.md) and [status/evidence log](../STATUS.md) for historical results. An ignored, skipped, missing or early-return fixture is not a PASS. A build or unit test is not a full in-game acceptance.

## Known limitations and non-goals

- **Physics:** the engine is not PhysX. Stable/default physics uses the ordinary solver; the optional `sl-physics/experimental-ordinary-zero-spin-qa` Cargo feature remains opt-in and off by default. It improves some ordinary pickup settling cases but diverges on raised and oblique wall contacts. Do not treat it as general physics parity or use it as an unqualified production default.
- **Gameplay:** not every role, item, effect, animation, edge case or late-join scenario has been independently validated in 15.0 PB2. Some behaviors may differ even when raw protocol IDs match.
- **Data:** authored content and collider metadata must be regenerated or admitted for the exact target. Unsupported/unresolved decorative targets are retained rather than guessed. No private game data is shipped.
- **Plugins:** C# plugins are trusted in-process code, not sandboxed. Rust modules are statically linked; dynamic Rust plugin ABI, arbitrary custom roles and drop-in EXILED/LabAPI/Harmony compatibility are not promised. The NextGen event catalog is separate from the implemented SDK surface.
- **Online and performance:** a previously successful authorized listing is not universal Central approval, full security qualification or a production load benchmark. Preserve normal verification and global bans. Requested tick rate, performance estimates and scoped tests are not SLA guarantees.
- **Shutdown:** graceful exits can notify clients; an abrupt kill, crash or operating-system forced termination cannot guarantee delivery.

Report ordinary bugs with the source SHA, game build, platform, expected behavior and observed result, using [Contributing](../CONTRIBUTING.md). Use the [security policy](../SECURITY.md) for sensitive reports.
