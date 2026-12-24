# Events

> **Evidence.** IMPLEMENTED API read from
> [`IPluginEvents.cs`](../../slforge/SLForge.SDK/Events/IPluginEvents.cs),
> [`PlayerSubscriptions.cs`](../../slforge/SLForge.SDK/Events/Subscriptions/PlayerSubscriptions.cs)
> and [`PlayerEvents.cs`](../../slforge/SLForge.SDK/Events/Player/PlayerEvents.cs).
> Handler ordering, staged mutation and lifetime are STATIC VERIFIED here, not
> RUNTIME VERIFIED.

Subscriptions belong to the plugin instance/generation. Use `Events` from inside
a plugin callback — never a static event aggregator:

```csharp
public override void OnEnabled()
{
    Events.Player.Joined(ev => Log.Info($"{ev.Player.Nickname} joined."));
    Events.Server.RoundStarted(_ => Log.Info("Round started."));

    // Higher priority runs first; equal priorities keep registration order.
    Events.Player.Hurting(ev =>
    {
        // Pre-damage decisions: 0..1,000,000; -1 is the instant-kill sentinel.
        if (ev.IsInstantKill) return;
        ev.SetDamage(ev.Damage * 0.5);
    }, priority: 10);
}
```

Every subscription method returns `IDisposable`. Dispose it to unsubscribe early;
otherwise the host removes all generation subscriptions on unload/reload.

## Dispatch rules

- **Owner thread, serial.** Delivery happens on the server owner thread. Do not
  block or start long work inside a handler; queue it (see
  [Scheduling](Scheduling.md)).
- **Priority.** Higher numbers run first. Equal priorities preserve registration
  order. Priorities are per event channel, not global.
- **Exceptions.** A throwing handler does not stop the remaining handlers; its
  failure is logged. A pre-event handler's own staged changes are discarded when
  it throws or produces an invalid value.
- **Lifetime.** A subscription is live until disposed or until its generation is
  retired. Registration from a retired generation is rejected.
- **Callbacks that may be deferred.** `Events.Player.Joined` is explicitly
  deferred to the next safe owner phase (not inside the native join). It is
  skipped if the player disconnects, changes role/incarnation before delivery,
  or the subscription is disposed. `JoinedSnapshot` is the direct
  becoming-ready channel and does not have those deferred rechecks.

## Pre-events and committed events

Some channels are pre-commit and carry a mutable decision; others are
informational post-commit notifications.

| Event | Kind | What a handler can do |
|---|---|---|
| `Player.Hurting` | Pre-commit, cancellable | Change damage via `Damage`/`SetDamage`, or `Cancel()` / `IsAllowed = false`. `-1` means instant kill. |
| `Player.ChangingRole` | Pre-commit, cancellable | Change `NewRole`/`SpawnFlags` (re-validated by the host) or cancel. Fires for cancellable assignments, including round start; not for the death-to-Spectator transition. |
| `Server.ConnectionOpening` | Pre-commit, cancellable | Veto registration of a connection before it is added. |
| `Effect.BeforeCustomEffectApplied` | Pre-commit | Decide whether a custom effect may be applied. |
| `Player.RoleChanged`, `Died`, `Healed`, `Escaped`, etc. | Post-commit | Observe only. |

Pre-event staging rules for `Hurting` and `ChangingRole`:

- Handlers for a **single plugin** share one working args instance and run in
  priority order.
- Invalid or throwing handlers discard **their own** changes.
- Cancellation is sticky. Once accepted, a later handler cannot un-cancel, and a
  later handler cannot clear another handler's cancellation.
- `BeforeDamageEvent.Player` is a snapshot, not a live object for writing state.
  Read live state through the context/player APIs during dispatch.

For `Hurting`, `-1` is the instant-kill sentinel. Do not scale or replace it with
an arbitrary damaged value. If God Mode causes the server to return before the
damage path, no `Hurting` event is delivered for that request.

## Player identity and deferred work

Events carry copied identity fields (`ConnectionId`, `PlayerId`, `NetId`,
`PlayerIncarnation`). A raw connection ID is not durable across reconnects or
slot reuse.

