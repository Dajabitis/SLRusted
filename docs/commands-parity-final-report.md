# Final 14.2.9 command parity report

The baseline is the audit commit `76dfaf7`. "Old" is that matrix; "new" is
[the final command matrix](commands-full-parity-matrix.md) on
`fix/commands-full-parity-1429`.

The original problematic set was exactly **44** registrations: 22 `partial` and 22 `missing`.
After this branch it is **29** registrations: 14 `partial` and 15 `missing`.

- **15 rows closed**: 10 `partial → implemented` and 5 `missing → implemented`.
- **2 rows improved** but not closed: `missing → partial`.
- **27 rows unchanged** and still accurately documented as partial or missing.

`implemented` below means the 14.2.9 registration and its server-side behavior are present in
Rust. It does **not** prove client-visible acceptance. **No official 14.2.9 game client was
launched during this work.** Every network, visual, animation and UI effect remains
`CLIENT_QA_REQUIRED`.

| Interface | Command | C# class | Old → new | Result, blocker or QA note |
|---|---|---|---|---|
| GameConsole | `1509` | `Scp1509ReceivedStatusCommand` | missing → **implemented** | Hidden game-console dump of the server's real `Scp1509Item.ResurrectStatuses`; exact `[1509] Start`/`End` framing. `CLIENT_QA_REQUIRED`. |
| GameConsole | `accuracystats` | `AccuracyStatsCommand` | missing → missing | Replaces the Unity client's crosshair; no such rendering path exists on the server. |
| GameConsole | `animcullingstats` | `AnimCullingStatsCommand` | missing → missing | Reads Unity animation culling state. Client-only diagnostic. |
| GameConsole | `buffer` | `BufferSizeCommand` | missing → **implemented** | Registered with `bs`. SLRusted uses `StandardOutput`, matching the game's default non-TcpConsole error. The `-console` TcpConsole size branch is not applicable. `CLIENT_QA_REQUIRED`. |
| GameConsole | `httpinfo` | `HttpInfoCommand` | missing → missing | Reports the game's `HttpQuery` state; no equivalent HTTP stack is exposed by SLRusted. |
| GameConsole | `id` | `IdCommand` | missing → **implemented** | Registered with `myid`. A player sender reports its Player ID; the server console gets the exact "must join a server" error. `CLIENT_QA_REQUIRED`. |
| GameConsole | `ip` | `IpCommand` | missing → missing | Needs the Central Server `ip.php` call and Unity `MainThreadDispatcher`. |
| GameConsole | `line` | `LineCommand` | partial → partial | Server-side state, help, toggle, test and duration responses match. Unity line creation/drawing is absent; the official client cannot see a line. |
| GameConsole | `pauseculling` | `PauseCullingCommand` | missing → missing | Calls Unity `CullingCamera.TogglePause()`. Client-only diagnostic. |
| GameConsole | `prr` | `PrrCommand` | missing → **implemented** | Hidden command with the exact `long`/`flood` syntax, log line and console output. `CLIENT_QA_REQUIRED`. |
| GameConsole | `stripdown` | `StripdownCommand` | missing → missing | Uses Unity reflection over live instantiated objects. Four children are also unavailable. |
| RemoteAdmin | `audiopooldebug` | `AudioPoolDebug` | missing → missing | Needs Unity `AudioSourcePoolManager`. No server-side pool exists. |
| RemoteAdmin | `config` | `ConfigCommand` | partial → **implemented** | All four children are registered and their server-side responses follow 14.2.9. `config open` cannot launch an OS editor; see its own row. `CLIENT_QA_REQUIRED`. |
| RemoteAdmin | `dummies` | `DummiesCommand` | partial → partial | Spawn/destroy/follow/action work on real entities; item keys and the supported SCP ability keys reach the real handlers. Abilities needing a camera, target or ragdoll id and prefab-defined item actions stay unadvertised; the repeated full `$9` feed matches 14.2.9. See `docs/dummies-audit.md`. |
| RemoteAdmin | `externallookup` | `ExternalLookupCommand` | missing → **partial** | Permissions, player-id validation and `disabled`/`urlonly` modes now work from `config_remoteadmin.txt`. The `fullauth` HTTP coroutine to the external lookup server is unsupported. |
| RemoteAdmin | `friendlyfiredetector` | `FriendlyFireDetectorCommand` | partial → partial | Response strings and detector state are corrected. Unity drawing of the detector volume and the Central Server webhook are absent. |
| RemoteAdmin | `gban-kick` | `GbanKickCommand` | missing → missing | Needs `RemoteAdminGlobalAccess` and the Central Server global-ban API. |
| RemoteAdmin | `gift` | `GiftCommand` | missing → missing | Needs seasonal `Scp2536Controller.Singleton`; this build compiles with holiday `None`. |
| RemoteAdmin | `remoteconsole` | `RconCommand` | partial → partial | Usage quotes the invoked alias, `RAUtils.FormatArguments` trailing space is kept and the RA config flag gates `!`. Central Server commands themselves cannot be executed. |
| RemoteAdmin | `tptree` | `TeleportTreeCommand` | missing → missing | Needs seasonal `Scp2536Controller.Singleton`; no holiday tree exists in a stock round. |
| RemoteAdmin | `version` | `VersionCommand` | missing → missing | Deliberately absent: aliases are checked before names, so `version` resolves to `buildinfo` and a second command would be unreachable. |
| RemoteAdmin | `visualizecolliders` | `VisualizeCollidersCommand` | missing → **implemented** | Toggles real networked visible-only primitive cubes over the current room's extracted box colliders, with the C# layer colours and `0.7` alpha. `visualize_colliders` proves spawn, SyncVars and toggle. `CLIENT_QA_REQUIRED`. |
| RemoteAdmin | `wave` | `WaveCommand` | partial → **implemented** | Five children are registered; `set` follows `Enum.TryParse<UpdateMessageFlags>` for names, comma combinations and hex. `CLIENT_QA_REQUIRED`. |
| RA / ConfigCommand | `open` | `OpenCommand` | missing → **partial** | Sender, active-server, file checks and all four responses match. Unity `Application.OpenURL` has no dedicated-server equivalent, so no editor is opened. |
| RA / ConfigCommand | `path` | `PathCommand` | partial → **implemented** | Reports `FileManager.GetAppFolder(true, true)` with the platform separator and honours `-configpath` through `SetConfigFolder`. `CLIENT_QA_REQUIRED`. |
| RA / ConfigCommand | `reload` | `ReloadCommand` | partial → **implemented** | Permission, log and reload path are registered. `CLIENT_QA_REQUIRED`. |
| RA / ConfigCommand | `value` | `ValueCommand` | partial → **implemented** | Reads raw `config_gameplay.txt` keys and blocks only the two exact query-password keys. `CLIENT_QA_REQUIRED`. |
| RA / DummiesCommand | `action` | `ActionDummyCommand` | partial → partial | Item keys and supported SCP subroutine keys now execute through the real item/subroutine handlers with indices from `roles.json`; prefab-defined `ItemSerializedDummyAction` targets remain unavailable from the installed data. |
| RA / DummiesCommand | `destroy` | `DestroyDummyCommand` | partial → partial | Deletion works and key listeners are discarded; the repeated full `$9` feed matches the installed server. |
| RA / DummiesCommand | `follow` | `FollowDummyCommand` | partial → partial | Movement and follow-toggle logic work; reconnect behavior still needs client QA. |
| RA / DummiesCommand | `spawn` | `SpawnDummyCommand` | partial → partial | Spawn packets, roles and the supported SCP ability keys work; the remaining abilities need a camera, target or ragdoll id. `CLIENT_QA_REQUIRED`. |
| RA / LineCommand | `help` | `LineHelpCommand` | partial → partial | Text is available, but no line can be drawn on the official client. |
| RA / LineCommand | `setduration` | `LineDurationCommand` | partial → partial | Server duration state is kept; Unity rendering is absent. |
| RA / LineCommand | `test` | `LineTestCommand` | partial → partial | Server-side response and F2 point format match; no visual line is produced. |
| RA / LineCommand | `toggle` | `LineToggleCommand` | partial → partial | Toggle state and response work; client visualization is absent. |
| RA / StripdownCommand | `component` | `StripdownComponentCommand` | missing → missing | Unity component reflection over live objects. |
| RA / StripdownCommand | `object` | `StripdownObjectCommand` | missing → missing | Unity object reflection over live objects. |
| RA / StripdownCommand | `print` | `StripdownPrintCommand` | missing → missing | Unity object dump. No equivalent scene graph on the server. |
| RA / StripdownCommand | `value` | `StripdownValueCommand` | missing → missing | Unity reflected field/property value read. |
| RA / WaveCommand | `debug` | `WaveDebugCommand` | partial → **implemented** | Registered with the 14.2.9 permission and response behavior. `CLIENT_QA_REQUIRED`. |
| RA / WaveCommand | `forcepause` | `WaveForcePauseCommand` | partial → **implemented** | Registered with the 14.2.9 permission and response behavior. `CLIENT_QA_REQUIRED`. |
| RA / WaveCommand | `list` | `WaveListCommand` | partial → **implemented** | Registered with the 14.2.9 permission and response behavior. `CLIENT_QA_REQUIRED`. |
| RA / WaveCommand | `set` | `WaveSetCommand` | partial → **implemented** | Names, comma combinations, hex, and `float.TryParse`/`int.TryParse` value behavior are ported. `CLIENT_QA_REQUIRED`. |
| RA / WaveCommand | `spawn` | `WaveSpawnCommand` | partial → **implemented** | Immediate forced spawn path and `RoleSpawnFlags` byte behavior are ported. `CLIENT_QA_REQUIRED`. |

