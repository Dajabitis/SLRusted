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
| Sprint with light and heavy attachment sets, then switch items repeatedly | The firearm's sprint speed and stamina cost follow the held item's weight and return to baseline after deselection or drop | Pending |
| Sprint with armor, SCP-1853 and then Micro-HID | SCP-1853 cancels armor penalties. The held Micro-HID still applies its speed cap and stamina cost, which clear on unequip or death | Pending |
| Apply and clear `PocketCorroding`, `Disabled` and `RainbowTaste` through Remote Admin | PocketCorroding prevents sprinting. RainbowTaste mitigates Disabled. Clearing the effects restores speed and sprinting | Pending |
| Spectate a player aiming the FSP-9 through draw, firing, reload, holster and role change | ADS starts after the selected draw animation, remains during shots, exits during reload and clears on holster or role change | Pending |
| Shoot past the arms of an unarmed Class-D while they stand, walk forward, backward or sideways, sprint forward, or jump in place | With the local hitbox capture installed, the ray follows the captured pose and its hitbox index. Teleport or change the role and check that the previous pose clears | Pending |
| Apply timed `Hypothermia` in a clear room, let it expire and repeat through a role change | The owner and observers receive the forced exposure start and removal. The role change clears the forced state immediately | Pending |
| Deploy SCP-244 near a corridor door and aim an automatic weapon one room away | The player receives no exposure behind the closed door. Opening the door lets the fog expand and slows ADS. Closing it makes the exposure and temperature decay | Pending |
| Place a loaded FSP-9 across the SCP-914 intake boundary and run Fine | The intersecting FSP-9 becomes a Crossvec and a stack containing its stored rounds. A fully outside or locked pickup stays in place | Pending |
| Run Fine with a partially discharged Disruptor in the intake and repeat with one held | The Disruptor keeps its serial and both the current client and a late joiner see the full charge | Pending |
| Carry SCP-1344 into 1:1 with no spare inventory slots | The flash grenade fills the slot freed by the goggles and the adrenaline appears at the output | Pending |
| Run Fine in inventory mode while carrying light and combat armor | Both armor results occupy the available slots and no armor pickup appears at the output | Pending |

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
