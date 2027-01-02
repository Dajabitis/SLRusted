# Stage 6 lab — public API coverage and exact gaps

Authoring pass status: **static sources only; no build or runtime evidence yet.**
The acceptance evidence is the Lead-authorized run recorded in
[OPERATOR-RUNBOOK.md](OPERATOR-RUNBOOK.md).

## 1. Public surfaces exercised

| Area | Public API used | Lab location |
| --- | --- | --- |
| Plugin lifecycle | `Plugin<TConfig>` → `OnPluginEnabled` / `OnPluginDisabled`; plain `Plugin` → `OnEnabled` / `OnDisabled`; `LifetimeToken` | all plugins; especially `LifecycleStress`, `FaultInjection` |
| Config | typed `Config`, `SaveConfig()`, auto-created `settings.jsonc` | `WelcomePlugin`, `AdminTools`, `CustomItems`, `DamageController`, `RoundManager`, `CustomRoles`, `WorldController`, `LifecycleStress`, `FaultInjection` |
| Commands | `Commands.RegisterPublic`, `RegisterAdmin(..., AdminPermission)`, `TryPostToOwner`; `PluginCommandContext.Name/Args/SenderKind` | all plugins; console-safe commands query players explicitly |
| Messages | `Player.TrySendBroadcast`, `Server.TryBroadcast` | `WelcomePlugin`, `AdminTools`, `RoundManager`, `CustomRoles`, `FaultInjection` no; Rust participant |
| Player | `Player.TryGet`, `Player.List`, `IsAlive`, `Nickname`, `TryHeal`, `TrySetRole` | `AdminTools`, `CustomItems`, `CustomRoles` |
| Events | `Events.Player.Joined`, `RoleChanged`, `Hurting`; `Events.Server.RoundStarted/RoundEnded/RoundRestartRequested/RoundRestarted`; `Events.Inventory.ItemUseCompleted` | `WelcomePlugin`, `CustomRoles`, `DamageController`, `RoundManager`, `CustomItems`, `FaultInjection`, `LifecycleStress` |
| Damage | `BeforeDamageEvent.Damage`, `IsInstantKill`, `Cancel()`, `IsCancelled`, `IsAllowed`; sticky veto; zero and `-1` sentinel preserved | `DamageController`, `FaultInjection` (throwing handler) |
| Custom items | `IPluginCustomItems.Register(id, appearance)`, `CustomItems.TrySpawnToPlayer`, `CustomItemInstance` use path, `ItemUseCompleted` | `CustomItems` |
| Round | `Round.State`, `TrySetLocked`, `TryForceStart`, `TryCancelEnding`, `Respawn.TryRequestWave(WaveType)` | `RoundManager`, `AdminTools` |
| World | `AdminToys.TrySpawnPrimitive`, `AdminToy.TryDestroy`, `ObjectPose`, `PrimitiveSettings`, `PrimitiveShape`, `PrimitiveFlags` | `WorldController` |
| Services | `IServiceAccess.Register<ILabBus>`, `IServiceAccess.Get<ILabBus>()`, plugin `dependencies`, shared composition | `PluginCommunication` + `PluginCommunicationConsumer` + `SLForge.Lab.Contracts` |
| NextGen | public `INextGenPluginRegistration` from `SLForge.NextGen.Runtime.Hosting`; `RegisterBeforeDamage` and `BeforeDamageArgs` | `DamageController` (optional probe) |
| Rust | static `Plugin` + `Registration`: `on_joined`, `command`; `cmd.is_server_console`, `cmd.defer` | `rust/LabRustParticipant` |

The source intentionally does not name `SLForge.Host.Game`, `ManagedServiceRegistry`,
`GameHost.ForTests`, `SLForge.NextGen.Tests`, reflection or `BindingFlags`.
`DamageController` is the only plugin that references the public NextGen runtime
assembly.

## 2. Exact public-API gaps

### G1 — No public in-process plugin test host

- `GameHost.ForTests` is internal and only visible to `SLForge.NextGen.Tests`.
- The public `GameHost` path needs a session-bind delegate and the native game
  fixture, which is the heavy server environment.
- The public `PluginManager<T>` / `PluginImageSource` / `IPluginSession<T>`
  surface alone does not construct a usable SDK game context.
