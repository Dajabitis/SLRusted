# Map editor

This is [ProjectMER](https://github.com/Smer4k/ProjectMER/), built into the server. It reads the same
schematic (`.json`) and map (`.yml`) files. It is not an SLForge plugin and needs no setting to enable it.

## Permissions

They are given with [`perm`](PERMISSIONS.md). `ra.FacilityManagement` does not give the editor.

| Permission | Gives |
|---|---|
| `ra.map-editor` | The whole editor; the same as `ra.map-editor.*`, and part of `ra.*` |
| `ra.map-editor.<command>` | One command by its full name, such as `ra.map-editor.load` |
| `ra.map-editor.toolgun` | The Tool Gun and everything it does: creating, selecting and deleting |

`perm permissions map-editor` lists them. One of them is enough to open the Remote Admin, without anything else in it.

```
perm group builder permission set ra.map-editor true
perm group builder permission set ra.map-editor.delete false
```

This builder still deletes with the Tool Gun; refuse `ra.map-editor.toolgun` too.

## Files

Created on start in the application folder:

```
MapEditor/config.yml
MapEditor/Maps/<map>.yml
MapEditor/Schematics/<name>/<name>.json     (subfolders are searched too)
```

A `ProjectMER` folder from before is renamed to `MapEditor` when the server starts.

## config.yml

The options of ProjectMER's own `config.yml`; one that is missing is added to the file with its default.
Changes apply from the next round. Maps are not loaded by themselves: a new round starts without them
unless an action loads them.

| Option | Default | Effect |
|---|---|---|
| `enable_file_system_watcher` | `true` | Shows changed files by themselves (looked at once a second): a loaded map is loaded again, unless it has unsaved changes, and a placed schematic is placed again. `mp list`, `mp load` and `mp create` always read the files as they are |
| `auto_select` | `true` | Created and pasted objects are selected |
| `use_always_global_coordinates` | `false` | New objects use world coordinates instead of a room's |
| `backward_compatibility` | `false` | Saving a map turns the doors, lockers, workstations, cameras, targets, capybaras and Tesla gates of new schematics into objects of the map |
| `on_waiting_for_players`, `on_round_started`, `on_lcz_decontamination_started`, `on_warhead_started`, `on_warhead_stopped`, `on_warhead_detonated` | `[]` | Actions for the event |

Actions: `load:<map>` and `unload:<map>`, where `*` and `?` match parts of names, `a||b` picks one at
random and `,` separates several; `wait:<ms>` pauses; `console:<command>` runs a server console command,
or a Remote Admin command after `/`. A command runs to the end of its line, commas included. YAML needs
quotes around a text with `: ` in it.

Not used: `use_client_side_static_toys`, `light_disabling_radius_scp2176`, `action_enabled` and
`banned_commands_for_actions` belong to features this server lacks (the first three are reported when
set), and the `triangle_*` layout is known.

## Commands

`mapeditor` (`mer`, `mp`) in Remote Admin and on the server console (`mp ...` or `/mp ...`).
Requires the [permission](#permissions) of the command.

| Command | Effect |
|---|---|
| `mp list` | Maps and schematics, and the folder |
| `mp load <map>` | Loads or reloads a map |
| `mp unload [map]` | Unloads one map, or all |
| `mp toolgun` | Gives or takes the Tool Gun |
| `mp create <object or schematic> [x y z]` | Creates it where you look, or at a position |
| `mp select [id]` | Selects the object you look at, or by ID; looking at nothing unselects |
| `mp position` / `rotation` / `scale` `[set\|add] [x y z]` | Shows, sets or adds to the selected object's transform; `scale` also takes one number for every side |
| `mp position bring` / `grab` | Brings it to you / makes it follow your aim until repeated |
| `mp modify [property] [value]` | Lists properties, or changes one; part of its name is enough. `map` moves the object to another map, `id` renames it, lists take `add`/`remove` |
| `mp undo` / `redo` | Your last 50 changes |
| `mp copy` / `paste` | The selected object, or the one you look at |
| `mp snap [size\|off]` | Grid for created, pasted and grabbed objects |
| `mp align` | Turns created objects to the surface |
| `mp indicators` | Shows or hides lights, spawnpoints and other invisible objects |
| `mp diff [map]` | What a save would change |
| `mp merge <output> <map> <map>...` | Merges map files |
| `mp objimport <file> [scale] [solid] [noflip] [overwrite]` | Turns an `.obj` mesh into a schematic of quads and triangles. With `overwrite`, those already placed change at once |
| `mp delete [id]` | Deletes the object you look at, or by ID |
| `mp save <map>` | Merges created objects into a map file and reloads it |

Objects: `Primitive`, `Light`, `Door`, `ItemSpawnpoint`, `PlayerSpawnpoint`, `Capybara`, `Text`,
`ShootingTarget`, `Teleport`, `Interactable`, `Waypoint`, `Scp079Camera`, `Generator`, `TeslaGate`, `Locker`,
`Workstation`, `PlayerBlocker`, `Prefab`. An object is aimed at by its collider or
its indicator; new objects always have one.

A primitive's `primitive_type` is one of `Sphere`, `Capsule`, `Cylinder`, `Cube`, `Plane`, `Quad`,
`Cone`, `Triangle`, `TriangleSolid`, `Triangle90` and `Triangle90Solid` (all of 15.0's). The flat
triangles are seen from one side; the solid ones are closed. `Triangle90` hangs down and to the left
of its pivot. Collision of the cone and triangles needs a `colliders.json` extracted with the
current `tools/asset-extract`.

A door's `door_type` is one of `Lcz`, `Hcz`, `Ez`, `Bulkdoor`, `Gate`, `SzExteriorDouble`,
`SzExteriorSingle`, `SzInteriorSingle`, `GarageWhite`, `GarageWhiteTall`, `GarageYellow` and `Prison`.
`required_permissions` takes names or a number (`mp modify requiredpermissions Checkpoints ExitGates`);
with any set, `Lcz`, `Ez` and `Gate` get their keycard readers. A `Gate` without permissions has no
buttons, so it opens only by command, by `is_open` or by SCPs that pry it. Scale 1 is the model's own
size, which for gates is larger than in the facility (about 0.586). Doors need `colliders.json` and
`identities.json` extracted with the current `tools/asset-extract`.

A `PlayerBlocker` is an invisible wall that only `roles` walk through (`mp modify roles add ClassD
Scientist`); without roles it stops everyone. `primitive_type` is its shape, as of a primitive.
`bullets_allowed` and `items_allowed` (both `true`) decide whether shots and thrown or dropped items
pass; they do so for every role. It is red while its indicator is shown. Collision only: SCP-173's
blink stops at it even for a role that may pass.

A camera's `camera_type` is `Lcz`, `Hcz`, `Ez`, `EzArm` or `Sz`, and `label` is its name on SCP-079's
map. It belongs to the room it is in. SCP-079 returns to its default camera when the one it uses is
removed.

A generator's times are in seconds; `required_permissions` works like a door's. Generators of a map
count toward SCP-079's recontainment, so every one of them must be engaged too. Moving one keeps its
state and progress; changing a property makes it anew.

A Tesla gate's `trigger_range`, `idle_range` (meters), `windup_time` and `cooldown_time` (seconds) are
the game's own while below 0. Scale 1 is the model's own size; the facility's gates use about 0.725.
Scale does not change the ranges. When the shock hits is decided by the client's animation, whatever
the times say. Cameras and Tesla gates need a `colliders.json` extracted with the current
`tools/asset-extract`.

A locker's `locker_type` is `PedestalScp500`, `LargeGun`, `RifleRack`, `Misc`, `Medkit`, `Adrenaline`,
`ExperimentalWeapon` or a pedestal of another SCP item (`PedestalScp018`, `...207`, `...244`, `...268`,
`...1853`, `...2176`, `PedestalScpScp1576`, `PedestalAntiScp207`, `...1344`, `...1509`). It holds what the
game puts in it and asks for the same permissions until a map says otherwise:

| Command | Effect |
|---|---|
| `mp modify loot` / `mp modify chambers` | Shows what is inside and the compartments |
| `mp modify loot add <item> [points] [min] [max] [times]` | Adds or replaces an item: its chance is `points + 1` tickets in the draw, `min` to `max` of it land in one compartment, and at most `times` compartments get it |
| `mp modify loot remove <item>` / `clear` / `default` | |
| `mp modify chambers <number\|all> permissions <names>` | Who opens it; `None` for everyone |
| `mp modify chambers <number\|all> open <true\|false>` | Whether it starts open |
| `mp modify chambers <number\|all> items <items\|any>` | What may land in it |

Changing the type brings back the defaults. Moving a locker or changing it closes it and rolls its
contents again. `is_interactable: false` makes a workstation a decoration. Lockers need
`mapgen.json`, `locker_anim.json` and `colliders.json`.

A `Prefab` is one of the game's own pieces, chosen with `prefab_type`:

| `prefab_type` | What it does here |
|---|---|
| `SimpleBoxes`, `PipesShort`, `PipesLong`, `BoxesLadder`, `TankSupportedShelf`, `AngledFences`, `HugeOrangePipes` | Solid decorations |
| `BrokenElectricalBox` | A decoration without collision |
| `CheckpointGate`, `CheckpointSingle` | Checkpoints that ask for the game's permissions |
| `Airlock` | Two doors, one of them always open |
| `BlastDoor` | Open until the warhead shuts it |
| `Door914` | Solid, closed, without buttons |
| `LandlinePhone` | Calls the facility's phones and the other placed ones |
| `BarbedWire` | An invisible box, the size of the object, that slows and hurts |
| `MetalGate` | An invisible box that rings for soldiers, SCP-173 and anyone with ammunition; not yet for metal items |
| `Sinkhole`, `Tantrum`, `TantrumBrownCandy`, `AmnesticCloud` | Their effect on humans, until the map is unloaded; scale does not change their size |
| `EmergencyGenerator`, `PersonnelLockerEngineer`, `...FacilityGuard`, `...OfficeWorker`, `...Scientist`, `...Vacant` | Solid only: they cannot be used, like the facility's own on this server |

ProjectMER has two objects for these, `MirrorPrefab` and `GamePrefab`. Their sections `mirror_prefabs` and
`game_prefabs` are read, and saving such a map writes one section `prefabs`, which ProjectMER does not
know. `Airlock`, `BlastDoor` and `LandlinePhone` need a `colliders.json` extracted with the current
`tools/asset-extract`.

## Buttons, triggers and animations

Schematics exported with SL-CustomObjects keep what their blocks do. An `Interactable` runs its actions
on `OnInteracted` (or `OnSearching`, `OnSearched` and `OnSearchAborted` when it takes time) and on
`OnAccessDenied` when the player lacks its permissions. A `Trigger` runs them on `OnTriggerEnter`,
`OnTriggerStay` and `OnTriggerExit`. The actions:

| Action | Effect |
|---|---|
| Command | Runs a Remote Admin command as the server; `[p_id]` is the player who caused it |
| Animation | Plays a state, sets a parameter, pauses or resumes an animator |
| SetComponentProperty | Changes a primitive, light, text, interactable, trigger or door |
| Destroy | Removes a block with everything below it |

`action_enabled: false` in `config.yml` turns actions off. `banned_commands_for_actions` lists commands
that never run, by any of their names. A schematic can run every other Remote Admin command, so load
only files you trust. The console names an action that cannot run, once.

Animations come from `<schematic>-Animators.json`, which SL-CustomObjects writes on Unity 6; AssetBundles
of older versions cannot be read. Only toys move: doors, generators, tesla gates, lockers, workstations
and pickups stay where they were made. What an animation turns off becomes invisible. Moving a
schematic does not start its animations over.

## Importing models

Export a mesh from Blender as Wavefront `.obj` (Y up), put the `.obj` and its `.mtl` in the
`Schematics` folder and run `mp objimport <file>`. It writes a schematic with the file's name (`-`
becomes `_`). Rectangles become one `Quad` and triangles one primitive each. The game has no shape for
a triangle that is neither right-angled nor isosceles, so those are put under invisible parents that
shear them; about 30 triangles share one. With `solid` they take two primitives instead. The limit is
20,000 objects, parents included. Concave faces are supported, faces with holes
are not. With `solid` every shape is 5 cm thick, inwards, and rectangles are cubes. Opaque shapes overlap by a twentieth of a millimetre to
hide seams; transparent ones only meet, so faint lines can remain. Names may
contain spaces; `mp objimport house 2` means `house 2.obj` when that exists, otherwise `house.obj`
at twice the size.

Colours and opacity come from the materials (`Kd`, `d`); textures are not used. Blender writes linear
colours, which are converted; other programs' values are used as they are. ProjectMER's `tricalib`
and `triinfo` are not needed: the triangles' layout is known.

`tools/model-convert/convert.py` makes such an `.obj` from `.glb`, `.gltf`, `.fbx`, `.stl`, `.ply`,
`.obj` or `.blend` with Blender. It turns textures and vertex colours into one colour per face, puts
the pivot under the model, and can set its size (`--size`) and simplify it (`--faces`).

## Tool Gun

A pistol that never fires. Its trigger creates with the flashlight on, selects with the flashlight
on while aiming, and deletes with it off. Reload and drop switch what it creates. The schematic and
the keys (undo, redo, copy, paste, quick edit, snap, grab) are in the game's Settings →
Server-specific → Map editor while the gun is carried; keys have no default binding.

The HUD shows the mode and its target, the controls, the selected object with its properties, and
the room, clipboard and grid. It needs Settings → Interface → Custom DisplayKit Elements.

Using the gun and its keys requires `ra.map-editor.toolgun`, whoever picked it up.

## Differences from ProjectMER

- **Not supported yet**: camera transfers, audio, light flicker, damageable blocks and triggers that
  react to other triggers. `mp load` lists what it left out, and `mp save` keeps those
  sections of the file.
- `Clutter` blocks of a schematic are there with their `SpawnChance`, with everything below them. It is
  drawn once per room when the map loads; moving the schematic does not draw again, saving the map does.
- `CullingZone` blocks: players get what is below one, up to 128 blocks per tick or its `ObjectPerSpawn`,
  when they, the player they watch or their SCP-079 camera are in it or in a zone connected to it, and
  lose it 60 seconds after they left. The server always collides with it. Doors, lockers, generators,
  workstations, Tesla gates, pickups, cameras, waypoints and player blockers below one are always there.
- `CullingParent` blocks: the client itself switches off the toys below one while it does not see the
  `BoundsSize` box. Unlike ProjectMER, the box turns with the schematic and toys deeper down belong to it too.
- Doors in schematics use every door type and the keycard variants, like doors in maps. ProjectMER
  makes plain ones and turns the newer types into `Ez`. A moved door keeps its state.
- A locker without `loot` or `chambers` in the file keeps the game's; ProjectMER makes it empty. The
  collision of its doors follows a straight path between closed and open.
- Toys have no parent and get their world pose. Only primitives that are sheared, by being rotated
  under a non-uniformly scaled parent, are spawned under it. Other sheared toys are as close as a
  rotation and scale get.
- Teleports react to a player's body approximated by a rounded upright line, checked every tick.
- The HUD names the keys by action: the server does not know what they are bound to.
- Item spawnpoints ignore weight, scale, gravity, ammo, attachments, durability, uses, delay and
  respawning. A schematic pickup with `Locked` is only locked, not a button.
- `ProjectMER` room names are matched by name. Unnamed rooms use the prefab names it knows.

## Implementation

`crates/sl-map-editor` holds formats, hierarchy and state and knows nothing about the game:
`editor/` has the loaded maps, editing, the Tool Gun and what is in the world, `files/` the map,
schematic and `.obj` formats, `object/` what the game is asked to place and `math/` Unity's
transforms. In
`crates/sl-game`, `session/map_editor.rs` connects rooms, commands, teleports and spawning,
`session/tool_gun.rs` the gun, its settings and HUD, and
`session/map_objects.rs` the doors, generators, Tesla gates, lockers and workstations, and
`admin_toys/placed.rs` spawns and removes toys in batches.
At most 128 objects are placed, 128 removed and 256 moved per tick. Editing moves an object's toys
when only its place changed and respawns them otherwise.
