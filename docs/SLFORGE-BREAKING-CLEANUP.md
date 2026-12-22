# SLForge breaking cleanup: removed compatibility mechanisms and migration

Date: 2026-12-21. Base tree: `a99fccd8`. This change applies the alpha policy of **one current
SLForge SDK + one current Host**: old precompiled plugins and old SDK versions are refused with a
clear diagnostic instead of being adapted. For the resulting contract see
[SLForge current alpha contract](SLFORGE-CURRENT.md).

## 1. Breaking changes at a glance

| Area | Before | After |
|---|---|---|
| Event subscriptions | Typed `Events.*`, plus virtual `On<Event>` overrides, `Legacy*` delegates, `PluginNotifications` keys, generic `Events.Subscribe<T>`, and flat `ItemUse*`/`Reload*` forwarders | Typed `Events.*` only, including grouped `Events.ItemUse.*` and `Events.Reload.*` |
| Host dispatch | Typed subscribers then legacy virtual override; no-subscriber checks considered overrides | Typed subscribers only; no-subscriber fast path checks typed `Has*Subscribers` only; no virtual override reflection |
| Manifest | `apiVersion: 1` | `apiVersion: 2` required by Host.Game, Host.Loader, Host.Packages, ManifestTool and the Named InProcess host; anything else is refused |
| SDK assembly | previous generation | `2.0.0.0` (`Version` `2.0.0`); rebuild plugins against it |
| Compatibility/test projects | `slforge/compatibility/**`, legacy notification/migration tests, old-ABI/Named-shim fixtures, old-provider arms | Removed; converted current witnesses/examples use typed-only subscriptions and `apiVersion: 2` |
| Named host | Reference host with virtual override support | Still operational as functional/performance reference, dispatching typed subscribers only and requiring `apiVersion: 2` |
| Greenfield cohort flags | `SLFORGE_PRIVATE_*` offers and `SLFORGE_PRIVATE_GREENFIELD_COMMANDS` | Unchanged; still functional inside experimental Greenfield (migration controls, not old-plugin compatibility) |

## 2. Removed mechanisms

### SDK (`slforge/SLForge.SDK/`)

- `Plugin/Plugin.cs`: removed all event `virtual void On<Event>` hooks, all `Legacy*`
  delegates/properties, all `Bind*Legacy` methods, `DispatchItemPickedUpCompat` /
  `DispatchItemDroppedCompat`, constructor virtual-slot binding, `HasSubscribers<T>(PluginNotification<T>)`
  and `PublishNotification<T>`. Typed `Dispatch*Typed` helpers used by hosts remain. Lifecycle
  hooks (`OnEnabled`, `OnDisabled`, `OnPluginEnabled`, `SLForgeModule.OnRegister/OnUnregister`)
  and custom-content behavior hooks remain.
- `Events/PluginEvents.cs`: removed `IPluginEvents.Subscribe<T>(PluginNotification<T>, ...)`,
  the `PluginNotifications` notification-channel machinery, and flat forwarders
  `ItemUseStarted` / `ItemUseActivated` / `ItemUseCompleted` / `ItemUseCancelled` and
  `ReloadStarted` / `ReloadCompleted` / `ReloadCancelled`. Canonical grouped
  `Events.ItemUse.*` / `Events.Reload.*` remain. Interest publication for `PlayerHealed`,
  `ItemPickedUp`, `ItemDropped` and `ShotFired` was rebuilt on the typed channels.
- `Events/PluginNotifications.cs`: deleted.
- XML docs and comments that described legacy virtuals, dual registration or "older host"
  fallbacks were updated where touched by this cleanup.

### Greenfield host (`slforge/greenfield/SLForge.Host.Game/`)

- `GameNotifications.cs`: removed every `Legacy*` check/invocation and compatibility helper.
  `Deliver` checks only typed subscriber flags, preserves per-owner cost/failure recording and
  the no-subscriber skip, and runs staged `BeforeDamage`, `ConnectionOpening` and
  `BeforeCustomEffectApplied` validation semantics unchanged.
- `ManagedNotificationSession.cs`: removed legacy cohort flags/fields/parameters and all
  `Bind*Legacy` calls; `Bind` is `(generation, entryType, nativeServices, interest)`.
