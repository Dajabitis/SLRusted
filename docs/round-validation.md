# Round acceptance for SCP:SL 14.2.9

Automated tests exercise Rust Session, Mirror messages, generated maps and extracted game data.
The owner's November 14 client log confirms successful online authentication. After switching
to the current build, the owner reported stable gameplay without errors. This confirms the
general client playtest; individual scenarios below remain pending unless explicitly checked.
Run this checklist with at least two official clients on the owner's private server.
The coding agent must not launch the game client.

Before testing, regenerate `data/world/identities.json` with `extract.py ... identities`, build
the release binary, and use the same 14.2.9 client/server data. Keep all data and authentication
keys local. See [README](../README.md#running-the-server) for startup and configuration.

| Scenario | Expected result | Manual result |
|---|---|---|
| Start empty, wait through idle/preauth grace | Idle enters; a join wakes it and authentication completes | Pending |
| Online lobby with two players | Countdown starts; initial roles, spawnpoints and inventory match | Pending |
| Floor, locker, dropped and thrown pickups on join and after reload | No pickup EndOfStream/size mismatch or firearm None errors; item type, serial and pose remain correct | Pending |
| Join before/after `roles.late_join_time` | Eligible late join gets its role; later join remains spectator | Pending |
| Detain, release, change role, leave, separate by 90 m | Custody snapshots and pickup restrictions remain consistent | Pending |
| Free and detained Class-D/scientist escapes | Correct role, retained eligible serials, faction reward and free-escape counts | Pending |
| NTF/Chaos primary and miniwaves | Correct ranks, callsign, composition, animation, CASSIE and subtitles | Pending |
| Kill/damage SCP, escape, collect SCP item | Native objective feed and one reward; drop/recollect same serial gives no second reward | Pending |
| Generator unlock/open/start/stop/reactivate | Permission/range/cooldowns, timer decay and one engagement reward match | Pending |
| Activator changes role or disconnects before engagement | Original activating role/name remains in the objective feed | Pending |
| Two spectators watch different living players | Each sees current stats only for the selected target; role changes/reconnect clear stale targets | Pending |
| `setspectatable 2 true`, then a late join | The player is missing from every spectator list, the new client included; `false` shows it again | Pending |
| `forceclass 1 Filmmaker` | No body, health HUD or voice; the Film Maker camera/keyframe tools only | Pending |
| Spectator looks at an Overwatch player without `GameplayData` | Listed as a spectator; a `GameplayData` holder sees Overwatch | Pending |
| LCZ announcement while spectating a player inside LCZ | Observer receives the listener's subtitles | Pending |
| Interior warhead lever, exterior scanner and button | Correct access/range, animation, start announcement and countdown | Pending |
| Warhead cancel/restart and final ten seconds | Resume scenario, cooldown and inevitable cutoff match | Pending |
| Warhead detonation with players underground/on surface/in a cabin | Correct casualties, blast doors, shake, disabled decontamination and summary kill count | Pending |
| End round, then repeat at least three times | Summary/dim/reload, fresh lobby, inventory/role/target state reset; same UDP connection survives | Pending |
| Disconnect/reconnect during lobby, round and reload | No stale custody, spectator target, inventory or authentication state | Pending |

Remaining dependencies tracked in [STATUS section 1](../STATUS.md#1-раунд-игроки-и-цели):
remaining firearm modules, inventory roles and effect blockers. The role re-sends inside the
position messages and the Film Maker client tools are not ported; hidden targets are not
created by the server yet. Idle simulation timing is covered for doors, effects, AHP,
regeneration, generator progress and grenade integration; verify these during the empty-server
scenario.
Other facility work includes Deadman Switch,
SCP-079 overcharge/recontainment and SCP-244 interaction with detonation.

Record the build commit, seed, configuration, player count and actual result when checking a row.
The offline UDP smoke test exercises three consecutive reloads on one connection, including
stale Ready/AddPlayer messages during reload. Live online authentication still requires this checklist.
Record a failure with its precise trigger and client/server logs; do not include tokens or keys.