- **Lab consequence:** multi-plugin tests are a real-server operator scenario
  (`harness/run-lab-operator.py` + `scenarios/lab-scenarios.json`), not an
  xUnit/in-process fixture. Client-dependent steps need a stock client on
  loopback.

### G2 — Service registry is deliberately minimal

`IServiceAccess` has only:

```csharp
T Get<T>() where T : class;
void Register<T>(T service) where T : class;
```

- No `TryGet`, no unregister, no enumeration.
- `Register<T>` is accepted only during enable work; reregistering a type throws.
- The provider must be a separate plugin from its consumers. A consumer's
  manifest must list the provider id in `dependencies`; lookup fails otherwise.
- Provider retirement removes registrations, and declared consumers must retire
  first. The lab tests this ordering rather than storing service handles across
  a generation.
- **Workaround in lab:** try/catch around `Get`, provider/consumer separation,
  and an extra consumer plugin. The throwing probe is recorded as a gap, not
  hidden.

### G3 — `TryPostForSender` does not work for a server-console sender

`TryPostForSender` resolves Remote Admin / Client Console player senders only.
A server-console command therefore cannot capture and re-resolve "the caller".
Console-focused lab commands accept an explicit `<player-query|all>` argument
and queue work with `TryPostToOwner`; player senders remain supported where
documented. This is an API-shape limitation, not a workaround in the lab.

### G4 — Rust public API has no cross-plugin surface

The public `sl_game::slforge_sdk` Rust surface has:

- join/hurt/item callbacks, custom item/effect registration and commands;
- no service registry equivalent, no `ILabBus` equivalent, no inter-plugin
  message channel and no managed interop;
- static linking only — there is no public Rust dynamic plugin package that the
  managed loader can `slforge load`.

`LabRustParticipant` is therefore a compile-time participant: it cannot publish
to or read from the C# bus, cannot be enabled by `slforge load`, and has no
`OnDisabled` equivalent. A full mixed-language communication test is blocked on
a future public interop surface.

### G5 — NextGen service availability is exception-driven

When NextGen is installed, `Context.Services.Get<INextGenPluginRegistration>()`
returns the public registration surface and `RegisterBeforeDamage` works.
Without it, the lookup throws `KeyNotFoundException`. There is no `TryGet` or
capability flag, so `DamageController` logs "NextGen registration unavailable"
and continues with its ordinary `Events.Player.Hurting` path. The lab does not
require NextGen to be present.

The lab cannot verify `INextGenPluginRegistration` without a host that installs
that provider; the status output reports availability and the operator run must
record it.

### G6 — No duplicate custom-item preflight

`IPluginCustomItems.Register` returns a registration or throws. The public
surface does not expose a non-throwing "is this type id registered" query. The
staged `CustomItemsCompetitor` is the conflict fixture: whichever package
registers second must fail without taking the first plugin down. This is the
documented behavior to observe, not an invented API.

### G7 — Event arguments are observations

Server round events carry immutable state; the lab does not mutate game state
from those callbacks. Live calls go through `TryPostToOwner` / the queued async
surface. Event-generation failures are contained by the host; the lab's
`FaultInjection` deliberately throws to make that visible.

## 3. Rejected approaches

- Referencing `SLForge.Host.Game`, `ManagedServiceRegistry` or internal test
  seams to fake multi-plugin host tests. Rejected: host-internal and outside
  public SDK.
- Inventing a `IServiceAccess.Unregister` or a `TryGet` in production code.
  Rejected: would modify production runtime and invent an API.
- Using `TryPostForSender` from server console. Rejected: it returns false for
  that sender kind; explicit target queries are used instead.
- A Rust plugin calling the C# bus. Rejected: no public surface exists; the gap
  is recorded rather than bridged with reflection/filesystem tricks.

## 4. Acceptance boundary

A green static check proves manifest/source preparation only. Real acceptance
needs, at minimum:

1. a clean lab build against the public SDK;
2. a loopback loopback-only server with the staged packages;
3. the `LAB-LOAD`, `LAB-BUS`, `LAB-WORLD`, `LAB-STRESS`, `LAB-FAULT` and
   `LAB-UNLOAD` console scenarios;
4. client-assisted `LAB-CANCEL`, `LAB-ROLES`, `LAB-ITEMS` and `LAB-FAULT-02`
   observations;
5. exported server logs and the operator's record of any environment-specific
   behavior (notably NextGen availability).