- `GameHost.cs`: removed `PluginNotifications.SealAndGetCount()` and updated session binding.
  Wire event offers and `GetGameEvents` behavior are unchanged.
- `GameEventInterest.cs`: healed interest now depends only on `HasHealedSubscribers`; removed
  `includeOverrides` / `LegacyPlayerHealed`.

### Named host (`slforge/SLForge.InProcess/`)

- `PluginManager.cs`: removed `Overrides(nameof(Plugin.On...))` reflection, override arguments
  from the `Loaded` record, override checks and virtual invocations in player, connection, role,
  damage, item/firearm, world, round, warhead, generator, SCP, intercom, handcuff, custom-effect
  and damage dispatchers. Interest masks now use typed subscriber properties only. Ordering,
  exception isolation, cost names, generation tags, staged rollback, commands and lifecycle are
  preserved.
- `PackageManifest.cs`: `CurrentApiVersion = 2` and `ApiVersionRefusal(version)`; `Validate`
  throws `InvalidDataException` with the refusal text on mismatch. `PluginManager.Prepare` and
  `EmbeddedManifestReader` share this validation.
- Removed `SLFORGE_TERMINAL_STOP_CONTRACT` hooks that referenced the deleted pinned-SDK hybrid
  fixture.

### Loader, packages and ManifestTool

- `SLForge.ManifestTool`: `GeneratePluginManifest` emits and requires `apiVersion: 2`;
  `EmbeddedManifestTasks` embeds `apiVersion: 2`.
- `SLForge.Host.Packages`: `LegacyPackages.CaptureStandalone` and `ManagedPackageBatch` require
  `apiVersion: 2` and report `PackageManifest.ApiVersionRefusal(...)` for other versions.
- `SLForge.Host.Loader` / loader hardening: unchanged manifest version behavior, plus process-wide
  context custody and sealed-discovery refusal hardening from this integration line.

### Removed compatibility folders, tests and test arms

- `slforge/compatibility/**` (`exiled-v1` and `legacy-item-use` samples) and their linked compile
  entries in `FixturePlugin.csproj` / `SLForge.SDK.Tests.csproj`.
- `SLForge.SDK.Tests/DeclaredNotificationTests.cs`, `LegacyItemUseMigrationTests.cs`, and the
  env-selectable compatibility modes in `Program.cs`. Added `TypedOnlyEventContractTests.cs`,
  which checks that `Plugin` exposes only `OnEnabled`/`OnDisabled` event-relevant hooks, has no
  `Legacy*` surface, no `PluginNotifications` type, no `Subscribe` or flat alias methods on
  `IPluginEvents`, no implicit callback without a subscription, and exactly one typed callback
  per subscription.
- Obsolete compatibility project fixtures: `slforge/tests/LegacyAbiFixture/`,
  `ManagedAbiErrorContract/`, `ManagedTerminalStopContract/`, `ManagedTerminalStopHybridHost/`,
  `negotiated-fixtures/`, and `run-negotiation-real.ps1`.
- `run-public-api.ps1 -ExiledSourcePort` switch and manifest branch; `run-inprocess.ps1`
  legacy-ABI fixture build/rejection step.
- Old-provider (`old-off`, `old-requested`, `reject-old-provider`), historical short/full prefix
  and pre-416/pre-432 provider arms and refusal markers in Rust boot tests, Python
  witness/scorer scripts and witness READMEs. `verify_ads_empty_boot.py` keeps only
  `sealed-empty`, `sealed-refused`, `live-idle`, `live-subscribed`; the refused manifest uses
  `apiVersion: 999` against the current `2`.
- Typed-plus-virtual expected traces in witness plugins/scorers (for example `typed,virtual`
  payloads and `virtual:*` trace rows); witnesses now emit one typed row per fact.
- Manifest literals `apiVersion: 1` in tracked examples, witnesses, inline test manifests and
  runner scripts were updated to `2`.

**Naming note:** `LegacyPackages`, `ParseLegacy`, `LoadPinnedLegacy` and
`Layout.LegacySidecarDirectory` are still present. "Legacy" there names the supported sidecar
`plugin.json` + entry DLL package layout as distinct from embedded manifests; it is not old-SDK
compatibility.

