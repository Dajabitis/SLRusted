# Changelog

## More of the game and Unity for LabAPI plugins · unpublished, 2027-01-02

- LabAPI plugins can use some 50 more things of the game and Unity, such as `RoundStart`, `InventoryExtensions.OnItemAdded`, the ammo of magazines and inventories, the size of rooms, `Physics.CheckCapsule`, `FindObjectsOfType` and `ColorUtility`.

## The version of a nightly package · unpublished, 2027-01-02

- A server from Nightly says `nightly-` and its commit as its version, such as `nightly-65d370ea`. Before it said the number of the last release.

## SLForge's folders for plugins · unpublished, 2027-01-02

- SLForge plugins can ask `Paths` for the folders of SLForge, the plugins, their settings and their data.

## The settings of SLForge plugins are YAML · unpublished, 2027-01-02

- The settings of SLForge plugins are in `settings.yml` now. What the plugin's author writes in `[Description]` stands as a comment above each option, and `CheckMinutes` is `check_minutes`.
- An older `settings.json` is taken over by itself and stays as `settings.json.old`. A `settings.jsonc`, which only Nightly had for a day, is not: copy what you have changed by hand.
- When a file has a mistake, the console says in which line.

## The data folder knows its version · unpublished, 2027-01-02

- `data` has a version now. When an update needs more from the game, the server says so in one line at start, and **Reinstall** makes `data` anew by itself. Deleting the folder first is not needed any more.
- Every folder from before this counts as old, so the next **Reinstall** makes it anew once.

## More of LabAPI · unpublished, 2027-01-02

- LabAPI plugins can use far more of `Player`, `Server`, `Round`, `Map`, doors, elevators, generators, Tesla gates, cameras, lockers, items, waves and decontamination, place toys, and keep data per player.
- 28 more events, such as aiming, flipped coins, used toys, hazards, door locks, created pickups, SCP-914's results, and what changes in SCP-079, 096 and 106.
- 27 events for commands, the admin chat, bans, voices, what brings the next wave closer, and a faction's influence. Plugins can refuse and change most of them.
- SLForge plugins get the same: `ExecutingCommand`, `SendingAdminChat`, `IssuingBan`, `UpdatingBan`, `RevokingBan`, `CompletingObjective`, `ChangingInfluence` and `ReachingMilestone`, each with its event afterwards, and `SendingVoice` and `ReceivingVoice`.
- The [README of the bridge](slforge/labapi/README.md) says what works.

## SCP-939, doors and items from the original's beta · unpublished, 2027-01-01

- **SCP-939:** its focus and lunge move, turn and land as in the game, and its claws hit where they are seen to hit, not through walls. Its lunge ends when a wall is between it and the other players it could hit.
- **Other SCPs:** SCP-3114's slap deals the game's damage and gives Hume Shield only for a kill. SCP-173 breaks the glass it runs into with Breakneck Speeds. SCP-049 cannot revive a body whose skin SCP-3114 took. Flamingos have the game's time to revive another one.
- **Doors:** a closing door can crush a player; `crush_players: false` turns it off. A checkpoint shows the health of all its doors. Elevators that go back on their own do so, and the lever of the warhead has the game's pause.
- **Items:** SCP-1344 tells others that they are seen only while they move or after they stay. SCP-1576 keeps its horn when dropped, and its warning reaches Overwatch. SCP-268, medicine, coins and the radio can be used and dropped when the game allows it. A charged Particle Disruptor still fires after it was dropped.
- **Chaos:** the arriving car can run players over, and the barriers at the exit open for it. The Snake on the Chaos keycard is shown to spectators.
- **Spawns:** a mini wave and those who escape arrive in the elevators on the surface, as in the game. Who still stands in such an elevator when it leaves for them dies.
- **Rounds:** who was in Overwatch stays there in the next round; `persistent_overwatch: false` in `config_remoteadmin.txt` turns it off. The tickets that decide who becomes an SCP are kept in `ScpTickets.txt` after a restart.
- Crushing doors, the returning elevators, the car, the barriers and the spawns in elevators need the `data` folder made again. Without that they stay as they were.

## Reload of LabAPI plugins · unpublished, 2027-01-01

- After a reload Harmony could take a patch from the old copy of a plugin, which then stayed in memory and could still run. Every loaded copy has an id of its own now.

## Ranks in one line · unpublished, 2026-12-31

