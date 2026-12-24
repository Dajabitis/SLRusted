# Stage 5 — World, Round, Services and Lifecycle Readiness Map (P3-MVP)

- Task: `task-60` (A4, `lifecycle-scheduler`).
- Baseline: `3fe0850f22b573b167c5c670c76ec5c3cf6225c0`, branch `feature/slforge-nextgen`.
- Artifact status: **STATIC READINESS MAP — DESIGN ONLY. No implementation, build, runtime test or acceptance is claimed.**
- Implementation gate: as of this baseline, `docs/nextgen/reviews/STAGE4-REVIEW.md` records S4-01..S4-05 as build/runtime not run and not accepted. Stage 5 work described here is **blocked on Lead confirmation of S4-01 runtime acceptance** and must not be mass-implemented before that gate.

Evidence labels used below:

- `STATIC` — inspected in the current catalog or source at the baseline above.
- `DESIGN` — proposed target behaviour; not implemented.
- `NOT RUN` — no build, test or runtime verification was performed for this map.
- `NOT ACCEPTED` — no acceptance claim is made.

## 1. Scope and sources

Sources of truth:

- `slforge/nextgen/contracts/events.v3.json` — 682 events, schema version 3, contract version 3.0.0; carries `eventKind`, `route` and `implemented`.
- `slforge/nextgen/contracts/source/target-catalog.json` — 682 target events; carries `delivery_phase`, `capability`, `phase`, `cancellation_supported`, `mutability`, `payload_type_proposal`, `arguments`, `current_slforge_routes`, `source_contracts`, `source_families` and `acceptance_refs`.
- Host ingress and service surfaces under `slforge/greenfield/SLForge.Host.Game`, `slforge/SLForge.SDK` and `slforge/nextgen`.

In scope: all **160** events whose `delivery_phase` is `P3-MVP` and whose domain is one of `facility`, `round`, `admin`, `warhead`. `facility` contributes `world_props` (80) and `generator` (17). `server_admin` and `warhead` cover the admin and warhead groups. "Services" in this map means the typed host service/snapshot/handle seams needed to service these events, including the generator service group; it is not a separate event domain.

Out of scope but relevant dependencies:

- The other 179 P3-MVP events (inventory, player, effect); this map does not assign or design them.
- The two P3-MVP player/session lifecycle entries (`SLF3.PLAYER.JOIN.LIFECYCLE`, `SLF3.PLAYER.LEAVE.LIFECYCLE`). They are outside these four domains but are prerequisites for correct session/round lifecycle ordering and must be coordinated with the player/session track.
- P3.1 and P4 events.
- Any implementation change. This document is the only deliverable.

## 2. Contract snapshot (STATIC)

P3-MVP contains 339 events. The 160 in this map break down by phase and cancellation as follows:

- 69 `pre` events, all cancellable; 69 `post`; 9 `state`; 13 `lifecycle`.
- 69 cancellable in total; 91 non-cancellable. All 69 pre events have `cancellation_supported=true`; no post, state or lifecycle event is cancellable.
- Mutability: 49 `pre_proposal`, 20 `veto_only`, 91 `read_only`. Veto-only pre events can cancel but must not receive payload mutations.
- 26 events have an existing legacy SLForge route; **134 have no route**. All 26 route references also have legacy host ingress references in source.
- 24 events have an `eventKind`; 26 have a route. Two routed events have `route` but `eventKind: null`.
- `implemented=false` for all 160. Generated descriptors exist, but the only generated payload classes in the current checkout are the damage payloads (`BeforeDamageArgs`, `AfterDamageArgs`); none of these 160 payload types is generated as a runtime class.
- All 160 public names are marked provisional requiring an ADR before freezing. Source confidence is 98 `source-confirmed` and 62 `inferred`.
- Three events have `type_conflicts` that need payload-type resolution: `SLF3.FACILITY.DAMAGE_DOOR.PRE` (`Player`), `SLF3.ROUND.END.LIFECYCLE` (`LeadingTeam`), `SLF3.ROUND.END.PRE` (`LeadingTeam`).

### 2.1 Workload by event group

| Group | Targets | Pre (vetoable) | Post | State | Lifecycle | Legacy route | Missing native ingress |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `world_props` | 80 | 35 | 37 | 8 | 0 | 7 | 73 |
| `generator` | 17 | 7 | 10 | 0 | 0 | 5 | 12 |
| `round_flow` | 28 | 11 | 5 | 0 | 12 | 9 | 19 |
| `server_admin` | 23 | 10 | 11 | 1 | 1 | 0 | 23 |
| `warhead` | 12 | 6 | 6 | 0 | 0 | 5 | 7 |
| **Total** | **160** | **69** | **69** | **9** | **13** | **26** | **134** |

Group definitions and implementation consequences:

- **`world_props`** is a mixed facility group, not only prop objects: doors, elevators, lockers, shooting-range targets, toys, SCP-330, tesla, decontamination, blood/bullet-hole placement, pickups, ragdolls, explosions and other world state. It has the largest passive-ingress and pre-veto surface.
- **`generator`** is the facility generator service lifecycle. It has no typed generator snapshot/command service today.
- **`round_flow`** carries the 12 round lifecycle entries plus connection and round-phase proposals/notifications. It is the source of the epoch cut.
- **`server_admin`** has no existing legacy route. Every admin event needs new native ingress and an authority review.
- **`warhead`** has five existing post routes but no pre routes.

## 3. Legacy ingress ledger (STATIC)

The following 26 targets have legacy routes. Route presence is **not** NextGen readiness: the current NextGen runtime only dispatches damage. See section 4 for the route-to-NextGen path.