## 3. Before/after plugin code

### Manifest

```json
// Before
{ "id": "example.hello", "entryAssembly": "HelloPlugin.dll", "entryType": "HelloPlugin", "apiVersion": 1 }

// After
{ "id": "example.hello", "entryAssembly": "HelloPlugin.dll", "entryType": "HelloPlugin", "apiVersion": 2 }
```

### Virtual override -> typed subscription

```csharp
// Before: legacy virtual hooks ran after the plugin's typed handlers
public sealed class WelcomePlugin : Plugin
{
    public override void OnPlayerJoined(PlayerEvent player)
    {
        player.TryGetPlayer(out var p);
        // ...
    }

    public override void OnPlayerHealed(PlayerHealedEvent healed) =>
        Log.Debug($"Gained {healed.Amount} health.");
}

// After: subscribe on this plugin's Events inside OnEnabled / OnPluginEnabled
public sealed class WelcomePlugin : Plugin
{
    public override void OnEnabled()
    {
        Events.Player.Joined(ev =>
        {
            var player = ev.Player;
            // ...
        });
        Events.PlayerHealed(healed => Log.Debug($"Gained {healed.Amount} health."));
    }
}
```

### `PluginNotifications` + generic `Subscribe` -> typed method

```csharp
// Before
Events.Subscribe(PluginNotifications.FirearmAdsChanged, CountAimStart);
Events.Subscribe(PluginNotifications.ItemPickedUp, item => Log.Debug($"Picked up {item.Serial}."));
Events.Subscribe(PluginNotifications.PlayerHealed, heal => Log.Debug($"Gained {heal.Amount} health."));

// After
Events.FirearmAdsChanged(CountAimStart);
Events.ItemPickedUp(item => Log.Debug($"Picked up {item.Serial}."));
Events.PlayerHealed(heal => Log.Debug($"Gained {heal.Amount} health."));
```

There is no `PluginNotifications.BeforeDamage` equivalent: staged decisions use
`Events.Player.Hurting` or `Events.BeforeDamage` only.

### Flat ItemUse/Reload forwarders -> grouped facets

```csharp
// Before
Events.ItemUseCompleted(ev => { /* ... */ });
Events.ItemUseStarted(ev => { /* ... */ });
Events.ReloadCompleted(ev => { /* ... */ });

// After
Events.ItemUse.Completed(ev => { /* ... */ });
Events.ItemUse.Started(ev => { /* ... */ });
Events.Reload.Completed(ev => { /* ... */ });
```

### Staged damage override -> ordered typed handlers

```csharp
// Before: one virtual override, reached after typed handlers
public override void OnBeforeDamage(BeforeDamageEvent hit)
{
    if (hit.Damage == 99) hit.IsAllowed = false;
}

// After: typed handlers share one staged channel per plugin, in priority order
Events.Player.Hurting(hit =>
{
    if (hit.Damage == 99) hit.IsAllowed = false;
    else if (hit.Damage > 0) hit.Damage *= 0.5;
}, priority: 10);
```

Multiple typed handlers keep the old before/after/throw ordering tests: each handler sees the
previous valid mutation, a throwing or invalid handler rolls back only its own step, and a veto
already accepted (`Cancel()` / `IsAllowed = false`) is sticky.

### Round start with deferred live API

```csharp
// Before: virtual override (legacy virtual ran after typed handlers)
public override void OnRoundStarted(RoundStartedEvent e)
{
    TryPostToOwner(() => { foreach (var p in Players.List) if (p.Role.IsAlive) p.SendBroadcast("Round started!"); });
}

// After: typed subscription; live gameplay calls stay in queued owner work
Events.RoundStarted(e =>
{
    Log.Info($"round started, spawned={e.PlayersSpawned}");
    TryPostToOwner(() =>
    {
        foreach (var p in Players.List)
            if (p.Role.IsAlive) p.SendBroadcast("Round started!");
    });
});
```

### Witness/scorer expectations

- Witness logs now contain one typed record per delivered fact (`typed:...` / `typed;...`);
  there is no virtual partner row.
- Per-plugin delivery counts in pickups/drop witnesses are typed handler counts (for example
  `1`), not `typed,virtual` pairs (`1,1`).
