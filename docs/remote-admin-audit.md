# Remote Admin command audit — SCP:SL 14.2.9

Sources checked for this audit (never from memory):

- `Assembly-CSharp.dll` of the installed 14.2.9 Dedicated Server
  (`C:\Program Files (x86)\Steam\steamapps\common\SCP Secret Laboratory Dedicated Server`),
  decompiled with `ilspycmd` into a git-ignored temp folder. Every command class below was read
  from that decompilation (`CommandSystem.Commands.*`, `RemoteAdmin`, `Respawning`,
  `Interactables.Interobjects`, `CustomPlayerEffects`, `Cassie`, `NetworkManagerUtils.Dummies`).
- `CommandSystem.Core.dll` (`CommandSystem.CommandHandler`) for name/alias resolution order.
- The extracted Unity project `D:\SCP14\SCPSL-Unity` for serialized prefab fields
  (`_ignoreRemoteAdmin`, `_ignoreLockdowns`, dummy doors, blast doors).
- `data/schema/schema.json` (message ids, SyncVars, enums) and `data/world/*.json`
  (identities, colliders, elevators, items, and the new `cassie.json`).
- Existing SLRusted code at the base commit `152e9a8`
  (`crates/sl-game/src/admin/**`, `crates/sl-admin`, `crates/slrusted/src/main.rs`).

Resolution rules that shape this audit (`CommandSystem.CommandHandler`):

