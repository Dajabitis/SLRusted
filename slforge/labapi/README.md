# LabAPI plugins

Runs LabAPI plugins on SLRusted. Plugins find stand-in assemblies in place of the game's and LabAPI's:
our own code under the original names, which does the work through SLForge. Most of LabAPI's `Player`, `Server`,
`Map` and items is there, and about half of its events. Much of the game behind it is not, so some plugins do not run.

## Use

Build `slforge/labapi/SLForge.LabApi` and copy the DLLs and `plugin.json` of its output to
`<app folder>/SLForge/plugins/<port>/LabApi`. Not to `plugins/global`: the bridge takes the port from
its folder. After that `./slrusted.sh` keeps it up to date. LabAPI plugins then go where LabAPI keeps them:

| Folder in `<app folder>/LabAPI` | Holds |
|---|---|
| `plugins/<port>`, `plugins/global` | Plugins |
| `dependencies/<port>`, `dependencies/global` | Their libraries |
| `configs/<port>/<plugin>` | Settings, written on the first start |

`slforge reload slforge.labapi` in the server console loads them again, new files included.

Permissions of plugins come from the server's [`perm` command](../../docs/PERMISSIONS.md), shared with SLForge plugins.
Plugins for LabAPI may only read them: `AddPermissions` and `RemovePermissions` do nothing, and the console names the
plugin that calls them. A `permissions.yml` in `configs` is not read.

At start the console names what a plugin uses and the bridge lacks. Such a plugin may still run until
it reaches one of these.

## What works

- Settings, properties and translations, priorities, commands with parent commands, permissions, log.
- `Player`: identity, role, health, position, zone, faction, spectators, console messages, hints, hitmarkers. `SetRole`.
- `Player`: room, Do Not Track, Remote Admin access. Read only.
- `Player`: adding, removing and dropping items, ammo, disarming, scale, god mode, damage with a reason.
- `Player`: effects with their remaining time, and stamina.
- `Player`: display name, custom info, AHP, Hume Shield, gravity, velocity, mutes, candies, throwing items, `CustomDataStore`.
- `Server` and `Round`: friendly fire, bans and kicks, restarts, the lobby and round lock, and what the round counts.
- Firearms, held or not: attachments by code and name, ammo in the magazine and the chamber, cocking, the
  bolt, the magazine, the flashlight. Reloading and unloading the one in hand. The chamber, cocking, the
  bolt and the magazine can only be set for automatic firearms.
- A radio's battery, range and state, and a Jailbird's charges, wear and reset. Only the battery can be set.
- `Modules` of a firearm: `MagazineModule`, and the hitscan module with its base damage, penetration and
  inaccuracy, which can only be read.
- `Pickup.List` and finding pickups by serial. Position, rotation, lock, weight, attachments and ammo of
  a pickup, its room, destroying it, creating one in another size, and its `Rigidbody`: speed, spin and pushes with `Impulse` or `VelocityChange`.
- `Ragdoll`: the list, role, name, place and damage, spawning and destroying. One cannot be moved, frozen or changed.
  `SpawnedRagdoll` comes on the next frame; `SpawningRagdoll` is missing. The damage handler of a ragdoll can be given to a new one.
- Candies of an SCP-330 bag and the energy of a Micro-HID.
- Doors: position, opening, `AdminCommand` and `Isolation` locks, and finding them by name tag, room or the `DoorName`
  of a gate or escape door. Not every map has every name. `Base` is a `BreakableDoor`, `PryableDoor`, `CheckpointDoor` or `ElevatorDoor`.
- Lockers, elevators and the warhead: state, opening, sending, starting and stopping.
- `Map`: rooms with their doors, neighbours and `FindPath`, lights, generators, Tesla gates, cameras, hazards, decontamination
  and random places. A Tesla gate that a plugin triggers fires at once, without its warning.
- Toys: primitives, lights, texts, interactables, cameras, waypoints, targets, capybaras and speakers, which play nothing.
  They follow the Unity object they are put under and go away with it.
- `Map.TurnOffLights`, new pickups, live frag and flash grenades, SCP-173's puddle, an open SCP-244,
  explosions. `Physics.Raycast` meets the map, pickups and grenades, never players. `RaycastHit.transform` has the object
  that was met and what it belongs to (door, locker, elevator panel, warhead panel), without the objects in between.
- `Object.Instantiate` of `ThrowableItem.Projectile` for frag and flash grenades: set `PreviousOwner`, then `NetworkServer.Spawn`
  and `ServerActivate`. The grenade is there from `ServerActivate` on.
- Events of players: joined, left, changed role, spawned, hurting, hurt, dying, death, updating an effect, using
  and used an item, picking up, changing and changed item, flipping a coin, escaping, escaped, using a door, a locker, a generator's lock or
  the warhead button.
