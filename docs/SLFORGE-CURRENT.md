# SLForge current alpha contract

Date: 2026-12-21. This is the current single-version SLForge C# SDK/Host contract after the
breaking compatibility cleanup. It applies to **SDK assembly generation `2.0.0.0`** and
**plugin manifest `apiVersion: 2`**.

Related documents:

- [SLForge breaking cleanup](SLFORGE-BREAKING-CLEANUP.md) - removed mechanisms, before/after
  plugin code and intentionally preserved semantics.
- [SLForge plugin quickstart](../slforge/README.md) - buildable examples and author-facing rules.
- [SLForge long-form reference](SLFORGE.md) - historical and native ABI detail; sections written
  before 2026-12-21 still describe legacy virtual hooks, `PluginNotifications` and manifest
  `apiVersion: 1`. Use this document first.

Alpha policy: **one current SDK + one current Host contract**. Old SDK versions and precompiled
plugins are not supported and are refused, not adapted. Named (`SLForge.InProcess`, ABI 22) stays
operational only as the functional/performance reference until independent parity acceptance;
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

- Host.Game, Host.Loader, Host.Packages, ManifestTool and the Named InProcess host accept only
  `apiVersion: 2`, for both sidecar `plugin.json` packages and embedded manifests.
- A non-2 manifest is refused at discovery/load with:

  ```text
  Unsupported plugin API version N; this Host requires API version 2. Recompile the plugin against the current SLForge SDK.
  ```

  ManifestTool reports the build-time equivalent:
  `plugin.json must have apiVersion 2; recompile the plugin against the current SLForge SDK.`
- Existing precompiled DLLs and old manifests (`apiVersion: 1`) are rejected, not shimmed. Rebuild
  the plugin against the current SDK, update its manifest to `apiVersion: 2`, and update the Host
  and SDK together. Do not ship a private copy of `SLForge.SDK.dll` with a plugin.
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

- Direct typed subscriptions, for example `Events.RoleChanged(...)`, `Events.PlayerAdded(...)`,
  `Events.PlayerJoined(...)`, `Events.PlayerLeaving(...)`, `Events.PlayerDied(...)`,
  `Events.PlayerHealed(...)`, `Events.EffectStateChanged(...)`, `Events.ConnectionOpened(...)`,
  `Events.ConnectionClosed(...)`, `Events.ItemPickedUp(...)`, `Events.ItemDropped(...)`,
  `Events.ItemSelected(...)`, `Events.ItemRemoved(...)`, `Events.ShotFired(...)`,
  `Events.AttachmentChanged(...)`, `Events.DoorInteracted(...)`, `Events.ElevatorUsed(...)`,
  `Events.LockerToggled(...)`, `Events.RoundStarted(...)`, `Events.RoundEnded(...)`,
  `Events.WaveSpawned(...)`, `Events.WarheadStarted(...)`, `Events.WarheadDetonated(...)`,
  `Events.AbilityUsed(...)`, `Events.GeneratorStarted(...)`, `Events.GeneratorEngaged(...)`,
  `Events.TeslaShocked(...)`, `Events.DecontaminationPhaseChanged(...)`,
  `Events.PlayerEscaped(...)`, `Events.PlayerTeleported(...)`, `Events.AdminToyInteracted(...)`,
  `Events.LandlineUsed(...)`, `Events.PlayerHandcuffed(...)`,
  `Events.PlayerHandcuffsRemoved(...)`, `Events.IntercomUsageStarted(...)`,
  `Events.IntercomUsageEnded(...)`, `Events.CustomEffectApplied(...)`,
  `Events.CustomEffectRemoved(...)`, `Events.CustomEffectTicked(...)`,
  `Events.FirearmAdsChanged(...)`, `Events.Scp914ItemOutcome(...)`,
  `Events.Scp049ResurrectionCompleted(...)`, `Events.WaitingForPlayersEntered(...)`,
  `Events.AudioLogPlaybackStarted(...)`, and the remaining typed methods on `IPluginEvents`.
  Every method takes `(Action<T> handler, int priority = 0)` and returns `IDisposable`.
- Grouped item-use subscriptions: `Events.ItemUse.Started`, `Events.ItemUse.Activated`,
  `Events.ItemUse.Completed`, `Events.ItemUse.Cancelled`.
- Grouped reload/unload subscriptions: `Events.Reload.Started`, `Events.Reload.Completed`,
  `Events.Reload.Cancelled`.