| Target ID | Legacy route | EventKind (id) | Phase | Source contract(s) |
| --- | --- | --- | --- | --- |
| `SLF3.FACILITY.ADMIN_INTERACT_TOY.POST` | `AdminToyInteracted` | `AdminToyInteracted` (41) | post | slforge:FacilitySubscriptions.AdminToyInteracted (FULL) |
| `SLF3.FACILITY.AUDIO_LOG_PLAYBACK_START.POST` | `AudioLogPlaybackStarted` | — (route only) | post | slforge:FacilitySubscriptions.AudioLogPlaybackStarted (FULL) |
| `SLF3.FACILITY.DOOR_INTERACT.POST` | `DoorInteracted` | `DoorInteracted` (26) | post | labapi:PlayerEvents.InteractedDoor (FULL); slforge:FacilitySubscriptions.DoorInteracted (FULL) |
| `SLF3.FACILITY.ELEVATOR_USE.POST` | `ElevatorUsed` | `ElevatorUsed` (27) | post | slforge:FacilitySubscriptions.ElevatorUsed (FULL) |
| `SLF3.FACILITY.LOCKER_TOGGLE.POST` | `LockerToggled` | `LockerToggled` (28) | post | slforge:FacilitySubscriptions.LockerToggled (FULL) |
| `SLF3.FACILITY.SHOCK_TESLA.POST` | `TeslaShocked` | `TeslaShocked` (37) | post | slforge:FacilitySubscriptions.TeslaShocked (FULL) |
| `SLF3.FACILITY.CHANGE_DECONTAMINATION_PHASE.STATE` | `DecontaminationPhaseChanged` | `DecontaminationPhaseChanged` (38) | state | slforge:FacilitySubscriptions.DecontaminationPhaseChanged (FULL) |
| `SLF3.FACILITY.ACTIVATION_GENERATOR_STOP.POST` | `GeneratorActivationStopped` | `GeneratorActivationStopped` (59) | post | slforge:FacilitySubscriptions.GeneratorActivationStopped (FULL) |
| `SLF3.FACILITY.DOOR_GENERATOR_TOGGLE.POST` | `GeneratorDoorToggled` | `GeneratorDoorToggled` (58) | post | slforge:FacilitySubscriptions.GeneratorDoorToggled (FULL) |
| `SLF3.FACILITY.ENGAGE_GENERATOR.POST` | `GeneratorEngaged` | `GeneratorEngaged` (36) | post | slforge:FacilitySubscriptions.GeneratorEngaged (FULL) |
| `SLF3.FACILITY.GENERATOR_START.POST` | `GeneratorStarted` | `GeneratorStarted` (35) | post | slforge:FacilitySubscriptions.GeneratorStarted (FULL) |
| `SLF3.FACILITY.GENERATOR_UNLOCK.POST` | `GeneratorUnlocked` | `GeneratorUnlocked` (57) | post | labapi:PlayerEvents.UnlockedGenerator (FULL); slforge:FacilitySubscriptions.GeneratorUnlocked (FULL) |
| `SLF3.ROUND.CONNECTION_OPEN.PRE` | `ConnectionOpening` | `ConnectionOpening` (10) | pre | slforge:ServerSubscriptions.ConnectionOpening (FULL) |
| `SLF3.ROUND.CLOSE_CONNECTION.POST` | `ConnectionClosed` | `ConnectionClosed` (12) | post | slforge:ServerSubscriptions.ConnectionClosed (FULL) |
| `SLF3.ROUND.CONNECTION_OPEN.POST` | `ConnectionOpened` | `ConnectionOpened` (11) | post | slforge:ServerSubscriptions.ConnectionOpened (FULL) |
| `SLF3.ROUND.REQUEST_RESTART.POST` | `RoundRestartRequested` | `RoundRestartRequested` (62) | post | slforge:ServerSubscriptions.RoundRestartRequested (FULL) |
| `SLF3.ROUND.SPAWN_WAVE.POST` | `WaveSpawned` | `WaveSpawned` (31) | post | slforge:ServerSubscriptions.WaveSpawned (FULL) |
| `SLF3.ROUND.END.LIFECYCLE` | `RoundEnded` | `RoundEnded` (30) | lifecycle | exiled:Server.RoundEnded (INVENTORY); labapi:ServerEvents.RoundEnded (FULL); slforge:ServerSubscriptions.RoundEnded (FULL) |
| `SLF3.ROUND.ENTER_PLAYER_WAIT.LIFECYCLE` | `WaitingForPlayersEntered` | — (route only) | lifecycle | slforge:ServerSubscriptions.WaitingForPlayersEntered (FULL) |
| `SLF3.ROUND.RESTART.LIFECYCLE` | `RoundRestarted` | `RoundRestarted` (63) | lifecycle | exiled:Server.RestartingRound (INVENTORY); labapi:ServerEvents.RoundRestarted (FULL); slforge:ServerSubscriptions.RoundRestarted (FULL) |
| `SLF3.ROUND.START.LIFECYCLE` | `RoundStarted` | `RoundStarted` (29) | lifecycle | exiled:Server.RoundStarted (INVENTORY); labapi:ServerEvents.RoundStarted (FULL); slforge:ServerSubscriptions.RoundStarted (FULL) |
| `SLF3.WARHEAD.CANCEL.POST` | `WarheadCancelled` | `WarheadCancelled` (50) | post | slforge:FacilitySubscriptions.WarheadCancelled (FULL) |
| `SLF3.WARHEAD.DETONATE.POST` | `WarheadDetonated` | `WarheadDetonated` (33) | post | exiled:Warhead.Detonated (INVENTORY); labapi:WarheadEvents.Detonated (FULL); slforge:FacilitySubscriptions.WarheadDetonated (FULL) |
| `SLF3.WARHEAD.LEVER_TOGGLE.POST` | `WarheadLeverToggled` | `WarheadLeverToggled` (56) | post | slforge:FacilitySubscriptions.WarheadLeverToggled (FULL) |
| `SLF3.WARHEAD.PANEL_UNLOCK.POST` | `WarheadPanelUnlocked` | `WarheadPanelUnlocked` (69) | post | slforge:FacilitySubscriptions.WarheadPanelUnlocked (FULL) |
| `SLF3.WARHEAD.START.POST` | `WarheadStarted` | `WarheadStarted` (32) | post | labapi:WarheadEvents.Started (FULL); slforge:FacilitySubscriptions.WarheadStarted (FULL) |

Facts to carry into implementation:

- Of the 26, 20 are `post`, 4 are `lifecycle`, 1 is `pre` (`SLF3.ROUND.CONNECTION_OPEN.PRE`) and 1 is `state` (`SLF3.FACILITY.DECONTAMINAT.STATE`).
- Existing legacy ingress lives in `slforge/greenfield/SLForge.Host.Game/Events/Facility/FacilityNotifications.cs` and the round/server ingress files (`Events/Server/RoundIngress.cs`, `ServerNotifications.cs`, `RoundObservationsIngress.cs`). Those paths publish legacy plugin events; they do not publish NextGen typed events.
- Both `SLF3.FACILITY.AUDIO_LOG_PLAYBACK_START.POST` (`AudioLogPlaybackStarted`) and `SLF3.ROUND.ENTER_PLAYER_WAIT.LIFECYCLE` (`WaitingForPlayersEntered`) have a route but no `eventKind`. NextGen must either use target-ID dispatch for both or allocate `eventKind`; it must not silently drop them because a descriptor is `null`.
- The legacy route set must not be assumed to be sufficient for NextGen. The 134 catalog-only events need new native report routes before they can be dispatched.
- All route names and handlers are static source references. No runtime exercise of these ingress points was performed for this map.

## 4. Target runtime path

### 4.1 Common pipeline (DESIGN)

```text
native authoritative state change / native decision point
  or existing legacy route for one of the 26 routed targets
        |
        v
host ingress (owner thread)
  -- stamp target id, generation, round epoch, world generation,
     operation/correlation id, and entity handles/revisions
        |
        v
gate: active generation + current round epoch + current world generation
      + valid handle/revision
        |
        +-- pre (69): stage -> ordered veto/mutation surface -> native validate/commit
        |              accepted commit -> post/state; veto/failure -> no post/state
        +-- post/state/lifecycle (91): read-only dispatch after authoritative state exists
```

Design rules:

1. Native state remains authoritative. NextGen handlers do not write world, round, generator, admin or warhead state directly; pre events propose changes that native validates and commits.
2. A committed pre event must be tied to its commit by a correlation/operation id so the corresponding post event cannot be orphaned or duplicated. Damage currently uses a damage id; the other 160 need an equivalent typed operation context.
3. `veto_only` pre payloads are read-only. `pre_proposal` payloads expose only the documented mutable fields. `read_only` post/state/lifecycle payloads must be immutable snapshots.
4. A veto or native commit failure suppresses every post/state event for that operation. A handler failure policy must match the S4-01 dispatch policy; this map assumes fail-closed pre handling and isolated read-only dispatch, subject to that existing decision.
5. Handler ordering is only defined where the existing event order contract defines it. That contract is currently damage-specific; a non-damage ordering policy is an open API decision (see section 6).
6. Dispatch must be owner-thread only; an inactive generation receives no new callbacks. In-flight work may finish, but it must not schedule a later callback without a live lease.
7. Target IDs are the NextGen dispatch identity. Legacy route names are transport/ingress names and must not become a second event identity.

### 4.2 Per-group runtime path