- Also of players: changing role, cuffing, dropping and picking up items, throwing, shooting, reloading,
  the radio, candies, the pocket dimension, Tesla gates, doors, elevators, lockers, generators, the
  warhead's lever, spectating, and coming into another room or zone.
- Events of the server: waiting for players, round started, ending, ended and restarted, waves, a
  projectile exploding, decontamination, generators, and the warhead. SCP-096 adding a target, SCP-049
  reviving, SCP-914 starting and its knob. `LabApi/Events/LabEvent.cs` has the whole list.
- Also: dropping and picking up ammo, armor and candies, searching, the radio, flashlights, attachments,
  dry firing, using generators and elevators, noclip, spawning, loadouts, reports, kicks, bans and mutes.
- Abilities of SCP-049, 079, 096, 106, 173, 939 and 3114, before and after. `LabApi/Events/Arguments` has them all.
- CASSIE announcements that start to play, and light containment being sealed.
- `CustomEventsHandler` and `CustomHandlersManager`. The console names overridden events that are missing.
- MEC coroutines. DisplayKit screens with boxes, texts and all styles. What is added to a screen after
  a player got it is not shown to them, as in the game.
- DisplayKit canvases for everybody (`Spawn()`), shown and hidden per player. The server has no hidden screens:
  showing one opens it anew.
- The four respawn waves with their time, tokens and influence.
- Server-specific settings of all eight kinds: they are sent to players, changed later with the `Send…Update` methods,
  and the answers arrive through `ServerOnSettingValueReceived`. The client of 15.0 public beta 2 does not show them
  yet, so there a player never answers and `GetSettingOfUser` returns an empty setting, as in the game.

A plugin can refuse or allow the use of doors, lockers, generators and the warhead button, using an
item and flipping a coin, and decide about escapes. The server holds such an action until the next
frame; without an answer it goes on after 0.25 s. Only keycard permissions are granted that way, a
locked door stays locked.

The other events that a plugin can refuse, such as `Hurting`, `ChangingRole`, `ShootingWeapon` or
`WaveRespawning`, are asked in the middle of what happens, so a plugin can change
the damage or the effect and stop a death. The server cannot be used at that moment: `Player` shows
what was known last (health is exact), and what the plugin does to players happens on the next frame.
Anything outside `Player` and the damage handler fails there. As in the game, a player whose death is
stopped has no health left until the plugin gives them some.

`PickingUpItem` is not asked for armor, ammo and candies, which have events of their own. A projectile
whose explosion is refused goes away, while the game leaves it lying there.

A refused ability of an SCP is taken back as if it had not been used. A loadout that a plugin changes comes
on the next frame. A pickup in another size still
falls like one of the usual size.

A role change after a death can be neither refused nor changed. `WaveRespawning` does not tell the
players. A refused wave is spent, as in the game.
`InteractedDoor` and `InteractedLocker` only come when something moved. `RoomChanged` and `ZoneChanged`
are looked for ten times a second.

The server does not raise these, so the bridge looks for what has changed. They come a few frames late: `HumeShieldBroken`,
`ChangedNickname`, `EnteredHazard`, `LeftHazard`, `PickupCreated`, `PickupDestroyed`, `DoorLockChanged`, `ElevatorSequenceChanged`,
`ModifiedFactionInfluence`, `WaveTeamSelected`, and what changes in SCP-049, 049-2, 079, 096 and 106.

Every other event comes after the fact.

- Harmony patches, see below.
- Unity components of a plugin, see below.
- `Player`: IP address, permissions (`ReferenceHub.serverRoles.Permissions`), overwatch, bypass, noclip, and
  the connection's `rtt` and `lastMessageTime`. The permissions and the connection are read four times a second.
- `Server.Tps`, `Server.RunCommand` and `ServerConsole.EnterCommand`. The command runs after the frame and its
  answer goes to the console, so what comes back is empty.
- `Authenticating`, which Northwood's LabAPI lacks and the changed one of ServerQueue has. Handlers may take as long as
  they like, one after another, and show a text meanwhile; what comes after an `await` runs on the server's thread.
  While a plugin listens, people can connect to a full server. The server itself never lets in more than fit.
  Northwood staff get in without a plugin being asked.
- `Player.Count` is how many slots are taken: everybody from the moment they are let in, and no dummies. LabAPI itself
  counts dummies and leaves out who still loads, with which ServerQueue let the whole queue in at once. `ReadyList` is
  as in LabAPI.
- `NetworkServer.connections`, `isReady` and `Disconnect` of a connection, and `NetworkManager.singleton` to hang a
  component on. The rest of Mirror is not there.