- Scorer backend choices are current `named`, `green`, `idle`/`off` only; old-off/old-requested
  choices and historical prefix arms were removed.

## 4. Intentionally preserved semantics

- **Lifecycle and scheduling:** `OnEnabled`/`OnDisabled`, `Plugin<TConfig>` config load/save and
  fallback behavior, `OnServerReady`, `RunOnce`, `RunEvery`, `RunOnServerAsync`,
  `TryPostToOwner`, `LifetimeToken`, `Context` attachment before `OnEnabled`, scoped config/data
  directories, bounded owner queue (64 pending), cancellation of pending work on unload, and
  "started callback may finish" behavior.
- **Event channel semantics:** copy-on-write sorted handler snapshots; higher priority first and
  registration order for ties; per-registration `IDisposable`; in-flight lease so a handler never
  starts after dispose or generation clear; subscriptions during dispatch take effect next
  dispatch; nested same-thread dispatch rejected; per-handler exception isolation and logging;
  generation retirement clears all subscriptions.
- **Staged decisions:** per-handler capture/restore, rollback of a throwing handler's changes,
  rollback of invalid staged mutations, preservation of earlier valid decisions and sticky
  cancellation, untouched native damage value and `-1` sentinel preservation, god-mode
  short-circuit before `BeforeDamage`, and `Events.Player.Joined` deferred delivery with identity
  re-resolution and skip-on-mismatch/dispose rules.
- **Commands:** registration, alias and permission rules, built-in command precedence,
  first-loaded-plugin name ownership, queued vs immediate dispatch behavior, admission-not-delivery
  replies, stale sender/incarnation checks where applicable, and cleanup on unload.
- **Custom content behavior:** custom item/effect definitions, state capture before item
  consumption, per-application effect stacks, bounded callback queue and `OnUsed`/`OnApplied`/
  `OnTick`/`OnRemoved` behavior are unchanged (Named reference host).
- **Hosts and loader:** Named ABI 22 remains operational as functional/performance reference and
  accepts the same `apiVersion: 2` manifests; Greenfield Services v1 owner-scoped reads, event
  cohorts, `SLFORGE_PRIVATE_*` flags and `SLFORGE_PRIVATE_GREENFIELD_COMMANDS` remain functional;
  loader ALC custody, shadow copies, package pinning, retirement leases, dependency checks and
  identity validation are unchanged. Malformed/wrong-major/truncated input refusal and capability
  absence refusal remain hardening behavior, not old-plugin compatibility.
- **Deferred, not removed in this cleanup:**
  - simplifying the Greenfield event wire table to one current `Events` major (per-cohort offers
    and `SLFORGE_PRIVATE_*` flags are still functional migration controls);
  - removing old ABI-22 service helper code from the SDK/Named (Named stays reference);
  - loader/package single sidecar layout simplification;
  - adding Greenfield mutating gameplay APIs (only if product need arises: append-only Services
    v1 slots with paired Rust/Host wrappers and real fixtures; no new subsystems).

## 5. Migration checklist

1. Rebuild the plugin against SDK `2.0.0.0` and update every `plugin.json`/embedded manifest to
   `apiVersion: 2`.
2. Move all event handling into typed `Events.*` subscriptions registered in `OnEnabled` or
   `OnPluginEnabled`; delete `On<Event>` overrides, `Legacy*`/`PluginNotifications` usage and
   generic `Subscribe` calls.
3. Replace flat `ItemUse*`/`Reload*` calls with `Events.ItemUse.*` / `Events.Reload.*`; replace
   `BeforeDamage` overrides with ordered `Events.Player.Hurting` handlers.
4. Check host capabilities before relying on live gameplay APIs or event sources: current
   Greenfield delivers only offered events (four by default, others behind flags), requires
   `SLFORGE_PRIVATE_GREENFIELD_COMMANDS=1` for commands, and does not provide mutating APIs;
   Named remains the reference host for those. See the capability matrix in
   [SLForge current alpha contract](SLFORGE-CURRENT.md).
5. Rebuild the Host and SDK together; old precompiled DLLs and `apiVersion: 1` manifests are
   refused with the recompile diagnostic and are not adapted.
