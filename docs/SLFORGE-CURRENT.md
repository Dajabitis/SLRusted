# SLForge current alpha contract

Date: 2026-12-22. This is the current single-version SLForge C# SDK/Host contract after the
breaking compatibility cleanup. It applies to **SDK assembly generation `2.0.0.0`** and
**plugin manifest `apiVersion: 2`**.

The [Greenfield cutover record](SLFORGE-GREENFIELD-CUTOVER.md) tracks current source and acceptance evidence.

Related documents:

- [SLForge breaking cleanup](SLFORGE-BREAKING-CLEANUP.md) - removed mechanisms, before/after
  plugin code and intentionally preserved semantics.
- [SDK v10 developer kit](SLFORGE-SDK-V10.md) - current source organization, inventory/role helpers,
  scoped subscriptions and the integration candidate's supported capabilities.
- [SLForge long-form reference](SLFORGE.md) - historical and native ABI detail; sections written
  before 2026-12-21 still describe legacy virtual hooks, `PluginNotifications` and manifest
  `apiVersion: 1`. Use this document first.

Alpha policy: **one current SDK + one current Host contract**. Plugins and dependencies built
against an older SDK are unsupported and must be rebuilt. See the admission rules below.
Greenfield is the sole managed runtime. The production host binds the complete 82-route profile and the typed live game capability tables at startup. Rust-only mode remains available for linked Rust modules.

## 1. Version boundary

| Item | Current value |
|---|---|
| Plugin manifest `apiVersion` | `2` (required) |
| SDK package version | `2.0.0` |
| SDK assembly / file version | `2.0.0.0` |
| Greenfield native contract | Services v1, generated Events/Commands and exact live capabilities V3 |

- Host.Game, Host.Packages (feeding Host.Loader), ManifestTool accept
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
  private copy of `SLForge.SDK.dll` with a plugin. Package admission resolves the exact identities of the admitted static dependency closure.
- The manifest API version and live native capability version are independent. The Rust host and managed host must match.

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
  only; Greenfield dispatches the typed subscriptions directly. No-subscriber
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

A package is a directory in `plugins/<port>` or `plugins/global`, or a ZIP archive of one put there
as it is, such as `plugins/7777/HelloPlugin.zip`. The archive has the files at its top or all in one
folder, without subfolders. It is read in memory and never unpacked; its configs and data go to the
directories named after the archive. A plugin that is there both ways is refused as a duplicate,
and other archives, such as `.rar` and `.7z`, are refused with a hint to use `.zip`.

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
- `Plugin<TConfig>` loads `settings.jsonc` from the scoped configuration directory before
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

## 5. Host capabilities

| Capability | Installed Greenfield contract |
| --- | --- |
| Events and commands | 82 existing typed event routes and the sticky two-phase command provider |
| Player, inventory and firearm | Live reads and mutations in owner work, player handles, insertion-qualified item handles, exact reserve and magazine writes |
| Map, pickups, scene and facility | Existing typed game and world tables, scoped snapshots, resource-owned scene operations |
| Custom items and effects | Registration, use and state in the published owner phase; generation-owned cleanup |
| Native and managed services | Negotiated bindings and shared contracts with declared dependencies; generation and epoch validation |
| Gameplay policies | Existing scalar native damage and medkit registries |
| Operator commands | `slforge status`, `list`, `info <id>`, `costs`, `drain`, `load <package>`, `reload <id>`, `unload <id>` |

Game reads and writes require an allowed published owner scope. Decision callbacks receive copies and cannot use mutable game state. See the [SDK developer kit](SLFORGE-SDK-V10.md) and [cutover contract](SLFORGE-GREENFIELD-CUTOVER.md).

### Narrow fixture profiles

The installed server enables the full event profile. Isolated native and managed tests can negotiate a narrow wire offer to exercise absent, malformed, idle and retired callback behavior. The following variables select these test cohorts. They are unnecessary in a standard installation.

| Flag (`=1`) | Typed events enabled |
|---|---|
| `SLFORGE_PRIVATE_PLAYER_OUTCOME_POST` | `Events.Player.RoleChanged` (#1), `Events.Player.Died` (#7) |
| `SLFORGE_PRIVATE_CONNECTION_STATE_POST` | `Events.Server.ConnectionOpened` (#11), `Events.Server.ConnectionClosed` (#12) |
| `SLFORGE_PRIVATE_STOCK_EFFECT_STATE` | `Events.Effect.EffectStateChanged` (#9) |
| `SLFORGE_PRIVATE_BEFORE_DAMAGE` | `Events.Player.Hurting` (staged) |
| `SLFORGE_PRIVATE_BEFORE_ROLE_CHANGE` | `Events.Player.ChangingRole` (staged) |
| `SLFORGE_PRIVATE_CONNECTION_OPENING` | `Events.Server.ConnectionOpening` (staged) |
| `SLFORGE_PRIVATE_BEFORE_CUSTOM_EFFECT` | `Events.Effect.BeforeCustomEffectApplied` (staged) |
| `SLFORGE_PRIVATE_PLAYER_ARRIVAL` | `Events.Player.Added`, `Events.Player.JoinedSnapshot` |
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

## 6. Verification evidence

The [cutover record](SLFORGE-GREENFIELD-CUTOVER.md) contains the actual candidate results. The [route matrix](SLFORGE-1.0-ROUTE-ACCEPTANCE.csv) tracks each agreed route independently on Windows and Linux. The [ignored test audit](SLFORGE-1.0-IGNORED-TESTS.csv) includes every baseline ignored Rust server libtest and its current selector or retirement reason.