- `PreAuthenticated` comes with the join, not before it. `ValidatedVisibility` is asked ten times a second;
  who is not visible looks like a spectator to that player, but is still heard.

Some of what is asked differs from the game:

- `CommandExecuting`: of a command of the server, plugins only see the name. `Command` can be set to another one, `Sender` cannot.
- `BanUpdating` comes alone, without the events of the old and the new ban. A ban that runs out has none.
- `SendingVoiceMessage` and `ReceivingVoiceMessage` come up to 50 times a second for each speaker, the second one also
  for each listener. Channel and sound can be changed, the speaker cannot.
- `ObjectiveEvents`: `Player` cannot be changed.

Not yet: the other events, such as those of SCP-914's single items and SCP-127, a firearm's other modules, the Server-specific tab.
These load but do nothing, which the console says at start: `NetworkServer.OnErrorEvent`, `SpeakerToy.Play`, and
`ToBeSpawned`, `SpawnOnFirstChamberOpening` and `Spawnpoint` of the game's `LockerChamber`.

`InventoryExtensions.OnItemAdded` and `OnItemRemoved` come a frame late and without the pickup. What a plugin writes to
`ReserveAmmo` reaches the server with `SendAmmoNextFrame`; more than the player can carry is refused.
`MagazineModule.ServerSetInstanceAmmo` only works for a firearm that somebody carries.

The weight of a pickup changes how long picking it up takes, not how it falls. The server always makes an
attachment code valid. In events that hold an action, a firearm shows its state of the last frame.

`RoleSyncEvent` is asked ten times a second and after role changes. The server writes the data of the
shown role itself; of what a plugin writes, only the first byte counts, as the unit of a Foundation role.

Entries that plugins add to Remote Admin's dummy menu load but do not show.

In events that hold an action, `AddItem` returns null because the item only comes on the next frame.

## Unity

`GameObject`, `Transform` and components work without Unity:

- A plugin's `MonoBehaviour` gets `Awake`, `OnEnable`, `Start`, `FixedUpdate`, `Update`, `LateUpdate`,
  `OnDisable` and `OnDestroy`, coroutines and `Invoke`. One that fails is named in the console once.
- Objects have parents, children, `SetActive`, `Destroy` and `GetComponent` in all its forms.
- `GameObject` and `transform` of a player, pickup, door or room follow the real one. A player and a pickup can
  be moved that way; a door and a room cannot. What a plugin adds to a player goes when they leave.
- `Object.FindObjectsOfType` finds what plugins have made, and the players, rooms, doors, pickups, generators and lockers.
- `Physics.Linecast` meets what `Raycast` does. `Physics.CheckCapsule` only meets the map.
- A reload destroys everything that plugins have made.

Players see nothing of an object that a plugin makes. Nothing collides, so `OnTriggerEnter` and the like never
come. Components of the game or Unity, such as `Rigidbody`, cannot be added. `Instantiate` only copies what is in `NetworkClient.prefabs`, which is the
sinkhole. One that is spawned with `NetworkServer.Spawn` slows players down like any other, whatever its size.
Sizes are multiplied axis by axis, so a turned child of a stretched parent is not slanted.
`Debug` writes warnings and errors to the console; the rest only reaches `Application.logMessageReceived`.

## Harmony

Plugins get Harmony 2.4.2, carried inside `SLForge.LabApi.dll` (MIT, Andreas Pardeike). It is loaded once
and stays until the server stops; the patches of plugins are taken back on a reload. Harmony then forgets the
methods, or it would keep the old plugins in memory. `SLForge.LabApi.Tests` checks that a reload frees them.

The game's code does not run here, so a patch only does something on a method that the server calls
on purpose:

| Method | Called |
|---|---|
| `PlayerEffectsController.OnRoleChanged` | When a player with effects changes role and something patches it. Effects stay on until it has run, on the next frame |
| `PlayerRoleManager.ServerSetRole` | Before a role change. A prefix may change the role and the flags |
| `PlayerStats.DealDamage` | Before a hit. A prefix may change `Damage` of the handler |
| `DoorVariant.ServerInteract` | When a player uses a door |
| `GeneratorBase.ServerInteract` | When a player uses a generator that is unlocked |
| `BanPlayer.KickUser`, `BanPlayer.BanUser` | Before a kick or ban from the Remote Admin or the console |
| `CassieAnnouncement.OnStartedPlaying` | A frame after an announcement has started |
| `SinkholeEnvironmentalHazard.OnEnter` | When a player steps into a sinkhole, again on every tick while it returns false. `IsActive` counts |
| `CorpsesCommand.Execute` | A frame after `cleanup corpses` has removed the ragdolls, for postfixes. A prefix cannot keep them |
| `Scp106PocketItemManager.Update` | When an item is about to fall out of the Pocket Dimension and when it does, not every frame. A transpiler may replace `SendToAll` and `TryGetComponent` in it. `TrackedItems` only holds items from the warning on |

