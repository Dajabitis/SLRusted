# Remote Admin spawn flags report — SCP:SL 14.2.9

This report closes the second-pass regression scenario for **Use Spawnpoint** and
**Grant Loadout**. It records the exact 14.2.9 Remote Admin wire format, the server-side effect
of all four flag combinations, and the automated proof added to this branch. No game client was
launched; official-client acceptance remains `CLIENT_QA_REQUIRED`.

## 1. Authoritative 14.2.9 sources

Decompiled dedicated-server assemblies were read outside the repository:

- `CommandSystem.Commands.RemoteAdmin/ForceRoleCommand.cs:14-72` — `forcerole`, aliases
  `fc`, `fr`, `forceclass`; optional third argument is a `byte` of `RoleSpawnFlags`.
- `CommandSystem.Commands.RemoteAdmin/GiveLoadoutCommand.cs:14-82` — `giveloadout`, aliases
  `sendloadout`, `giveinventory`, `grantloadout`; the same byte controls whether the inventory
  is reset before the role's items are added.
- `PlayerRoles/RoleSpawnFlags.cs:5-12` — `None = 0`, `AssignInventory = 1`,
  `UseSpawnpoint = 2`, `All = -1`.
- `PlayerRoles/PlayerRoleManager.cs:102-166` — `ServerSetRole(role, reason, spawnFlags)`.
- `PlayerRoles.FirstPersonControl.Spawnpoints/RoleSpawnpointManager.cs:45-72` — the transform is
  changed only when `UseSpawnpoint` is set.
- `InventorySystem.Items/InventoryItemProvider.cs:49-195` — `RoleChanged` grants the loadout only
  with `AssignInventory`; reset clears items and reserve ammo first.
- `RemoteAdmin/CommandProcessor.cs:80-140`, `RemoteAdmin/QueryProcessor.cs:144-150` — the panel
  sends a **text command** on the encrypted RA channel. There is no separate binary role request.

The official client source in the local Unity project confirms the sending side:
`RemoteAdmin/Menus/RoleManagementMenu.cs:95-111` (`BuildCommand`) computes

```text
flags = 0
if ToggleResetInventory.Value -> flags |= 1  // Grant Loadout
if ToggleSpawnpoint.Value     -> flags |= 2  // Use Spawnpoint
query = "forcerole <playerIds> <role> <flags>"
```

and `RemoteAdmin/Menus/RaCommandMenu.cs:107-148` formats selected player IDs as `id.id.` and
selected role options as their `RoleTypeId.ToString()` value.

An absent or unparsable byte is `RoleSpawnFlags.All` in both C# commands, so it behaves as `3`.

## 2. Server-side result of the four combinations

`ServerSetRole` always changes the role, health, effects, SCP state, spectator links, spawn
protection and `RoleSyncInfo`. Only two effects depend on the flags:

| Byte | Use Spawnpoint | Grant Loadout | Position | Inventory / reserve ammo |
|---:|:---:|:---:|---|---|
| `0` | off | off | unchanged | unchanged |
| `1` | off | on  | unchanged | replaced by the new role's loadout |
| `2` | on  | off | moved to the role spawnpoint | unchanged |
| `3` | on  | on  | moved to the role spawnpoint | replaced by the new role's loadout |

`255`, `-1` (parsed as invalid by `byte.TryParse`) and any non-numeric value fall back to `All`
and behave like `3`. `giveloadout` never changes the role or position; with bit 0 set it resets
the inventory, otherwise the role's items are added on top.

## 3. Rust implementation

The path is already present and was verified end to end in this pass:

- `crates/sl-game/src/admin/commands/gameplay.rs:781-800` — `SPAWN_ASSIGN_INVENTORY`,
  `SPAWN_USE_SPAWNPOINT`, `role_spawn_flags()`.
- `crates/sl-game/src/admin/commands/gameplay.rs:824-882` — `force_role()` passes the two bits to
  `PlayerRoleManager.ServerSetRole` and preserves the original permission matrix.
- `crates/sl-game/src/admin/commands/gameplay.rs:973-1029` — `give_loadout()` uses the same byte.
- `crates/sl-game/src/session.rs:4702-4729`, `4758-5076` — `set_role_with_flags()` and
  `change_role_inner()`: position/yaw only with `UseSpawnpoint`; items/reserve ammo only with
  `AssignInventory`; all other state is updated for every flag combination.
- `crates/sl-game/src/admin/mod.rs:478-496`, `572+` — the encrypted RA channel dispatch used by
  the official panel (`process_query` → `execute_command`).

No handler change was needed. The earlier console-only tests could not prove that the real RA
sender and the menu's third argument behave correctly, so the gap was in the **evidence**, not in
the flag mapping.

## 4. Automated proof

`crates/sl-game/tests/loadout_commands.rs` now contains ten data-backed tests. The new tests are:

1. `ra_role_management_menu_flags_change_the_real_player_state`
   - sends `forcerole <pid>. ClassD <0|1|2|3>` through `admin::process_query` with
     `Sender::Player(1)` and real `ForceclassWithoutRestrictions`;
   - checks the role, exact position retention or spawnpoint movement, exact inventory retention
     or ClassD loadout, and the `RoleSyncInfo` messages received by both observers.
2. `ra_role_management_menu_flags_apply_to_scps_spectators_and_dummies`
   - repeats the four flags for SCP-173, Spectator and an RA-spawned dummy;
   - checks that SCPs use their spawnpoint only with bit 1, that Spectators keep their position
     because they have no spawnpoint, and that `Grant Loadout` clears the previous items for
     roles with no starting inventory.

Pre-existing tests still cover console aliases, invalid bytes, `giveloadout`, permissions, dummies
and the `RoleSyncInfo` wire format. All ten pass:

```text
cargo test -p sl-game --test loadout_commands
test result: ok. 10 passed; 0 failed
```

## 5. Remaining limitations

- `CLIENT_QA_REQUIRED`: the official admin panel's visual toggles, tooltip state and on-screen
  result must still be checked by the owner with the real client. This branch never launched it.
- LabApi events `OnSpawning`, `OnSpawned` and `OnChangingRole` are not ported; the server-side
  role state and Mirror role sync are.
- `ServerRoles` Overwatch↔Spectator switching does not expose these flags in vanilla either and
  continues to use `RoleSpawnFlags.All`.

## 6. Conclusion

`Use Spawnpoint` and `Grant Loadout` are **fixed and verified** for the real Remote Admin command
path, all four combinations, ordinary roles, SCPs, Spectators and networked dummies. The previous
observation could not be reproduced after the first-pass handler work; the new RA tests make any
future regression fail before client QA.
