# SLForge public capabilities: first API gate

> **Superseded (2026-12-21):** this migration map predates the typed-only cleanup and the
> manifest `apiVersion: 2` contract. For the current contract see
> [SLFORGE-CURRENT.md](SLFORGE-CURRENT.md) and
> [SLFORGE-BREAKING-CLEANUP.md](SLFORGE-BREAKING-CLEANUP.md).

Scope: `acc08413cff768385b987f96c43b4a89a75ab591` + SDK slice `5c1bf6ee3726c469ffce6fea7a7fcece28523cdb`. This is a migration map, not a binary-compatibility claim. No new ABI slots, event IDs, interest bits or binding files. Mandatory host ABI 22 (`fnv1a64:7e64d02e966f7de4`) is inherited, not freshly fingerprinted. No changes to the protocol, credentials, admin authorization or role enums.

### Rust owner-thread elevator example

```rust
use sl_game::slforge_sdk::{ElevatorGroup, Game, Result};

fn request_arrivals_floor(game: &mut Game<'_>) -> Result {
    game.send_elevator(ElevatorGroup::GateA01, 1)
}
```

As with C# `Elevator.TrySend(ElevatorGroup.GateA01, 1)`, level indices are zero-based and resolved against the current map. Success means accepted or queued, not arrived; these calls do not change lock reasons or raise the player-interaction event `ElevatorUsed`.

For a role-play event that enables the standard lock on the other landings,
a Rust callback can use the same dynamic lock as C# `Elevator.TrySetDynamicLock`:

```rust
use sl_game::slforge_sdk::{ElevatorGroup, Game, Result};

// Call from an owner callback with doors attached; use false when the event ends.
fn set_event_elevator_mode(game: &mut Game<'_>, active: bool) -> Result {
    game.set_elevator_dynamic_lock(ElevatorGroup::GateA01, active)
}
```

This applies the shared admin-command reason to the other floors, not to the
destination. Clearing it preserves other reasons, but does not restore an
older owner of that same shared reason. Coordinate the use of this bit with
other code. The setting is not swept on plugin unload, and is not an
interlock, a permission change, or a player interaction. A missing chamber
or door context returns `Error::Unavailable` without changing the map.

## First slice: one private reply, never to the next occupant

A command like `rp-status` used to require posting an owner action and re-resolving the managed command context yourself. The Rust high-level command exposed arguments and a console flag, not a sender. Using a typed player ID supplied by the caller would change whose status was read. The new path needs no user-supplied ID, native calls or generation arithmetic.

```csharp
// Inside Plugin.OnEnabled; the full fixture also rejects extra arguments.
Commands.Register("rp-status", cmd =>
    TryPostForSender(cmd, p => p.Broadcast(p.IsAlive ? "On duty." : "Off duty.", 5))
        ? "Status queued." : "Status not queued.");
```

```rust
// Inside Plugin::register; Registration::command still owns permissions/aliases.
cx.command("rp-status", &[], "", |cmd| {
    cmd.defer_for_sender(|game, p| {
        let text = if p.is_alive(game) { "On duty." } else { "Off duty." };
        p.broadcast(game, text, 5)
    })?;
    Ok("Status queued.".into())
})?;
```

