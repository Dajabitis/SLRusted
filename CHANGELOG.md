# Changelog

## SLForge SDK stabilization (unpublished, 2026-12-14)

- Keep ABI 22 and public signatures; avoid unused damage snapshots on an empty native bus and redundant stack materialization in optimized handlers.
- Share immutable identity fields and use borrowed lookup in the warmed timing sink. Keep generation, owner, validation, cancellation and rollback checks.
- Add [comparative fanout measurements and caveats](docs/SLFORGE-DAMAGE-MEASUREMENTS.md) and a [proposal for generated service wrappers](docs/SLFORGE-NATIVE-WRAPPER-PLAN.md). No runtime migration.

## SLForge public SDK · unpublished, 2026-12-14

- Add [C# and Rust examples](slforge/README.md) for joins, staged damage decisions, per-item state, stacked effects, permission-gated commands and map interactions. The Rust host explicitly opts in; no dynamic Rust loader is introduced.
- Keep gameplay in the existing server registries. Capture custom-item state before consumption; reuse definitions but not instances across round replacement. Reject stale unregister requests.
- **Rebuild the server, managed host, SDK and plugins together.** Managed ABI 22 changes damage and completed-use payloads and the unregister signature. Plugin manifest `apiVersion` remains 1.

## SLForge Custom Effects · unpublished, 2026-12-14

- Add server-side, independently timed custom effects for Rust modules and C# plugins, with cancellable application, periodic healing, per-instance state and generation-checked cleanup. Managed ABI 21 requires rebuilding SDK and host together.
- Exercise real custom-item use, ticking, cancellation, reload, restart and unload via the gameplay fixtures. No client schema extension.

## Alpha 5 December beta sync — unpublished

- Schedule primary NTF rappelling from the extracted helicopter rig and send deployment and cleanup RPCs. Wait for the last dummy before departure.
- Apply the updated SCP-953 selection weight while preserving the availability check.
- Report empty collision assets separately from failed decodes.

## Alpha 5 integration — unpublished, 2026-12-13

- Integrate gameplay, SLForge and concurrency with the Phase 2 movement, elevator, observer, ChaosCar and grapple changes.
- Preserve both replication visibility checks and defer managed work until physics is ready. Refuse missing or incomplete mandatory geometry.
- Check the loaded SDK table prefixes before starting the host. Preserve append-only extensions and reject reordered slots, even at equal size.
- Apply gameplay model offsets and SCP-096 capsule scaling to SLForge queries. Honor cancelled role changes during escape, resurrection and flock spawning.
- Send the departed simulator to a newly ready observer before the next tick. Exact native frozen-pose parity is still blocked.

## Unreleased — documentation consolidation, 2026-12-12

- Consolidate the active documentation around STATUS, PLAN, original-client QA, architecture, operations and SLForge. Preserve dated reports in a separate private history archive and retain original source-linked reference paths.
- Correct stale claims that the 15.0 server stage is complete; distinguish candidates, isolated evidence, missing fixtures and original-client QA.
- No gameplay, configuration, protocol, tests, build version or release artifact changes. The supplied snapshot's Cargo version remains `0.1.0-alpha.4`.

## Alpha 5 — 15.0 migration (unpublished; Phase 2 open)

- Assembly layout/extractors, regenerated 15.0 schema/world, version gates and wire adaptations; local transport/auth interop.
- New Surface rooms/seasonal content, elevator and door changes, two-range radio, role flags including ShowIntroScreen, SCP-953 and ChaosCar server modules.
- Isolated integration reports cover Gate A, passenger movement, SCP-173 viewer lifecycle, ChaosCar 13-byte settings, active grapple observer state and per-schema smoke/test updates.
- Native locker curve regression passed on 600 frames; strict seasonal fixture correction. SCP-018 divergence, terminal SCP-953 late join, missing Oracle records, full strict workspace, Linux and client acceptance remain open. See [STATUS](STATUS.md) for exact evidence and SHA boundaries.

## Alpha 4 — 14.2.9 local candidate (unpublished)

- Animated locker colliders, pickup waypoint bindings, wake/revalidation and online late-join ordering.
- Ordinary drop frame velocity, pitch, free-fall displacement, angular cap and sleep; SCP-018 local contact/sweep improvements. Final client retake and continuous trajectory parity not established.

## Alpha 3 — 2026-12-05, private pre-release `alpha3-pre`

- SCP-127 pickup greeting, draw and ammunition; shotgun reload/pump transition; Logicer empty reload; movement/door curves and stationary ragdoll stale velocity.
- Windows and Linux x86_64 packages; owner accepted selected earlier builds. Final shotgun transition not independently accepted here.

## Alpha 2

- Configuration bootstrap/reload, BOM and precedence, managed plugin scopes/dependencies and settings creation; gameplay/protocol/physics stabilization and private fixture tests.

## Alpha 1

- Initial integrated 14.2.9 candidate: gameplay, physics, security, version reporting, graceful shutdown, Windows/Linux packaging and recorded parity limitations.

Historical release reports are preserved outside the active docs. See [History](docs/HISTORY.md).