| Group | Concrete ingress path | Runtime/service prerequisites | Phase-specific constraints |
| --- | --- | --- | --- |
| `world_props` | Six existing post routes plus one existing state route can bridge through the legacy host handlers. The other 73 targets need additive native facility callbacks at the relevant native action/report point (door/elevator/locker/target/toy interaction, decontamination, spawn/effect and state-change events). | World snapshot/service with world generation, entity handles and revisions; an operation/correlation context; map/state refresh after commit for post/state payloads. | 35 pre targets are cancellable proposals at native action boundaries (28 pre_proposal, 7 veto_only). A veto must prevent the native action; post/state must not be emitted in that case. Spawn/effect targets must not become a way for NextGen to write world state directly. |
| `generator` | Five existing post routes bridge through the current facility generator notifications. Seven pre and five post targets need new generator ingress at the native generator activation/stop/unlock/interaction points. | Typed generator service/snapshot: stable generator id, authoritative state, locks, engaged state; typed commands and results; handle valid for the current world/round epoch. | All seven pre targets are cancellable (four pre_proposal, three veto_only). The pre decision must sit before the native generator transition. Five legacy post notifications must not fire twice after a bridge. |
| `round_flow` | One pre route (`ConnectionOpening`), four post routes and four lifecycle routes exist. Ten pre, one post and eight lifecycle targets need new round/server ingress. The host must feed round transitions into a `RoundEpochSource` owned by the NextGen session. | Round epoch source/world generation; round snapshots with session, round, lock and state; connection/player-session ordering; access to the phase and cancellation result from native transitions. | Every pre target is cancellable. A veto on starting/ending/restarting/team selection must suppress the native transition, and no lifecycle event may announce a transition that did not commit. Epoch cut and lifecycle order are specified in section 7. |
| `server_admin` | No legacy route exists. All 10 pre, 11 post, 1 state and 1 lifecycle target need new native ingress from the admin/ban/config/command subsystem, plus actor identity/authority snapshots. | Typed admin service and audit context: actor, target, action, result, state revision and authority decision. No generic admin state mutation from NextGen handlers. | Admin pre events are security-sensitive and must be authority-checked before veto/mutation is considered. Post events must reflect committed admin state, not an attempted request. Ban/config/config-reload ordering must not race with the audit record. |
| `warhead` | Five existing post routes bridge from current warhead notifications. Six pre and one post target need new warhead ingress at native start/stop/detonate/lever/panel/deadman boundaries. | Typed warhead service/snapshot with enable, progress, detonation, deadman, remaining time and lock state; typed command results; operation correlation. | Pre events are cancellable and must run before the native transition. A veto on start/stop/detonate must leave the native warhead state unchanged; the corresponding post event must not appear. Do not infer pre/post pairing solely from event names. |

Concrete runtime path for an existing route (for example a legacy post facility notification):

```text
legacy host handler (already sees the committed native fact)
  -> NextGen bridge entry (owner thread; target id, epoch, generation, operation id)
  -> gate
  -> typed post dispatch to active NextGen subscribers
```

Concrete runtime path for a new pre target:

```text
native action boundary
  -> host ingress creates a pre proposal with payload snapshot
  -> typed pre dispatch (veto / permitted staged mutation)
  -> native validate + commit
  -> on acceptance emit the matching post/state event; on failure emit nothing
```

The exact native hook for each of the 134 new targets still has to be proved against the pinned game/plugin build. The source-contract confidence split (98 confirmed, 62 inferred) is not proof that a native SlForge report point exists; an inferred source record requires native verification before coding.

## 5. Typed host service, snapshot and handle seams (backup review)

This is the "services" readiness audit: what the host and SDK expose today, and what the NextGen runtime cannot yet consume.

### 5.1 What exists and can be reused (STATIC)

- `OwnerGameReads` (`slforge/SLForge.SDK/World/Facility/OwnerGameReads.cs`) offers a generation-scoped player roster read and `CaptureMap()`. Its `MapSnapshot` exposes rooms, doors and pickups.
- `MapSnapshot` records and lookup helpers expose handle/component/room associations. Its own contract states that reads are consecutive, not atomic, and that captured lookups do not query the host or establish that an entity is still live.
- Static SDK reads exist for `Round.State`, `Respawn.Waves`, `Warhead.TryRead`, `Doors.List` and related facility data. These are useful for constructing snapshots, but they are global static surfaces rather than NextGen generation-scoped services.
- `RoundEpoch`, `RoundEpochSource` and the deferred-scheduling/lease primitives exist in the NextGen runtime and already encode monotonic `(session, round)` identity and stale-work rejection.
- `IServiceAccess.Register<T>` exists; the host currently registers only `INextGenPluginRegistration` for NextGen (`slforge/greenfield/SLForge.Host.Game/Runtime/ManagedNotificationSession.cs:85-86`).

### 5.2 Missing typed services, snapshots and handles

| Missing seam | Current state | Consequence for Stage 5 |
| --- | --- | --- |
| Generic typed NextGen event dispatch + registration | `EventBus` and `NextGenPluginRegistration` only implement damage (registration surface exposes before/after damage only). Non-damage kinds are rejected. | No route, legacy or new, can deliver a typed P3-MVP event to NextGen yet. This is the first runtime gap, after S4-01. |
| Additive native report ingress for non-damage events | Native/host ingress for these groups is legacy-only; there is no generic SlForge native report callback surface. 134 targets have no route at all. | New native report routes and host adapters are required before implementation of new targets. Admin has zero routes. |
| Round epoch feed into host/NextGen | Host has no reference to `RoundEpoch`, `RoundEpochSource`, `DeferredScheduler` or `GenerationLeaseRegistry` (static search of `slforge/greenfield`). | Lifecycle dispatch, stale-event rejection and deferred-work invalidation cannot be enforced from the host today. |
| Round snapshot/identity | `Round.State` exposes started/summary/locked/elapsed only; no session id, round number, epoch or world generation. | Round payloads and lifecycle gating need identity that the current snapshot does not carry. |
| World snapshot with epoch/revision | Map capture covers rooms/doors/pickups only; no generators, elevators, warhead or revision. It is non-atomic and does not prove liveness. | World payloads cannot be made safely stale-aware; an old map's handles can look valid after a restart without a generation check. |
| Generator service/snapshot/handle | No generator snapshot or typed generator service is published. Existing SDK surface is legacy notification-centric. | Generator pre/post targets cannot be committed or snapshotted safely. |
| Warhead generation-scoped service | Static `Warhead.TryRead` and command helpers exist; no generation-scoped typed service or operation result with revision. | Pre proposals and post payloads need an authoritative service seam with stale-handle rejection. |
| Admin service and audit/authority context | No typed admin read/command/audit surface in the NextGen host seam; no admin ingress. | All 23 admin targets are blocked, including security-review of veto/authority semantics. |
| Stable world handles and liveness/revision | `EntityHandle` provides id/generation per entity, but map snapshots explicitly do not prove liveness or currentness. | Need a typed world-entity reference carrying world generation and (where applicable) round epoch/revision; validate before pre commit and before post/state dispatch. |
| Operation identity/correlation | Damage has an id; non-damage targets have no general operation context. | Pre commit must pair with exactly one post/state; duplicate callbacks and orphan posts must be testable. |
| Host-published typed NextGen services | `IServiceAccess` exists, but only the NextGen damage registration is published. | Plugins cannot read or command round/world/generator/warhead/admin through generation-scoped services. |
| Non-damage ordering policy | Existing dispatch ordering is defined only for damage. | The 160-event map cannot rely on cross-plugin ordering until a policy is decided and tested. |

## 6. API gaps and decisions needed

Ranked gaps for the Lead:

1. **S4-01 runtime acceptance gate.** No Stage 5 implementation may start until runtime acceptance is recorded. This map does not shift that gate.
2. **Generic event surface.** Extend dispatch and registration beyond damage, including target-ID dispatch for the two route-only events. The host must register the NextGen typed event services, not just `INextGenPluginRegistration`.
3. **Native ingress inventory for 134 events.** This includes 68 cancellable pre targets and all 23 admin targets. Source inventories identify candidate hooks, but the native report/commit point must be proved for each; 62 of the 160 source records are inferred.
4. **Payload model.** Generate typed payloads for 160 targets (only damage payloads exist). Resolve the three `type_conflicts`. Normalize source-union arguments, duplicated aliases and mutable fields. Freeze public names through the required ADR before exposing them.
5. **Typed services and snapshots.** Define round, world, generator, warhead and admin service/snapshot/result surfaces; world generation and entity liveness; operation correlation; and how the host publishes them via `IServiceAccess`.
6. **Round epoch and world-generation authority.** Decide the exact epoch cut at waiting/start/end/restart/map-generation boundaries and wire the host to `RoundEpochSource`. Publish a world generation at map generation/restart and reject stale world handles. This requires one explicit policy, not per-group guesses.
7. **Admin authority and ordering.** Decide whether plugins can veto admin operations, and enforce actor authority and audit ordering before any admin pre-event exposure. Admin has no legacy fallback.
8. **Ordering contract.** Define ordering for non-damage handlers and pre/post correlation, or explicitly state that only native transition order and per-plugin order are guaranteed.
9. **S4-01-compatible failure semantics.** Reuse the S4-01 pre-veto/commit/failure policy once it is accepted rather than inventing a second one.
10. **Two route-only event kinds.** Decide whether `AudioLogPlaybackStarted` and `WaitingForPlayersEntered` remain route-only target IDs or receive allocated `eventKind` values.