Use [C# example](../slforge/tests/FixturePlugin/AdminCommands.cs) and [Rust example](../crates/sl-game/tests/slforge_sdk/plugins.rs) for matching refusal text and argument validation. For an administrative operation, use `RegisterAdmin` or a named permission as in `rp-notice`, **not** the unprivileged registration above. Validate inputs before scheduling; keep callbacks synchronous.

- [Managed helper](../slforge/SLForge.SDK/Plugin/SenderCommands.cs): `protected bool TryPostForSender(PluginCommandContext, Action<Player>, CancellationToken = default)` captures a value identity, not a live player, and reuses [owner work](../slforge/SLForge.SDK/Plugin/OwnerQueue.cs) (64 entries per plugin). Null arguments throw; missing sender, refusal or pre-cancellation returns false. Queue admission is immediate, not transactional rollback if the handler later throws.
- [Rust helper](../crates/sl-game/src/slforge_sdk.rs): `Command::defer_for_sender` accepts a one-shot `FnOnce(&mut Game, Player) -> Result + Send + 'static`. `Error::Unavailable` for missing sender; `Error::Conflict` for a second deferred action. One action staged per command, enqueued on successful handler return only; the existing shared inbox (1024) can still refuse admission. Resolve the saved connection and nonzero incarnation in the owner drain. The current hub alone cannot establish identity.
- Both accept RA-player and client-console identities only. Console/query, incomplete identities, a new life in the same slot and a retired plugin cannot receive a stale action. The queued reply is not proof of delivery. Use `Try`/`Option` for normal absence, explicit errors for invalid context or refused mutations. Keep `Events.Player.Joined`, `Events.Player.Hurting`, `player.Inventory.Add`, `CustomEffects.Register<T>` and the existing owner-thread API. Do not retain live handles across callbacks.
- [Command dispatch](../crates/sl-game/src/admin/mod.rs) keeps the no-handler early return and permission-only pass. No additional event subscription, managed call or scan on unrelated paths. On a matched Rust execution the only new pre-handler work is selecting an optional connection/incarnation; no queue allocation until requested. On managed dispatch the helper runs only when called. This is a path comparison, **not** a throughput measurement.

## Evidence key

- **E**: local EXILED source `03aa51c9508da49daa710407904e94d9fab7243e`, default `EXILED.props:18` version 9.15.0, not the 9.15.1 reference assemblies. Relative paths start at `Exiled.API/Features/`; P = `Player.cs`; EV = `Exiled.Events/EventArgs/Player/`; CR = `Exiled.CustomRoles/API/Features/`; CI = `Exiled.CustomItems/API/Features/`. Line numbers identify representative source declarations, not every overload.
- **L**: local Dedicated 15.0 public beta build 27367720, `LabApi.dll` 2.0.0.0, SHA-256 `BB45433C498060DBECD3DD7C3E4BDB5E710D815E05381CCF7B13F11991DB407A`; wrapper names under `LabApi.Features.Wrappers` unless qualified. **N**: same install, `Northwood.SCPSL.dll` SHA-256 `0A27E90CC12C3C1545EB43E5EAAA4FEA746791BB412C89290EBC88587247F3AA`. Public metadata/type anchors only. A 15.0 anchor does not imply a matching callable SLForge operation.
- [Rust SDK](../crates/sl-game/src/slforge_sdk.rs), [raw Rust events](../crates/sl-plugin-api/src/lib.rs) (marked `bus`; not equivalent to ergonomic SDK access), [C# features](../slforge/SLForge.SDK/Features), [events](../slforge/SLForge.SDK/Events/PluginEvents.cs), [world](../slforge/SLForge.SDK/World), [plugins](../slforge/SLForge.SDK/Plugin), [managed loader](../slforge/SLForge.InProcess/PluginManager.cs). A dash means no corresponding high-level path identified in this slice.
- **R** = [Rust session tests](../crates/sl-game/tests/slforge_sdk/acceptance.rs); **M** = [embedded CoreCLR test](../crates/slrusted/src/slforge/tests/public_api.rs); **S** = [simulated managed checks](../slforge/tests/SLForge.SDK.Tests/PublicApiBench.cs). Only the concrete subcase named is evidenced. `EQUIVALENT` means equivalent outcome after source port, not matching type layout or timing. `PARTIAL` means the last column identifies an open difference. `MISSING` means no supported public path found here, not proof the game lacks an implementation. No row claims arbitrary EXILED/LabAPI plugin loadability.
- Owners: 1 integration/contract; 2 SDK; 3 components; 4 hooks; 5 compatibility; 6 world; 7 runtime. Other lanes' proposed changes are not counted as merged capabilities.

### Plugin, commands and services

| Source / operation | Meaning and 15.0 anchor | Rust | C# | Status / owner | Test, difference or blocker |
|---|---|---|---|---|---|
| E Plugin.cs:87,94 `OnEnabled()/OnDisabled()` | Activate/retire. L Loader.Features.Plugins.Plugin.Enable/Disable | `Plugin::register/on_ready`, `Plugins::unload` | `Plugin.OnEnabled/OnDisabled` | PARTIAL 2/7 | R/M unload, reload and stale callbacks. Rust statically linked; logical retirement is not physical DLL unload. |
| E Plugin.cs:61,75 `RequiredExiledVersion, Config`; Paths.cs:56 `Configs` | Configuration, dependencies and data. L Plugin.RequiredApiVersion | `Plugin::ID`; no matching config wrapper | `Plugin<TConfig>`, `DataDirectory`, manifest dependencies | PARTIAL 2/7 | M receipt in plugin data. No shared cross-language config/dependency format or version-loader equivalence tested. |
| E Log.cs:28 `Info` | L Features.Console.Logger | — | `Plugin.Log.Info/Warn/Error` | PARTIAL 2 | Rust scoped logger and per-plugin output mapping unverified. |
| E Cassie.cs:81 `DelayedMessage(string,float,…)` | Timer use case; no verified 15.0 MEC continuation equivalent | `Command::defer`, `Plugins::drain` | `RunOnce/RunEvery/TryPostToOwner` | PARTIAL 2 | R/M owner queue, not MEC coroutine suspension or Rust timer parity. |
| E P:1365 `Get(ICommandSender)`; P:2618 `Broadcast(ushort,string,…)` | L Player.TryGet(ICommandSender,out Player), SendBroadcast(string,ushort,…); N RemoteAdmin.PlayerCommandSender.ReferenceHub | `Command::defer_for_sender`, `Player::broadcast` | `TryPostForSender`, `Player.Broadcast` | EQUIVALENT 2 | R/M caller only, no eager action, console, bad args, slot reuse, reload, unload. R role/life replacement. S client console, missing identity, cancellation. |
| E Plugin.cs:186 `GetCommand` | Named command, arguments, aliases, RA permission gate. N RemoteAdmin.CommandProcessor, PlayerCommandSender.Permissions | `Registration::command`, `Command::args/defer` | `Commands.RegisterAdmin`, `command.Args` | EQUIVALENT 2 | R/M `rp-msg` denied vs permitted `rp-notice` broadcast. Scope: one built-in permission and reply, not a custom policy engine. |
| E Map.cs:173 `Broadcast` | L Player.SendBroadcast; N Broadcast | `Game::broadcast` | `Server.Broadcast`, `Broadcasts.Send` | EQUIVALENT 2 | R/M exact global recipients, default flags only. |
| E P:3282 `ShowHint(string,float)` | L Player.SendHint(string,float) | — | — | MISSING 2/5 | Broadcast is not a hint. Need supported hint operation and client QA. |
| E Cassie.cs:48 `Message(string,…)` | L Cassie | bus `CassieAnnouncementQueued` | `Cassie.TryEnqueue/TryClear` | PARTIAL 2 | Observation is not enqueue; subtitle, held and timing options need explicit mapping. |
| E Core/UserSettings/SettingBase.cs:263 `Register(settings,predicate)` | N UserSettings.ServerSpecific.ServerSpecificSettingsSync | — | — | MISSING 2 | Define scoped definitions, value validation, join sync and cleanup, distinct from plugin config. |
| E Round.cs:47,82,260 `IsStarted/IsLocked/Start()` | L Round.IsRoundStarted/IsLocked/Start | `Game::round`; bus `RoundStarted/Ended` | `Round.State/TrySetLocked/TryForceStart/TryRequestWave` | PARTIAL 2 | Rust state is observational, no matching controls; restart/wave cases untested. |
| Administrative policy beyond plugin permission checks | N RemoteAdmin.CommandProcessor | unchanged | unchanged | SECURITY_OUT_OF_SCOPE 1 | No changes to privileges, auth, bans or transport policy. |

### Player, combat and roles

| Source / operation | Meaning and 15.0 anchor | Rust | C# | Status / owner | Test, difference or blocker |
|---|---|---|---|---|---|
| E P:150,1456,1463 `List/Get(int)/Get(string)` | L Player.List/Get(int)/Get(uint). **L Get(string) takes user ID**, not nickname. | `Game::players/player/player_named` | `Players.List/TryFind/GetByNetId` | PARTIAL 2 | Rust excludes host and uses unique exact ASCII name. C# includes host, RA ID then exact then unique prefix. S exact beats earlier ambiguous prefixes, duplicate exact rejected; already correct, no search rewrite. |
| E P:347,365 `DisplayNickname/Nickname` | L Player.Nickname/DisplayName | `player_named` | `Player.Nickname` | PARTIAL 2/6 | Read/search is not setting per-viewer appearance. No verified display override. |
| E P:974,1036,1110 `Health/HumeShield/Stamina` | L Player.Health/HumeShield/StaminaRemaining | `Player::health/set_health/heal` | `Stats.Health/HumeShield/ReadCombat` | PARTIAL 2 | R/M healing; no paired high-level stamina or shield mutation claim. |
| E P:533,553,569,3927 `Position/Rotation/Velocity/Teleport(Vector3)` | L Player.Position/Rotation; N ReferenceHub | `Player::teleport` | `Player.Position/Yaw`, `Movement.TryReadPose/SetGravity/SetScale/Teleport` | PARTIAL 2/6 | Stored pose is not arbitrary movement, full quaternion write or client prediction. |
| E P:3562 `EnableEffect<T>` | L Player.EnableEffect<T>(byte,float,bool) | `Effects::apply` for custom types | `Player.TryEnableEffect`, `Effects`, `CustomEffects.Register<T>` | PARTIAL 2 | R/M custom Bleeding. Vanilla and custom effect identity, stacking and reload are different. |
| E P:4160 `TryGetRaycastedHitbox` | N HitboxIdentity | — | `GetHitboxes`, `Physics.TryRaycastPlayers` | PARTIAL 2/6 | Need typed Rust query and comparable masks/coordinates; no accuracy claim. |
| E P:1276 `CurrentSpectatingPlayers` | N PlayerRoles.Spectating.SpectatorRole | bus `SpectatingTargetChanged` | `SpectatingTargetChanged` | PARTIAL 2 | Target transition is not reverse observer enumeration or per-viewer visibility control. |
| E P:793,840 `IsMuted/IsSpeaking`; EV VoiceChattingEventArgs.cs:49,59 | L Player.IsMuted/IsSpeaking; L PlayerSendingVoiceMessageEventArgs | bus `MuteFlagsChanged/VoiceStartedTransmitting` | `TryGetMuteFlags/TrySetMuteFlags`, voice notifications | PARTIAL 2 | No per-recipient routing or cancellable voice mutation established. |
| EV HurtingEventArgs.cs:55,70 `Amount/IsAllowed` | L PlayerHurtingEventArgs.DamageHandler/IsAllowed; N StandardDamageHandler | `Registration::on_hurting`, `Hurting::set_damage/cancel` | `Events.Player.Hurting`, `Damage/IsAllowed` | EQUIVALENT 2/4/5 | R/M scale for scientist and deny the 99-point fixture case. R bounds and sticky cancellation. Only numeric standard damage, not handler replacement. |
| E P:2430 `Hurt(float,DamageType)`; EV HurtingEventArgs.cs:62 `DamageHandler` | N PlayerStatsSystem.DamageHandlerBase, StandardDamageHandler | `Player::damage` (no attacker, unknown translation) | `Player.TryDamage(amount,out died,translation,attacker)` | PARTIAL 2/4 | Missing custom-handler semantics, armor/hit context and general after-damage pair; no Unity object exchange. |
| E P:2447 `Heal(float,bool)`; EV HealingEventArgs.cs:39,42, DiedEventArgs | L Player.Heal(float); N PlayerStatsSystem.PlayerStats | `Player::heal`, bus `PlayerHealed/PlayerDied` | `Player.Heal/TryKill`, `PlayerHealed/PlayerDied` | PARTIAL 2/4 | R/M heal after item consumption; notifications do not cancel healing or death. |
| E Roles/Role.cs:215 `Set(RoleTypeId,SpawnReason,RoleSpawnFlags)`; EV ChangingRoleEventArgs.cs:124,129 | L Player.SetRole(RoleTypeId,RoleChangeReason,RoleSpawnFlags) | `Player::role`, bus `BeforeRoleChange/RoleChangeCompleted` | `Role.Set`, `BeforeRoleChange.Cancel`, `RoleChanged` | PARTIAL 2 | Rust raw proposal edits are not C# setters. No arbitrary loadout transfer or full reason/flag parity. |
| E CR CustomRole.cs:96,626 `Role/AddRole(Player)`; CustomAbility.cs:280 `AddAbility(Player)` | N PlayerRoles.PlayerRoleManager controls **vanilla** base | inventory/effects only | Role + inventory/effects only | MISSING 2/3 | Need stable content ID + assignment/incarnation, loadout transaction, cooldown, cleanup on role/life/reload and policy tests. Not simulated by a command. |
| E Roles/Scp173Role.cs:160 `IsObserved` and SCP-specific role methods | N PlayerRoles.PlayableScps.Scp049.Scp049ResurrectAbility (example) | bus `AbilityUsed` | `AbilityUsed`, `Scps.List` | PARTIAL 2/4 | Notification is not a pre-use veto, observer set or typed per-ability state. |
| New client-native role identifiers | Stock role catalogue in L Player.SetRole | — | — | CLIENT_LIMITED 2 | Server overlays must retain a real client-known base, not mint wire enums. |

### Inventory and content

| Source / operation | Meaning and 15.0 anchor | Rust | C# | Status / owner | Test, difference or blocker |
|---|---|---|---|---|---|
| E P:2904 `AddItem(ItemType)` | L Player.AddItem(ItemType,ItemAddReason) | `player.inventory().add` | `player.Inventory.Add` | EQUIVALENT 2 | R/M Welcome grants one stock medkit to a living player; R spectator skips grant. Not all item classes or reasons. |
| E P:2160,2473 `DropItem(Item)/UseItem(Item)`; Items/Item.cs:290 `Get(ushort)` | L Player.AddItem(Pickup); N InventorySystem.Inventory | `Inventory::items`, `ItemInstance`; bus use events | `Inventory.TryDrop/GetItem`, `Pickup.Serial`, item notifications | PARTIAL 2 | No matched transfer or forced-use operation. Serial alone cannot protect against reuse. Verify pickup ownership, death and reload. |
| E P:2650 `AddAmmo`; Items/Firearm.cs:186,348,372 in-game properties | L FirearmItem, Player.AddAmmo(ItemType,ushort) | `Item::firearm` snapshot | `Inventory.GiveAmmo`, `Firearm` | PARTIAL 2 | SDK surface is asymmetric. No verified shared state controls for all properties. |
| EV ReloadingWeaponEventArgs, ShootingEventArgs | L PlayerReloadingWeaponEventArgs / PlayerShootingWeaponEventArgs | bus reload notices, `ShotFired/DryFired` | reload notices, `ShotFired/DryFired` | PARTIAL 2/4 | Notifications only, not before/cancel or configurable recoil. |
| E Items/Throwable.cs:88, MicroHid.cs:70, Jailbird.cs:53; SCP items | L ThrowableItem, MicroHIDItem, JailbirdItem, Scp500Item | bus `GrenadeExploded/MicroHidWindDown/JailbirdAttacked`, generic types | matching notices, `ItemTypeId` | PARTIAL 2/4 | No verified typed per-item lifecycle for all special items. |
| E Items/Keycard.cs:48 `Permissions` | L KeycardItem | generic `ItemType` | generic inventory item | MISSING 2 | No typed card data round-trip proven. |
| E CI CustomItem.cs:62 `Id`; Items/Item.cs:433 `CreatePickup` | L Item + Pickup as vanilla shell; custom registry is server-side | `CustomItem::on_used`, `ItemInstance::state/set_state` | `CustomItems.Register<T>`, `CustomItemInstance` | PARTIAL 2/5 | R/M MedicalInjector consumes a string snapshot. Versioned bounded DTOs, migration and cross-language transfer/reload not covered. |
| Server-defined effect state (compare E P:3562 vanilla) | L Player.EnableEffect<T> is **not** a custom protocol effect | `CustomEffect`, `Effect::state/set_state` | `CustomEffects.Register<T>`, `BeforeCustomEffectApplied` | PARTIAL 2 | R/M applied/tick/removal. Need schema/version, one authoritative store and parity for edits/renewal. |

### World, replication and event boundaries

| Source / operation | Meaning and 15.0 anchor | Rust | C# | Status / owner | Test, difference or blocker |
|---|---|---|---|---|---|
| E Room.cs:42 `List`, Doors/Door.cs:65 `List` | L Room, Door; N MapGeneration.RoomIdentifier | `Game::rooms/doors`, `Door::room`, `Room::doors` | `Map.Rooms/Doors`, `Door.TryGetRoom`, `Room.Doors` | EQUIVALENT 2/6 | R/M WorldInteraction verifies bidirectional membership for one real entrance. |
| E Doors/Door.cs:125 `IsOpen`, Lift.cs:129 `Status` | N DoorVariant/ElevatorChamber | bus `DoorInteracted/ElevatorUsed`, `Game::send_elevator/set_elevator_dynamic_lock` | `Door.SetOpen/SetLock`, `Elevator.TrySend/TrySetDynamicLock` | PARTIAL 2/6 | Destination and dynamic elevator lock share the existing game path; individual door controls remain managed-only. Door target is not physical closure; no interlock or pre-interaction veto implied. |
| E Lockers/Locker.cs:219 `AddItem(ItemType)`, Generator.cs:99 `IsEngaged` | L Locker, Generator | bus `LockerToggled/GeneratorEngaged` | `Facility.TryEngageAllGenerators`, notices | PARTIAL 2/6 | Missing locker content and per-generator controls. |
| E Pickups/Pickup.cs:569 `CreateAndSpawn` | L Pickup, N ItemPickupBase | `Game::spawn_pickup`, `Pickup::destroy` | `Map.SpawnPickup`, `Pickup.Destroy` | EQUIVALENT 2/6 | R/M own medkit spawn, discovery, destruction; original object retained. No full pickup option parity. |
| E Ragdoll.cs:387 `CreateAndSpawn` | L Ragdoll; N RagdollManager | — | — | MISSING 2/6 | No validated public corpse lifecycle, serial binding or late-join replay. |
| E Warhead.cs:201 `Start()`, Intercom.cs:40 `State`, Scp914.cs:142 `Start` | L Warhead, IntercomRoom, Scp914Room | bus `WarheadStarted/IntercomUsageStarted/Scp914Activated` | `Warhead.TryStart`, `Intercom.TrySetState`, 914 notifications | PARTIAL 2/6 | Notice is not operation. Rust controls and a paired 914 activation path missing. |
| E Toys/Primitive.cs:97 `Create` | N AdminToys.PrimitiveObjectToy | `spawn_primitive`, `destroy_admin_toy` | `AdminToys.TrySpawnPrimitive`, `AdminToy.TrySetTransform/TryDestroy` | PARTIAL 3/6 | No validated universal components, interactable ownership or host-level atomic batch in this slice. |
| Solid world-geometry query (separate from player hitboxes) | Same Session collision query and layer mask | Game::raycast -> RaycastHit | Physics.TryRaycast | EQUIVALENT 2/6 | Typed hit/miss/unavailable; directions are normalized, triggers excluded, player hitboxes not queried. Group is not a network object handle. |
| E P:4160 query and E Toys/Primitive.cs collision use cases | L PrimitiveObjectToy; N HitboxIdentity | `spawn_physics_collider`, `PhysicsCollider::set_transform` | `Physics.TryRaycast`, `PhysicsBodies.CreateBox` | PARTIAL 2/6 | A hidden replicated toy is not Rust's nonreplicated collider. Need optional C# contract; no new mandatory slot. |
| E Room.cs:257 `Get(Vector3)`; lighting and environment | L Room, LightsController; N CustomPlayerEffects.FogControl | `Room::has_light/set_light_color/blackout`, `create_zone`, `Zone::contains/set_fog`, `set_player_fog` | `Room.TrySetLightColor/TryBlackout`, `Environment.TrySetFog` | PARTIAL 2/6 | C# has no corresponding zone handle. Per-player preset does not prove arbitrary weather; late join, leave and priority still need testing here. |
| L Item.GameObject; E API uses live Unity objects | N AdminToyBase | server-side handles | `World.GameObject` network descriptor | NOT_APPLICABLE 3 | A Unity object reference cannot be dereferenced in Rust. Model components separately; no pretend Unity API. |
| E P:2618 targeted output and private visuals | N Broadcast, PrimitiveObjectToy | `spawn_private_primitive/update_private_primitive` | `Player.ClientWorld.TrySpawnPrimitive`, `ClientVisual.TryUpdate` | PARTIAL 2/6 | R/M targeted serialized broadcast only. Verify foreign-recipient refusal, reconnect, late join and scene expiry on visuals separately. |
| Stock model, rendered state | L PrimitiveObjectToy / LightSourceToy | server data | server data | CLIENT_LIMITED 6 | No arbitrary client RPC, new assets or visual guarantee inferred from serialization. Real client QA outstanding. |
| EV VerifiedEventArgs versus player joined | N ReferenceHub; compare L Player.List | `on_joined`, bus lifecycle events | `Events.Player.Joined`, `PlayerLeaving` | PARTIAL 2/5 | R/M join and stale slot. Joined is not an authentication guarantee or drop-in Verified timing. |
| EV InteractingDoorEventArgs, PickingUpItemEventArgs; map events | L PlayerPickingUpItemEventArgs; N DoorVariant | bus item, world, round and ability notices | `ItemPickedUp/DoorInteracted/RoundStarted/AbilityUsed` | PARTIAL 2/4 | Post notifications cannot veto. No broad pre-interaction or map generation hook demonstrated. |
| Event traffic with no subscribers | SLForge dispatch, not a 15.0 wrapper | `has_handlers` guard | existing managed interest path | UNVERIFIED 1/2 | R command absent before load/after shutdown; M unknown after unload. No independent zero-subscriber interop counter measured. |

### Rust departure cleanup

Use `Player::incarnation_key()` for state tied to a particular tracked life
and `Registration::on_leaving` to remove that key on departure. The queued
notice contains no `Player` or `Game` and cannot resolve a replacement on a
reused connection. It includes scene teardown for players the owner retires;
it is not a synchronous LabAPI `Leaving` or `Left` hook. It does not report
role changes or guarantee cleanup callbacks on plugin or process shutdown.

### Rust and C# lobby-entry notification

Register `Registration::on_waiting_for_players_entered` before the scene
starts to reset per-scene effect state or prepare a role-play lobby.
`WaitingForPlayersEntered` carries only the process-local scene ID. The
first owner gameplay tick publishes it once the local host has completed
startup and the collision world is installed. The stock PB1 dedicated server
raises its analogous event during the local `CharacterClassManager.Start`
before starting the lobby coroutine; the Rust hook does not promise Unity
frame timing.

This is not a login, player Ready, countdown change, or `RoundStarted`. It
does not repeat when the lobby timer resets. The Rust opt-in host runs
handlers on its regular `Plugins::drain`. There is no replay for late
subscribers, and a delayed callback is skipped if its scene was replaced.
Check `game.round()` if the callback also requires the round not to have
started at delivery.

Managed plugins can subscribe with Events.Server.WaitingForPlayersEntered to receive
the same committed event's UInt64 SceneId. It is an observation, not a Unity
object handle or a veto. On the managed path the callback observes the commit
synchronously; post subsequent owner work if needed and check the target scene
before applying it. Disposing the subscription or unloading its plugin stops
delivery. There is no replay on load or reload. The scalar callback is optional:
older hosts still load without it. It adds no struct or table slot to ABI22.
Use the isolated run-scene.ps1 -WaitingForPlayersProbe fixture to verify both
language consumers and managed generation retirement without a client.

### Rust lobby state snapshot

`Game::lobby_state()` can be read from an owner callback even if the plugin
missed lobby entry. It returns the current lobby lock and the phase committed
by the owner: waiting, countdown (including zero), start pending, started, or
unavailable for an unknown timer value. The lobby lock is not the round-summary
lock; it can change before the next countdown update. No clock extrapolation,
event replay, client display, or game mutation is implied.

### Rust door animation snapshots

`door.animation(game)?` reads the same server-side component state as C#
`Door.ReadAnimation()`: modeled progress, exact state, and whether the
panel colliders are triggers. It is not the commanded open target and does
not infer original-client rendering or whether a player can pass. Use it
in an owner callback with a door registry. The result is a captured value;
a despawned or previous-scene `Door` cannot be queried again.

### Rust room snapshots

Read `room.snapshot(game)?` in an owner callback for the same room index,
schema name and zone, world position, and light-controller presence as C#
`Room.Snapshot`. `RoomNameId` and `ZoneId` preserve their raw 32-bit
values (`.id()`); unknown values are not mapped to `NONE`. Keep a
`RoomSnapshot` as an observation, not as a live room handle. Resolve a new
`Room` in the new scene; calling `snapshot` on an older handle returns
`Error::Stale`.

### Rust room lighting

Capture a room value, then use it within an owner-thread callback:

    let room = game.rooms().next().ok_or(Error::Unavailable)?;
    if room.has_light(game)? {
        room.set_light_color(game, [0.2, 0.5, 1.0, 1.0])?;
        let _affected = room.blackout(game, 2.0)?;
    }

Like the existing C# Room methods, this edits the shared facility's registered
light controllers. It does not create plugin-owned or private lights. Passing
zero seconds restores the room's lights; zero affected controllers is valid.
The color must be normalized RGBA, and setting color in a room with no light
is unavailable. A captured room from a previous scene is stale even when the
room index is reused. The focused Rust test checks server-side state only, not
stock-client rendering.

## Validation record (Windows, 2026-12-15)

Tested the source subsequently committed as `5c1bf6ee` in `D:\SLRusted-next-public-sdk` before the documentation commit. Shared Cargo target `D:\SLRusted-build-cache\target`; `SLRUSTED_STRICT_FIXTURES=1`, `SLRUSTED_TEST_DATA=D:\SLRusted-unified\data` read-only (schema, identities, mapgen, roles, items). Schema and identities hashes matched the trial data; the other three are fixture inputs, not a certified release datapack. No production server or client, sockets, Central, external package source or extra target. Local managed restore against an empty directory with NuGet audit off, then Release `dotnet build --no-restore -p:UseSharedCompilation=false` for SDK.Tests, InProcess and FixturePlugin: zero errors/warnings. Same SDK SHA-256 `10991CD19FAEE7DF818841DCF05F61A4384633FA007728506D87C7314794E10B` in all three outputs.

| Gate | Actual result (exit 0) |
|---|---|
| `dotnet slforge/tests/SLForge.SDK.Tests/bin/Release/net8.0/SLForge.SDK.Tests.dll` | `PASS: 457 managed assertions (simulated ABI 2 + optional player extension)`. Harness wording, not an ABI22 fingerprint check. |
| `slforge/tests/run-public-api.ps1 -Nethost <win-x64 8.0.25 native nethost.dll>` | Compiled `slrusted` and `sl-game` from this worktree before running `slrusted-813b90db4eeaca50.exe`. `slforge::tests::public_api::managed_public_api_round_trip ... ok`, `SLFORGE_DX_MANAGED_VERIFIED=6`, 1 passed / 0 failed / 0 ignored / 54 filtered. Real CoreCLR with in-memory Session and MirrorServer. |
| `cargo test --locked --offline --jobs 2 -p sl-game --test custom_items public_api:: -- --nocapture` | Compiled `sl-game` here before `custom_items-11b9e40b918838c5.exe`. `sender_command_is_private_and_never_retargets_a_new_life_or_plugin ... ok`, `SLFORGE_DX_RUST_PLUGINS_VERIFIED=6`, 9 passed / 0 failed / 0 ignored / 6 filtered. Two intentional panic probes caught by their tests. |
| `cargo clippy --locked --offline --jobs 2 -p sl-game --test custom_items -p slrusted --bin slrusted -- -D warnings`; `cargo fmt --all -- --check` | Both clean. Clippy scope is the named targets, not the entire workspace. |

The SDK tests use simulated calls; the Rust and managed fixtures exercise the real game logic without a transport. The managed harness checks exact targeted output, a receipt after the owner drain, no receipt for the old occupant and no additional receipt on reload. These are execution-time observations, **not** identities of whatever binary now occupies the shared target. On a new worktree verify the actual compile path and the sender checks, not just reused names or the six-scenario marker. Old binary consumer, full workspace, performance, cross-platform, live network and original client acceptance remain **NOT TESTED**. No broad parity or custom-role completion claim.

## Timer contract: cancel until owner delivery

`RunOnce` posts one synchronous owner callback after the requested delay.
`RunEvery` waits the full period after the previous attempt settles: it has at
most one queued or running callback per timer and does not catch up missed
ticks. Positive periodic intervals below 1 ms use 1 ms, including retries.
Both use the same bounded owner queue. If the queue is full, the SDK
logs the refusal: a one-shot ends; a repeating timer waits its normal period
before trying again. A plugin action that throws is logged and does not stop
the periodic timer.

Disposing the returned token before the owner claims the callback skips it,
including after enqueue. Unload also cancels it. An already started callback
can finish. These timers are not player or object lifetimes; keep the caller's
player-incarnation or object-generation guard. No MEC segment-ordering or
Rust timer parity is implied. The signatures and ABI22 are unchanged.

Validation on Windows, 2026-12-15:

- `32e55879d01deb2af6399e9c7788ee7d0c20e1c8`: Release SDK, SDK.Tests and
  InProcess Host compiled with zero errors and warnings from the isolated SDK
  worktree and existing local restore assets. The first targeted execution
  exposed a test clock reused by two fixtures, not a production scheduler
  failure. `bbc37926548c18c87f88e4d1bf0171ac672d2a14` resets only that test
  clock; no production SDK or Host source difference.
- On `bbc37926`, SDK.Tests Release build with `--no-restore -p:UseSharedCompilation=false -m:2 -nodeReuse:false --nologo -c Release`
  passed with zero warnings/errors. `SLFORGE_OWNER_SCHEDULE_ONLY=1` then
  executing `slforge/tests/SLForge.SDK.Tests/bin/Release/net8.0/SLForge.SDK.Tests.dll`
  produced `PASS: 25 owner schedule assertions` (exit 0). Expected logs:
  one deliberately thrown periodic action, one refusal at queue capacity.
  Covered cancellation before deadline, cancellation after enqueue,
  already-running callback completion, fixed delay after owner completion,
  bounded refusal, continued ticks after a fault, and retiring the timer
  generation. No unrelated tests were rerun.
- SDK SHA-256 `3FFC71FD3E5460B7DB3B2BD032BB13331F290CBF6F30B3E600E97ADD04128EE5`;
  targeted test DLL SHA-256 `939839606AC283BD043C849D929801D4A8B7245A9C531590C1F119B81A63D47B`.
  Host stayed at its first Release build:
  `E34C3CFE7D3CA39FA34CCE53D8045C9DE6F7D42F79A06A7A0B592FBF0F655CC9`.
  The SDK beside that Host embeds `32e55879`, whereas the SDK in the test
  output embeds `bbc37926`; do not treat those as byte-identical.
- No restore, Cargo, server, client, network, or original plugin run. This is
  a focused test of the actual managed owner queue and schedulers, with a
  manually controlled delay for deterministic ordering, not a live-server
  timing claim.

## Unsigned native service values

A linked Rust module's explicit service contract can use C# type `uint` for
method arguments and results, record fields, and list elements. Use
`abi::Writer::u32` and `abi::Reader::u32` in Rust; generated C# uses the
existing `UInt32` codec on both sides of the managed wrapper. The payload is
four bytes, little-endian, and covers the full range from 0 to 4,294,967,295.

This is an additive exporter capability, not a Host ABI22 change. Changing
`int` or `long` to `uint` in an existing service changes its schema
fingerprint. Version the contract deliberately, deploy matching providers
and regenerate consumers; do not silently replace an older contract or
reinterpret old signed wire data. Existing wrappers, optional method-only
negotiation, and generation/owner checks are unchanged.