- `TryGetCommand` checks the **alias dictionary first**, then the command dictionary, both
  case-insensitive. An alias therefore shadows a later command of the same name: `version` is an
  alias of `buildinfo`, so the separate `VersionCommand` ("version") is unreachable and is **not**
  ported (registering it would also trip SLRusted's duplicate-name assertion).
- `RegisterCommand` throws on a duplicate command name or duplicate alias. SLRusted's
  `Registry::register` asserts the same, so the ported set must stay collision-free.
- Remote Admin queries arrive on the encrypted RemoteAdmin channel and require
  `ServerRoles.RemoteAdmin`; the server console (`/cmd`) runs the same handler as
  `ServerConsoleSender` (every permission, `FullPermissions = true`).
- `executeas` masks the target's permissions with the sender's (or `PermissionsHandler.FullPerm`
  for a non-player sender: server console or Query) for the duration of one command, then
  restores them. It never grants the console's `ulong.MaxValue` to a player.

Permission names are `PlayerPermissions` flags (`sl_admin::permissions::perm`). "any of" means
`Misc.CheckPermission(sender, perms[])` (union). "all of" means sequential checks.

## Legend

- **Ported** = present in Rust at the base commit and behaving like the original.
- **Added** = implemented by this change (`feat/ra-complete`).
- **Blocked** = needs a subsystem another agent owns or that is not ported; listed, not faked.
- **Skipped** = intentionally not ported (client-only debug, seasonal, or Central Server staff).

## Complete Remote Admin registry (registration order)

| # | C# class | Command | Aliases | Permission | Source | Rust status |
|---|---|---|---|---|---|---|
| 1 | QueryCommand | query | – | ServerConsoleCommands | RA+console | Blocked (Query server is agent #10) |
| 2 | CassieClear | clearcassie | cassieclear | Announcer | RA+console | Ported; queue clear added |
| 3 | AudioPoolDebug | audiopooldebug | audiopoolingdebug | none | RA+console+client | Skipped (Unity audio pool is client-side) |
| 4 | BuildInfoCommand | buildinfo | v, ver, version | none | RA+console | Ported |
| 5 | ConfigCommand | config | cfg | per-subcommand | RA+console | `reload`/`path`/`value` ported; `open` is not registered |
| 6 | ContactCommand | contact | – | RA access | RA+client | Ported |
| 7 | EchoCommand | echo | – | RA access | RA+console+client | Ported (hidden) |
| 8 | ForceStartCommand | forcestart | fs, rs, start, roundstart | RoundEvents | RA+console | Ported |
| 9 | GlobalTagCommand | globaltag | gtag, gtg, gt | in-game | RA+client | Ported (no global badge) |
| 10 | HelloCommand | hello | – | none | RA+console+client | Ported |
| 11 | HelpCommand | help | – | none | RA+console+client | Ported |
| 12 | HideTagCommand | hidetag | htag, ht | in-game | RA+client | Ported |
| 13 | NextRoundCommand | nextround | nr | ServerConsoleCommands | RA+console | Ported |
| 14 | NoopCommand | noop | – | none | RA+console+client | Ported (hidden) |
| 15 | PermCommand | perm | – | none | RA+console | Ported |
| 16 | PlayersCommand | players | pl, list | PlayerSensitiveDataAccess | RA+console | Ported; dummies excluded |
| 17 | QuitCommand | quit | exit, stop | ServerConsoleCommands (+`-y` for players) | RA+console | Ported |
| 18 | RedirectCommand | redirect | rstop, rexit, rquit | ServerConsoleCommands | RA+console | Ported (through the restart machinery; set `requests.redirect_port`) |
| 19 | RefreshCommandsCommand | refreshcommands | – | ServerConsoleCommands | RA+console | Ported |
| 20 | RestartNextRoundCommand | restartnextround | rnr | ServerConsoleCommands | RA+console | Ported |
| 21 | RidListCommand | ridlist | rids | none | RA+console | Ported |
| 22 | ShowTagCommand | showtag | tag, stag, st, sh | in-game | RA+client | Ported |
| 23 | SoftRestartCommand | softrestart | srestart, sr | ServerConsoleCommands | RA+console | Ported |
| 24 | Shared.SrvCfgCommand | srvcfg | – | none (extended view needs ServerConsoleCommands/ServerConfigs) | RA+client | Ported |
| 25 | StopNextRoundCommand | stopnextround | snr | ServerConsoleCommands | RA+console | Ported |
| 26 | SubscribeCommand | subscribe | sub | ServerLogLiveFeed (+ServerConsoleCommands for console feed) | RA+console | Ported (RA players and Query clients receive live console/log feeds) |
| 27 | TpsCommand | tps | – | none | RA+console | Ported |
| 28 | UnsubscribeCommand | unsubscribe | unsub | none | RA+console | Ported (live feed subscriptions are dropped on disconnect) |
| 29 | UptimeRoundsCommand | uptime | rounds | none | RA+console | Ported |
| 30 | BanCommand | ban | – | any banning (kick) / length permission | RA+console | Ported |
| 31 | GbanKickCommand | gban-kick | – | RemoteAdminGlobalAccess (staff) | RA | Skipped (Central Server staff) |
| 32 | OfflineBanCommand | offlineban | oban | any banning / length permission | RA+console | Ported |
| 33 | UnbanCommand | unban | pardon | LongTermBanning | RA+console | Ported |
| 34 | BringCommand | bring | – | PlayersManagement, in-game alive | RA | Ported |
| 35 | BypassCommand | bypass | bm | FacilityManagement | RA | Ported |
| 36 | CassieAdvancedCommand | cassieadvanced | – | Announcer | RA | Ported; queued |
| 37 | CassieCommand | cassie | – | Announcer | RA | Ported; queued |
| 38 | CassieSilentCommand | cassie_silent | cassie_silentnoise, cassie_sn, cassie_sl | Announcer | RA | Ported; queued |
| 39 | CassieWordsCommand | cassiewords | – | none | RA | Added |
| 40 | ChangeColorCommand | changecolor | changec, ccolor | FacilityManagement, in-game alive | RA | Ported |
| 41 | ChangeCustomPlayerInfoCommand | custominfo | customi, cinfo | PlayersManagement | RA | Added |
| 42 | ChangeNameCommand | setname | setnickname, setnick | PlayersManagement | RA | Added |
| 43 | ClearEffectsCommand | cleareffects | cfx, clearfx | Effects | RA | Ported |
| 44 | DangerCommand | danger | – | Effects | RA | Ported |
| 45 | DestroyToyCommand | destroytoy | – | FacilityManagement | RA | Ported |
| 46 | DisarmCommand | disarm | da | PlayersManagement | RA | Added |
| 47 | DisplayNameCommand | name | nickname, nick | PlayersManagement | RA | Added |
| 48 | EffectCommand | effect | pfx | Effects | RA | Ported; AllowEnabling gate added |
| 49 | ElevatorCommand | elevator | lift, elev, el, lt | FacilityManagement (list/lock/send/unlock), PlayersManagement (teleport) | RA | Ported |
| 50 | ExecuteAsCommand | executeas | runas | ExecuteAs | RA | Ported; security tests added |
| 51 | ExternalLookupCommand | externallookup | – | any of 8 view/manage perms, in-game | RA (hidden) | Blocked (asks the Central Server) |
| 52 | ForceAttachmentsCommand | forceattachments | forceatt | PlayersManagement, in-game | RA | Ported |
| 53 | ForceRoleCommand | forcerole | fc, fr, forceclass | Forceclass* / Overwatch | RA | Ported |
| 54 | FriendlyFireDetectorCommand | friendlyfiredetector | tk, tkd, teamkilldetector, ffd | PlayersManagement | RA | Ported (`status`/`pause`/`unpause`, per-player counters; webhook reports are not sent) |
| 55 | GiveLoadoutCommand | giveloadout | sendloadout, giveinventory, grantloadout | GivingItems, round started | RA | Added |
| 56 | GodCommand | god | – | PlayersManagement | RA | Ported |
| 57 | GotoCommand | goto | – | PlayersManagement, in-game alive | RA | Ported |
| 58 | HealCommand | heal | – | PlayersManagement | RA | Ported |
| 59 | AddCandyCommand | addcandy | candy, trickortreat | GivingItems | RA | Ported |
| 60 | PlayerInventoryCommand | playerinventory | playerinv, pinv, pinventory | PlayersManagement | RA | Ported |
| 61 | StripCommand | strip | clear | PlayersManagement | RA | Ported |
| 62 | KeyCommand | enkey | – | all of ServerConsoleCommands, PermissionsManagement, PlayerSensitiveDataAccess, ServerConfigs; `enable_crypto_debug` | RA (hidden) | Added (disabled by default) |
| 63 | KillCommand | kill | – | PlayersManagement | RA | Ported |
| 64 | LobbyLockCommand | lobbylock | ll, llock | RoundEvents, lobby only | RA | Ported |
| 65 | IntercomResetCommand | intercom-reset | icomreset, ir | any of RoundEvents, FacilityManagement, PlayersManagement | RA | Ported |
| 66 | IntercomSpeakCommand | icom | speak | Broadcasting | RA | Ported |
| 67 | IntercomTimeoutCommand | intercom-timeout | icomstop, icomtimeout, it | any of 6 kick/ban/event perms | RA | Ported |
| 68 | NoclipCommand | noclip | n, nc | Noclip | RA | Ported |
| 69 | OverchargeCommand | overcharge | ocharge, flicker, blackout | RoundEvents | RA | Ported |
| 70 | OverwatchCommand | overwatch | ovr | Overwatch | RA | Ported |
| 71 | PermissionsManagementCommand | permissionsmanagement | pm | PermissionsManagement | RA | Ported |
| 72 | PingCommand | ping | – | none (self) / PlayersManagement (other) | RA | Ported |
| 73 | PocketDimensionDebug | pddebug | 106debug | RoundEvents | RA | Ported |
| 74 | RAConfigCommand | setconfig | sc | ServerConfigs | RA | Ported (five options, see the notes) |
| 75 | RconCommand | remoteconsole | remoteconsole, rcon, sudo | ServerConsoleCommands | RA | Ported (`!` central commands refused) |
| 76 | ReleaseCommand | release | free | PlayersManagement | RA | Added |
| 77 | ReloadConfigCommand | reloadconfig | rc | ServerConfigs | RA | Ported |
| 78 | WaveCommand | wave | wv | RespawnEvents | RA | Ported (`debug`, `forcepause`, `list`, `set`, `spawn <wave> true` uses the immediate spawn path) |
| 79 | RoomTPCommand | roomtp | rtp, ridtp | PlayersManagement, in-game | RA | Ported |
| 80 | RoundLockCommand | roundlock | rl, rlock | RoundEvents | RA | Ported |
| 81 | RoundTimeCommand | roundtime | rtime, rt | none | RA | Ported |
| 82 | ScaleCommand | scalechange | changescale | none (original has no permission check) | RA | Added |
| 83 | AddExperienceCommand | addexperience | addexp, add079exp, addxp | PlayersManagement | RA | Ported |
| 84 | SetExperienceCommand | setexperience | setexp, set079exp, setxp, exp | PlayersManagement | RA | Ported |
| 85 | SetLevelCommand | setlevel | settier, level, lvl | PlayersManagement | RA | Ported |
| 86 | Scp3114HistoryCommand | scp3114history | 3114history, history3114, historyscp3114 | PlayersManagement | RA | Ported (per-round identity history) |
| 87 | SetGravityCommand | setgravity | – | none (original has no permission check) | RA | Ported |
| 88 | SetGroupCommand | setgroup | sg, setrole | SetGroup | RA | Ported |
| 89 | SetHealthCommand | hp | sethealth, sethp | PlayersManagement | RA | Ported |
| 90 | SetHiddenSpectatableCommand | setspectatable | setspectvis, hidespectator, hidespec | Vanish | RA | Ported |
| 91 | SetMaxHealthCommand | maxhp | setmaxhealth, setmaxhp | PlayersManagement | RA | Ported |
| 92 | SpawnToyCommand | spawntoy | – | FacilityManagement, in-game | RA | Ported |
| 93 | SSSExampleCommand | sssimplementationexample | sssexample | PermissionsManagement | RA | Ported |
| 94 | StareCommand | stare | – | any of ForceclassSelf, ForceclassWithoutRestrictions, in-game | RA | Ported |
| 95 | StateCommand | 096state | state096, state | any of ForceclassSelf, ForceclassWithoutRestrictions, in-game | RA | Ported |
| 96 | VersionCommand | version | – | none | RA | Skipped (shadowed by `buildinfo` alias `version`) |
| 97 | VisualizeCollidersCommand | visualizecolliders | visualisecolliders, viscols | FacilityManagement, in-game alive | RA | Not ported (the original spawns networked primitive toys for room box colliders) |
| 98 | WikiCommand | wiki | – | none | RA | Ported |
| 99 | WarheadCommand | warhead | wh | WarheadEvents | RA | Ported |
| 100 | StripdownCommand | stripdown | – | PermissionsManagement | RA+console | Blocked (reflection over live Unity objects) |
| 101 | ServerEventCommand | SERVER_EVENT | – | per-subcommand | RA | Ported |
| 102 | IntercomMuteCommand | imute | – | any of BanningUpToDay, LongTermBanning, PlayersManagement | RA | Ported |
| 103 | IntercomTextCommand | intercomtext | icomtxt | Broadcasting | RA | Ported |
| 104 | IntercomUnmuteCommand | iunmute | – | any of BanningUpToDay, LongTermBanning, PlayersManagement | RA | Ported |
| 105 | MuteCommand | mute | – | any of BanningUpToDay, LongTermBanning, PlayersManagement | RA | Ported |
| 106 | UnmuteCommand | unmute | – | any of BanningUpToDay, LongTermBanning, PlayersManagement | RA | Ported |
| 107 | CustomKeycardCommand | customkeycard | ckeycard | GivingItems | RA | Added |
| 108 | ForceEquipCommand | forceequip | fequip, forceeq | GivingItems | RA | Ported |
| 109 | GiveCommand | give | – | GivingItems | RA | Ported |
| 110 | RemoveItemCommand | removeitem | – | GivingItems | RA | Ported |
| 111 | DummiesCommand | dummies | dummy | FacilityManagement | RA | Partial (`spawn`/`destroy`/`follow`, movement, usable-item and SCP-330 candy actions, item prefab key actions; SCP role ability keys remain; see [dummy audit](dummies-audit.md)) |
| 112 | CloseDoorCommand | close | closedoor, c | FacilityManagement | RA | Ported; IgnoreRemoteAdmin filter added |
| 113 | DestroyDoorCommand | destroy | destroydoor | FacilityManagement | RA | Ported; filter added |
| 114 | DoorsListCommand | doorslist | doors, dl | FacilityManagement | RA | Ported |
| 115 | DoorTPCommand | doortp | dtp, doorteleport | PlayersManagement | RA | Ported |
| 116 | LockDoorCommand | lock | lockdoor, l | FacilityManagement | RA | Ported; filter added |
| 117 | LockdownCommand | lockdown | ld | FacilityManagement | RA | Ported; IgnoreRemoteAdmin filter added |
| 118 | OpenDoorCommand | open | opendoor, o | FacilityManagement | RA | Ported; filter added |
| 119 | RepairDoorCommand | repair | repairdoor | FacilityManagement | RA | Ported; filter added |
| 120 | UnlockDoorCommand | unlock | unlockdoor, ul | FacilityManagement | RA | Ported; filter added |
| 121 | DmsCommand | deadmanswitch | dms | WarheadEvents | RA | Ported |
| 122 | DecontaminationCommand | decontamination | decont | RoundEvents | RA | Ported |
| 123 | CleanupCommand | cleanup | – | FacilityManagement | RA | Ported |
| 124 | BroadcastCommand | broadcast | bc, alert | Broadcasting | RA | Ported |
| 125 | ClearBroadcastCommand | clearbroadcasts | cl, clearbc, bcclear, clearalert, alertclear | Broadcasting | RA | Ported |
| 126 | PlayerBroadcastCommand | playerbroadcast | pbc | Broadcasting | RA | Ported |
| 127 | LineCommand | line | debugline, drawline, drawableline, lines | per-subcommand | RA+console | Ported (server-side lines; client-only subcommands documented) |
| 128 | PocketDimensionCommand | pocketdimension | pocketdim, shadowrealm, pd | PlayersManagement, in-game, round started | RA | Ported |
| 129 | Console.RoundRestartCommand | roundrestart | rr, restart | RoundEvents | RA+console | Ported |
| 130 | GiftCommand | gift | addgift | GivingItems | RA | Skipped (Christmas/SCP-2536 seasonal) |
| 131 | TeleportTreeCommand | tptree | teleporttree | GivingItems | RA | Skipped (Christmas/SCP-2536 seasonal) |

## Game console (server) registry additions

| C# class | Command | Aliases | Permission | Rust status |
|---|---|---|---|---|
| BufferSizeCommand | buffer | bs | ServerConsoleCommands | Blocked (TcpConsole buffer introspection) |
| PrrCommand | prr | – | ServerConsoleCommands | Blocked (TcpConsole flood debug) |
| DisconnectCommand | disconnect | dc | query/client sender only | Added (returns the original refusal on console) |
| IdCommand | id | myid | none | Not registered in SLRusted; the earlier "host player id" claim was incorrect |
| AccuracyStatsCommand / AnimCullingStatsCommand / PauseCullingCommand / HttpInfoCommand / IpCommand / ReloadTranslationsCommand / Scp1509ReceivedStatusCommand | – | – | – | Skipped (client rendering/HTTP/Central Server debug) |

## Behaviour notes that the implementation must honour

- **CASSIE** (`CassieAnnouncementDispatcher`): announcements are queued, not sent immediately.
  `CassieTtsAnnouncer.TryPlay` computes the playback duration from the clip database
  (`CassieLineDatabase.AllLines`, 974 lines in 14.2.9) through seven interpreters
  (lookup, `$` modifiers, numbers, past tense, continuous, plural, degree). A background tone adds
  2.5 s; the post-announcement cooldown is 1 s (no background) or 3.1 s (background).
  `OnStartedPlaying` glitchifies the content (`CassieGlitchifier`). `ClearAll` cancels the queue and
  sends an empty custom payload. `cassiewords` lists `AllLines.ApiName`, optionally filtered by a
  case-insensitive regex.
- **Doors** (`BaseDoorCommand`): doors whose class implements `INonInteractableDoor` with
  `IgnoreRemoteAdmin == true` are skipped by every door command and by `lockdown`. In 14.2.9 that
  is `ElevatorDoor`, `DummyDoor` (blast doors), the SCP-914 chamber doors
  (`BasicNonInteractableDoor._ignoreRemoteAdmin = 1`) and the HCZ-939 dummy door. `lockdown`
  additionally respects `IgnoreLockdowns`. `destroy`/`repair` only target `IDamageableDoor`.
- **Elevators** (`ElevatorCommand`): groups are the `ElevatorGroup` enum; `lock`/`unlock` accept a
  level index, `dynamic` (lock every floor but the destination, re-applied on arrival) or all;
  `send` uses `ServerSetDestination(level, allowQueueing: true)`; `teleport` places players inside
  the chamber, at a floor door (`DoorTPCommand.EnsurePositionSafety`) or outside the destination
  door. `list` reports levels, transit state and lock state.
- **Disarm/Release** (`DisarmedPlayers`): an administrative disarm adds an entry with disarmer
  netId 0, drops everything, and is only released by `release` (or role change/disconnect); the
  auto-release distance/weapon checks skip disarmer-0 entries.
- **GiveLoadout** (`InventoryItemProvider.ServerGrantLoadout`): requires a started round and a role
  with a `StartingInventories.DefinedInventories` entry; `RoleSpawnFlags.AssignInventory` (bit 1,
  default `All`) decides whether the inventory is reset first.
- **CustomKeycard** (`CustomKeycardCommand`): the second argument is a customizable `ItemType`;
  the remaining arguments are consumed in `Details` order by each `ICustomizableDetail`
  (`CommandArguments`), with `_` standing for spaces in text fields and `Misc.TryParseColor` for
  colours.
- **Enkey** (`KeyCommand`): hidden; requires four permissions at once and
  `EncryptedChannelManager.CryptographyDebug` (`enable_crypto_debug`, default false). It prints
  ECDH keys and logs a security warning; it must stay disabled by default.
- **Rcon** (`RconCommand`): `remoteconsole`/`rcon`/`sudo`, permission ServerConsoleCommands; runs
  the line through `ServerConsole.EnterCommand` as the *original sender* (so `/` and `@` prefixes
  still work); leading `!` central-server commands are refused unless
  `allow_central_server_commands_as_ServerConsoleCommands` is set in the RA config.
- **ExecuteAs**: masks target permissions by the sender's for one command; never escalates.
- **Setconfig** (`RAConfigCommand`): `FRIENDLY_FIRE` (bool/toggle), `PLAYER_LIST_TITLE` (string),
  `PD_REFRESH_EXIT` (bool), `SPAWN_PROTECT_ENABLED` (bool/toggle), `SPAWN_PROTECT_TIME` (int);
  each refreshes `ServerConfigSynchronizer` where the original does.
- **Dummies** (`DummyUtils`): a dummy is a real player prefab on a `DummyNetworkConnection`
  (id from 65535 downwards, address 127.0.0.1, no transport). It gets the `Dummy` group
  (pumpkin badge, no permissions, required kick power 255). `players` skips dummies, while the
  RA player list marks them with a dummy icon; the RA dummy-actions feed (`$9`) lists their actions. `follow` adds a `PlayerFollower`
  (max 20 m, min 1.75 m, speed 30). `action` runs a named module action on selected dummies.
- **Scale** (`ScaleCommand`): no permission check in the original; sets
  `FpcScaleController.Scale`, broadcast as `SyncedScaleMessages.ScaleMessage` and replayed on join.
- **Spawn protection** (`SpawnProtected`): `spawn_protect_enabled` (default false),
  `spawn_protect_time` (default 8), teams default to FoundationForces + ChaosInsurgency; while
  active it cancels attacker damage and blocks enabling negative effects.
## Final integration pass (23–24.11.2026)

Ported in this pass, all with integration tests (`crates/sl-game/tests/ra_commands_more.rs`):

- **`elevator`** (`ElevatorCommand` + `ElevatorListCommand`, `ElevatorLockCommand`,
  `ElevatorUnlockCommand`, `ElevatorSendCommand`, `ElevatorTeleportCommand`): groups are the
  `ElevatorGroup` enum (`elevators::group::ALL`, names in `elevators::GROUP_NAMES`), so `list`
  prints one line per group with level count, transit state and lock state (`-1` all levels,
  `-2`/`dynamic` re-applies the admin lock on every floor but the destination). `send` uses
  `ServerSetDestination(level, allowQueueing: true)`; `teleport` places players in the chamber,
  at a floor door (through `DoorTPCommand.EnsurePositionSafety`) or outside the chamber door.
  Permissions: `FacilityManagement` for list/lock/send/unlock, `PlayersManagement` for teleport
  (the original's `ElevatorTeleportCommand` checks the latter). Every successful change writes the
  usual `Administrative`/`RemoteAdminActivity_GameChanging` log line.
- **`setconfig`** (`RAConfigCommand`): the five options of 14.2.9 only (`FRIENDLY_FIRE`,
  `PLAYER_LIST_TITLE`, `PD_REFRESH_EXIT`, `SPAWN_PROTECT_ENABLED`, `SPAWN_PROTECT_TIME`), parsed
  with `bool.TryParse` (plus the `toggle` spelling) and `int.TryParse`. The log line is written
  before the value is validated, like the original. `FRIENDLY_FIRE`/`PLAYER_LIST_TITLE` refresh
  the spawned `ServerConfigSynchronizer` (`RefreshMainBools` + `RefreshRAConfigs`' server name);
  the inventory-limit lists are left untouched because they cannot change here.
  `PD_REFRESH_EXIT` only stores `PocketDimensionTeleport.RefreshExit`, which 14.2.9 never reads.
- **`remoteconsole`** (`RconCommand`, aliases `rcon`/`sudo`): runs the line through the server
  console's own parser as the sender (`console_command_as`): `/cmd` and `@admin-chat` prefixes
  work, game-console commands run through the game-console handler, replies go back to the
  sender. A leading `!` is refused because the central server commands are not supported at all
  here (the original gated them on `allow_central_server_commands_as_ServerConsoleCommands`).
- **`stare`** (`StareCommand`): SCP-173 sets `Scp173ObserversTracker.SimulatedStare` (a fake
  observer for the duration, tracked as `simulated_targets` so the blink timer reacts), SCP-049-2
  sets `ZombieBloodlustAbility.SimulatedStare` (bloodlust sees a fake human), SCP-096 calls
  `Scp096RageCycleAbility.ServerTryEnableInput(duration)`. Other roles log and reply nothing, as
  the original's null response does.
- **`096state`** (`StateCommand`): prints `RageState` and `AbilityState` by name
  (`Docile`/`Distressed`/`Enraged`/`Calming`, `None`/`TryingNotToCry`/`Attacking`/`Charging`/
  `PryingGate`) and logs the line.
- **`scp3114history`** (`Scp3114HistoryCommand`): a per-round list of SCP-3114 instances
  (`crates/sl-game/src/scp3114_history.rs`), one per spawn, each with the identity history
  recorded at every disguise status change (ragdoll nickname + role, or "No disguise"), cleared
  when a round starts, printed with minutes/seconds ages and `GetColoredName`-style role colours.
- **`setlevel`/`addexperience`/`setexperience`**, **`redirect`**, **`ridlist`**, **`reloadconfig`**
  and **`line`** were finished in the same pass.

Still not ported, documented instead of faked:

- `visualizecolliders` creates networked primitive toys for the current room's box colliders;
  it is not ported. `audiopooldebug` depends on the Unity audio pool.
- Some dummy item actions, firearm key actions and SCP ability actions are not yet ported;
  `externallookup` asks the Central Server; `stripdown` reflects over live Unity objects.
  These are listed as blocked/unsupported in the audit table rather than returning fake data.
  `subscribe`/`unsubscribe` are now ported for RA players, Query clients and the server console.
  `friendlyfiredetector` is ported, but its optional webhook report
  (`ff_detector_*_webhook_report`, `CheaterReport`) goes to the Central Server and is not sent;
  the kill, kick, ban, admin-chat, broadcast and server-log actions all run.

## Registration-level parity pass (28.11.2026)

The full 14.2.9 registration set — **151 top-level registrations** (149 distinct names) and
**64 nested commands** — is accounted for in
[the full command matrix](commands-full-parity-matrix.md). At registration level **171** entries
are implemented, **22** are partial and **22** are deliberately absent. The missing set contains
client-only Unity diagnostics, TcpConsole internals, seasonal SCP-2536 commands, Central Server
staff calls and reflection over live Unity objects; no fictional replacements were added.
Corrections made in this pass:

- `elevator` aliases are exactly `lift`, `elev`, `el`, `lt` (not `elevators`/`lifts`).
- `executeas`/`runas` uses `PermissionsHandler.FullPerm` for console and Query senders and the
  player's own mask for player senders; it never escalates a player to `ulong.MaxValue`.
- Query handshake flags, `subscribe`/`unsubscribe` and disconnect now mutate one
  `Arc<Mutex<FeedSubscriptions>>`; console output is enqueued into the same bounded feed queue,
  and config reload rebinds the map when the Query server restarts.
- Dummy key listeners are registered lazily on the first poll of an equipped item
  (`DummyKeyEmulator.GetAction`); `$9` has no weapon keys before Equip. The observer's
  third-person item uses `Inventory.CurItem`, covered by a decode test.
- `version` stays an alias of `buildinfo` (the separate `VersionCommand` is unreachable and
  would collide); `config open` and the server-console `id` are documented gaps.

Official-client acceptance of RA commands and the encrypted Query protocol is still outstanding.