## 7. Generation, epoch and lifecycle constraints

These are design constraints, not implemented behaviour.

### 7.1 Generation

- A subscription/timer is owned by a plugin generation. After unload, no new callback may be delivered to that generation; an in-flight callback may finish. A handler cannot revive its generation.
- Any pre dispatcher must be able to commit only if the generation that owns the subscription is still active. A generation unload between pre and commit must not turn a plugin into an authority over native state.
- Deferred work and callbacks must capture the generation lease and round epoch at creation. Without a current lease, they are rejected, and a captured pre/post payload must not be replayed after the lease expires.
- Native ingress must not retain references to mutable NextGen-owned handlers after unload.

### 7.2 Round epoch

- Round identity is `(session, round)`. Epochs are monotonic; moving backwards or restarting an old numeric round must not make prior work valid again.
- The host must start a new server session at session/or game-server lifecycle boundaries and advance the epoch at round end. The two player/session lifecycle events (outside this map) are natural anchors, but their ordering with round lifecycle must be defined by the session track.
- The closing round's lifecycle event (`RoundEnded`) belongs to the closing epoch. After that lifecycle boundary, `EndRound()` advances the epoch so captured timers and old-round callbacks are stale. The next round's events must carry the new epoch.
- A pre event targeting a transition runs under the epoch in which the transition is decided. If the transition commits, the resulting lifecycle event announces the new state; if it is vetoed, no new epoch is installed.
- Waiting-for-players and map-generation transitions sit at round boundaries. A single policy must state whether they are owned by the closing, upcoming or session epoch, and that policy must be tested. This map flags it as an open decision rather than silently assigning a round number.
- `RoundRestarted` after a committed restart must use the new epoch; old epoch work cannot fire into the new round. `RoundShutdown` is terminal for the current session.

### 7.3 World and entity generations

- `RoundMapGenerated` is the lifecycle anchor for adopting a new map world. A new world generation must be published no later than that lifecycle dispatch. Old map/entity handles must be rejected for pre commit and must not be replayed into the new map.
- `MapSnapshot` is read-only and non-atomic. A payload may use a snapshot, but a pre commit or state event must validate the referenced handle against the current world generation and revision rather than trusting the snapshot's existence.
- A round restart that regenerates the map must not let an entity handle from the previous world resolve in the new world. Server objects that legitimately survive a round need their own generation rule and documented lifetime.
- Generator, warhead and admin object handles need the same treatment; an id alone is not proof of currentness.

### 7.4 Lifecycle order and cancellation

- Lifecycle events are emitted only after the corresponding native transition commits and the authoritative snapshot/state exists.
- Every pre target is cancellable. A veto at a round transition must suppress all dependent post/lifecycle events for that transition and must leave the prior state authoritative.
- `RoundStarted`, `RoundEnded`, `RoundRestarted`, `WaitingForPlayersEntered` (route-only lifecycle), `RoundMapGenerated`, waves and decontamination lifecycle entries are ordering facts, not mere notifications. Tests must assert their relative order and epoch, not only their occurrence.
- Post/state events are observations after commit. They must not be emitted for a failed native action, a vetoed pre event, or a suppressed duplicate callback.
- Admin lifecycle and player/session lifecycle are cross-cutting: session start/end must be ordered before any round lifecycle that depends on them, and admin operations must be sequenced with the audit record they describe.
- State events require a real authoritative state change. A repeated observation with no change must not create a duplicate event; an event/state revision must make deduplication testable.
- Shutdown must invalidate round and generation leases. A shutdown event must not be followed by queued work from the same session.

## 8. Dependency-ordered implementation plan (DESIGN — blocked until S4-01 acceptance)

The slices below order work so route bridges, lifecycle identity and native ingress are established before the large cancellable surface. No slice is authorized yet.

| Slice | Depends on | Scope | Concrete work | Exit gate |
| --- | --- | --- | --- | --- |
| 0. Gate | — | No code | Lead records S4-01 runtime acceptance and resets a build/test slot policy. | Written Lead confirmation; not present at this baseline. |
| 1. Contract prep | Slice 0 | 160 targets, no dispatch | Validate exact scope/counts. Normalize payload arguments and three type conflicts. Define operation id, generation/epoch stamps and public-name ADR. Decide ordering policy and the two route-only EventKind cases. | Approved contracts/ADR and static lock tests; no runtime claim. |
| 2. Generic dispatch and host seam | Slice 1 | Runtime/host infrastructure | Add generic typed dispatch and registration beyond damage; add the host bridge and typed service registration; publish world/round services; retain S4-01 damage acceptance. | A non-damage synthetic event reaches an active generation with owner-thread/lease checks, and damage regression remains accepted. |
| 3. Existing passive routes | Slice 2 | 21 existing routes: 20 post + 1 state | Bridge the existing legacy routes as read-only passive dispatch. Start with the route-only `AudioLogPlaybackStarted` post case. Do not enable lifecycle/pre yet. | All 21 legacy passive routes dispatch once; no legacy double dispatch; payloads are read-only. |
| 4. Lifecycle and typed services | Slice 2 | 13 lifecycle targets + host services | Wire the host to a round epoch source and a world generation. Bridge the four existing lifecycle routes and the typed round/world/generator/warhead/admin service seams. Add deferred-work epoch capture. | Lifecycle order and epoch-cut tests pass; old-epoch timers and old-world handles are rejected. |
| 5. New passive ingress | Slices 3–4 | 49 new post, 8 new state, 9 new lifecycle | Add native report points and payload snapshots for passive events, group by group (facility/world props, generator, round, warhead, admin). Add no pre surface in this slice. | Each new passive event fires exactly once after committed state, with correct generation/epoch/world identity. |
| 6. Cancellable pre surface | Slices 2–5 | 68 new pre + existing `ConnectionOpening` = 69 pre | Add veto-aware native ingress at each pre decision point, typed staged proposals and native commits. Start with generator/warhead and round transition vetoes under the epoch tests, then facility worlds, then admin with authority review. | Veto suppresses native commit and all post/state; accepted pre commits exactly once; only 49 pre_proposal targets allow documented mutation. |
| 7. Coverage and acceptance | Slices 3–6 | All 160 | Complete the per-event matrix, failure/security tests, concurrency checks and evidence labels in an authorized slot. | Separate build/test evidence and explicit acceptance; no acceptance inherited from this static map. |

Coverage math for the slices: 21 + 4 + (49 + 8 + 9) + 69 = **160**. `world_props` and admin work do not start from an implied runtime baseline: 73 world targets and all 23 admin targets require new ingress.

## 9. Test strategy (NOT RUN)

### 9.1 Static checks (available without a build)

These should become repeatable contract-lock checks before any implementation slice:

- Scope is exactly the 160 P3-MVP targets in the four domains; group counts are 80/17/28/23/12.
- Phase counts are 69/69/9/13; every pre target is cancellable; every post/state/lifecycle target is not.
- Mutability counts are 49 pre_proposal + 20 veto_only + 91 read_only, and every `veto_only` target has a read-only payload.
- Exactly 26 targets have routes; 24 have an `eventKind`; the route-only exceptions are exactly the two named targets; all 160 have `implemented=false` at this map.
- No route collision, no target-id collision, and every route has a host ingress source reference.
- Payload proposal names exist for all 160 and the three known type conflicts remain explicitly tracked until resolved.
- Every target has a phase-appropriate acceptance reference and a source/host trace; inferred source records are not silently promoted to confirmed.

The counts in this document were produced by direct static queries of the two catalogs. No repository test suite, compiler or runtime test was executed for this map.

### 9.2 Runtime and acceptance tests (future, authorized slot only)

Event-level matrix, run in an authorized slot after S4-01 acceptance:

| Area | Required evidence |
| --- | --- |
| Pre veto/commit | For each of the 69 pre targets: veto produces no native commit and no post/state; acceptance produces exactly one native commit; when that commit has a defined post/state event, exactly one matching post/state appears; a `veto_only` payload is not mutable; a `pre_proposal` payload only mutates documented fields. |
| Post/state | Exactly one read-only callback after commit; no callback on veto/failure; duplicate native reports do not produce duplicate state events; state events require a real revision change. |
| Lifecycle order | `RoundStarted`/`RoundEnded`/`RoundRestarted`/`WaitingForPlayersEntered`/`RoundMapGenerated`, wave and decontamination transitions occur in the native-ordered sequence with the correct epoch; no lifecycle announcement exists for a vetoed transition. |
| Generation | Unload during queued/in-flight dispatch prevents new callbacks; a commit from an unloaded generation is rejected; a reload cannot see an old generation's lease; owner-thread enforcement holds. |
| Round epoch | Old-round events and captured callbacks are dropped after `EndRound()`; restart/map generation advances identity; old entity/world handles are rejected; monotonicity is checked for session changes. |
| World generation | Map generation and restart adopt a new world generation; stale room/door/pickup/generator/warhead handles cannot commit or resolve; survivors are handled only by their documented lifetime rule. |
| Admin authority | Actor authority is checked before any veto; denied operations emit no post; exactly one audit record per operation; readonly admin payloads cannot mutate state. |
| Ordering | Only ordering guaranteed by the chosen policy is asserted. If a general non-damage ordering guarantee is added, it is verified separately. |
| Coverage/evidence | The 160-event matrix is complete. Every result is labeled as build, runtime or acceptance evidence; skipped, missing and not-run items are reported separately. |

Recommended first acceptance slices (after the generic runtime gate, not before):

1. Existing passive route bridge for 21 targets, especially the two route-only cases.
2. Round epoch and lifecycle slice, with old-epoch/old-world invalidation tests.
3. Generator and warhead pre/commit pairs, where state is small and the authority boundary is clear.
4. Facility world props, split into passive and pre slices.
5. Admin, last and with explicit authority review, because it has zero legacy routes.

## 10. API gaps and backup findings for `task-60`

- Static map complete: 160 targets mapped; 26 legacy routes catalogued; 134 new-ingress targets identified; 13 lifecycle targets and their epoch constraints listed.
- Backup service-seam review complete: the host exposes map/roster reads and static round/warhead/facility reads, but not the typed NextGen services/snapshots/handles needed for the four groups. The host shows no NextGen use of the runtime epoch/deferred/lease primitives; only the damage registration service is currently published.
- Highest-risk gaps: no generic non-damage dispatch/registration; no native ingress for 134 targets (all 23 admin); no round epoch/world generation feed; no typed generator/warhead/admin services; payload classes and correlation ids absent.
- Implementation remains blocked on S4-01 runtime acceptance. This map makes no acceptance claim.

## Appendix A. In-scope event inventory (STATIC)

IDs, phase, cancellability, legacy-route presence and proposed payload type are copied from the target catalog. Public names remain provisional. Payload types are proposals only; no runtime payload classes are generated for these events in the current checkout. "Legacy route" means a route name exists; it does not mean NextGen dispatch exists.

### `world_props` — 80 targets