- Player facade: `Events.Player.Joined(handler, priority)` (deferred live-player callback, see
  below) and `Events.Player.Hurting(handler, priority)` (the same staged channel as
  `Events.BeforeDamage`).

Recent integrated routes use the same typed surface: `Events.EffectStateChanged` (#9),
`Events.ConnectionOpened`/`Events.ConnectionClosed` (#11/#12), `Events.RoleChanged` (#1),
`Events.PlayerDied` (#7), `Events.IntercomUsageStarted`/`Events.IntercomUsageEnded` (#46/#47),
`Events.CustomEffectApplied`/`Events.CustomEffectRemoved` (#75/#76),
`Events.PlayerHandcuffed`/`Events.PlayerHandcuffsRemoved` (#51/#52).

Removed from the SDK and both hosts:

- all event `virtual void On<Event>` hooks on `Plugin` (only lifecycle `OnEnabled`/`OnDisabled`
  and `OnPluginEnabled` remain virtual/abstract);
- `Legacy*` delegates/properties, `Bind*Legacy` helpers, `Dispatch*Compat` helpers,
  constructor virtual-slot binding;
- the `PluginNotifications` catalog and generic `Events.Subscribe<T>(PluginNotification<T>, ...)`;
- flat duplicate forwarders `Events.ItemUseStarted/Activated/Completed/Cancelled` and
  `Events.ReloadStarted/Completed/Cancelled` (use `Events.ItemUse.*` / `Events.Reload.*`).

### Dispatch rules

- Higher `priority` runs first within one plugin; equal priorities keep registration order.
- Keep the returned `IDisposable` only to unsubscribe early. Dispose it from owner work outside
  the event callback. Do not put a generation-lifetime subscription in a local `using` inside
  `OnEnabled`; it would unsubscribe when the method returns. The host clears all subscriptions
  when the plugin generation retires.
- Subscription lists are copy-on-write. A handler never **starts** after its token was disposed
  or the generation was cleared (in-flight lease). Subscribing during dispatch takes effect from
  the next dispatch.
- Nested dispatch of an event channel on the same thread is rejected and reported as an error
  instead of recursing. A throwing handler is logged; other handlers still run.
- Each delivered fact invokes a typed subscription exactly once. Hosts dispatch typed subscribers
  only; Named and Greenfield no longer reflect over or invoke virtual overrides. No-subscriber
  fast paths consult only the typed `Has*Subscribers` flags. Per-owner cost/failure recording is
  unchanged.
- `Events.Player.Joined` runs at the next safe owner-command phase, not inside the native join.
  Delivery is skipped when the identity is incomplete, the player disconnected, or the
  role/incarnation changed, or when the subscription was disposed before delivery. It does not
  guarantee a playable role or free inventory slot.

### Staged decision events

`BeforeDamage` (`Events.Player.Hurting` / `Events.BeforeDamage`), `BeforeRoleChange`,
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
  command handler has no live gameplay access; queue live work with a queued registration,
  `RunOnServerAsync` or `TryPostToOwner`, and report admission rather than delivery. Unload
  removes command registrations and drops pending work.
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
| Services/modules (`Context.Services`, `SLForgeModule`, `SlForgeNative`, negotiated services, `SceneObject`/scene wire) | Yes | No; `Context.Services` throws `NotSupportedException` ("Service publication is not available in a notification-only host.") |
| Operator console commands | `slforge list`, `info`, `status`, `costs`, `load`, `enable`, `disable`, `reload`, `unload`, `drain` | `slforge status`, `slforge costs` only; other subcommands report that the Greenfield backend exposes only status and costs |

**Named-only mutating APIs are not yet Greenfield-provided.** Greenfield currently gives plugins
owner-scoped reads, event subscriptions and (flag-gated) commands. Any future Greenfield
mutations must extend the existing Services v1 table append-only with paired Rust provider and
Host.Game wrappers and real fixtures; do not reintroduce `SlForgeGame` statics or virtual event
hooks. No new subsystems (Network Prefabs, GameObject/Component/Transform, generic physics
triggers) are part of this tranche.

### Greenfield event cohorts (opt-in flags)

Greenfield event delivery is still controlled by `SLFORGE_PRIVATE_*` environment variables on
both the Rust and managed sides. These flags are migration controls inside experimental
Greenfield, not compatibility with old plugins. Without flags only the four default events
(`ItemPickedUp`, `ItemDropped`, `PlayerHealed`, `FirearmAdsChanged`) are offered. On the Named
reference host all of these typed events are available without Greenfield flags.

| Flag (`=1`) | Typed events enabled |
|---|---|
| `SLFORGE_PRIVATE_PLAYER_OUTCOME_POST` | `Events.RoleChanged` (#1), `Events.PlayerDied` (#7) |
| `SLFORGE_PRIVATE_CONNECTION_STATE_POST` | `Events.ConnectionOpened` (#11), `Events.ConnectionClosed` (#12) |
| `SLFORGE_PRIVATE_STOCK_EFFECT_STATE` | `Events.EffectStateChanged` (#9) |
| `SLFORGE_PRIVATE_BEFORE_DAMAGE` | `Events.Player.Hurting` / `Events.BeforeDamage` (staged) |
| `SLFORGE_PRIVATE_CONNECTION_OPENING` | `Events.ConnectionOpening` (staged) |
| `SLFORGE_PRIVATE_BEFORE_CUSTOM_EFFECT` | `Events.BeforeCustomEffectApplied` (staged) |
| `SLFORGE_PRIVATE_PLAYER_ARRIVAL` | `Events.PlayerAdded`, `Events.PlayerJoined` (identity payloads only; live player resolution still unprovided) |
| `SLFORGE_PRIVATE_ROUND_COHORT` | `Events.RoundStarted`, `Events.RoundEnded`, `Events.RoundRestarted` |
| `SLFORGE_PRIVATE_GENERATOR_COHORT` | `Events.GeneratorStarted`, `GeneratorEngaged`, `GeneratorUnlocked`, `GeneratorDoorToggled`, `GeneratorActivationStopped` |
| `SLFORGE_PRIVATE_FACILITY_COHORT` | `Events.DoorInteracted`, `ElevatorUsed`, `LockerToggled` |
| `SLFORGE_PRIVATE_SCP914_POST` | `Events.Scp914Activated`, `Scp914KnobChanged`, `Scp914CycleCompleted` |
| `SLFORGE_PRIVATE_HANDCUFF_POST` | `Events.PlayerHandcuffed` (#51), `Events.PlayerHandcuffsRemoved` (#52) |
| `SLFORGE_PRIVATE_INTERCOM_POST` | `Events.IntercomUsageStarted` (#46), `Events.IntercomUsageEnded` (#47) |
| `SLFORGE_PRIVATE_WARHEAD_POST` | `Events.WarheadStarted`, `WarheadDetonated`, `WarheadCancelled`, `WarheadLeverToggled`, `WarheadPanelUnlocked` |
| `SLFORGE_PRIVATE_CUSTOM_EFFECT_POST` | `Events.CustomEffectApplied` (#75), `Events.CustomEffectRemoved` (#76) |
| `SLFORGE_PRIVATE_ITEM_USE_COMPLETED` | `Events.ItemUse.Completed` |
| `SLFORGE_PRIVATE_INVENTORY_STATE_POST` | `Events.ItemSelected`, `ItemRemoved`, `AttachmentChanged` |
| `SLFORGE_PRIVATE_ITEM_LIFECYCLE_POST` | `Events.ItemUse.Started/Activated/Cancelled`, `Events.Reload.Started/Completed/Cancelled` |
| `SLFORGE_PRIVATE_POCKET_POST` | `Events.PocketDimensionCaptured`, `PocketDimensionEscaped`, `PocketDimensionFailed` |
| `SLFORGE_PRIVATE_GREENFIELD_COMMANDS` | Command dispatch (`GetGameCommands`/`GameCommandDispatcher`); not an event cohort |

Many SDK event kinds have no Greenfield wire callback at all and are delivered only by the Named
reference host (for example `BeforeRoleChange`, `PlayerLeaving`, `WaveSpawned`, `AbilityUsed`,
`TeslaShocked`, `DecontaminationPhaseChanged`, `PlayerEscaped`, `PlayerTeleported`,
`AdminToyInteracted`, `LandlineUsed`, `ThrowableThrown`, `CassieAnnouncementQueued`,
`SpectatingTargetChanged`, `RadioToggled`, `VoiceChannelChanged`, `MuteFlagsChanged`,
`RoundRestartRequested`, `GrenadeExploded`, `JailbirdAttacked/Exploded`,
`VoiceStartedTransmitting`, `DryFired`, `MicroHidExploded/WindDown`, `CustomEffectTicked`,
`ShotFired`). Some optional typed methods on `IPluginEvents` also keep default
`NotSupportedException` implementations for event sources that do not offer them.

## 6. Verification evidence levels

This section separates evidence kinds rather than treating a compile as runtime proof. The
statements below describe the cleaned candidate built from base `a99fccd8` (integration
candidate at time of writing: `c61396b7`, docs commit is separate from any binary build SHA).

| Level | Scope | Status on the cleaned candidate |
|---|---|---|
| Source/static review | Typed-only contract implementation, host dispatch, manifest v2 checks, scorer/runner updates | Implemented and reviewed in source; no independent reviewer sign-off yet |
| Managed compile (Windows x64, .NET SDK 8.0.419, offline/isolated artifacts) | SDK, InProcess, Host.Game, Host.GameContracts, SDK.Tests, loader/packages/Host.LoaderContracts, converted examples/witnesses/fixtures | **Passed** for the named projects (0 warnings/0 errors recorded for InProcess, Host.Game, Host.GameContracts, SDK.Tests, Loader/Packages/Host.LoaderContracts). Converted witness/fixture/example sources compile against SDK `2.0.0.0`; a few project-reference fixtures need generated assets and were not rebuilt. |
| Managed runtime smoke (simulated ABI, no Cargo/game assets) | `SLForge.SDK.Tests` and selected `Host.GameContracts`/`Host.LoaderContracts` checks | **Passed**: SDK.Tests `1002 managed assertions` including `TypedOnlyEventContractTests`; Host.GameContracts default offers/ADS, `--healed-interest`, `--command-dispatch-core`, `--pickup-wire`, `--feature-read-prefixes`, `--scoped-native-list-copy`, `--scoped-native-read-semantics`, `--empty-roster <fresh>`; Host.LoaderContracts `14 PASS` checks. External-DLL suites (`--aim-counter-reload`, `--partial-enable-rollback`, `--mixed-packages`, `--production-startup`) run through the candidate runner and are not claimed here. |
| Native Rust compile/tests | `cargo +1.99.1 test --locked --offline --no-run -p slrusted --bin slrusted --features greenfield-game-interop` (fresh target) | **Not passing / not verified** on the cleaned candidate as of 2026-12-21: the final Windows runner's Cargo build step failed with exit 101 (2 rustc errors in the `slrusted` test binary), so no installed arm executed. |
| Installed Windows functional cohort | Named + Greenfield active/idle/flag-off and native-only-after-stop/retirement for #9 `EffectStateChanged`, #11/#12 `ConnectionOpened`/`ConnectionClosed`, plus regression subset (#51/#52 Handcuff, #1/#7 Outcome, #46/#47 Intercom, #75/#76 CustomEffect post; Round/Damage if time) | **Not executed** on the cleaned candidate (runner reported 0/12 arms and 0/1 managed boundary because the native build failed). Earlier `a99fccd8`-line witnesses still asserted typed+virtual traces and are not evidence for this contract. |
| Linux build and functional cohort | Exact candidate ELF/libtest, same current-contract cohort, ordinary Greenfield/Named restart and exit 0 | **Not executed**; runner manifest/template prepared, no Linux run receipts for the cleaned candidate. |
| Independent review and parity acceptance | Review of merged candidate before any PASS; Named functional/performance parity | **Pending**. Named has not been replaced or shown equivalent; do not describe the cleaned candidate as release-ready or parity-proven. |

## 7. Remaining roadmap

1. Restore the native Rust build/tests on the cleaned candidate and run the Windows installed
   cohort (Named/Greenfield active, idle, flag-off, native-only-after-stop/retirement, payload,
   order and cost checks for #9/#11/#12 and the regression subset).
2. Run the exact candidate on Linux (ELF/libtest, same cohort, ordinary Greenfield/Named restart
   and clean exit 0) with the current-only runner.
3. Obtain independent review of the merged candidate and record unresolved/untested items
   explicitly before reporting PASS.
4. Deferred next tranche (not part of this cleanup): simplify the Greenfield event wire table to
   one current `Events` major by removing per-cohort offers and `SLFORGE_PRIVATE_*` flags; remove
   old ABI-22 service helper code from the SDK/Named (Named stays reference); simplify the
   loader/package sidecar layout; and, only if product need requires it, add Greenfield mutating
   capabilities by extending Services v1 append-only with paired Rust/Host wrappers and real
   fixtures.
5. Keep historical docs/examples that still mention manifest `apiVersion: 1`, virtual hooks or
   `PluginNotifications` from being used as current acceptance gates; this document and
   [SLForge breaking cleanup](SLFORGE-BREAKING-CLEANUP.md) supersede them for the current alpha
   contract.
