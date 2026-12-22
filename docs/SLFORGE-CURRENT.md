# SLForge current alpha contract

Date: 2026-12-22. This is the current single-version SLForge C# SDK/Host contract after the
breaking compatibility cleanup. It applies to **SDK assembly generation `2.0.0.0`** and
**plugin manifest `apiVersion: 2`**.

The [Greenfield cutover record](SLFORGE-GREENFIELD-CUTOVER.md) supersedes this snapshot's
host selection, native capabilities and acceptance status.

Related documents:

- [SLForge breaking cleanup](SLFORGE-BREAKING-CLEANUP.md) - removed mechanisms, before/after
  plugin code and intentionally preserved semantics.
- [SDK v10 developer kit](SLFORGE-SDK-V10.md) - current source organization, inventory/role helpers,
  scoped subscriptions and the integration candidate's supported capabilities.
- [SLForge plugin quickstart](../slforge/README.md) - buildable examples and author-facing rules.
- [SLForge long-form reference](SLFORGE.md) - historical and native ABI detail; sections written
  before 2026-12-21 still describe legacy virtual hooks, `PluginNotifications` and manifest
  `apiVersion: 1`. Use this document first.

Alpha policy: **one current SDK + one current Host contract**. Plugins and dependencies built
against an older SDK are unsupported and must be rebuilt. See the admission rules below.
Greenfield is the single supported target architecture. Named remains temporarily in this
source checkpoint because the frozen Greenfield native boundary lacks necessary capabilities;
Greenfield (`SLForge.Host.Game` + owner-scoped Services v1) is the current target host, but its
event/command cohorts are still opt-in and it does not yet provide the Named host's mutating
gameplay API.

## 1. Version boundary

| Item | Current value |
|---|---|
| Plugin manifest `apiVersion` | `2` (required) |
| SDK package version | `2.0.0` |
| SDK assembly / file version | `2.0.0.0` |
| Named host native ABI | 22 (reference host, unchanged) |
| Greenfield native contract | Services v1 + generated `Events`/`Commands` wire tables (experimental, per-cohort offers) |

- Host.Game, Host.Packages (feeding Host.Loader), ManifestTool and the Named InProcess host accept
  only `apiVersion: 2`, for both sidecar `plugin.json` packages and embedded manifests. Direct
  callers of `Host.Loader.PluginManager.Load(id, PluginImageSource)` supply their own manifest gate.
- A non-2 manifest is refused at discovery/load with:

  ```text
  Unsupported plugin API version N; this Host requires API version 2. Recompile the plugin against the current SLForge SDK.
  ```

  ManifestTool reports the build-time equivalent:
  `plugin.json must have apiVersion 2; recompile the plugin against the current SLForge SDK.`
- Old compiled plugins are unsupported. Rebuild the entry and its managed dependencies against
  the current SDK, use `apiVersion: 2`, and update the Host and SDK together. Do not ship a
  private copy of `SLForge.SDK.dll` with a plugin. A matching Named sidecar manifest does not
  validate SDK references throughout the transitive dependency graph: a private or shared
  dependency built against an older SDK might still fail only when used. Greenfield's
  package binder checks exact assembly identities for its admitted static dependency closure.
- `apiVersion` is the managed contract version, not the native ABI: Named ABI 22 and the
  Greenfield wire-table major remain separate numbers.
- `slforge/compatibility/**` and the legacy migration/notification test projects are removed.
  Names such as `LegacyPackages` or `LegacySidecarDirectory` in loader code refer to the supported
  sidecar `plugin.json` + entry DLL layout, not to old-SDK compatibility.

## 2. Typed-only event model

Public plugin events are subscribed **only** through typed methods on the plugin instance's
`Events` property (`Plugin.Events`, `IPluginEvents`), normally inside `OnEnabled` or
`OnPluginEnabled`.

Kept canonical forms:

