# Dummy command audit — 14.2.9

The command names, aliases, permissions, responses and dummy movement constants were checked
against the installed 14.2.9 Release dedicated server. The relevant types include
`DummiesCommand`, its four children, `DummyUtils`, `PlayerFollower`, `RoleAssigner`,
`DummyActionCollector`, `RaDummyActions`, `FirstPersonMovementModule`, `Inventory` and
`UsableItem`.

## Implemented

- `dummies spawn [nickname]` (`s`, `create`), `destroy <players|all>` (`d`, `kill`,
  `remove`), `follow <players>` (`f`, `trail`) and `action <players> <module> <action>`
  all require `FacilityManagement`. Follow also requires an in-game sender.
- A dummy has a player prefab, player ID, `ID_Dummy`, and the native Dummy group and badge.
  Its internal connection ID is negative and has no transport peer. Other clients receive an
  ordinary non-owner player spawn. Dummy IDs and nicknames are accepted by player-targeting
  commands, and the Remote Admin player list identifies dummies. `players` excludes them.
- Dummies participate in lobby and round-start role assignment. The native server uses the
  same `ID_Dummy` for all dummies when checking already-spawned late joiners; this is tracked
  for dummies too. Existing late-join human-role selection remains an approximation.
- Follow toggles per dummy, removes itself when either participant has no first-person role,
  teleports above 20 m, and otherwise moves at 30 units/s while at least 1.75 m away. It uses
  the existing server movement and collision path.
- The `$9` Remote Admin action list and `action` expose first-person look, walking and jump,
  inventory equip/holster/drop, start/cancel for the usable items supported by the existing
  item handlers, and the `Scp330Bag->Eat_<index>_<kind>` / `Drop_<index>_<kind>` actions for
  every candy in an equipped bag. Item groups use both serial and `(ANY)` forms. Drop is exposed
  only when the existing pickup path and its template can perform it. A matching `(ANY)` group
  can invoke more than one action, as in the original.
- The emulated key actions follow `DummyKeyEmulator`: `Click` schedules a one-frame hold,
  `Hold` stays active until `Release`, and the catalogue switches `Hold` to `Release` while a
  key is active. The advertised keys come from the prefab scripts in `items.json`: firearm
  trigger/ADS/reload/inspect/flashlight/roulette/mode-selector, Micro-HID primary/secondary/
  inspect, Jailbird attack/charge/inspect, SCP-1509 attack/inspect, coin/keycard/tape autosync
  keys. `FlashlightItem`/`LanternItem` are excluded because the original reads `Input` directly
  for them. Every key builds an `AutosyncMessage` and goes through the same handler as a client
  packet, so the normal validation, cooldowns, RPCs, shots and item state apply. State is
  discarded when the item is removed, the dummy disconnects or its role changes.
- `players` prints the original `AllHubs.Count - 1` header count (dummies included) while still
  listing only non-dummy clients, matching `PlayersCommand`.
- Tests exercise command permissions and replies, spawn packets to two observers, late-join
  spawning, distinct identities for several dummies sharing `ID_Dummy`, identity and badge
  state, normal role targeting, deletion, follow, movement, damage and death, item use, drops,
  candy actions, key state transitions, key-driven firearm shots and coin flips, and role
  assignment before and after round start. Data-dependent tests skip when extracted data is
  missing.

## Remaining work

- The original discovers more actions from item components and role subroutines. SCP ability
  key actions (`SubroutineBase`), SCP-079 key abilities and prefab-defined
  `ItemSerializedDummyAction` entries are not yet ported or advertised. The extractor stores
  no UnityEvent targets, so those names cannot be recovered from the installed data.
  Item-state restrictions currently follow the existing Rust inventory implementation and may
  differ for special items. The key catalogue is data-driven from prefab scripts; unlike the
  original's lazily registered listeners, it advertises keys for an item that has never been
  equipped by that dummy.
- `$9` returns the implemented catalogue on each request instead of replicating the original
  per-receiver dirty-cache optimization. The existing first-person movement implementation
  determines actual collisions and jump physics; movement without a loaded physics world uses
  its existing fallback.
- `CLIENT_QA_REQUIRED`: packet and server integration tests do not establish full visual or
  gameplay compatibility. The owner still needs to test an official client: create a named dummy, assign a role, inspect
  the RA player/action lists, exercise follow and movement, give/equip/use/drop an item, remove
  the dummy and reconnect another client. No game client was launched during this change.