## Remaining limitations

- **Unity-only**: `accuracystats`, `animcullingstats`, `pauseculling`, `audiopooldebug`,
  `line`, `friendlyfiredetector`, `stripdown` (and its children) and `config open`. The server
  can reproduce state and text, but not client drawing, audio, crosshairs, culling, reflection
  or OS editor launch. `visualizecolliders` now creates real networked primitive toys from the
  extracted colliders; only client-side acceptance remains unverified.
- **Central Server / external HTTP**: `ip`, `gban-kick`, `externallookup fullauth`, the
  `remoteconsole !` command execution and the FFD webhook need services or coroutines SLRusted
  does not implement.
- **Seasonal**: `gift` and `tptree` need the holiday SCP-2536 controller; this build has
  `active_holiday = None` by default.
- **Dummies**: the supported SCP role keys now synthesize real `SubroutineMessage` commands;
  the remaining abilities need a camera, target or ragdoll id, and prefab-defined UnityEvent
  actions are still unavailable. The repeated full `$9` feed is parity with 14.2.9.
  See `docs/dummies-audit.md`.
- **Intentional absence**: `version` is an alias of `buildinfo` and resolves there first.

## Client QA checklist

The owner must test with the official 14.2.9 client before release:

1. RA and game console: `config` (`reload`, `path`, `value`, `open`), `wave` (`debug`,
   `forcepause`, `list`, `set`, `spawn`), `remoteconsole`/`rcon`/`sudo`, `buffer`, `id`, `prr`.
   Compare aliases, permission errors, rich text, trailing spaces, logs and line endings.
2. Wave state: force-spawn primary/miniwaves, set flags by name, comma list, decimal and hex,
   and confirm the client sees the same timer/pause/token updates and CASSIE lines.
3. `line` and `friendlyfiredetector`: confirm server text, then record that the client-side
   drawing/webhook gaps are still present. `visualizecolliders`: confirm the primitive cubes
   appear over the current room's box colliders and disappear on a second invocation.
4. Dummies: spawn, role assignment, `$9` catalogue, equip/use/drop, follow, observer view,
   reconnect and destroy.
5. Record all remaining missing rows as known limitations; do not emulate client-only Unity
   diagnostics with fictional server responses.

This report closes the **registration-level** audit only. It is not evidence of full gameplay,
wire or visual compatibility with the official server.