| Target ID | Public event | Phase | Cancellable | Legacy route | Payload type |
| --- | --- | --- | --- | --- | --- |
| `SLF3.FACILITY.ANNOUNC_CHAO_ENTRANCE.PRE` | FacilityAnnouncingChaosEntrance | pre | yes | — | `FacilityAnnouncingChaosEntranceArgs` |
| `SLF3.FACILITY.ANNOUNC_ENTRANCE_NTF.PRE` | FacilityAnnouncingNtfEntrance | pre | yes | — | `FacilityAnnouncingNtfEntranceArgs` |
| `SLF3.FACILITY.ANNOUNC_SCP_TERMINATION.PRE` | FacilityAnnouncingScpTermination | pre | yes | — | `FacilityAnnouncingScpTerminationArgs` |
| `SLF3.FACILITY.BLAST_CHANGE_DOOR.PRE` | FacilityBlastDoorChanging | pre | yes | — | `FacilityBlastDoorChangingArgs` |
| `SLF3.FACILITY.BLOOD_PLAC.PRE` | FacilityPlacingBlood | pre | yes | — | `FacilityPlacingBloodArgs` |
| `SLF3.FACILITY.BULLET_HOLE_PLAC.PRE` | FacilityPlacingBulletHole | pre | yes | — | `FacilityPlacingBulletHoleArgs` |
| `SLF3.FACILITY.BUTTON_UNLOCK_WARHEAD.PRE` | FacilityUnlockingWarheadButton | pre | yes | — | `FacilityUnlockingWarheadButtonArgs` |
| `SLF3.FACILITY.CHANGE_CHECKPOINT_DOOR_SEQUENCE.PRE` | FacilityCheckpointDoorSequenceChanging | pre | yes | — | `FacilityCheckpointDoorSequenceChangingArgs` |
| `SLF3.FACILITY.CHANGE_GRENADE_INTO.PRE` | FacilityChangingIntoGrenade | pre | yes | — | `FacilityChangingIntoGrenadeArgs` |
| `SLF3.FACILITY.CONNECTOR_ROOM_SPAWN.PRE` | FacilitySpawningRoomConnector | pre | yes | — | `FacilitySpawningRoomConnectorArgs` |
| `SLF3.FACILITY.DAMAGE_DOOR.PRE` | FacilityDoorDamaging | pre | yes | — | `FacilityDoorDamagingArgs` |
| `SLF3.FACILITY.DAMAGE_SHOOT_TARGET.PRE` | FacilityDamagingShootingTarget | pre | yes | — | `FacilityDamagingShootingTargetArgs` |
| `SLF3.FACILITY.DAMAGE_WINDOW.PRE` | FacilityDamagingWindow | pre | yes | — | `FacilityDamagingWindowArgs` |
| `SLF3.FACILITY.DECONTAMINAT.PRE` | FacilityDecontaminating | pre | yes | — | `FacilityDecontaminatingArgs` |
| `SLF3.FACILITY.DIMENSION_INTO_PICKUP_PLAC_POCKET.PRE` | FacilityPlacingPickupIntoPocketDimension | pre | yes | — | `FacilityPlacingPickupIntoPocketDimensionArgs` |
| `SLF3.FACILITY.DOOR_HID_MICRO_OPEN.PRE` | FacilityMicroHIDOpeningDoor | pre | yes | — | `FacilityMicroHIDOpeningDoorArgs` |
| `SLF3.FACILITY.DOOR_INTERACT.PRE` | FacilityInteractingDoor | pre | yes | — | `FacilityInteractingDoorArgs` |
| `SLF3.FACILITY.DOOR_INTERACT_KEYCARD_THROW.PRE` | FacilityThrownKeycardInteractingDoor | pre | yes | — | `FacilityThrownKeycardInteractingDoorArgs` |
| `SLF3.FACILITY.DOOR_REPAIR.PRE` | FacilityDoorRepairing | pre | yes | — | `FacilityDoorRepairingArgs` |
| `SLF3.FACILITY.EFFECT_GRENADE_SPAWN.PRE` | FacilitySpawningGrenadeEffect | pre | yes | — | `FacilitySpawningGrenadeEffectArgs` |
| `SLF3.FACILITY.ELEVATOR_INTERACT.PRE` | FacilityInteractingElevator | pre | yes | — | `FacilityInteractingElevatorArgs` |
| `SLF3.FACILITY.EXPLOD_GRENADE.PRE` | FacilityExplodingGrenade | pre | yes | — | `FacilityExplodingGrenadeArgs` |
| `SLF3.FACILITY.EXPLOD_PROJECTILE.PRE` | FacilityProjectileExploding | pre | yes | — | `FacilityProjectileExplodingArgs` |
| `SLF3.FACILITY.EXPLOSION_SPAWN.PRE` | FacilityExplosionSpawning | pre | yes | — | `FacilityExplosionSpawningArgs` |
| `SLF3.FACILITY.FILL_LOCKER.PRE` | FacilityFillingLocker | pre | yes | — | `FacilityFillingLockerArgs` |
| `SLF3.FACILITY.GENERAT.PRE` | FacilityGenerating | pre | yes | — | `FacilityGeneratingArgs` |
| `SLF3.FACILITY.INTERACT_LEVER_WARHEAD.PRE` | FacilityInteractingWarheadLever | pre | yes | — | `FacilityInteractingWarheadLeverArgs` |
| `SLF3.FACILITY.INTERACT_LOCKER.PRE` | FacilityInteractingLocker | pre | yes | — | `FacilityInteractingLockerArgs` |
| `SLF3.FACILITY.INTERACT_SCP330.PRE` | FacilityInteractingScp330 | pre | yes | — | `FacilityInteractingScp330Args` |
| `SLF3.FACILITY.INTERACT_SHOOT_TARGET.PRE` | FacilityInteractingShootingTarget | pre | yes | — | `FacilityInteractingShootingTargetArgs` |
| `SLF3.FACILITY.ITEM_SPAWN.PRE` | FacilitySpawningItem | pre | yes | — | `FacilitySpawningItemArgs` |
| `SLF3.FACILITY.LIGHT_OFF_TURN.PRE` | FacilityTurningOffLights | pre | yes | — | `FacilityTurningOffLightsArgs` |
| `SLF3.FACILITY.RAGDOLL_SPAWN.PRE` | FacilitySpawningRagdoll | pre | yes | — | `FacilitySpawningRagdollArgs` |
| `SLF3.FACILITY.SCP244_SPAWN.PRE` | FacilityScp244Spawning | pre | yes | — | `FacilityScp244SpawningArgs` |
| `SLF3.FACILITY.SPAWN_TEAM_VEHICLE.PRE` | FacilitySpawningTeamVehicle | pre | yes | — | `FacilitySpawningTeamVehicleArgs` |
| `SLF3.FACILITY.ADD_ELEVATOR_PICKUP.POST` | FacilityElevatorPickupAdded | post | no | — | `FacilityElevatorPickupAddedArgs` |
| `SLF3.FACILITY.ADD_ELEVATOR_PLAYER.POST` | FacilityElevatorPlayerAdded | post | no | — | `FacilityElevatorPlayerAddedArgs` |
| `SLF3.FACILITY.ADD_PICKUP.POST` | FacilityPickupAdded | post | no | — | `FacilityPickupAddedArgs` |
| `SLF3.FACILITY.ADD_PICKUP_TOY_WAYPOINT.POST` | FacilityWaypointToyPickupAdded | post | no | — | `FacilityWaypointToyPickupAddedArgs` |
| `SLF3.FACILITY.ADD_PLAYER_TOY_WAYPOINT.POST` | FacilityWaypointToyPlayerAdded | post | no | — | `FacilityWaypointToyPlayerAddedArgs` |
| `SLF3.FACILITY.ADMIN_INTERACT_TOY.POST` | AdminToyInteracted | post | no | `AdminToyInteracted` | `AdminToyInteractedArgs` |
| `SLF3.FACILITY.ANNOUNC_DECONTAMINATION.POST` | FacilityAnnouncingDecontamination | post | no | — | `FacilityAnnouncingDecontaminationArgs` |
| `SLF3.FACILITY.AUDIO_LOG_PLAYBACK_START.POST` | AudioLogPlaybackStarted | post | no | `AudioLogPlaybackStarted` | `AudioLogPlaybackStartedArgs` |
| `SLF3.FACILITY.BLOOD_PLAC.POST` | FacilityPlacedBlood | post | no | — | `FacilityPlacedBloodArgs` |
| `SLF3.FACILITY.BULLET_HOLE_PLAC.POST` | FacilityPlacedBulletHole | post | no | — | `FacilityPlacedBulletHoleArgs` |
| `SLF3.FACILITY.BUTTON_UNLOCK_WARHEAD.POST` | FacilityUnlockedWarheadButton | post | no | — | `FacilityUnlockedWarheadButtonArgs` |
| `SLF3.FACILITY.CHANGE_GRENADE_INTO.POST` | FacilityChangedIntoGrenade | post | no | — | `FacilityChangedIntoGrenadeArgs` |
| `SLF3.FACILITY.DAMAGE_DOOR.POST` | FacilityDoorDamaged | post | no | — | `FacilityDoorDamagedArgs` |
| `SLF3.FACILITY.DAMAGE_SHOOT_TARGET.POST` | FacilityDamagedShootingTarget | post | no | — | `FacilityDamagedShootingTargetArgs` |
| `SLF3.FACILITY.DAMAGE_WINDOW.POST` | FacilityDamagedWindow | post | no | — | `FacilityDamagedWindowArgs` |
| `SLF3.FACILITY.DESTROY_PICKUP.POST` | FacilityPickupDestroyed | post | no | — | `FacilityPickupDestroyedArgs` |
| `SLF3.FACILITY.DOOR_INTERACT.POST` | DoorInteracted | post | no | `DoorInteracted` | `DoorInteractedArgs` |
| `SLF3.FACILITY.DOOR_INTERACT_KEYCARD_THROW.POST` | FacilityThrownKeycardInteractedDoor | post | no | — | `FacilityThrownKeycardInteractedDoorArgs` |
| `SLF3.FACILITY.DOOR_REPAIR.POST` | FacilityDoorRepaired | post | no | — | `FacilityDoorRepairedArgs` |
| `SLF3.FACILITY.ELEVATOR_INTERACT.POST` | FacilityInteractedElevator | post | no | — | `FacilityInteractedElevatorArgs` |
| `SLF3.FACILITY.ELEVATOR_PICKUP_REMOVE.POST` | FacilityElevatorPickupRemoved | post | no | — | `FacilityElevatorPickupRemovedArgs` |
| `SLF3.FACILITY.ELEVATOR_PLAYER_REMOVE.POST` | FacilityElevatorPlayerRemoved | post | no | — | `FacilityElevatorPlayerRemovedArgs` |
| `SLF3.FACILITY.ELEVATOR_SEQUENCE.POST` | FacilityElevatorSequencesUpdated | post | no | — | `FacilityElevatorSequencesUpdatedArgs` |
| `SLF3.FACILITY.ELEVATOR_USE.POST` | ElevatorUsed | post | no | `ElevatorUsed` | `ElevatorUsedArgs` |
| `SLF3.FACILITY.EXPLOD_PROJECTILE.POST` | FacilityProjectileExploded | post | no | — | `FacilityProjectileExplodedArgs` |
| `SLF3.FACILITY.EXPLOSION_SPAWN.POST` | FacilityExplosionSpawned | post | no | — | `FacilityExplosionSpawnedArgs` |
| `SLF3.FACILITY.GENERAT.POST` | FacilityGenerated | post | no | — | `FacilityGeneratedArgs` |
| `SLF3.FACILITY.INTERACT_LEVER_WARHEAD.POST` | FacilityInteractedWarheadLever | post | no | — | `FacilityInteractedWarheadLeverArgs` |
| `SLF3.FACILITY.INTERACT_LOCKER.POST` | FacilityInteractedLocker | post | no | — | `FacilityInteractedLockerArgs` |
| `SLF3.FACILITY.INTERACT_SCP330.POST` | FacilityInteractedScp330 | post | no | — | `FacilityInteractedScp330Args` |
| `SLF3.FACILITY.INTERACT_SHOOT_TARGET.POST` | FacilityInteractedShootingTarget | post | no | — | `FacilityInteractedShootingTargetArgs` |
| `SLF3.FACILITY.INTERACT_TOY.POST` | FacilityInteractedToy | post | no | — | `FacilityInteractedToyArgs` |
| `SLF3.FACILITY.LOCKER_TOGGLE.POST` | LockerToggled | post | no | `LockerToggled` | `LockerToggledArgs` |
| `SLF3.FACILITY.PICKUP_REMOVE_TOY_WAYPOINT.POST` | FacilityWaypointToyPickupRemoved | post | no | — | `FacilityWaypointToyPickupRemovedArgs` |
| `SLF3.FACILITY.PLAYER_REMOVE_TOY_WAYPOINT.POST` | FacilityWaypointToyPlayerRemoved | post | no | — | `FacilityWaypointToyPlayerRemovedArgs` |
| `SLF3.FACILITY.RAGDOLL_SPAWN.POST` | FacilitySpawnedRagdoll | post | no | — | `FacilitySpawnedRagdollArgs` |
| `SLF3.FACILITY.SHOCK_TESLA.POST` | TeslaShocked | post | no | `TeslaShocked` | `TeslaShockedArgs` |
| `SLF3.FACILITY.BLAST_CHANGE_DOOR.STATE` | FacilityBlastDoorChanged | state | no | — | `FacilityBlastDoorChangedArgs` |
| `SLF3.FACILITY.CHANGE_CHECKPOINT_DOOR_SEQUENCE.STATE` | FacilityCheckpointDoorSequenceChanged | state | no | — | `FacilityCheckpointDoorSequenceChangedArgs` |
| `SLF3.FACILITY.CHANGE_COLOR_ROOM.STATE` | FacilityRoomColorChanged | state | no | — | `FacilityRoomColorChangedArgs` |
| `SLF3.FACILITY.CHANGE_DECONTAMINATION_PHASE.STATE` | DecontaminationPhaseChanged | state | no | `DecontaminationPhaseChanged` | `DecontaminationPhaseChangedArgs` |
| `SLF3.FACILITY.CHANGE_DOOR_LOCK.STATE` | FacilityDoorLockChanged | state | no | — | `FacilityDoorLockChangedArgs` |
| `SLF3.FACILITY.CHANGE_ELEVATOR_SEQUENCE.STATE` | FacilityElevatorSequenceChanged | state | no | — | `FacilityElevatorSequenceChangedArgs` |
| `SLF3.FACILITY.CHANGE_LIGHT_ROOM.STATE` | FacilityRoomLightChanged | state | no | — | `FacilityRoomLightChangedArgs` |
| `SLF3.FACILITY.CHECK_CONDITION_END_ROUND.STATE` | FacilityRoundEndingConditionsCheck | state | no | — | `FacilityRoundEndingConditionsCheckArgs` |

