# Map editor

A built-in port of the ProjectMER (MapEditorReborn) plugin by Michal78900, following the Smer4k
fork. It reads the same schematic (`.json`) and map (`.yml`) files. It is part of the server, not
an SLForge plugin, and needs no setting to enable it.

## Files

Created on start in the application folder:

```
ProjectMER/config.yml
ProjectMER/Maps/<map>.yml
ProjectMER/Schematics/<name>/<name>.json     (subfolders are searched too)
```

`config.yml` runs actions on `on_waiting_for_players` and `on_round_started`. Each is
`load:<map>` or `unload:<map>`; `*` and `?` match parts of names, `a||b` picks one at random,
`,` separates several and `wait:<ms>` pauses. A new round starts without custom maps unless an
action loads them. Changes to `config.yml` apply from the next round.

## Commands

`mapeditor` (`mer`, `mp`) in Remote Admin and on the server console (`mp ...` or `/mp ...`).
Requires `FacilityManagement`.

| Command | Effect |
|---|---|
| `mp list` | Maps and schematics, and the folder |
| `mp load <map>` | Loads or reloads a map |
| `mp unload [map]` | Unloads one map, or all |
| `mp create <object or schematic> [x y z]` | Creates it where you look, or at a position |
| `mp delete [id]` | Deletes the object you look at, or by ID |
| `mp save <map>` | Merges created objects into a map file and reloads it |

Objects: `Primitive`, `Light`, `ItemSpawnpoint`, `Capybara`, `Text`, `Interactable`,
`ShootingTarget`, `Waypoint`. Only objects with a collider can be deleted by looking at them.

## Differences from ProjectMER

- **Not supported yet**: doors, workstations, lockers, teleports, player spawnpoints, SCP-079
  cameras, generators, Tesla gates, mirror and game prefabs, player blockers, culling, triggers,
  clutter, audio, animations, light flicker, block actions, the tool gun, `modify`, `position`,
  `rotation`, `scale`, `undo`, `copy`. `mp load` lists what it left out, and `mp save` keeps those
  sections of the file.
- Toys have no parent: each gets its world pose. A rotated block under a non-uniformly scaled
  parent is placed correctly but not sheared.
- Item spawnpoints ignore weight, scale, gravity, ammo, attachments, durability, uses, delay and
  respawning. A schematic pickup with `Locked` is only locked, not a button.
- `ProjectMER` room names are matched by name. Unnamed rooms use the prefab names it knows.

## Implementation

`crates/sl-map-editor` holds formats, hierarchy and state and knows nothing about the game. In
`crates/sl-game`, `session/map_editor.rs` connects rooms, commands and spawning, and
`admin_toys/placed.rs` spawns and removes toys in batches.
At most 128 objects are placed and 128 removed per tick.