- Direct typed subscriptions, for example `Events.Player.RoleChanged(...)`, `Events.Player.Added(...)`,
  `Events.Player.JoinedSnapshot(...)`, `Events.Player.Leaving(...)`, `Events.Player.Died(...)`,
  `Events.Player.Healed(...)`, `Events.Effect.EffectStateChanged(...)`, `Events.Server.ConnectionOpened(...)`,
  `Events.Server.ConnectionClosed(...)`, `Events.Inventory.ItemPickedUp(...)`, `Events.Inventory.ItemDropped(...)`,
  `Events.Inventory.ItemSelected(...)`, `Events.Inventory.ItemRemoved(...)`, `Events.Firearm.ShotFired(...)`,
  `Events.Firearm.AttachmentChanged(...)`, `Events.Facility.DoorInteracted(...)`, `Events.Facility.ElevatorUsed(...)`,
  `Events.Facility.LockerToggled(...)`, `Events.Server.RoundStarted(...)`, `Events.Server.RoundEnded(...)`,
  `Events.Server.WaveSpawned(...)`, `Events.Facility.WarheadStarted(...)`, `Events.Facility.WarheadDetonated(...)`,
  `Events.Scp.AbilityUsed(...)`, `Events.Facility.GeneratorStarted(...)`, `Events.Facility.GeneratorEngaged(...)`,
  `Events.Facility.TeslaShocked(...)`, `Events.Facility.DecontaminationPhaseChanged(...)`,
  `Events.Player.Escaped(...)`, `Events.Player.Teleported(...)`, `Events.Facility.AdminToyInteracted(...)`,
  `Events.Communication.LandlineUsed(...)`, `Events.Player.Handcuffed(...)`,
  `Events.Player.HandcuffsRemoved(...)`, `Events.Communication.IntercomUsageStarted(...)`,
  `Events.Communication.IntercomUsageEnded(...)`, `Events.Effect.CustomEffectApplied(...)`,
  `Events.Effect.CustomEffectRemoved(...)`, `Events.Effect.CustomEffectTicked(...)`,
  `Events.Firearm.FirearmAdsChanged(...)`, `Events.Scp.Scp914ItemOutcome(...)`,
  `Events.Scp.Scp049ResurrectionCompleted(...)`, `Events.Server.WaitingForPlayersEntered(...)`,
  `Events.Facility.AudioLogPlaybackStarted(...)`, and the remaining typed methods on `IPluginEvents`.
  Every method takes `(Action<T> handler, int priority = 0)` and returns `IDisposable`.
- Grouped item-use subscriptions: `Events.Inventory.ItemUseStarted`, `Events.Inventory.ItemUseActivated`,
  `Events.Inventory.ItemUseCompleted`, `Events.Inventory.ItemUseCancelled`.
- Grouped reload/unload subscriptions: `Events.Firearm.ReloadStarted`, `Events.Firearm.ReloadCompleted`,
  `Events.Firearm.ReloadCancelled`.
- Player facade: `Events.Player.Joined(handler, priority)` (deferred live-player callback, see
  below) and `Events.Player.Hurting(handler, priority)` (the same staged channel as
  `Events.Player.Hurting`).

