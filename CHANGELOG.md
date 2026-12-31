# Changelog

## PB2 gameplay and physics fixes · 2026-12-31

- Match character slope and steep-face handling, terrain triangle diagonals, ordinary pickup angular speed, and measured simple-contact restitution/velocity-change behavior more closely to the Unity reference.
- Restore authored Surface personnel lockers, their contents and chamber animation data using the updated extraction tools; no proprietary extracted asset or scene data is shipped in this source update. Regenerate the operator's admitted data with the updated tools.
- Restore distinct CHECKPOINT_EZ_HCZ_A/B names and retain the SCP-953 containment correction. Restore the native MicroHID pedestal pickup sound-preference marker and its first-equip lifetime; the audible stand unplug itself still needs an original-client check.
- Correct ordinary pickup collisions with breakable glass: resolve the exact window group rather than its containing room. Preserve the stock impact eligibility and window health.
- Correct SCP-1507 and SCP-1509 gameplay feedback paths. For SCP-1509, suppress the duplicate world confirmation clip only for its owner; spectators and other recipients keep the ordinary confirmation, and hitmarkers are unchanged. The previous audio routing is available for comparison with `SLRUSTED_SCP1509_OWNER_AUDIO_QA=0`.
- Respect stock room/connector clutter conflicts during facility generation so colliders of identified conflicting decorative subtrees do not remain in the server scene. Regenerate admitted collider data with the new extractor; old data without the metadata remains supported.
- Send the native shutdown notification to ready clients during a graceful stop, rather than a round-restart message. Handle documented Windows console control events on a best-effort basis; forced termination cannot guarantee delivery.
- Keep the measured zero-spin pickup experiment behind the explicit Cargo feature `sl-physics/experimental-ordinary-zero-spin-qa`, off by default. The experiment improves ordinary floor settling in controlled and client observations but does not yet match raised releases or oblique wall contacts. Do not treat it as full PhysX parity or enable it by default.

## Gameplay fixes · unpublished, 2026-12-30

- The surface warhead panel's start button and card reader are where the game has them. The server measured the distance to a place 7 m away, because the panel moves at the start of the round and they do not.
- Northwood staff and players with a reserved slot get into a full server, as in the game. They were let through the first check and then disconnected. `reserved_slots` in `config_gameplay.txt` works. Without it there are as many as there are players in `UserIDReservedSlots.txt`.
- Players are disconnected at once when the server stops, as in the game. Before, their ping climbed until they timed out.
- `hp` sets health past the maximum, as in the game. Healing still stops at the maximum.

## Physics and movement fixes · unpublished, 2026-12-29

- SCP-018 hurts only players whose body it touches, and starts to bounce on its own at the same moment as on the original 15.0 server.
- SCP-018 and SCP-2176 thrown away with T activate on a hard hit. SCP-244 thrown away with T flies forward instead of falling at the feet.
- Boxes without any thickness stop things again, among them some panes of the checkpoint between Heavy and Entrance.
- Jumping up stairs no longer drops the server's copy of the player through them.
- A door that shuts on a player no longer lifts them up its frame.
- Landing after noclip no longer kills.
## Faster physics queries and doors · unpublished, 2026-12-29

- The server only looks at objects that changed when it sends updates, not at every object of the map.
- A round restart no longer waits 3.2 seconds before the new map is made. The map is made while the players load, as in the game.
- Doors are found directly by their object and remember their rooms. The PR author reported lower idle CPU use; performance has not yet been independently benchmarked.
- Physics queries skip distant bodies in groups instead of testing each one, which matters with thousands of admin toys.

## 15.0 PB2 Central Server trust · unpublished