### `generator` — 17 targets

| Target ID | Public event | Phase | Cancellable | Legacy route | Payload type |
| --- | --- | --- | --- | --- | --- |
| `SLF3.FACILITY.ACTIVATE_GENERATOR.PRE` | FacilityActivatingGenerator | pre | yes | — | `FacilityActivatingGeneratorArgs` |
| `SLF3.FACILITY.CLOSE_GENERATOR.PRE` | FacilityClosingGenerator | pre | yes | — | `FacilityClosingGeneratorArgs` |
| `SLF3.FACILITY.DEACTIVATE_GENERATOR.PRE` | FacilityDeactivatingGenerator | pre | yes | — | `FacilityDeactivatingGeneratorArgs` |
| `SLF3.FACILITY.GENERATOR_INTERACT.PRE` | FacilityInteractingGenerator | pre | yes | — | `FacilityInteractingGeneratorArgs` |
| `SLF3.FACILITY.GENERATOR_OPEN.PRE` | FacilityOpeningGenerator | pre | yes | — | `FacilityOpeningGeneratorArgs` |
| `SLF3.FACILITY.GENERATOR_STOP.PRE` | FacilityStoppingGenerator | pre | yes | — | `FacilityStoppingGeneratorArgs` |
| `SLF3.FACILITY.GENERATOR_UNLOCK.PRE` | FacilityUnlockingGenerator | pre | yes | — | `FacilityUnlockingGeneratorArgs` |
| `SLF3.FACILITY.ACTIVATE_GENERATOR.POST` | FacilityActivatedGenerator | post | no | — | `FacilityActivatedGeneratorArgs` |
| `SLF3.FACILITY.ACTIVATION_GENERATOR_STOP.POST` | GeneratorActivationStopped | post | no | `GeneratorActivationStopped` | `GeneratorActivationStoppedArgs` |
| `SLF3.FACILITY.CLOSE_GENERATOR.POST` | FacilityClosedGenerator | post | no | — | `FacilityClosedGeneratorArgs` |
| `SLF3.FACILITY.DEACTIVATE_GENERATOR.POST` | FacilityDeactivatedGenerator | post | no | — | `FacilityDeactivatedGeneratorArgs` |
| `SLF3.FACILITY.DOOR_GENERATOR_TOGGLE.POST` | GeneratorDoorToggled | post | no | `GeneratorDoorToggled` | `GeneratorDoorToggledArgs` |
| `SLF3.FACILITY.ENGAGE_GENERATOR.POST` | GeneratorEngaged | post | no | `GeneratorEngaged` | `GeneratorEngagedArgs` |
| `SLF3.FACILITY.GENERATOR_INTERACT.POST` | FacilityInteractedGenerator | post | no | — | `FacilityInteractedGeneratorArgs` |
| `SLF3.FACILITY.GENERATOR_OPEN.POST` | FacilityOpenedGenerator | post | no | — | `FacilityOpenedGeneratorArgs` |
| `SLF3.FACILITY.GENERATOR_START.POST` | GeneratorStarted | post | no | `GeneratorStarted` | `GeneratorStartedArgs` |
| `SLF3.FACILITY.GENERATOR_UNLOCK.POST` | GeneratorUnlocked | post | no | `GeneratorUnlocked` | `GeneratorUnlockedArgs` |

### `round_flow` — 28 targets

| Target ID | Public event | Phase | Cancellable | Legacy route | Payload type |
| --- | --- | --- | --- | --- | --- |
| `SLF3.ROUND.ACTIVATE_DEADMAN_SEQUENCE.PRE` | RoundDeadmanSequenceActivating | pre | yes | — | `RoundDeadmanSequenceActivatingArgs` |
| `SLF3.ROUND.CHOOS_QUEUE_START_TEAM.PRE` | RoundChoosingStartTeamQueue | pre | yes | — | `RoundChoosingStartTeamQueueArgs` |
| `SLF3.ROUND.CONNECTION_OPEN.PRE` | ConnectionOpening | pre | yes | `ConnectionOpening` | `ConnectionOpeningArgs` |
| `SLF3.ROUND.DECONTAMINATION_LCZ_START.PRE` | RoundLczDecontaminationStarting | pre | yes | — | `RoundLczDecontaminationStartingArgs` |
| `SLF3.ROUND.END.PRE` | RoundRoundEnding | pre | yes | — | `RoundRoundEndingArgs` |
| `SLF3.ROUND.GENERAT_MAP.PRE` | RoundMapGenerating | pre | yes | — | `RoundMapGeneratingArgs` |
| `SLF3.ROUND.RESPAWN_SELECT_TEAM.PRE` | RoundSelectingRespawnTeam | pre | yes | — | `RoundSelectingRespawnTeamArgs` |
| `SLF3.ROUND.RESPAWN_TEAM.PRE` | RoundRespawningTeam | pre | yes | — | `RoundRespawningTeamArgs` |
| `SLF3.ROUND.RESPAWN_WAVE.PRE` | RoundWaveRespawning | pre | yes | — | `RoundWaveRespawningArgs` |
| `SLF3.ROUND.SELECT_TEAM_WAVE.PRE` | RoundWaveTeamSelecting | pre | yes | — | `RoundWaveTeamSelectingArgs` |
| `SLF3.ROUND.START.PRE` | RoundRoundStarting | pre | yes | — | `RoundRoundStartingArgs` |
| `SLF3.ROUND.CLOSE_CONNECTION.POST` | ConnectionClosed | post | no | `ConnectionClosed` | `ConnectionClosedArgs` |
| `SLF3.ROUND.CONNECTION_OPEN.POST` | ConnectionOpened | post | no | `ConnectionOpened` | `ConnectionOpenedArgs` |
| `SLF3.ROUND.REQUEST_RESTART.POST` | RoundRestartRequested | post | no | `RoundRestartRequested` | `RoundRestartRequestedArgs` |
| `SLF3.ROUND.RESPAWN_TEAM.POST` | RoundRespawnedTeam | post | no | — | `RoundRespawnedTeamArgs` |
| `SLF3.ROUND.SPAWN_WAVE.POST` | WaveSpawned | post | no | `WaveSpawned` | `WaveSpawnedArgs` |
| `SLF3.ROUND.ACTIVATE_DEADMAN_SEQUENCE.LIFECYCLE` | RoundDeadmanSequenceActivated | lifecycle | no | — | `RoundDeadmanSequenceActivatedArgs` |
| `SLF3.ROUND.ANNOUNC_DECONTAMINATION_LCZ.LIFECYCLE` | RoundLczDecontaminationAnnounced | lifecycle | no | — | `RoundLczDecontaminationAnnouncedArgs` |
| `SLF3.ROUND.DECONTAMINATION_LCZ_START.LIFECYCLE` | RoundLczDecontaminationStarted | lifecycle | no | — | `RoundLczDecontaminationStartedArgs` |
| `SLF3.ROUND.END.LIFECYCLE` | RoundEnded | lifecycle | no | `RoundEnded` | `RoundEndedArgs` |
| `SLF3.ROUND.ENTER_PLAYER_WAIT.LIFECYCLE` | WaitingForPlayersEntered | lifecycle | no | `WaitingForPlayersEntered` | `WaitingForPlayersEnteredArgs` |
| `SLF3.ROUND.GENERAT_MAP.LIFECYCLE` | RoundMapGenerated | lifecycle | no | — | `RoundMapGeneratedArgs` |
| `SLF3.ROUND.PLAYER_WAIT.LIFECYCLE` | RoundWaitingForPlayers | lifecycle | no | — | `RoundWaitingForPlayersArgs` |
| `SLF3.ROUND.RESPAWN_WAVE.LIFECYCLE` | RoundWaveRespawned | lifecycle | no | — | `RoundWaveRespawnedArgs` |
| `SLF3.ROUND.RESTART.LIFECYCLE` | RoundRestarted | lifecycle | no | `RoundRestarted` | `RoundRestartedArgs` |
| `SLF3.ROUND.SELECT_TEAM_WAVE.LIFECYCLE` | RoundWaveTeamSelected | lifecycle | no | — | `RoundWaveTeamSelectedArgs` |
| `SLF3.ROUND.SHUTDOWN.LIFECYCLE` | RoundShutdown | lifecycle | no | — | `RoundShutdownArgs` |
| `SLF3.ROUND.START.LIFECYCLE` | RoundStarted | lifecycle | no | `RoundStarted` | `RoundStartedArgs` |