- During dispatch, `TryGetPlayer`/`GetPlayer` or
  `TryResolve`/`Resolve` operate on the captured incarnation.
- In deferred work, re-resolve the captured
  `PlayerIncarnationIdentity`; do not act on a copied ID.
- For `BeforeRoleChange`, the captured identity is pre-change: resolving it after
  the assignment commits is expected to fail. Resolve during the pre-event or
  use the completed `RoleChanged` event instead.

## Event catalogue

All names below are subscription methods on the listed `Events` property. Check
[`IPluginEvents.cs`](../../slforge/SLForge.SDK/Events/IPluginEvents.cs) and the
subscription classes for the exact payload type of each method.

**`Events.Player`** — `Joined`, `RoleChanged`, `Added`, `JoinedSnapshot`,
`Leaving`, `Hurting`, `ChangingRole`, `Died`, `Healed`, `Escaped`, `Teleported`,
`Handcuffed`, `HandcuffsRemoved`, `SpectatingTargetChanged`.

**`Events.Server`** — `ConnectionOpening`, `ConnectionOpened`,
`ConnectionClosed`, `RoundStarted`, `WaitingForPlayersEntered`, `RoundEnded`,
`WaveSpawned`, `RoundRestartRequested`, `RoundRestarted`.

**`Events.Inventory`** — `ItemPickedUp`, `ItemDropped`, `ItemSelected`,
`ItemRemoved`, `ThrowableThrown`, `GrenadeExploded`, `JailbirdAttacked`,
`JailbirdExploded`, `MicroHidExploded`, `MicroHidWindDown`, `RadioToggled`,
`ItemUseStarted`, `ItemUseActivated`, `ItemUseCompleted`, `ItemUseCancelled`.

**`Events.Firearm`** — `FirearmAdsChanged`, `ShotFired`, `AttachmentChanged`,
`DryFired`, `ReloadStarted`, `ReloadCompleted`, `ReloadCancelled`.

**`Events.Facility`** — `DoorInteracted`, `ElevatorUsed`, `LockerToggled`,
`WarheadStarted`, `WarheadDetonated`, `GeneratorStarted`, `GeneratorEngaged`,
`TeslaShocked`, `DecontaminationPhaseChanged`, `AdminToyInteracted`,
`AudioLogPlaybackStarted`, `WarheadCancelled`, `WarheadLeverToggled`,
`GeneratorUnlocked`, `GeneratorDoorToggled`, `GeneratorActivationStopped`,
`WarheadPanelUnlocked`.

**`Events.Scp`** — `Scp914ItemOutcome`, `Scp049ResurrectionCompleted`,
`AbilityUsed`, `PocketDimensionCaptured`, `PocketDimensionEscaped`,
`PocketDimensionFailed`, `Scp914Activated`, `Scp914KnobChanged`,
`Scp914CycleCompleted`.

**`Events.Communication`** — `LandlineUsed`, `IntercomUsageStarted`,
`IntercomUsageEnded`, `CassieAnnouncementQueued`, `VoiceChannelChanged`,
`MuteFlagsChanged`, `VoiceStartedTransmitting`.

**`Events.Effect`** — `EffectStateChanged`, `BeforeCustomEffectApplied`,
`CustomEffectApplied`, `CustomEffectRemoved`, `CustomEffectTicked`.

The SDK exposes these subscriptions only. It does not document a public API for
plugins to publish their own events, and this guide does not invent one.

## Relationship to the NextGen `EventBus`

The managed plugin API above is separate from the NextGen runtime's typed
`EventBus` and its `BeforeDamage`/`AfterDamage` channels (the v3 generated
contracts). NextGen tests can drive that bus through helpers in
`SLForge.Testing` (`PluginGenerationHarness`, `HandlerRecorder<TArgs>`), but
those helpers do not register a managed plugin and are not a plugin API. See
[NEXTGEN-CONTRACTS.md](../NEXTGEN-CONTRACTS.md).

## Related

- [Commands](Commands.md) — the other callback surface.
- [Thread Safety](Thread-Safety.md) — why handlers must stay short and owner-bound.
- [Migration from EXILED](Migration-EXILED.md) — event mapping.