- Require an operator-provisioned master public key and a verified token key for Online Mode. Use the PB2 cache layout and refresh intervals, keep network refresh opt-in, and preserve global ban enforcement. See [Operations](docs/OPERATIONS.md#pb2-online-mode).

## SLForge alpha current-contract cleanup · unpublished, 2026-12-21

- Make the public C# event surface typed-only: subscribe through `Events.*`, including grouped `Events.ItemUse.*` / `Events.Reload.*`. Removed virtual `On<Event>` hooks, `Legacy*` delegates/properties, `Bind*Legacy`, `PluginNotifications`, generic `Events.Subscribe<T>` and flat `ItemUse*`/`Reload*` forwarders. Both hosts dispatch typed subscribers only; staged Before* rollback and sticky-cancel rules are preserved ([breaking cleanup](docs/SLFORGE-BREAKING-CLEANUP.md)).
- Require plugin manifest `apiVersion: 2` and advance the SDK assembly generation to `2.0.0.0`. Host, Loader, Packages and ManifestTool refuse `apiVersion: 1` with a clear recompile diagnostic; rebuild SDK, host and plugins together. Named remains the functional/performance reference host with the same manifest version ([current contract](docs/SLFORGE-CURRENT.md)).
- Remove `slforge/compatibility/**`, legacy notification/migration tests, old-ABI/Named-shim fixtures and old-provider/historical-prefix test arms; converted witnesses and examples use typed subscriptions and one typed trace row per fact. Greenfield events and commands stay cohort-flag gated, and Named-only mutating gameplay APIs are not yet Greenfield-provided. Managed compile/smoke passed (SDK.Tests 1002 assertions, Host.LoaderContracts 15 PASS including explicit `apiVersion: 1` refusal, Host.GameContracts PASS). On final verified commit `d7546cf5` (production code identical to `122b49ea`), Windows and Linux verification passed: 12/12 installed arms plus managed boundary, Handcuff 4/4 typed-only arms, Outcome named/green, 20/20 Linux current-contract cases, and ordinary Greenfield/Named Linux restart; see `docs/SLFORGE-CURRENT.md` for exact evidence. Broader route regression, performance parity and Named cutover remain outside this entry.

## Custom World infrastructure · unpublished, 2026-12-14

- Opt-in `generation = "disabled"`: sends the verified `SeedSynchronizer` generation-disabled seed (−1), builds no vanilla facility, and requires operator `custom-spawnpoints.json`. Vanilla mode unchanged.
- Physics-only colliders with no replicated object (Rust SDK + Session), `overlap_box`/`check_box`, sampled capsule cast/overlap queries with batch equivalents, and trigger reporting on hits/overlaps.
- Custom zones with per-player forced fog (`FogControl`), batch primitive spawning for public and private visuals, and a harness-level demo custom map. Server-controllable falling snow was investigated and does not exist on the stock client; only fog is controllable (see [Custom World](docs/CUSTOM-WORLD.md)).
- C# facades (`Environment`, `Visuals`, `PhysicsBodies`) on the existing ABI; C# zones and no-NetObject physics colliders await appended WorldApiV1 slots.

## Alpha 5 · Windows x64 release candidate 36a42348 · 14 December 2026

- Recorded all five corrected regressions in the strict workspace log. The paired capture matched 582/582 map objects with 713 identical components; 45 known component differences remain excluded.
- Cargo reported 2,402 ok, 0 failed and 9 ignored. Fourteen `ok` results returned early. The [release candidate guide](docs/archive/pb1/RELEASE-CANDIDATE.md) identifies each skip, the missing fixture or scenario, the tested executable and its SHA-256.
- Both offline SLForge modes started and exited cleanly. Multiplayer passed 92/92 steps three times on seed 424242 (276/276 total). This is a local candidate; original-client acceptance is still pending.

## Alpha 5 · Dedicated 15.0 Public Beta 1 reference update

- Match the Surface panel's local spawn position and initialize the emergency generator countdown from its extracted activation duration. Strict map comparison now requires paired captures from the same Dedicated version.
- Check the primary NTF wave immediately before and at the 14.1-second animation deadline. Keep the guard inventory and keycard assertions.
- Refresh the private seed 12345 layout and player snapshots from Dedicated 0b66881b. The release adds Rappelling to the initial effect list and a helicopter sequence to Surface identities. The captures stay outside Git.

## Alpha 5 unified candidate · local only

- Merged December server sync, gameplay parity and SLForge ABI 22. RoundStarted fires once after assignment and reports PlayersSpawned. The optional eight-word interest sink preserves the ABI 22 family gates.
- Flush pending item events on disconnect death before inventory teardown. A regression checks one notification for the dropped medkit across cleanup and the next tick.

## Alpha 5 overnight gameplay parity — unpublished, 2026-12-14

- Firearms: buckshot `MaxHits` damage divisor/per-target cap and miss-sized hitmarker, 7f airborne inaccuracy penalty, Disruptor rapid handler and single-shot final-count divisor, A7 forward-sphere burn with duration cap, SCP-127 `Scp127Bullets` death translation, random map-pickup attachment codes, SCP-item category limit 2, Disruptor/MicroHID unconditional dropping, and no chamber double-count for SCP-914 revolver ammo.
- SCPs: SCP-049-2 bloodlust constants (0.3 s / 0.125 / 0.25 per tick), SCP-049 sense duration clear and unconditional `TargetNull` resurrection error, SCP-079 zero spawn aux plus warhead signal-loss/Surface-camera forcing and conditional warhead immunity, SCP-939 claw cooldown 0.72 s, SCP-953 grapple disguise fallback (last same-team, then random role disguise).
- Server behaviour: AFK manager with kick message and immunity, lethal disconnect damage behind `disconnect_drop`, intercom timing config, `914_mode` and YAML `pd_exit_count` wiring, vanilla spawn-protection defaults (enabled, prevent-all, 12 s), warhead wave timers capped at 60 s for nearly-ready waves, BarbedWire pulse, Decontaminating Cassie override, `ScpReviveBlockMessage` handling, and `DoorPermissionFlags.All` corrected to `0x7FF`.
## SLForge SDK stabilization (unpublished, 2026-12-14)

- Keep ABI 22 and public signatures; avoid unused damage snapshots on an empty native bus and redundant stack materialization in optimized handlers.
- Share immutable identity fields and use borrowed lookup in the warmed timing sink. Keep generation, owner, validation, cancellation and rollback checks.
- Add [comparative fanout measurements and caveats](docs/archive/slforge/SLFORGE-DAMAGE-MEASUREMENTS.md) and a [proposal for generated service wrappers](docs/archive/slforge/SLFORGE-NATIVE-WRAPPER-PLAN.md). No runtime migration.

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
