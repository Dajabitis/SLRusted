# LabAPI plugins

Runs LabAPI plugins on SLRusted. Plugins find stand-in assemblies in place of the game's and LabAPI's:
our own code under the original names, which does the work through SLForge. Only a small part of the
game is there so far, so simple plugins run and most others do not.

## Use

Build `slforge/labapi/SLForge.LabApi` and copy the DLLs and `plugin.json` of its output to
`<app folder>/SLForge/plugins/<port>/LabApi`. Not to `plugins/global`: the bridge takes the port from
its folder. LabAPI plugins then go where LabAPI keeps them:

| Folder in `<app folder>/LabAPI` | Holds |
|---|---|
| `plugins/<port>`, `plugins/global` | Plugins |
| `dependencies/<port>`, `dependencies/global` | Their libraries |
| `configs/<port>/<plugin>` | Settings, written on the first start |

`slforge reload slforge.labapi` in the server console loads them again, new files included.

At start the console names what a plugin uses and the bridge lacks. Such a plugin may still run until
it reaches one of these.

## What works

- Settings, properties and translations, priorities, commands with parent commands, permissions, log.
- `Player`: identity, role, health, position, zone, faction, spectators, console messages, hints. `SetRole`.
- `Player`: room, Do Not Track, Remote Admin access. Read only.
- `Player`: adding, removing and dropping items, ammo, disarming, scale, god mode, damage with a reason.
- `Player`: effects and stamina. An effect's remaining time can be set and extended but not read.
- Firearms, held or not: attachments by code and name, ammo in the magazine and the chamber, cocking, the
  bolt, the magazine, the flashlight. Reloading and unloading the one in hand. The chamber, cocking, the
  bolt and the magazine can only be set for automatic firearms.
- `Pickup.List` and finding pickups by serial. Position, rotation, lock, weight, attachments and ammo of
  a pickup, destroying it, and its `Rigidbody`: speed, spin and pushes with `Impulse` or `VelocityChange`.
- Candies of an SCP-330 bag and the energy of a Micro-HID. Both can only be set.
- Doors: position, opening, `AdminCommand` locks, and finding them by name tag, room or the `DoorName`
  of a gate or escape door. Not every map has every name.
- `Map.TurnOffLights`, new pickups, live frag and flash grenades, SCP-173's puddle, an open SCP-244,
  explosions and raycasts against the map.
- Events of players: joined, left, changed role, spawned, hurting, hurt, dying, death, updating an effect, using
  and used an item, picking up, changing and changed item, flipping a coin, escaping, escaped, using a door, a locker, a generator's lock or
  the warhead button.
- Also of players: changing role, cuffing, dropping and picking up items, throwing, shooting, reloading,
  the radio, candies, the pocket dimension, Tesla gates, doors, elevators, lockers, generators, the
  warhead's lever, spectating, and coming into another room or zone.
- Events of the server: waiting for players, round started, ending, ended and restarted, waves, a
  projectile exploding, decontamination, generators, and the warhead. SCP-096 adding a target, SCP-049
  reviving, SCP-914 starting and its knob. `LabApi/Events/LabEvent.cs` has the whole list.
- `CustomEventsHandler` and `CustomHandlersManager`. The console names overridden events that are missing.
- MEC coroutines. DisplayKit screens with boxes, texts and all styles. What is added to a screen after
  a player got it is not shown to them, as in the game.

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

`PickingUpItem` is not asked for armor, ammo and candies. A projectile whose explosion is refused goes
away, while the game leaves it lying there. A Jailbird's charges are only known in `PickingUpItem` and
`ChangingItem`.

A role change after a death can be neither refused nor changed. `WaveRespawning` does not tell the
players. A refused wave is spent, as in the game. `Tesla` only has a position and `Elevator` nothing.
`InteractedDoor` and `InteractedLocker` only come when something moved. `RoomChanged` and `ZoneChanged`
are looked for ten times a second.

Every other event comes after the fact.

- Harmony patches, see below.

Not yet: the other events, a firearm's `Modules`, the radio's and Jailbird's details, a pickup's scale and
room, Unity components.

The weight of a pickup changes how long picking it up takes, not how it falls. The server always makes an
attachment code valid. In events that hold an action, a firearm shows its state of the last frame.

`RoleSyncEvent` is asked ten times a second and after role changes. The server writes the data of the
shown role itself; of what a plugin writes, only the first byte counts, as the unit of a Foundation role.

Entries that plugins add to Remote Admin's dummy menu load but do not show.

In events that hold an action, `AddItem` returns null because the item only comes on the next frame.

## Harmony

Plugins get Harmony 2.4.2, carried inside `SLForge.LabApi.dll` (MIT, Andreas Pardeike). It is loaded once
and stays until the server stops; the patches of plugins are taken back on a reload.

The game's code does not run here, so a patch only does something on a method that the server calls
on purpose:

| Method | Called |
|---|---|
| `PlayerEffectsController.OnRoleChanged` | When a player with effects changes role and something patches it. Effects stay on until it has run, on the next frame |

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