Recent integrated routes use the same typed surface: `Events.Effect.EffectStateChanged` (#9),
`Events.Server.ConnectionOpened`/`Events.Server.ConnectionClosed` (#11/#12), `Events.Player.RoleChanged` (#1),
`Events.Player.Died` (#7), `Events.Communication.IntercomUsageStarted`/`Events.Communication.IntercomUsageEnded` (#46/#47),
`Events.Effect.CustomEffectApplied`/`Events.Effect.CustomEffectRemoved` (#75/#76),
`Events.Player.Handcuffed`/`Events.Player.HandcuffsRemoved` (#51/#52).

Removed from the SDK and both hosts:

- all event `virtual void On<Event>` hooks on `Plugin` (only lifecycle `OnEnabled`/`OnDisabled`
  and `OnPluginEnabled` remain virtual/abstract);
- `Legacy*` delegates/properties, `Bind*Legacy` helpers, `Dispatch*Compat` helpers,
  constructor virtual-slot binding;
- the `PluginNotifications` catalog and generic `Events.Subscribe<T>(PluginNotification<T>, ...)`;
- flat duplicate forwarders `Events.ItemUseStarted/Activated/Completed/Cancelled` and
  `Events.ReloadStarted/Completed/Cancelled` (use `Events.Inventory.ItemUse*` / `Events.Firearm.Reload*`).

### Dispatch rules

- Higher `priority` runs first within one plugin; equal priorities keep registration order.
- Keep the returned `IDisposable` only to unsubscribe early. Dispose it from owner work outside
  the event callback. Do not put a generation-lifetime subscription in a local `using` inside
  `OnEnabled`; it would unsubscribe when the method returns. The host clears all subscriptions
  when the plugin generation retires.
- Subscription lists are copy-on-write. Disposal or generation cleanup prevents new callback
  leases. A callback that already holds a lease may finish during self-disposal. Subscribing
  during dispatch takes effect on the next dispatch.
- On the managed side, a distinct channel may dispatch synchronously. A channel already on the
  same thread's dispatch stack is rejected and reported instead of recursing. This does not
  grant native reentry. A throwing handler is logged; other handlers still run.
- Each delivered fact invokes a typed subscription exactly once. Hosts dispatch typed subscribers
  only; Named and Greenfield no longer reflect over or invoke virtual overrides. No-subscriber
  fast paths consult only the typed `Has*Subscribers` flags. Per-owner cost/failure recording is
  unchanged.
- `Events.Player.Joined` runs at the next safe owner-command phase, not inside the native join.
  Delivery is skipped when the identity is incomplete, the player disconnected, or the
  role/incarnation changed, or when the subscription was disposed before delivery. It does not
  guarantee a playable role or free inventory slot.

### Staged decision events

`BeforeDamage` (`Events.Player.Hurting`), `BeforeRoleChange`,
`ConnectionOpening` and `BeforeCustomEffectApplied` are synchronous staged decisions, not
after-the-fact notifications:

- handlers run in priority order against the captured event args; live gameplay API calls are
  not available inside the callback;
- each handler runs against a snapshot of the mutable args state (`EventChannel.DispatchStaged` /
  typed staged dispatch). A throwing handler or a handler that leaves invalid state has only its
  own changes rolled back (including its cancel), and the error is reported; valid changes from
  earlier handlers stand;
- cancellation is sticky: `Cancel()` / `IsAllowed = false` accepted from an earlier handler
  cannot be undone by setting `IsAllowed = true` later;
- `BeforeDamage` preserves the untouched native damage value (including the `-1` instant-kill
  sentinel); god-mode hits return before the damage hook and never reach `Hurting`;
- do not keep event args after the callback returns.

## 3. Manifest, SDK and package format

A sidecar manifest is a `plugin.json` placed next to the entry DLL:

```json
{
  "id": "example.hello",
  "entryAssembly": "HelloPlugin.dll",
  "entryType": "HelloPlugin",
  "apiVersion": 2,
  "dependencies": [],
  "sharedAssemblies": []
}
```

- `id` is a unique short token; `entryAssembly` is the entry DLL leaf; `entryType` is the full
  CLR type name of a public, concrete, non-generic `Plugin` subclass with a public parameterless
  constructor.
- Embedded manifests generated by ManifestTool embed the same `apiVersion: 2`; ManifestTool
  rejects a source `plugin.json` with any other version.
- Host/loader/package admission checks manifest version during discovery and again before
  activation. Invalid manifests are refused with a diagnostic; they are not adapted.
- Third-party assemblies belong in `dependencies` (installed plugin IDs) or `sharedAssemblies`
  (explicit local DLL names, never `SLForge.SDK.dll`). Do not install the SDK, build receipts or
  the whole publish folder beside the plugin.
- SLForge is disabled by default. Enabling the host or changing its settings requires a server
  restart. See [installation](SLFORGE.md#102-current-installation-exists) for `slforge.toml` and
  host deployment; operator commands differ by backend (see capability matrix).

## 4. Plugin lifecycle and owner-thread rules

- `Plugin` lifecycle hooks run serially on the host owner thread: construction, `Context`
  attachment, `OnEnabled`/`OnPluginEnabled`, event handlers, owner-work callbacks, command
  handlers, timers and `OnDisabled`. Accessing `Context` before activation throws.
- `Plugin<TConfig>` loads `settings.json` from the scoped configuration directory before
  `OnPluginEnabled`. Missing files are created from defaults; unreadable/invalid settings log an
  error and fall back to defaults. `SaveConfig()` explicitly persists current values.
- Event handlers and owner-work callbacks run on the owner thread. Keep callbacks synchronous;
  copy only immutable values for background work and observe `LifetimeToken`.
- Scheduling helpers:
  - `OnServerReady(Action)` queues one callback for the next safe owner phase after enable; it is
    not inline and not a recurring round event.
  - `RunOnce(TimeSpan, Action)` and `RunEvery(TimeSpan, Action)` run on the owner thread through
    `OwnerSchedule`; `RunEvery` waits a full period after each callback completes, and slow drains
    do not accumulate missed callbacks.
  - `RunOnServerAsync(Action/Func<Task>, CancellationToken)` queues work on the owner thread. For
    the `Func<Task>` overload, only the first segment runs on the owner thread; continuations after
    an incomplete `await` run on the thread pool and must post back through `RunOnServerAsync` or
    `TryPostToOwner` before touching live state.
  - `TryPostToOwner(Action, CancellationToken)` is fire-and-forget admission: `true` means
    queued, not executed. The owner queue is bounded (64 pending); rejection is reported/logged.
  - Never block the owner thread with `.Wait()`, `.Result` or `GetAwaiter().GetResult()` on work
    that needs a later owner drain.
- If a task captures a player/entity, revalidate it on the owner thread before use. Do not
  retarget a replacement player by name or connection.
- Commands: registration, permission checks (`AdminPermission` or explicit public), built-in
  command precedence and first-loaded-plugin ownership apply before dispatch. An immediate
  handler has no live gameplay access. Queue work with a queued registration, `RunOnServerAsync`
  or `TryPostToOwner` for capabilities the host actually offers. Queue admission is not execution.
  Unload removes registrations and drops pending work.
- Retirement/unload: the host stops owner work and cancels `LifetimeToken` before `OnDisabled`.
  After `OnDisabled`, the host clears generation-owned event subscriptions, command registrations
  and custom-content registrations even if the hook throws. `OnDisabled` should release only
  plugin-owned external resources (file handles, third-party subscriptions, timers) and must be
  safe if `OnEnabled` failed partway. Losing the host process is not a gameplay cleanup callback.
- Reload prepares a replacement generation before retiring the current one; a failed replacement
  preparation keeps the current generation live. Reload/re-enable creates a fresh instance and
  does not undo gameplay changes already made.

## 5. Host capability matrix

Legend: **Yes** = provided by that host today; **No** = not provided (throws/refuses or absent);
**Gated** = works only with the named opt-in setting on both Rust and managed sides.

| Capability | Named reference host (`SLForge.InProcess`, ABI 22) | Greenfield current host (`SLForge.Host.Game`, owner-scoped Services v1) |
|---|---|---|
| Manifest `apiVersion: 2`, SDK `2.0.0.0` | Yes (enforced) | Yes (enforced by Host.Loader/Host.Packages, sidecar and embedded) |
| Typed-only event dispatch | Yes, full SDK typed event surface | Yes, typed-only dispatch for offered wire events |
| Default offered events (no `SLFORGE_PRIVATE_*` flags) | All host-supported typed events | `ItemPickedUp`, `ItemDropped`, `PlayerHealed`, `FirearmAdsChanged` only |
| `Events.Player.Joined` (deferred live `Player`) | Yes | No (live-player resolution is `SlForgeGame`-backed and throws; see event-arg note) |
| Event-arg live player resolution (`TryGetPlayer`, `GetPlayer`, `PlayerIncarnationIdentity.TryResolve`) | Yes | No (`GameApiUnavailableException` / `HostNotConfigured`; payload identity fields only) |
| Owner work (`OnServerReady`, `RunOnce`, `RunEvery`, `RunOnServerAsync`, `TryPostToOwner`) | Yes | Yes (owner-work pump) |
| Owner-scoped reads `Context.PlayerViews.TryGetEffectiveViewPosition` | No (default/empty struct; use live `Player`/`Movement` API) | Yes, in owner work scope; returns `false` for unoffered capability/stale/unready |
| Owner-scoped reads `Context.GameReads.ReadPlayerRoster()` / `CaptureMap()` (`HasPlayerRoster`/`HasMap`) | No (default/empty struct; use `Players`/`Map`) | Yes, in owner work/command scope only; activation-time direct read is rejected (`ContextRejected`); returns copied snapshots |
| Live gameplay reads/mutations (`Player`/`Players`, `Server`, `Inventory`/`Item`/`Firearm`/`Pickup`, `Map`, `Room`/`Door` mutators, `Round`, `Warhead`, `Cassie`, `Elevator`, `Intercom`, `Environment`, `Physics`, `Effects`, `CustomItems`, `CustomEffects`, `AdminToys`, `ClientWorld`) | Yes | No (`GameApiUnavailableException(HostNotConfigured)`, or `InvalidOperationException` for unavailable native service dispatch). Values obtained from `CaptureMap()` are readable snapshots only. |
| Commands (`Commands.Register*`, `AdminPermission`) | Yes | Gated by `SLFORGE_PRIVATE_GREENFIELD_COMMANDS=1` |
| Command sender live `Player` (`TryGetPlayer`, `GetPlayer`, `TryPostForSender`) | Yes | No; `PluginCommandContext.TryGetScopedSenderIdentity` returns a copied `PlayerIdentity` only inside the queued/dispatch owner scope |
| Custom item/effect registration and behavior hooks (`OnUsed`, `OnApplied`, `OnTick`, `OnRemoved`) | Yes | No (Named-only native tables) |
| Patches (`Patches.Damage`, `Patches.Medkit*`) | Yes | No (Named-only) |
| CLR-only `Context.Services.Register<T>` / `Get<T>` | Yes | Scoped managed registry. Startup-only registration, declared dependent lookup, owner-thread access and generation cleanup. Declared sidecar contract DLLs share a bounded CLR context with immutable identity. |
| Native services, `ISlForgeAbiService`, `SlForgeNative`, negotiated services, `SceneObject`/scene wire | Yes | Unavailable without the corresponding native service transport and registration lifecycle. |
| Operator console commands | `slforge list`, `info`, `status`, `costs`, `load`, `enable`, `disable`, `reload`, `unload`, `drain` | `slforge status`, `slforge costs` only; other subcommands report that the Greenfield backend exposes only status and costs |

**Named-only mutating APIs are not yet Greenfield-provided.** Greenfield currently gives plugins
owner-scoped reads, event subscriptions and (flag-gated) commands. Any future Greenfield
mutations must extend the existing Services v1 table append-only with paired Rust provider and
Host.Game wrappers and real fixtures; do not reintroduce `SlForgeGame` statics or virtual event
hooks. No new subsystems (Network Prefabs, GameObject/Component/Transform, generic physics
triggers) are part of this tranche.

### Owner capabilities: players, roles, items and commands

Greenfield's Services v1 table exposes snapshots, sender identity and event interest, not
gameplay write calls. Rust remains the gameplay owner. The managed owner queue determines
when an offered capability may run, not whether the capability exists.

| Area | What Greenfield actually provides | Fixture for this boundary |
|---|---|---|
| Players and roles | Owner work can copy roster identity (`Handle`/`NetId`/`PlayerId`) or read effective view position when offered. Roster rows contain no health, current role or inventory. `Role.Read`/`TrySet`, live player lookup, health/damage/heal, movement, disarm and mute still use Named. Flagged `RoleChanged`/`PlayerDied` observe committed outcomes. Flagged `BeforeRoleChange` and `BeforeDamage` can veto or change their staged proposals, without granting live mutation access. | `scoped_game_reads_fixture::greenfield_scoped_game_reads_real_owner_work`, `Host.GameContracts --feature-read-prefixes` and `--before-role-change-decision`, `before_damage_optin::before_damage_optin_rejects_bad_managed_proposal_atomically` |
| Items | Owner work can copy world pickup snapshots via `CaptureMap()`, not read a live inventory or refresh/mutate a pickup. Inventory give/ammo/select/remove/drop/clear, firearm attachment writes, pickup spawn/destroy and custom item registration/state remain Named-only. Pickup/drop reports, and the flagged inventory/item-use/reload cohorts, are post-commit observations. | `map_reads_fixture::native_map_readers_use_real_greenfield_owner_scope`, `inventory_state_post_boot::installed_stock_inventory_state_post_cohort`, `item_lifecycle_post_boot::installed_stock_item_lifecycle_post_cohort` |
| Commands | `SLFORGE_PRIVATE_GREENFIELD_COMMANDS=1` enables dispatch; permissions are evaluated by Rust and owner work is scoped to the live plugin generation. `TryGetScopedSenderIdentity` copies identity for the same player incarnation inside that scope. `TryGetPlayer`, `GetPlayer` and `TryPostForSender` require Named's live player API. | `command_queue_fixture::{installed_greenfield_queued_command_sender_and_retirement,installed_greenfield_commands_flag_off}` |

These fixtures check their own boundaries, not write parity or acceptance of every route on the
current combined build.

### Greenfield event cohorts (opt-in flags)

Greenfield event delivery is still controlled by `SLFORGE_PRIVATE_*` environment variables on
both the Rust and managed sides. These flags are migration controls inside experimental
Greenfield, not compatibility with old plugins. Without flags only the four default events
(`ItemPickedUp`, `ItemDropped`, `PlayerHealed`, `FirearmAdsChanged`) are offered. On the Named
reference host all of these typed events are available without Greenfield flags.

| Flag (`=1`) | Typed events enabled |
|---|---|
| `SLFORGE_PRIVATE_PLAYER_OUTCOME_POST` | `Events.Player.RoleChanged` (#1), `Events.Player.Died` (#7) |
| `SLFORGE_PRIVATE_CONNECTION_STATE_POST` | `Events.Server.ConnectionOpened` (#11), `Events.Server.ConnectionClosed` (#12) |
| `SLFORGE_PRIVATE_STOCK_EFFECT_STATE` | `Events.Effect.EffectStateChanged` (#9) |
| `SLFORGE_PRIVATE_BEFORE_DAMAGE` | `Events.Player.Hurting` (staged) |
| `SLFORGE_PRIVATE_BEFORE_ROLE_CHANGE` | `Events.Player.ChangingRole` (staged) |
| `SLFORGE_PRIVATE_CONNECTION_OPENING` | `Events.Server.ConnectionOpening` (staged) |
| `SLFORGE_PRIVATE_BEFORE_CUSTOM_EFFECT` | `Events.Effect.BeforeCustomEffectApplied` (staged) |
| `SLFORGE_PRIVATE_PLAYER_ARRIVAL` | `Events.Player.Added`, `Events.Player.JoinedSnapshot` (identity payloads only; live player resolution still unprovided) |
| `SLFORGE_PRIVATE_ROUND_COHORT` | `Events.Server.RoundStarted`, `Events.Server.RoundEnded`, `Events.Server.RoundRestarted` |
| `SLFORGE_PRIVATE_GENERATOR_COHORT` | `Events.Facility.GeneratorStarted`, `GeneratorEngaged`, `GeneratorUnlocked`, `GeneratorDoorToggled`, `GeneratorActivationStopped` |
| `SLFORGE_PRIVATE_FACILITY_COHORT` | `Events.Facility.DoorInteracted`, `ElevatorUsed`, `LockerToggled` |
| `SLFORGE_PRIVATE_SCP914_POST` | `Events.Scp.Scp914Activated`, `Scp914KnobChanged`, `Scp914CycleCompleted` |
| `SLFORGE_PRIVATE_HANDCUFF_POST` | `Events.Player.Handcuffed` (#51), `Events.Player.HandcuffsRemoved` (#52) |
| `SLFORGE_PRIVATE_INTERCOM_POST` | `Events.Communication.IntercomUsageStarted` (#46), `Events.Communication.IntercomUsageEnded` (#47) |
| `SLFORGE_PRIVATE_WARHEAD_POST` | `Events.Facility.WarheadStarted`, `WarheadDetonated`, `WarheadCancelled`, `WarheadLeverToggled`, `WarheadPanelUnlocked` |
| `SLFORGE_PRIVATE_CUSTOM_EFFECT_POST` | `Events.Effect.CustomEffectApplied` (#75), `Events.Effect.CustomEffectRemoved` (#76) |
| `SLFORGE_PRIVATE_ITEM_USE_COMPLETED` | `Events.Inventory.ItemUseCompleted` |
| `SLFORGE_PRIVATE_INVENTORY_STATE_POST` | `Events.Inventory.ItemSelected`, `ItemRemoved`, `AttachmentChanged` |
| `SLFORGE_PRIVATE_ITEM_LIFECYCLE_POST` | `Events.Inventory.ItemUseStarted/Activated/Cancelled`, `Events.Firearm.ReloadStarted/Completed/Cancelled` |
| `SLFORGE_PRIVATE_POCKET_POST` | `Events.Scp.PocketDimensionCaptured`, `PocketDimensionEscaped`, `PocketDimensionFailed` |
| `SLFORGE_PRIVATE_FACILITY_PROPS_POST` | `Events.Facility.AdminToyInteracted`, `AudioLogPlaybackStarted` |
| `SLFORGE_PRIVATE_SCP049_RESURRECTION_POST` | `Events.Scp.Scp049ResurrectionCompleted` |
| `SLFORGE_PRIVATE_SCP914_ITEM_OUTCOME` | `Events.Scp.Scp914ItemOutcome` |
| `SLFORGE_PRIVATE_VOICE_OBSERVATIONS` | `Events.Communication.VoiceChannelChanged`, `MuteFlagsChanged`, `VoiceStartedTransmitting` |
| `SLFORGE_PRIVATE_FIREARM_FIRE_POST` | `Events.Firearm.ShotFired`, `DryFired` |
| `SLFORGE_PRIVATE_THROWN_GRENADE_POST` | `Events.Inventory.ThrowableThrown`, `GrenadeExploded` |
| `SLFORGE_PRIVATE_CASSIE_RADIO_POST` | `Events.Communication.CassieAnnouncementQueued`, `RadioToggled` |
| `SLFORGE_PRIVATE_STOCK_ITEM_POST` | `Events.Inventory.JailbirdAttacked`, `JailbirdExploded`, `MicroHidExploded`, `MicroHidWindDown` |
| `SLFORGE_PRIVATE_LOCAL_OBSERVATIONS_POST` | `Events.Communication.LandlineUsed`, `SpectatingTargetChanged` |
| `SLFORGE_PRIVATE_ROUND_OBSERVATIONS` | `Events.Server.WaveSpawned`, `RoundRestartRequested`, `WaitingForPlayersEntered` |
| `SLFORGE_PRIVATE_PLAYER_TRANSITIONS` | `Events.Player.Escaped`, `PlayerTeleported` |
| `SLFORGE_PRIVATE_SESSION_OBSERVATIONS` | `Events.Scp.AbilityUsed`, `TeslaShocked`, `DecontaminationPhaseChanged` |
| `SLFORGE_PRIVATE_PLAYER_LEAVING` | `Events.Player.Leaving` |
| `SLFORGE_PRIVATE_CUSTOM_EFFECT_TICK` | `Events.Effect.CustomEffectTicked` |
| `SLFORGE_PRIVATE_GREENFIELD_COMMANDS` | Command dispatch (`GetGameCommands`/`GameCommandDispatcher`); not an event cohort |

The full-82 candidate includes source implementations for the listed routes. Both hosts expose
the same SDK subscription implementation. Actual Greenfield delivery depends on paired host
configuration, provider capability and event admission; a source route or subscription alone
does not establish installed delivery. See [STATUS](../STATUS.md) for current evidence.

## 6. Verification evidence levels

This section separates evidence kinds rather than treating a compile as runtime proof. Production
code was fixed at `122b49ea37cee57908831a6cbc039c40c131d4b0` (tree
`4f9e8c17d8e8a1790ef385aa5d06d41fb28b1f47`), which addresses the two major findings from the
independent review of `191595f1`; the tree compiled and exercised for every receipt below is the
final verified commit `d7546cf5072a7282c13d665771cb89fc990484e4` (tree
`bf6ac62d237cfd9b6c23d6d8af49197ede4e9c44`), whose delta from `122b49ea` is documentation only.

| Level | Scope | Status on the cleaned candidate |
|---|---|---|
| Source/static review | Typed-only contract implementation, host dispatch, manifest v2 checks, scorer/runner updates | Independent review in `D:\SLRusted-DeepSeek-Coordination\review-final-1.md`: no blockers in production code; two majors (standalone manifest refusal diagnostic, stale typed+virtual ignored harness expectations) fixed in `122b49ea`. Pixel's independent acceptance remains pending. |
| Managed compile (Windows x64, .NET SDK 8.0.419, offline/isolated artifacts) | SDK, InProcess, Host.Game, Host.GameContracts, SDK.Tests, Host.LoaderContracts, converted witnesses | **Passed** with 0 warnings/0 errors for InProcess, Host.Game, Host.GameContracts, Host.LoaderContracts, SDK.Tests and the installed witnesses. Converted example/fixture sources compile; project-reference fixtures needing generated assets were not rebuilt. |
| Managed runtime smoke (simulated ABI, no Cargo/game assets) | `SLForge.SDK.Tests` and `Host.GameContracts`/`Host.LoaderContracts` checks | **Passed**: SDK.Tests `1002 managed assertions`; Host.GameContracts `--empty-roster` PASS; Host.LoaderContracts `15 PASS` including explicit `apiVersion: 1` refusal diagnostic. |
| Native Rust compile/tests | `cargo +1.99.1 test --locked --offline --no-run -p slrusted --bin slrusted --features greenfield-game-interop` (fresh target) | **Passed** on Windows and Linux. Exact libtest/server hashes are recorded in the native build receipts under the evidence paths below. Full workspace test suite not run. |
| Installed Windows functional cohort | Named + Greenfield active/idle/flag-off and native-only-after-stop/retirement for #9/#11/#12, plus typed-only regressions #51/#52 Handcuff and #1/#7 Outcome | **Passed** on `d7546cf5`: `D:\SLRusted-DeepSeek-Evidence\win-final-05\summary.json` PASS (12/12 arms + 1/1 managed boundary, `input_rehash=true`); Handcuff 4/4 typed-only PASS (active: 14 native / 12 typed / 6+6 costs; idle/off: 0 typed, 0 costs); Outcome named/green PASS (`PLAYER_OUTCOME_POST_PASS case=... native=8`). |
| Linux build and functional cohort | Exact candidate ELF/libtest, same 20 current-contract cases, ordinary Greenfield/Named restart and exit 0 | **Passed** on `d7546cf5`: `D:\SLRusted-DeepSeek-Coordination\linux-runner\runs\candidate-d7546cf5072a\linux-paired-runs\summary.json` PASS 20/20 (SHA-256 `22D8B89B…B5B32`); ordinary Greenfield and Named restart receipts PASS. |
| Cutover/parity acceptance | Named functional/performance parity and default switch | **Pending**. Named remains the default host; no route was switched or removed; no full ADS/whole-server performance parity claim is made. |

## 7. Remaining roadmap

1. Broader regression on the typed-only contract: re-run the other previously verified routes
   (#46/#47 Intercom, #75/#76 CustomEffect post, Round/BeforeDamage/Facility/Item lifecycle) on the
   new contract; add equivalent Linux coverage.
2. Deferred next tranche (not part of this cleanup): simplify the Greenfield event wire table to
   one current `Events` major by removing per-cohort offers and the remaining `SLFORGE_PRIVATE_*`
   rollout flags; remove old ABI-22 service helper code from the SDK/Named (Named stays
   reference); simplify the loader/package sidecar layout; and, only if product need requires it,
   add Greenfield mutating
   capabilities by extending Services v1 append-only with paired Rust/Host wrappers and real
   fixtures.
3. Continue migration of the remaining 30/82 routes (including #4 `PlayerLeaving`, #77 demand-gated
   tick, #6 `BeforeRoleChange`) and re-run ADS benchmarks on the new typed-only candidate.
4. Keep historical docs/examples that still mention manifest `apiVersion: 1`, virtual hooks or
   `PluginNotifications` from being used as current acceptance gates; this document and
   [SLForge breaking cleanup](SLFORGE-BREAKING-CLEANUP.md) supersede them for the current alpha
   contract.