- `perm export line` gives all ranks, players and permissions as one line, without the log. `perm import <line> confirm` loads it on another server. Only the server console can do both, and what was there is saved first.
- The [permission editor](https://dajabitis.github.io/SLRusted-PermEditor/) changes this line in the browser.

## Versions are dates · 2027.1.1-1, 2027-01-01

- The version is the day of the release and its number on that day: `2027.1.1-1`, then `2027.1.1-2`. It is still a beta.

## License · 2027.1.1-1, 2027-01-01

- The server is under the GPL-3.0, with an exception that leaves plugins any license. The SLForge SDK, the plugin templates and the LabAPI bridge are under the MIT license.
- The package holds these licenses and says which commit it was built from.

## Players out of sight · 2027.1.1-1, 2026-12-31

- A player is only told the positions of others within 36 m, or 100 m on the surface, as in the game. Everyone was sent everyone, so a wallhack showed the whole facility. This also keeps the levels apart: nobody in Light Containment is told of Heavy Containment, the Entrance Zone or the surface.
- Whoever wears SCP-268 is not sent to others, except to those with an active SCP-1344.
- SCPs keep their own rules: teammates with an outline are seen at any distance, an enraged SCP-096 only gets its targets, however far, and is seen as far as it is heard. Spectators, Overwatch and SCP-079 get everyone, as before.

## Reinstall on a panel keeps the game data · 2027.1.1-1, 2026-12-31

- **Reinstall** no longer downloads the game and makes `data` again when it is there, also when you uploaded it yourself. It did so after almost every update. It is made anew only when a file is missing or the package is for another build of the game.
- When a package can read more from the game, `install.log` says so. Delete the `data` folder before the Reinstall to get that.

## Log lines of LabAPI plugins · 2027.1.1-1, 2026-12-31

- A line of a LabAPI plugin starts with `[LabAPI] [BetterCoin]`, and the plugin's name is there once, also when the plugin writes it itself.

## Physics, SCP-1509 and flamingos from the original's beta · 2027.1.1-1, 2026-12-31

- Walking on steep slopes and against steep faces, the ground of the surface, and how items bounce and spin are closer to the game.
- An item thrown at a window damages the window it hits, not another one of the same room.
- SCP-1509 reaches as far as in the game, deals 20 damage to everyone hit besides its target, and breaks glass. Its owner no longer hears a hit twice; `SLRUSTED_SCP1509_OWNER_AUDIO_QA=0` brings the second sound back.
- A flamingo pecks whoever is closest to the middle of its view, not the nearest one, and can peck everyone who is an enemy. Pecking the air plays its animation.
- The two checkpoints between Heavy Containment and the Entrance Zone are called `CHECKPOINT_EZ_HCZ_A` and `CHECKPOINT_EZ_HCZ_B` again. Both could get the same name.
- The Micro-HID taken from its pedestal sounds as in the game when it is first drawn.
- Decorations of corridors that the game leaves out where a room is in the way no longer block players there. This needs `colliders.json` made again with the new extractor; the old one works as before.
- Players are told that the server shuts down with the message the game has for it, and have a moment to get it. Before, it was the one of a round restart.
- On Windows, closing the console window stops the server properly, as far as Windows leaves time for it.

## More fixes taken from the original's beta · 2027.1.1-1, 2026-12-31

- The shotgun can be used after its draw and after a cancelled reload at the moment its animation allows it.
- The shotgun no longer shows its owner empty rounds after quick shots. The game itself does that differently.
- Players are stopped by thin obstacles at the height of their chest, such as rails. They could walk through them.
- An item that is pushed or moved does not fall asleep again at once.
- Touching slanted boxes and shots along the edge of a box are worked out exactly.
- A dummy in a turning elevator turns with it.
- Doors keep their open state when the collision world is replaced.
- The height of the eyes comes from the game data. Data made before this keeps the old formula.

## Models and slanted schematics in the map editor · 2027.1.1-1, 2026-12-31

- `mp objimport` makes one primitive of almost every triangle instead of two. A fox of 782 triangles takes 868 objects, not 1510. Import a model again with `overwrite` to get this.
- Schematics whose parts are slanted by a stretched parent look as they were made, and collide in that shape. They were straightened before, which left gaps.
- `enable_file_system_watcher` is on in new configs and follows schematics too: one that is changed or imported again is placed again where it stands. An existing `config.yml` keeps its value.
- `mp objimport <file> <scale> overwrite` changes the models that already stand. They kept their old size until they were moved.
- `mp scale 0.2` scales every side.
- A changed `-Animators.json` is noticed without touching the schematic itself.
- What is attached to a scaled object is as far from it as in the game. The scale was left out of the distance.

## rspark: what the server is busy with · 2027.1.1-1, 2026-12-31

- `rspark tps`, `rspark health` and `rspark plugins` show TPS, how long a tick takes and what each plugin takes of it, LabAPI plugins one by one. `profiler` is another name for `rspark`. See [docs/RSPARK.md](docs/RSPARK.md).
- `rspark profiler start` and `stop` make a report: an HTML file with a chart, the plugins of LabAPI and SLForge with their methods, and the slowest ticks.
- The Remote Admin asks for the permission `ra.rspark`. `[rspark] enabled = false` in `slrusted.toml` turns it off.

## Newest fixes taken from the original's beta · 2027.1.1-1, 2026-12-31

- A keycard thrown at the reader of a door opens it when the card may do that. The reader has to be part of the game data, see below.
- An item that hits a window hard enough damages it.
- The shotgun ejects its empty shells, and its reload stops at the right moment when the ammo runs out. The empty shells need new game data too.
- The revolver counts as reloading while its hammer is let down first, and a speedloader follows the animation of the game.
- Items lying on each other come to rest together.
- New commands of Remote Admin: `outline`, `tptree`, `grapple`, `micromovementeffect` and `stripdown`. New in the server console: `ip`, `networkstatus`, `accuracystats` and `pauseculling`.
- `version` in Remote Admin is a command of its own, as in the game.
- Data made from the game before this keeps working, but without thrown keycards and empty shells.
- On an online server, commands of a player who has not logged in yet are ignored, except for the few the game needs to join.
- Broken or oversized network packets are dropped as a whole, and a closing connection takes no more data.
- Joining: the limit for one address is checked before the token, a challenge belongs to the account it was made for, and players behind a trusted proxy no longer share one limit.
- Banning someone again replaces the old ban also when the ID was written differently.
- Northwood staff get full permissions only when their token names none and `enable_northwood_access` is on. The game needs just one of the two.
- Remote Admin cannot write a line break into a config file, which could have added lines of its own.
- The log says so when players could not be disconnected while the server stops.
- `role_trace` keeps the last 4096 changes and says how many older ones are gone. It grew without an end before.
- With the optional adaptive physics rate, a long tick no longer makes one step more than its limit.
- The monitor keeps the history of the profiler rows it shows, and publishing telemetry holds its lock shorter.

## Reloading LabAPI plugins frees their memory · 2027.1.1-1, 2026-12-31

- `slforge reload slforge.labapi` no longer leaves the old bridge and plugins in memory. With nine plugins the server grew by 268 MB in 20 reloads, and now by 35 MB, most of it in the first ones.
- What a plugin leaves behind is dropped when it is unloaded: coroutines, permission providers, and handlers of door, settings and network error events.

## Releases on GitHub and an egg that updates itself · 2027.1.1-1, 2026-12-31

- GitHub builds the package for game panels: `nightly` after every commit on `dev`, and versions with a number at the press of a button. Both also have the server program for Windows, without the part for plugins.
- The egg downloads SLRusted by itself. `CHANNEL` chooses between `release` and `nightly`, and `REPO_URL` takes the link of another repository, such as a fork, also on GitLab, Gitea or Forgejo.
- `AUTO_UPDATE` gets the newest version at every start. It goes back to the version before when the new one does not start.
- `USER_UPLOAD` installs a package that you upload, as before.

## More fixes taken from the original's beta · 2027.1.1-1, 2026-12-30

- A grenade that another explosion sets off keeps the motion the blast gave it. It stopped in the air before.
- The hit of a Jailbird is heard. The game expects two values in that message and got one.
- An emergency door release under its glass can be used, and a wall in front of it blocks it. The room was compared instead of the button.
- The door of the SCP-953 chamber is called `953`. It had the name `096` of another door.
- When noclip is taken away in the air, the player stays at the last place noclip allowed, and not at the one sent after that.

## Fixes taken from the original's beta · 2027.1.1-1, 2026-12-30

- Players no longer time out right after the server stood still for a moment. The pause counted as their silence.
- The drawer under the glass case of an SCP item opens and closes. It has its own button and needs no card.
- SCP-953 disguised as a human can throw grenades.
- White candy given by a plugin or Remote Admin lasts as long as asked. Its time ran on another clock.
- The wave menu of Remote Admin counts in whole seconds.
- The server list gets the full version of the game, and `server_list_port_override`, `transparently_modded_server` and `server_access_restriction` of `config_gameplay.txt` work. An unregistered server reports as often as the original.
- A player is refused when the ban list cannot be read, instead of let in. After a refused login nothing more is accepted from that connection. IPv4 addresses written as IPv6 are compared as the same address.

## Shooting at buttons, lockers and grenades with plugins · 2027.1.1-1, 2026-12-30

- The LabAPI bridge has everything that ShootingInteractions (its build for 15.0) uses: a ray finds buttons of doors, gates and checkpoints, elevator panels, lockers, the warhead's panels, pickups and grenades, and plugins can use them.
- LabAPI plugins: `Player.Camera`, `Warhead`, `Elevator`, lockers and their chambers, and door locks as `Isolation` besides `AdminCommand`. Doors and dropped grenades have the class they have in the game.
- LabAPI plugins: grenades can be copied, thrown and pushed, SCP-018 started, SCP-2176 and SCP-244 broken.
- SLForge: `Physics.TryAim` tells what a ray has met. New are `Lockers`, `Throwables`, `Elevator.TryRead`, `Warhead.TryReadPanel`, `door.TryReadDetails`, `door.TryPlayDenied` and `player.Movement.TryGetView`.
- The surface warhead panel's start button and card reader are where the game has them. The server measured the distance to a place 7 m away, because the panel moves at the start of the round and they do not.
- A `NullReferenceException` in a plugin no longer ends the server on Linux. .NET now gets a signal stack of its own.

## Hitmarkers for plugins · 2027.1.1-1, 2026-12-30

- SLForge: `player.TryShowHitmarker(size, type, playSound)` shows the mark of a hit to a player and whoever spectates them, usual or blocked.
- LabAPI plugins: `player.SendHitMarker(size)` and the game's `Hitmarker.SendHitmarkerDirectly(...)` do the same.
- LabAPI plugins that read `LabApiProperties.CompiledVersion` while they run no longer fail to load for it.

## Launching players and gravity of rooms for plugins · 2027.1.1-1, 2026-12-29

- SLForge: `player.Movement.TryLaunch(speed)` throws a player up smoothly, like a jump of any strength.
- SLForge: `room.TrySetGravity(...)` changes the gravity for everyone in a room, and `room.TryResetGravity()` gives it back. Players get their own back when they leave.
- SLForge: `Pickups.Push(center, radius, speed)` pushes items away from a point, like an explosion without damage.

## Hits and flight of SCP-018 · 2027.1.1-1, 2026-12-28

- SCP-018 hurts only players whose body it touches, as in the game. It used to hit the whole movement capsule, also the empty space beside the head.
- SCP-018 starts to bounce on its own at the same moment as on the original server: when a wall is within one step of its travel, not when it touches it.
- SCP-018 thrown away with T bounces and speeds up after its first hard hit, like a thrown one. Dropped from the inventory it stays an ordinary item, unless it falls from higher up.
- SCP-2176 thrown away with T shatters on a hard hit, or starts its fuse of 10 s on a weaker one. Dropped from the inventory it stays an ordinary item.
- SCP-244 thrown away with T flies forward like any other item. It used to fall at the feet.
- Boxes without any thickness stop things again: the panes `GLASS (3)`-`GLASS (6)` of the checkpoint between Heavy and Entrance, among others. SCP-018 flew through them.

## One check on GitHub · 2027.1.1-1, 2026-12-28

- Every push to `dev` builds the server, SLForge and the LabAPI bridge, and runs Clippy and the tests that need no files of the game. The workflows of the original are gone.

## Permissions of the map editor · 2027.1.1-1, 2026-12-28

- The map editor has its own permissions: `ra.map-editor` for all of it, or one for each command, such as `ra.map-editor.load`.
- **`ra.FacilityManagement` does not give the map editor any more.** Ranks with `ra.*` keep it, others need `ra.map-editor`.

## Licenses in the package · 2027.1.1-1, 2026-12-28

- The package holds the license texts of its libraries in `THIRD-PARTY-NOTICES.txt`. A library without one stops the packaging.

## Ranks and permissions by command · 2027.1.1-1, 2026-12-27

- `perm` manages ranks and permissions from the server console and the Remote Admin. They are kept in `SLForge/permissions.db`, count at once and are shared by all ports. See [Permissions](docs/PERMISSIONS.md).
- **Ranks and members in `config_remoteadmin.txt` are not used any more, and not taken over.** Until the first rank is made nobody has the Remote Admin, and the console says which commands to type. The other settings of that file stay.
- Permissions can be given to one player, not only to a rank, and a player can have several ranks. The weight of a rank decides which one is shown and wins, and takes the place of the kick power.
- Nobody can give a rank or change somebody of their own weight or above, nor give what they do not have. This goes for `setgroup` too. Changes and refusals are in `perm log`.
- `myplugin.*` gives one level, `myplugin.*.*` up to two, `myplugin.^*` all of them, and `.*` everything but the Remote Admin, which is `ra.*`.
- `perm search`, `perm verbose`, `perm export` and `perm import` find who has what, show what plugins ask, and make and load backups.
- SLForge plugins get `player.HasPermission`, `sender.CheckPermission("...")`, `Permissions` to read and change everything, and `Events.Server.PermissionsChanged`. LabAPI plugins get the same answers and may only read.
- A command registered with a permission of its own can be used by players who have it.

## Sinkholes and corpse cleanup for plugins · 2027.1.1-1, 2026-12-27

- Patches of `SinkholeEnvironmentalHazard.OnEnter` and `CorpsesCommand.Execute` are called, so the console no longer warns about them with CorpsesFallPocketDimension.
- A sinkhole that a LabAPI plugin spawns slows players down, unless the plugin keeps them out. Before, it was only to be seen.

## Ragdolls and the Pocket Dimension for plugins · 2027.1.1-1, 2026-12-27

- LabAPI plugins get `Ragdoll`, `PlayerEvents.SpawnedRagdoll` and patches of `Scp106PocketItemManager.Update`. CorpsesFallPocketDimension works: bodies fall out of the Pocket Dimension in place of items, with a sinkhole and blood.
- They can also copy and spawn the sinkhole from `NetworkClient.prefabs`, send an `AutosyncRpc` to everybody, and get the `Rigidbody` of a pickup with `GetComponent`.
- SLForge gets `Ragdolls`, `PocketItems` and `GameVisuals`.

## SLForge lists its plugins · 2027.1.1-1, 2026-12-27

- The console tells which SLForge plugins were enabled, with version and author, and how many of them, as it does for LabAPI plugins.

## A bad datagram no longer stops the server · 2027.1.1-1, 2026-12-27

- A datagram with source port 0 is ignored, and a datagram that the system refuses to send is dropped. Before, one such packet closed the server.

## Full servers, staff and nicknames · 2027.1.1-1, 2026-12-27

- Northwood staff and players with a reserved slot get into a full server, as in the game. They were let through the first check and then disconnected.
- A plugin that makes people wait before they get in, such as ServerQueue, is not asked about Northwood staff. The Community Server Guidelines do not allow to keep them out.
- `reserved_slots`, `nickname_filter` and `nickname_filter_replacement` in `config_gameplay.txt` work. They were ignored before. Without `reserved_slots` there are as many as there are players in `UserIDReservedSlots.txt`.

## Counting players · 2027.1.1-1, 2026-12-27

- `Server.PlayerCount` of SLForge no longer counts the server itself. It is the number of taken slots, so it can be compared with `Server.MaxPlayers`.
- `Player.Count` of LabAPI plugins counts players who still load and no longer counts dummies. With ServerQueue only as many get in as there are free slots, and the others keep seeing their position.

## Plugins decide who gets in · 2027.1.1-1, 2026-12-27

- A plugin can keep someone who connects waiting before they get in, with a text on their screen, let them in or turn them away. In SLForge that is `Events.Player.Authenticating`, in LabAPI the async `PlayerEvents.Authenticating` of the LabAPI that ServerQueue needs.
- While a plugin does that, people can connect to a full server and wait. Bans, the whitelist and the login are checked before, as always. Without such a plugin nothing changes.
- SLForge also gets `Server.MaxPlayers`, `Server.GetConnectionState` and `Server.TryDisconnect`.

## Jumping up stairs · 2027.1.1-1, 2026-12-27

- Jumping up stairs or a slope no longer pushes the server's copy of the player through them. Outside Gate A it fell into the pit and the player died at the top of the stairs.

## Shut doors · 2027.1.1-1, 2026-12-27

- A player who jumps while a door is shut on them is no longer lifted onto the door and the roof above it on the server.

## Faster round restart · 2027.1.1-1, 2026-12-27

- A round restart no longer waits 3.2 seconds before the new map is made. The map is made while the players load, as in the game. Bots are back in the lobby in about 1 second or less instead of 3.5 to 3.8; the original client has not been tried yet.

## Landing after noclip · 2027.1.1-1, 2026-12-26

- Turning noclip off with the Remote Admin command no longer leaves the server's copy of the player behind. On thin floors, such as the walkway outside Gate A, that copy fell through and the player died in the pit.

## Central Server commands from Remote Admin · 2027.1.1-1, 2026-12-26

- `sudo !command` reaches the Central Server when `allow_central_server_commands_as_ServerConsoleCommands` is on. It was refused before.
- A passed verification check is a green line in the console, not a rejected connection.

## Server info from the config · 2027.1.1-1, 2026-12-26

- `serverinfo_pastebin_id` in `config_gameplay.txt` works: players see that text as the server info, and the server list gets it. It was ignored before.

## Northwood staff and the verified state like in the game · 2027.1.1-1, 2026-12-26

- An account that bypasses bans can no longer be banned, by a command or by the teamkill detector. A verified server kicks it instead.
- A server with `verkey.txt` counts as verified from the start and stays so while it runs. Before, one failed request to the Central Server took that away, and with it the rights of staff.
- Remote Admin marks Northwood staff and lets them see user IDs and IP addresses as the game does. Only staff and admins who manage permissions can put these accounts into overwatch.
- Hidden badges in a player's details show only to admins who may see them. `hidetag` and `globaltag` work on global badges.
- When the Central Server asks for a restart, the server restarts at once, not after the round.

## Staff lockers · 2027.1.1-1, 2026-12-26

- The green lockers of the staff open: the door and the drawer, by anyone, with what the game puts in them. The extractors skipped these five prefabs, so the server only showed them closed. They work in the Map Editor as well (`mp create Prefab`, `PersonnelLocker...`).
- This needs `data` made again with the new extractors. With the old one they stay closed.

## LabAPI bridge: respawn timers · 2027.1.1-1, 2026-12-26

- Plugins such as Timers load: canvases for everybody that can be hidden per player, the time of the four respawn waves, and all named colors of Unity.
- Server-specific settings of plugins work in all eight kinds: they are sent to players, can be changed later, and the answers reach the plugin. The client of 15.0 public beta 2 does not show them yet, so this is only tested with the bot. SLForge plugins have `ServerSettings` for the same.

## LabAPI bridge: more Harmony patches · 2027.1.1-1, 2026-12-26

- Harmony patches now work on about 80 more methods of the game: items, weapons, the warhead, SCP-914, lockers, elevators, waves and the abilities of SCPs. A prefix that returns false stops the action. The list is in `slforge/labapi/README.md`.

## SLForge: events before and after an action · 2027.1.1-1, 2026-12-26

- SLForge plugins get events for 79 actions that only LabAPI plugins could decide about: items, doors, weapons, the warhead, waves, kicks and bans, reports, SCP-914 and the abilities of SCPs. They have LabAPI's names: `DroppingItem` can refuse or change it, `DroppedItem` tells that nobody refused it.
- They work next to the LabAPI bridge. SLForge plugins are asked first, and what they refuse the bridge does not see.

## Fixes from the Alpha 6 candidate · 2027.1.1-1, 2026-12-26

Taken from `integration/sem-alpha6-midday-candidate-20261226`, without its build, CI and test tooling:

- SCP-3114: a victim is let go when SCP-3114 leaves or changes role, and strangling is blocked from the moment the disguise drops.
- SCP-953: its grapple ends properly when it leaves.
- Items stay on a locker's drawer until it has stopped. Spectators let go of a player who cannot be watched any more. White candy's after-effects count from the right moment.
- Plugins hear the state of the gate that was pried, not of the first one of the object.
- SLForge: no error for a player without an inventory, and spawned pickups and primitives are returned without the gameplay table.

## LabAPI: Unity objects · 2027.1.1-1, 2026-12-26

- Plugins can make `GameObject`s and add components of their own to them, to players, pickups, doors and rooms. `Update`, coroutines, parents and `Destroy` work.
- Plugins can read a player's IP address, permissions and connection, run console commands and hide a player from others. The plugins AdminTools, Updater and Diagnostics load and run.
- Rooms and doors tell plugins which way they are turned.

## Less CPU for doors · 2027.1.1-1, 2026-12-26

- The server uses about a third of the CPU it did: 7 % of a core instead of 23 % when empty, 9 % instead of 23 % in a round with one bot, at 60 TPS. Each tick compared every door with every other one and searched for the rooms of all doors again, for SCP-079, even without one.

## Reports of players · 2027.1.1-1, 2026-12-26

- Reporting a player works: staff read it in the admin chat, the console logs it, and a Discord webhook gets it when `report_send_using_discord_webhook` and `report_discord_webhook_url` are set. Reports of cheaters go to Northwood, but only from a verified server.
- A listed server without `central_server.address` asks the Central Server for its IP address.
- Every console command that starts with `!` goes to the Central Server, not only `!verify`, and the answer is logged.
- LabAPI: four events for reports. The reason of a report, kick or ban can be changed.

## More LabAPI events and Harmony methods · 2027.1.1-1, 2026-12-26

- LabAPI plugins get about 100 more events: ammo, armor, candies, searching, radio, lights, attachments, generators, elevators, spawning, loadouts, kicks, bans, mutes, CASSIE and the abilities of seven SCPs. Most can be refused.
- Radio and Jailbird details, two kinds of weapon modules, and the room and size of pickups.
- Harmony patches also work on role changes, damage, doors, generators, kicks, bans and the start of CASSIE announcements.

## Clutter and culling in schematics · 2027.1.1-1, 2026-12-25

- Map editor: `Clutter`, `CullingZone` and `CullingParent` blocks of schematics work.

## The settings folder is `.config` · 2027.1.1-1, 2026-12-26

- `./slrusted.rs` and the egg keep configs, plugins, maps and logs in `.config` instead of `AppData`. An existing `AppData` is renamed at the next start or Reinstall.

## Leaving players in the log · 2027.1.1-1, 2026-12-26

- A player who leaves is logged like one who joins: `<user id> disconnected from endpoint <address>`, with the time on the server, the player count and the nickname.
- The Central Server's token key is logged when it changes, not at every refresh.

## .NET in the package · 2027.1.1-1, 2026-12-25

- `slrusted.zip` brings .NET 10 for the plugins, so the machine does not need one.
- `dotnet_root` in `slforge.toml` names the folder of the .NET to use. Without it, the installed one is used.

## Game prefabs in the map editor · 2027.1.1-1, 2026-12-25

- `mp create Prefab` places 26 pieces of the game: decorations, checkpoints, an airlock, a phone, hazards and more. It is one object for ProjectMER's `MirrorPrefab` and `GamePrefab`, whose maps and schematics load too.
- `colliders.json` has the airlock, the blast door and the phone: extract it again to place those three.

## Fixes from the integration branch · 2027.1.1-1, 2026-12-25

- An emergency release button waits until its door has stopped moving or being pried, and does nothing for a destroyed door.
- A player who joins late gets the state of SCP-953 once and in the right order.
- `ridlist` also counts rooms inside other rooms.
- A plugin command keeps its identity when it runs another command or the round changes meanwhile.

## The map editor's folder · 2027.1.1-1, 2026-12-25

- The map editor's folder is now `MapEditor`, with a README. A `ProjectMER` folder is renamed at the next start, with everything in it.
- Its page in the Server-specific settings is called "Map editor".

## Egg for game panels · 2027.1.1-1, 2026-12-25

- An egg for Pterodactyl, Pelican and Calagopus installs the server from an uploaded `slrusted.zip`, see [EGG](docs/EGG.md).
- `./slrusted.rs package` makes that ZIP, with a server that also runs on older Linux systems.
- `tools/asset-extract/make_data.py` makes the whole `data` folder in one go, logs every finished file and refuses another build of the game.
- Reinstalling with a new package downloads the game again only when `data` has to change.
- The console no longer shows SCP-173's gate and observers; the log file does.

## Firearms and pickups for LabAPI plugins · 2027.1.1-1, 2026-12-24

- LabAPI plugins can read and change a firearm's attachments, ammo, chamber, magazine and flashlight, held or not, and start a reload.
- They can list the pickups of the map, move, turn, push, lock and destroy them, and change their weight, ammo and attachments.
- SLForge plugins can do the same through `Firearm` and `Pickup`.
- The server knows the names of attachments; before, it read all of them as `None`.

## 51 more events for LabAPI plugins · 2027.1.1-1, 2026-12-24

- LabAPI plugins hear of 51 more events: weapons, thrown and dropped items, handcuffs, doors, lockers, generators, rooms, the pocket dimension, Tesla gates, SCP-914, SCP-049, waves, the warhead and more.
- They can refuse a role change, a drop, cuffing, a shot, a reload, a throw, a candy, a Tesla gate, the pocket dimension, the warhead's start and stop, a wave and the end of the round. They can change the new role and the winner.
- Plugins built on `CustomEventsHandler` load, and say which of their events the bridge lacks.
- SLForge plugins can decide the same through thirteen new `DecisionKinds`.

## Screens, hints and more events for LabAPI plugins · 2027.1.1-1, 2026-12-24

- LabAPI plugins can build whole DisplayKit screens of boxes and texts with all styles, for chosen players, and send hints. `UsefulHints` 2.0.0 works.
- They hear, and may refuse, when a player picks up an item, takes another in hand or becomes a target of SCP-096, and when a grenade goes off. They hear of respawned waves.
- SLForge plugins can do the same through `Player.TryOpenScreen`, `Player.TrySendHint` and four new `DecisionKinds`.

## Health commands and roles that one player sees · 2027.1.1-1, 2026-12-24

- `hp` and `sethp` can set more health than the role's maximum, from Remote Admin and the console; before, the server cut it to the maximum. Healing still stops there.
- The server console runs Remote Admin commands without the slash too, when it has no command of that name.
- Plugins can show a player with another role to chosen players only: SLForge's `Player.TrySetFakeRoleFor` and LabAPI's `RoleSyncEvent`. The disguise of `BetterCoin` works.

## Items, doors and grenades for LabAPI plugins · 2027.1.1-1, 2026-12-24

- LabAPI plugins can change items, ammo, scale and doors, turn off lights, and create pickups, live grenades, an open SCP-244 and SCP-173's puddle. They hear when a player spawns. `BetterCoin` works, apart from its Remote Admin menu.
- SLForge plugins can do the same, and find doors by name. A player's scale may be negative, which mirrors the player.

## Damage, deaths, effects and items for LabAPI plugins · 2027.1.1-1, 2026-12-24

- LabAPI plugins can change or stop damage, stop a death, change effects, and refuse using an item or flipping a coin. They can also give and end effects and set stamina. `ScpItemBuffs` works.
- SLForge plugins can do the same through `Decisions.TrySetJudge`, and read and set stamina through `Stats`.

## Dummies for plugins and repeated ids in maps · 2027.1.1-1, 2026-12-24

- Plugins hear of dummies: SLForge's events no longer refuse them, `Players.Dummies` lists them, and LabAPI's `Player.List` contains them as in the game.
- The map editor keeps every object of a map file that uses one id in several sections. The later ones get a new id, such as `one_2`; before, only one of them stayed.

## Harmony patches for LabAPI plugins · 2027.1.1-1, 2026-12-24

- LabAPI plugins can use Harmony. So far one method of the game can really be changed: what a role change does to a player's effects. `EffectKeeper` works; the console names patches that can have no effect.
- SLForge plugins can decide the same through `DecisionKinds.RoleEffects`, and change an effect's intensity without its duration.

## Doors, hits and escapes for LabAPI plugins · 2027.1.1-1, 2026-12-24

- LabAPI plugins hear of hits, deaths, escapes, round ends and the use of doors, lockers, generators and the warhead button, and can decide about that use and about escapes. `RemoteKeycard`, `CuffedEscapeSwap`, `DamageNumbers` and `Stats` load.
- SLForge plugins can do the same through `Decisions`, and texts on a player's screen take a color, scale and left margin.

## First LabAPI plugins · 2027.1.1-1, 2026-12-24

- A SLForge plugin in `slforge/labapi` loads LabAPI plugins from `LabAPI/plugins`. Simple ones run; the console names what the others still lack. Harmony patches do not work yet.
- SLForge plugins can write to a player's console, show texts on a player's screen, see whom a player spectates and register a command object themselves.
- A plugin that sets a player's fog no longer drops the player's map editor selection and tool gun.

## Scanner for LabAPI plugins · 2027.1.1-1, 2026-12-24

- `slforge/labapi` has a tool that reads LabAPI plugins without running them and lists what they need from the game: members, events, patches and commands. It is the first step towards loading such plugins, which does not work yet.

## Buttons, triggers and animations in schematics · 2027.1.1-1, 2026-12-24

- Buttons and triggers of ProjectMER schematics run their actions: Remote Admin commands, animations, changes to other blocks and doors, and removing blocks. `config.yml` can turn this off and lists the commands that are never run.
- Schematics exported from Unity 6 play their animations.

## Parts of the server in the log · 2027.1.1-1, 2026-12-24

- Lines of the server name its part: `[Server.Auth]`, `[Server.Network]`, `[Server.Players]`, `[Server.Map]` or `[Server.Config]`. Starting and stopping stay `[Server]`.

## Merge of integration/sem-final-fdd-verified-20261224 · 2027.1.1-1, 2026-12-24

- Brings the PB2 gameplay corrections, SLForge NextGen, the plugin templates and the release pipeline. Its .NET projects and packaging now target .NET 10 as well. The SCP-953 terminal physics stays removed.

## Supported game version · 2027.1.1-1, 2026-12-24

- The server says at start which version of SCP:SL it supports. The version is the full one of the current game, 15.0.0-public-beta-2-78f82a89, also in `buildinfo` and the server logs.

## Plugins from ZIP archives · 2027.1.1-1, 2026-12-24

- SLForge loads a C# plugin straight from a ZIP archive in `plugins/<port>` or `plugins/global`, also with `slforge reload`. Other archives, such as `.rar` and `.7z`, get a warning that asks for `.zip`.

## Who joins and leaves · 2027.1.1-1, 2026-12-24

- A player who joins gets the original server's three lines: preauthenticated, authenticated (with the player ID and token serial number) and the nickname. One line says who left: nickname, user ID, IP address, time played and the number of players. Rejected connections say why. The technical lines about connections are only in the log file.

## Smaller test builds · 2027.1.1-1, 2026-12-23

- Debug and test builds keep only line numbers as debug info and no incremental files, and `./slrusted.rs clean` deletes them without touching the release server.

## Dragged map objects leave no copies · 2027.1.1-1, 2026-12-23

- Moving a door, generator, tesla gate, locker or workstation no longer leaves copies on the client. It was built anew under its old net id, which the client then forgot; now it gets a new one at each step, as in ProjectMER.

## SCP-953 grapple as in the current game · 2027.1.1-1, 2026-12-23

- The game no longer simulates a grappled victim's body, so the server's copy of that physics and its missing data file are gone, and with them the warning at start.
- Players who join later are told about finished grapples, in the message layout of the current game.

## Quieter console · 2027.1.1-1, 2026-12-23

- A terminal shows only what an operator needs, with a short time and stronger colours. Every line goes to `ServerLogs/<port>/Console <start>.txt`; LocalAdmin and a redirected stdout still get all of them.
- Every line has a level after the time, `INFO`, `WARN`, `ERROR` or `DEBUG` (file only), and the part of the server it comes from: `[Server]`, `[MapEditor]`, `[SLForge]`, or a plugin's own name. The name follows from the code that logs, so messages no longer carry one by hand. Crates log with the `log` macros.
- What C# plugins print goes through the same log and into its file.
- The server says how long it took to start.
- `./slrusted.rs` (rust-script) builds and starts the server: `build`, `build-run` and `run`, with `--release` or `--debug`.

## Cheaper map editor blocks · 2027.1.1-1, 2026-12-23

- Blocks of a map are static for clients while they stand still, so a game client no longer updates each of them in every frame. They stop being static while they are moved.
- The server only looks at objects that changed when it sends updates: 20,000 standing blocks at 120 TPS cost about 2 % of a core instead of 13 %.

## Map editor player blocker · 2027.1.1-1, 2026-12-23

- `PlayerBlocker`, in maps and schematics: an invisible wall that only chosen roles walk through. Shots and items can be let through or stopped separately.

## Map editor config · 2027.1.1-1, 2026-12-23

- `ProjectMER/config.yml` has ProjectMER's options: reloading changed map files, world coordinates, compatibility with the original plugin, actions for decontamination and the warhead, and `console:` commands in actions. Options an existing file lacks are added to it.

## Map editor lockers and workstations · 2027.1.1-1, 2026-12-23

- `mp create Locker` places any of ProjectMER's 17 lockers and `mp create Workstation` a workstation, in maps and in schematics. `mp modify loot` and `mp modify chambers` set what a locker holds, how likely, and who opens it.

## Central Server key retry · 2027.1.1-1, 2026-12-23

- After a failed download of the Central Server key the server tries again after 30 seconds; it waited 60. Without a cached key nobody can sign in until then. The unused 14.2.9 server directory code is removed.

## More player actions for SLForge plugins · 2027.1.1-1, 2026-12-23

- `Player.TryExplode`, `TryKill(reason)`, `TrySetFakeRole` / `TryResetFakeRole`, `TrySetGhost` and `IsGhost`. The game table's fingerprint changed: update the server, host and SDK together. Tried with a bot on an isolated server; not yet confirmed in the original client.
- Plugin commands appear in the Remote Admin suggestions with their description, aliases and, for `IUsageProvider` commands, arguments. A player gets the list when the panel first opens, so a reloaded plugin's new commands show after reconnecting.
- SLForge starts with a relative `-appdatapath`, such as `-appdatapath AppData`. It refused the path and loaded no plugins.
- A plugin that sets a role in its own callback no longer logs `BeforeRoleChange: invalid managed response`. As before, plugins are not asked about such a change.

## LabAPI-style commands in SLForge plugins · 2027.1.1-1, 2026-12-23

- Plugins write commands as in LabAPI and EXILED: `ICommand` classes with `[CommandHandler]`, `ParentCommand` and `sender.CheckPermission`. See `slforge/README.md`.
- Plugin commands can use the live game while they run and answer the sender at once. Refusals and failures are shown as errors. Update the server, host and SDK together.

## SLForge on .NET 10 · 2027.1.1-1, 2026-12-23

- The managed host, SDK, plugins and tools target .NET 10; .NET 8 is out of support. Servers with C# plugins need the .NET 10 runtime and its `nethost`. Checked on native Linux only: SDK assertions, an installed host and the litenet, preauth and crypto interop tests.

## Accounts in SLForge plugins · 2027.1.1-1, 2026-12-23

- `player.UserId` gives C# plugins the authenticated account, or null before authentication and in offline mode. The game table's fingerprint changed: update the server, host and SDK together and rebuild plugins.

## Soft restart brings the server back · 2027.1.1-1, 2026-12-23

- `softrestart` (`sr`), and `restartnextround` after its round, start the server again in the same console instead of ending it. Under LocalAdmin the process still exits and LocalAdmin starts it, as in the game.
- Players told to reconnect are no longer disconnected in the same moment, which could end their automatic reconnect. They wait as long as the server took to start instead of always 25 seconds. The same applies to `stopnextround <port>`. The owner confirmed `sr` in the original client: it returned by itself.

## SCP-079 cameras, generators and Tesla gates in the map editor · 2027.1.1-1, 2026-12-23

- `mp create Scp079Camera`, `Generator` and `TeslaGate`, their map sections and schematic blocks. SCP-079 can use the cameras and returns to its default one when its camera is removed; generators can be operated and count toward recontainment; Tesla gates trigger at their own ranges. Requires extracting `colliders.json` again. Not yet confirmed in the original client.

## Doors in the map editor, garage doors · 2027.1.1-1, 2026-12-23

- `mp create Door`, `doors` in maps and door blocks in schematics: all twelve of ProjectMER's door types with permissions, lock and initial state. They block, open, break and can be moved and resized. Requires extracting `colliders.json` again.
- Garage doors stop blocking players once open. They have no animation clip, so the server did not know their panels move; the extractor now takes the motion from the game's roller settings. Requires extracting `identities.json` again. Neither is confirmed in the original client yet.

## Editor HUD position and Remote Admin members · 2027.1.1-1, 2026-12-22

- The map editor HUD fills the screen again: its card sits below the noclip hints and its status line at the bottom, instead of everything at the top edge. Not yet confirmed in the original client.
- A member line in `config_remoteadmin.txt` that is commented out, badly indented or outside `Members` is reported in the console instead of silently giving no role, and the default file explains how to write one.

## Large schematics no longer slow the server · 2027.1.1-1, 2026-12-22

- Physics queries skip distant toys in groups instead of testing each one. With 12,204 primitives and one bot a tick took 23–33 ms at worst percentiles and now takes about 4 ms, close to an empty map's 3.5 ms.

## Triangles and model import · 2027.1.1-1, 2026-12-22

- 15.0's `Cone`, `Triangle`, `TriangleSolid`, `Triangle90` and `Triangle90Solid` primitives work in schematics, maps, `spawntoy` and the primitive spawner settings, with collision from the game's meshes. Requires extracting `colliders.json` again.
- `mp objimport` turns a Wavefront `.obj` mesh into a schematic of quads and triangles, with one `Quad` per rectangle, Blender's colours and opacity, and concave faces.
- `tools/model-convert` converts other model formats for it, keeping texture and vertex colours per face.

## Map editor: Tool Gun, HUD and editing · 2027.1.1-1, 2026-12-22

- `mp toolgun` gives ProjectMER's Tool Gun with its HUD, schematic list and key binds. New commands: `select`, `position`, `rotation`, `scale`, `modify`, `undo`, `redo`, `copy`, `paste`, `snap`, `align`, `indicators`, `diff`, `merge`.
- Map teleports and player spawnpoints work. Lights, spawnpoints and other invisible objects have indicators.
- The editor's formats and state moved to their own crate, `sl-map-editor`.

## Console colours · 2027.1.1-1, 2026-12-22

- Console lines are coloured by meaning with the game's `ConsoleColor`s: green when ready or a player joins, red for errors, yellow for warnings, dark cyan for shutdown and restarts, cyan for connections and the Central Server, dark gray for details. Remote Admin replies on the console are green or red by result. LocalAdmin receives the same colours; timestamps are dimmed on a terminal. Colours are off when stdout is not a terminal or `NO_COLOR` is set.
- Control characters in logged text (such as nicknames) no longer reach the terminal.

## Built-in map editor · 2027.1.1-1, 2026-12-22

- Port of ProjectMER as a server feature: `mp list/load/unload/create/delete/save`, its schematic and map files, and round actions in `ProjectMER/config.yml`. Primitives, lights, texts, interactables, waypoints, capybaras, shooting targets, item spawnpoints and schematics are supported; see [Map editor](docs/MAP-EDITOR.md) for what is not.
- Spawning any admin toy no longer copies the whole game schema (0.22 ms per toy; 128 toys now take about 0.6 ms). Many toys can be removed in one collision rebuild.

## Graceful shutdown · 2027.1.1-1, 2026-12-22

- Nested room objects (Class-D cell doors, elevator doors, breakable glass and every other room identity) now spawn with their local pose and scale under their room, like the original 15.0 server. 15.0's `StaticBaker` no longer reparents them, so the world pose sent before placed them outside the room (invisible on the client while the server still blocked the doorway). Checked against a spawn dump of the original dedicated server (seed 4242): position, rotation and scale of all 458 nested objects match.
- `quit`, SIGINT/SIGTERM and `StopNextRound` now send every client a transport Disconnect after the `RoundRestart` message, like `LiteNetLib4MirrorTransport.ServerStop` (`LiteNetManager.Stop(sendDisconnectMessages: true)`). Clients no longer see their ping climb and time out when the server stops. Covered by a unit test of `MirrorServer::disconnect_all`; original-client confirmation is pending.
- Gate B landmark check no longer compares a fixed `resources.assets:NNNN` prefab path (it changes with every game build); platform and bridge must share one prefab root. The startup log now names the Unity version the world data was extracted from.

## SLForge alpha current-contract cleanup · 2027.1.1-1, 2026-12-21

- Make the public C# event surface typed-only: subscribe through `Events.*`, including grouped `Events.ItemUse.*` / `Events.Reload.*`. Removed virtual `On<Event>` hooks, `Legacy*` delegates/properties, `Bind*Legacy`, `PluginNotifications`, generic `Events.Subscribe<T>` and flat `ItemUse*`/`Reload*` forwarders. Both hosts dispatch typed subscribers only; staged Before* rollback and sticky-cancel rules are preserved ([breaking cleanup](docs/SLFORGE-BREAKING-CLEANUP.md)).
- Require plugin manifest `apiVersion: 2` and advance the SDK assembly generation to `2.0.0.0`. Host, Loader, Packages and ManifestTool refuse `apiVersion: 1` with a clear recompile diagnostic; rebuild SDK, host and plugins together. Named remains the functional/performance reference host with the same manifest version ([current contract](docs/SLFORGE-CURRENT.md)).
- Remove `slforge/compatibility/**`, legacy notification/migration tests, old-ABI/Named-shim fixtures and old-provider/historical-prefix test arms; converted witnesses and examples use typed subscriptions and one typed trace row per fact. Greenfield events and commands stay cohort-flag gated, and Named-only mutating gameplay APIs are not yet Greenfield-provided. Managed compile/smoke passed (SDK.Tests 1002 assertions, Host.LoaderContracts 15 PASS including explicit `apiVersion: 1` refusal, Host.GameContracts PASS). On final verified commit `d7546cf5` (production code identical to `122b49ea`), Windows and Linux verification passed: 12/12 installed arms plus managed boundary, Handcuff 4/4 typed-only arms, Outcome named/green, 20/20 Linux current-contract cases, and ordinary Greenfield/Named Linux restart; see `docs/SLFORGE-CURRENT.md` for exact evidence. Broader route regression, performance parity and Named cutover remain outside this entry.

## Custom World infrastructure · 2027.1.1-1, 2026-12-14

- Opt-in `generation = "disabled"`: sends the verified `SeedSynchronizer` generation-disabled seed (−1), builds no vanilla facility, and requires operator `custom-spawnpoints.json`. Vanilla mode unchanged.
- Physics-only colliders with no replicated object (Rust SDK + Session), `overlap_box`/`check_box`, sampled capsule cast/overlap queries with batch equivalents, and trigger reporting on hits/overlaps.
- Custom zones with per-player forced fog (`FogControl`), batch primitive spawning for public and private visuals, and a harness-level demo custom map. Server-controllable falling snow was investigated and does not exist on the stock client; only fog is controllable (see [Custom World](docs/CUSTOM-WORLD.md)).
- C# facades (`Environment`, `Visuals`, `PhysicsBodies`) on the existing ABI; C# zones and no-NetObject physics colliders await appended WorldApiV1 slots.

## Alpha 5 · Windows x64 release candidate 36a42348 · 14 December 2026

- Recorded all five corrected regressions in the strict workspace log. The paired capture matched 582/582 map objects with 713 identical components; 45 known component differences remain excluded.
- Cargo reported 2,402 ok, 0 failed and 9 ignored. Fourteen `ok` results returned early. The [release candidate guide](docs/archive/pb1/RELEASE-CANDIDATE.md) identifies each skip, the missing fixture or scenario, the tested executable and its SHA-256.
- Both offline SLForge modes started and exited cleanly. Multiplayer passed 92/92 steps three times on seed 424242 (276/276 total). This is a local candidate; original-client acceptance is still pending.

## Alpha 5 · Dedicated 15.0 Public Beta 1 reference update

- Match the Surface panel's local spawn position and initialize the emergency generator countdown from its extracted activation duration. Strict map comparison now requires paired captures from the same Dedicated version.
- Check the primary NTF wave immediately before and at the 14.1-second animation deadline. Keep the guard inventory and keycard assertions.
- Refresh the private seed 12345 layout and player snapshots from Dedicated 0b66881b. The release adds Rappelling to the initial effect list and a helicopter sequence to Surface identities. The captures stay outside Git.

## Alpha 5 unified candidate · local only

- Merged December server sync, gameplay parity and SLForge ABI 22. RoundStarted fires once after assignment and reports PlayersSpawned. The optional eight-word interest sink preserves the ABI 22 family gates.
- Flush pending item events on disconnect death before inventory teardown. A regression checks one notification for the dropped medkit across cleanup and the next tick.

## Alpha 5 overnight gameplay parity — unpublished, 2026-12-14

- Firearms: buckshot `MaxHits` damage divisor/per-target cap and miss-sized hitmarker, 7f airborne inaccuracy penalty, Disruptor rapid handler and single-shot final-count divisor, A7 forward-sphere burn with duration cap, SCP-127 `Scp127Bullets` death translation, random map-pickup attachment codes, SCP-item category limit 2, Disruptor/MicroHID unconditional dropping, and no chamber double-count for SCP-914 revolver ammo.
- SCPs: SCP-049-2 bloodlust constants (0.3 s / 0.125 / 0.25 per tick), SCP-049 sense duration clear and unconditional `TargetNull` resurrection error, SCP-079 zero spawn aux plus warhead signal-loss/Surface-camera forcing and conditional warhead immunity, SCP-939 claw cooldown 0.72 s, SCP-953 grapple disguise fallback (last same-team, then random role disguise).
- Server behaviour: AFK manager with kick message and immunity, lethal disconnect damage behind `disconnect_drop`, intercom timing config, `914_mode` and YAML `pd_exit_count` wiring, vanilla spawn-protection defaults (enabled, prevent-all, 12 s), warhead wave timers capped at 60 s for nearly-ready waves, BarbedWire pulse, Decontaminating Cassie override, `ScpReviveBlockMessage` handling, and `DoorPermissionFlags.All` corrected to `0x7FF`.
## SLForge SDK stabilization (unpublished, 2026-12-14)

- Keep ABI 22 and public signatures; avoid unused damage snapshots on an empty native bus and redundant stack materialization in optimized handlers.
- Share immutable identity fields and use borrowed lookup in the warmed timing sink. Keep generation, owner, validation, cancellation and rollback checks.
- Add [comparative fanout measurements and caveats](docs/archive/slforge/SLFORGE-DAMAGE-MEASUREMENTS.md) and a [proposal for generated service wrappers](docs/archive/slforge/SLFORGE-NATIVE-WRAPPER-PLAN.md). No runtime migration.

## SLForge public SDK · 2027.1.1-1, 2026-12-14

- Add [C# and Rust examples](slforge/README.md) for joins, staged damage decisions, per-item state, stacked effects, permission-gated commands and map interactions. The Rust host explicitly opts in; no dynamic Rust loader is introduced.
- Keep gameplay in the existing server registries. Capture custom-item state before consumption; reuse definitions but not instances across round replacement. Reject stale unregister requests.
- **Rebuild the server, managed host, SDK and plugins together.** Managed ABI 22 changes damage and completed-use payloads and the unregister signature. Plugin manifest `apiVersion` remains 1.

## SLForge Custom Effects · 2027.1.1-1, 2026-12-14

- Add server-side, independently timed custom effects for Rust modules and C# plugins, with cancellable application, periodic healing, per-instance state and generation-checked cleanup. Managed ABI 21 requires rebuilding SDK and host together.
- Exercise real custom-item use, ticking, cancellation, reload, restart and unload via the gameplay fixtures. No client schema extension.

## Alpha 5 December beta sync — unpublished

- Schedule primary NTF rappelling from the extracted helicopter rig and send deployment and cleanup RPCs. Wait for the last dummy before departure.
- Apply the updated SCP-953 selection weight while preserving the availability check.
- Report empty collision assets separately from failed decodes.

## Alpha 5 integration — unpublished, 2026-12-13

- Integrate gameplay, SLForge and concurrency with the Phase 2 movement, elevator, observer, ChaosCar and grapple changes.
- Preserve both replication visibility checks and defer managed work until physics is ready. Refuse missing or incomplete mandatory geometry.
- Check the loaded SDK table prefixes before starting the host. Preserve append-only extensions and reject reordered slots, even at equal size.
- Apply gameplay model offsets and SCP-096 capsule scaling to SLForge queries. Honor cancelled role changes during escape, resurrection and flock spawning.
- Send the departed simulator to a newly ready observer before the next tick. Exact native frozen-pose parity is still blocked.

## Unreleased — documentation consolidation, 2026-12-12

- Consolidate the active documentation around STATUS, PLAN, original-client QA, architecture, operations and SLForge. Preserve dated reports in a separate private history archive and retain original source-linked reference paths.
- Correct stale claims that the 15.0 server stage is complete; distinguish candidates, isolated evidence, missing fixtures and original-client QA.
- No gameplay, configuration, protocol, tests, build version or release artifact changes. The supplied snapshot's Cargo version remains `0.1.0-alpha.4`.

## Alpha 5 — 15.0 migration (unpublished; Phase 2 open)

- Assembly layout/extractors, regenerated 15.0 schema/world, version gates and wire adaptations; local transport/auth interop.
- New Surface rooms/seasonal content, elevator and door changes, two-range radio, role flags including ShowIntroScreen, SCP-953 and ChaosCar server modules.
- Isolated integration reports cover Gate A, passenger movement, SCP-173 viewer lifecycle, ChaosCar 13-byte settings, active grapple observer state and per-schema smoke/test updates.
- Native locker curve regression passed on 600 frames; strict seasonal fixture correction. SCP-018 divergence, terminal SCP-953 late join, missing Oracle records, full strict workspace, Linux and client acceptance remain open. See [STATUS](STATUS.md) for exact evidence and SHA boundaries.

## Alpha 4 — 14.2.9 local candidate (unpublished)

- Animated locker colliders, pickup waypoint bindings, wake/revalidation and online late-join ordering.
- Ordinary drop frame velocity, pitch, free-fall displacement, angular cap and sleep; SCP-018 local contact/sweep improvements. Final client retake and continuous trajectory parity not established.

## Alpha 3 — 2026-12-05, private pre-release `alpha3-pre`

- SCP-127 pickup greeting, draw and ammunition; shotgun reload/pump transition; Logicer empty reload; movement/door curves and stationary ragdoll stale velocity.
- Windows and Linux x86_64 packages; owner accepted selected earlier builds. Final shotgun transition not independently accepted here.

## Alpha 2

- Configuration bootstrap/reload, BOM and precedence, managed plugin scopes/dependencies and settings creation; gameplay/protocol/physics stabilization and private fixture tests.

## Alpha 1

- Initial integrated 14.2.9 candidate: gameplay, physics, security, version reporting, graceful shutdown, Windows/Linux packaging and recorded parity limitations.

Historical release reports are preserved outside the active docs. See [History](docs/HISTORY.md).
