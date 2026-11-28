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
  key is active. Listeners are registered lazily, as in `DummyKeyEmulator.GetAction`: only an
  equipped item whose module polls a key on this frame contributes it to `$9`, so an unarmed
  dummy has no weapon keys before `dummies action ... Equip`. The advertised keys come from the
  prefab scripts in `items.json`: firearm trigger/ADS/reload/inspect/flashlight/roulette/
  mode-selector, Micro-HID primary/secondary/inspect, Jailbird attack/charge/inspect, SCP-1509
  attack/inspect, coin/keycard/tape autosync keys. `FlashlightItem`/`LanternItem` are excluded
  because the original reads `Input` directly for them. Every key builds an `AutosyncMessage`
  and goes through the same handler as a client packet, so the normal validation, cooldowns,
  RPCs, shots and item state apply. Registration and state are discarded when the item is
  removed, the dummy disconnects or its role changes. A holster or a direct selection of
  another item also drops them: the catalogue no longer shows the old item's keys, and an old
  `dummy action ... Key->Click` can no longer fire it.
- Role subroutine keys follow `SubroutineBase.PopulateDummyActions`: a category appears once its
  ability polls a key for the first time, and each key exposes `->Click` (GetActionDown) or
  `->Hold`/`->Release` (GetAction) according to its emulator state. Ported with a real server
  handler are SCP-049 `Reload->Click` (call) and `ToggleFlashlight->Click` (sense), SCP-096
  `Zoom->Click` (charge) and `Reload->Hold` (rage cycle, delayed by the client's 0.4 s hold),
  SCP-106 `Run->Click` (stalk), SCP-173 `ToggleFlashlight->Click` (tantrum) and `Run->Click`
  (breakneck speeds), SCP-939 `Sneak->Hold` (focus sync) and `ToggleFlashlight->Hold` (amnestic
  cloud), SCP-1507 `ToggleFlashlight->Release` (vocalize), and SCP-079 `Scp079Blackout->Click`,
  `Scp079Lockdown->Click` and `Shoot->Click` (blackout room, lockdown room and Tesla). Every one
  synthesizes a `SubroutineMessage` with an index from `roles.json` and goes through
  `Session::on_subroutine`, so cooldowns, state changes and RPCs are the server's real ones.
  A bool payload is written on Hold/Release, and a role change discards the old listeners.
- `players` prints the original `AllHubs.Count - 1` header count (dummies included) while still
  listing only non-dummy clients, matching `PlayersCommand`.
- Tests exercise command permissions and replies, spawn packets to two observers, late-join
  spawning, distinct identities for several dummies sharing `ID_Dummy`, identity and badge
  state, normal role targeting, deletion, follow, movement, damage and death, item use, drops,
  candy actions, key state transitions, key-driven firearm shots and coin flips, role
  assignment before and after round start, lazy key registration before/after Equip, stale key
  removal after Holster and destroy, the repeated full `$9` feed, and the `CurItem` delta
  decoded from an observer's state after Equip (item type and dummy serial). Role-key tests
  cover the catalogue of every supported role, stale keys after a role change, an SCP-049 call
  with the exact extracted index/target/role, and SCP-939's bool payload on Hold and Release.
  Data-dependent tests skip when extracted data is missing.

## Remaining work

- The original discovers more actions from item components and role subroutines. The ability
  keys listed above are advertised only when their server-side handler exists. Abilities that
  need a camera, a targeted player or a ragdoll id (attacks, resurrect, revive/consume,
  SCP-096 try-not-to-cry and an unconfigured charge, SCP-173 snap and teleport, SCP-939 claw,
  lunge and focus, SCP-1507 attack, SCP-3114 disguise/reveal/strangle/dance, SCP-106 Hunters
  Atlas and SCP-079 camera switch) stay unadvertised: a bare button there would not synthesize
  a valid command. SCP-079 keys appear only once the map has a default camera and its role state
  is spawned. Prefab-defined `ItemSerializedDummyAction` entries are still not advertised: the
  extractor stores no UnityEvent targets, so those names cannot be recovered from the installed
  data. Item-state restrictions currently follow the existing Rust inventory implementation and
  may differ for special items. The key catalogue is data-driven from prefab scripts and now
  uses lazy registration like the original; a remaining simplification is that the catalogue is
  rebuilt from the currently equipped item's descriptor list on every key update instead of
  keeping the original per-module listener objects across frames.
- `$9` returns the implemented catalogue on each request. The decompiled 14.2.9
  `RaDummyActions.ReceiveData(CommandSender, string)` reads `NonDirtyReceivers` but has no path
  that adds a sender to the set; `GatherData` therefore appends every dummy on every request.
  The repeated full feed is parity with the installed server, not an unported optimization.
  The existing first-person movement implementation determines actual collisions and jump
  physics; movement without a loaded physics world uses its existing fallback.
- `CLIENT_QA_REQUIRED`: packet and server integration tests do not establish full visual or
  gameplay compatibility. The owner still needs to test an official client: create a named dummy, assign a role, inspect
  the RA player/action lists, exercise follow and movement, give/equip/use/drop an item, confirm
  that a holstered weapon adds no `$9` keys until Equip and that another client sees the equipped
  third-person item, remove the dummy and reconnect another client. No game client was launched
  during this change.

## Final matrix status

The 14.2.9 registration matrix marks `dummies`, `spawn`, `destroy`, `follow` and `action` as
`partial`. The parent and all four children were already partial in the baseline audit and stay
partial after the command-parity pass: the server-side command paths and the implemented item
and role keys are real, but the remaining abilities and prefab-defined actions above are still
open. No dummy row was falsely promoted to `implemented`.

The exact old/new statuses for all 44 baseline problem rows are in
[the final 14.2.9 command report](commands-parity-final-report.md).