A prefix that returns false stops what the method stands for, except in the first, `OnStartedPlaying` and `CorpsesCommand.Execute`.

The methods below only stand for what the server is about to do. A prefix can look at the arguments and at
`Owner`, `Hub` or `Firearm`, and stop it by returning false. Nothing else can be changed that way; LabAPI's
events can. The method is empty and called before LabAPI's event, so a postfix runs before anything has happened,
and also when an event refuses it later. A `NetworkReader` is always empty.

| What | Methods |
|---|---|
| Items | `Inventory.ServerSelectItem`, `ServerDropItem`; `InventoryExtensions.ServerDropAmmo`; `InventoryItemProvider.ServerGrantLoadout`; `ValidateStart` of `Pickup`, `Item`, `Ammo` and `ArmorSearchCompletor`; `Complete` of `Item`, `Ammo`, `Armor` and `Scp330SearchCompletor`; `UsableItemsController.ServerReceivedStatus`; `ThrowableItem.ServerProcessThrowConfirmation`; `TimeGrenade.ServerFuseEnd`; `ServerProcessCmd` of `Coin` and `RadioItem`; `FlashlightNetworkHandler.ServerProcessMessage` |
| Weapons | `ServerProcessCmd` of `AutomaticActionModule`, `PumpActionModule`, `DoubleActionModule`, `DisruptorActionModule`, `AnimatorReloaderModuleBase` and `FlashlightAttachment`; `UpdateServer` of the first two; `AutomaticActionModule.ServerShoot`; `DoubleActionModule.FireLive`, `FireDry`; `DisruptorActionModule.ServerProcessStartCmd`; `AttachmentsServerHandler.ServerReceiveChangeRequest` |
| Players | `PlayerStats.KillPlayer`, `RoleSpawnpointManager.SetPosition`, `Escape.ServerHandlePlayer`, `DisarmingHandlers.ServerProcessDisarmMessage`, `FpcNoclipToggleMessage.ProcessMessage`, `CheaterReport.UserCode_CmdReport__…` |
| Facility | `ServerInteract` of `Locker`, `ElevatorChamber`, `Scp330Interobject`, `Scp914Controller`, `AlphaWarheadNukesitePanel` and `AlphaWarheadActivationPanel`; `AlphaWarheadActivationPanel.ServerInteractKeycard`; `AlphaWarheadController.StartDetonation`, `CancelDetonation(ReferenceHub)`; `WaveSpawner.SpawnWave` |
| SCPs | `ServerProcessCmd` of the abilities of SCP-049, 079, 096, 106, 173, 939 and 3114; `Scp079DoorLockChanger.ServerUnlock`; `Scp096TargetsTracker.AddTarget`; `PryableDoor.TryPryGate`; `Scp106StalkAbility.ServerSetStalk`; `Scp106Attack.ServerShoot`; `Scp173TeleportAbility.TryBlink`; `Scp939ClawAbility.DamagePlayer` |

The server knows no single method for these, so use the events: Tesla gates, the end of the round, mutes, the
pocket dimension and changes of effects. `PatchedMethods` holds the table.

Any other method of a stand-in can be patched too, but only calls from plugins reach the patch. The
console names such patches. A patch of a method that the stand-ins lack fails, and its plugin with it.
A stand-in gets such a method by calling it from the bridge and marking it `ServerCalls`.

## Scanner

`SLForge.LabApi.Scanner` reads plugins without running them and lists, as Markdown, what they need:
members of LabAPI, Unity and the game, events, Harmony patches, commands and Unity components.

```sh
dotnet run -c Release --project slforge/labapi/SLForge.LabApi.Scanner -- <plugin.dll or folder>... \
    --game "<server>/SCPSL_Data/Managed" > report.md
```

| Option | Effect |
|---|---|
| `--game <folder>` | Also names what the installed game lacks, so the plugin is for another version |
| `--provided <folder>` | Leaves out what our stand-in assemblies already have |
| `--members` | Every member and patch of every plugin |
| `--top <number>` | Length of the type rankings |

Limits: members are compared by name, not by overload. Patches picked while running, and anything
reached by reflection or by name, are not seen. That a member exists says nothing about whether it
works. LabAPI's events were C# events and are now fields; plugins built for either are read.

## License

The bridge is under the [MIT license](LICENSE). Plugins made for LabAPI may have any license: using the bridge does not
put them under the GPL. LabAPI itself is by Northwood Studios and not part of this repository.