### `server_admin` — 23 targets

| Target ID | Public event | Phase | Cancellable | Legacy route | Payload type |
| --- | --- | --- | --- | --- | --- |
| `SLF3.ADMIN.ADD_NAME_UNIT.PRE` | ServerAddingUnitName | pre | yes | — | `ServerAddingUnitNameArgs` |
| `SLF3.ADMIN.BAN.PRE` | ServerBanUpdating | pre | yes | — | `ServerBanUpdatingArgs` |
| `SLF3.ADMIN.BAN_ISSUE.PRE` | ServerBanIssuing | pre | yes | — | `ServerBanIssuingArgs` |
| `SLF3.ADMIN.BAN_REVOKE.PRE` | ServerBanRevoking | pre | yes | — | `ServerBanRevokingArgs` |
| `SLF3.ADMIN.CHAT_SEND.PRE` | ServerSendingAdminChat | pre | yes | — | `ServerSendingAdminChatArgs` |
| `SLF3.ADMIN.CHEATER_REPORT.PRE` | ServerReportingCheater | pre | yes | — | `ServerReportingCheaterArgs` |
| `SLF3.ADMIN.COMMAND_EXECUTE.PRE` | ServerCommandExecuting | pre | yes | — | `ServerCommandExecutingArgs` |
| `SLF3.ADMIN.COMPLETE_OBJECTIVE.PRE` | ServerCompletingObjective | pre | yes | — | `ServerCompletingObjectiveArgs` |
| `SLF3.ADMIN.LOCAL_REPORT.PRE` | ServerLocalReporting | pre | yes | — | `ServerLocalReportingArgs` |
| `SLF3.ADMIN.UNBANN.PRE` | ServerUnbanning | pre | yes | — | `ServerUnbanningArgs` |
| `SLF3.ADMIN.BAN_ISSUE.POST` | ServerBanIssued | post | no | — | `ServerBanIssuedArgs` |
| `SLF3.ADMIN.BAN_REVOKE.POST` | ServerBanRevoked | post | no | — | `ServerBanRevokedArgs` |
| `SLF3.ADMIN.CHAT_SEND.POST` | ServerSentAdminChat | post | no | — | `ServerSentAdminChatArgs` |
| `SLF3.ADMIN.COMMAND_EXECUTE.POST` | ServerCommandExecuted | post | no | — | `ServerCommandExecutedArgs` |
| `SLF3.ADMIN.CONFIG_RELOAD.POST` | ServerReloadedConfigs | post | no | — | `ServerReloadedConfigsArgs` |
| `SLF3.ADMIN.GAMEPLAY_RELOAD.POST` | ServerReloadedGameplay | post | no | — | `ServerReloadedGameplayArgs` |
| `SLF3.ADMIN.PERMISSION_RELOAD.POST` | ServerReloadedPermissions | post | no | — | `ServerReloadedPermissionsArgs` |
| `SLF3.ADMIN.PLUGIN_RELOAD.POST` | ServerReloadedPlugins | post | no | — | `ServerReloadedPluginsArgs` |
| `SLF3.ADMIN.RA_RELOAD.POST` | ServerReloadedRA | post | no | — | `ServerReloadedRAArgs` |
| `SLF3.ADMIN.RELOAD_TRANSLATION.POST` | ServerReloadedTranslations | post | no | — | `ServerReloadedTranslationsArgs` |
| `SLF3.ADMIN.UNBANN.POST` | ServerUnbanned | post | no | — | `ServerUnbannedArgs` |
| `SLF3.ADMIN.BAN.STATE` | ServerBanUpdated | state | no | — | `ServerBanUpdatedArgs` |
| `SLF3.ADMIN.ALL_PLAYER_SPAWN.LIFECYCLE` | ServerAllPlayersSpawned | lifecycle | no | — | `ServerAllPlayersSpawnedArgs` |

### `warhead` — 12 targets

| Target ID | Public event | Phase | Cancellable | Legacy route | Payload type |
| --- | --- | --- | --- | --- | --- |
| `SLF3.WARHEAD.ACTIVATE_PANEL.PRE` | WarheadActivatingWarheadPanel | pre | yes | — | `WarheadActivatingWarheadPanelArgs` |
| `SLF3.WARHEAD.CHANGE_LEVER_STATUS.PRE` | WarheadChangingLeverStatus | pre | yes | — | `WarheadChangingLeverStatusArgs` |
| `SLF3.WARHEAD.DEADMAN_INITIAT_SWITCH.PRE` | WarheadDeadmanSwitchInitiating | pre | yes | — | `WarheadDeadmanSwitchInitiatingArgs` |
| `SLF3.WARHEAD.DETONATE.PRE` | WarheadDetonating | pre | yes | — | `WarheadDetonatingArgs` |
| `SLF3.WARHEAD.START.PRE` | WarheadStarting | pre | yes | — | `WarheadStartingArgs` |
| `SLF3.WARHEAD.STOP.PRE` | WarheadStopping | pre | yes | — | `WarheadStoppingArgs` |
| `SLF3.WARHEAD.CANCEL.POST` | WarheadCancelled | post | no | `WarheadCancelled` | `WarheadCancelledArgs` |
| `SLF3.WARHEAD.DETONATE.POST` | WarheadDetonated | post | no | `WarheadDetonated` | `WarheadDetonatedArgs` |
| `SLF3.WARHEAD.LEVER_TOGGLE.POST` | WarheadLeverToggled | post | no | `WarheadLeverToggled` | `WarheadLeverToggledArgs` |
| `SLF3.WARHEAD.PANEL_UNLOCK.POST` | WarheadPanelUnlocked | post | no | `WarheadPanelUnlocked` | `WarheadPanelUnlockedArgs` |
| `SLF3.WARHEAD.START.POST` | WarheadStarted | post | no | `WarheadStarted` | `WarheadStartedArgs` |
| `SLF3.WARHEAD.STOP.POST` | WarheadStopped | post | no | — | `WarheadStoppedArgs` |
