# Configuration and item animation parity audit (14.2.9)

The integration base was `408b9f9` on `integration/slrusted-final`. Work was done in the
separate `fix/appdata-item-animations` worktree. The schema and world data used for these tests
were copied into that worktree's ignored `data/` directory. The installed game DLL and the local
14.2.9 decompilation were consulted; no game code or assets are included in these commits.

## AppData findings

The previous default was the relative `AppData` directory under the process working directory.
The original `FileManager.RefreshAppFolder` normally uses the current account's roaming folder
and the `SCP Secret Laboratory` subdirectory. The account used for this audit has the standard
`config/7777` directory, while the integration checkout had no local `hoster_policy.txt`.
Real user configuration files were not changed or used for the tests.

The previous first-start `slrusted.toml` contained every section, so it overrode the game file
even if nobody had edited it. The integration checkout's file exactly matched that generated
template. The new template has commented examples; an exact untouched legacy template is also
treated as defaults without rewriting it. An edited TOML retains the existing **section-level**
priority: every present section overrides its corresponding game settings, even fields omitted
within that section. Remove or comment out such a section to use those game settings.

On Windows the default is `%APPDATA%/SCP Secret Laboratory/config/<port>/`. Explicit
`-appdatapath` and `admin.app_folder` take precedence over `hoster_policy.txt`; the policy is
searched in the working directory and then the default app folder, and
`gamedir_for_configs: true` selects local `AppData`. An existing `-configpath` overrides the
per-port config directory for gameplay, sharing and Remote Admin files. CLI overrides continue
to apply on reload. The startup and reload logs identify the selected folder and source, as well
as effective principal settings and conflicts. `config value` reports those effective values;
credential-like keys are refused. Other keys are shown as raw game-file values with a priority
warning. This is not a complete per-key provenance report for every supported game setting.

The game-file reader handles UTF-8/UTF-16 BOMs and CRLF. It follows `YamlConfig`'s line format,
not a general YAML parser: comments start at the beginning of a line and quotes are literal
characters rather than YAML quoting syntax. Invalid typed values use getter defaults and are
reported; unknown and unsupported keys are reported separately. The isolated server test
exercised `server_name`, `max_players`, `friendly_fire`, `server_tickrate`,
`lobby_waiting_time`, `auto_round_restart_time`, `map_seed`, group membership, and reload.
It observed server name, player capacity, friendly-fire state and configured seed through the
running server; countdown and tickrate behavior still merit client/operational checks.
Changing a seed affects the next generated map. Bind address, port, online mode, data directory
and app folder require a restart; query listener/password changes also require a restart.

## Original animation paths and changes

Item selection and the held identifier are synchronized by `Inventory`; viewmodels perform
their own draw/holster animations. The interaction raycast is client-side, followed by
`InteractionCoordinator.CmdServerInteract` with the target identity and collider id. The door
checks distance, locks, permissions and animation availability on the server. It toggles its
state immediately when permitted; a protected door calls the permission provider on success or
on a cooldown-limited denial. The normal keycard event contains the item serial and success
flag, not a new door animation RPC or door ID.

`KeycardItem` sends an `AutosyncMessage` for inspect and waits for the public response. The
client tracks inspection by serial and starts its own `KeycardViewmodel` animator. Previously
the server dropped that request; it now relays start/stop, clears it on holster and supplies a
start-time snapshot to a late joiner. The Surface Access Pass prefab has inspect disabled.
The server now also emits the native `OnKeycardUsed` success/denial event for doors, protected
lockers, generator unlocks and the warhead reader. The Chaos card has a separate detail message:
door flags and names are sent where known; unnamed connector doors may use `Door_UNKNOWN`.
Requester signatures for lockers, generators and the warhead reader have not been extracted,
so their Chaos-card detail display is not sent. This does not establish visual parity.

The original firearm `SimpleInspectorModule` uses the prefab's modular Autosync id. The server
previously ignored it. The implementation now sends the native start/stop bool and derives the
normal end from each extracted inspector layer's transitions. It handles the modeled busy and
ADS states, but is not a full Unity Animator simulation: all busy-module combinations, blends,
interruption timing and late spectator presentation require client QA. If an exported transition
cannot be resolved, the client can finish its own animation and holstering clears server state;
there is no invented timeout. Existing queued-shot handling was retained.

## Ordinary item inventory

All visual claims below require **CLIENT_QA**. Equip/holster is driven by the synchronized held
item and its local viewmodel where one exists. ItemType numbers/names come from the local schema
and exported templates. SCP-specific and seasonal content was not changed in this work.

| ItemType | Equip / holster | Inspect and use | Server path and status |
|---|---|---|---|
| 0 Janitor, 1 Scientist, 2 ResearchCoordinator, 3 ZoneManager, 4 Guard, 5 MtfPrivate, 6 ContainmentEngineer, 7 MtfOperative, 8 MtfCaptain, 9 FacilityManager, 11 O5 | Keycard viewmodel | Inspect; reader use | Keycard Autosync inspect and use added; late-join inspect snapshot; CLIENT_QA. |
| 10 ChaosInsurgency | Chaos card viewmodel | Inspect, reader use and animated details | Same events plus the separate detail message for doors; other requester details remain open; CLIENT_QA. |
| 63 CustomTaskForce, 64 CustomSite02, 65 CustomManagement, 66 CustomMetalCase | Keycard viewmodel | Inspect; reader use | Same keycard events; custom graphic payload remains separate; CLIENT_QA. |
| 61 SurfaceAccessPass | Card viewmodel | Inspect disabled in prefab; reader use | Single-use ExitGates permission, closing restriction, one-shot consumption, delayed removal and drop destruction ported with tests; CLIENT_QA. |
| 13 COM-15, 20 E-11-SR, 21 Crossvec, 23 FSP-9, 24 Logicer, 30 COM-18, 39 Revolver, 40 AK, 41 Shotgun, 47 ParticleDisruptor, 48 COM-45, 52 FR-MG-0, 53 A7, 62 SCP-127 | Firearm viewmodel and prefab-specific draw | Inspector; fire, reload and ADS as supported by each module | `SimpleInspectorModule` Autosync now routed; original firearm state machines remain in place; CLIENT_QA, especially reload/shot interruption and spectators. |
| 12 Radio | Radio viewmodel | No Inspect input found; range and power actions | `ClientRadioCommandMessage` and status sync ported; SCP-914 OneToOne/Fine refills battery on the same serial, leaving enabled/range intact, with a status diff for a held radio and none for a pickup; CLIENT_QA. |
| 15 Flashlight | Flashlight viewmodel | No Inspect input found; toggle animation | Toggleable-light message and status were already implemented; CLIENT_QA. |
| 14 Medkit, 33 Adrenaline, 34 Painkillers | Usable-item viewmodel | No Inspect input found; use/cancel | Usable `StatusMessage` and server use timers were already implemented; CLIENT_QA. |
| 25 HE grenade, 26 Flashbang | Throwable viewmodel | No Inspect input found; pin, throw/cancel | `ThrowableItemRequestMessage` and cancellation/audio paths were already implemented; CLIENT_QA. |
| 35 Coin | Coin viewmodel | Inspect key initiates a flip, not a separate inspection | Coin Autosync result and cooldown were already implemented; CLIENT_QA. |
| 16 MicroHID, 50 Jailbird | Their own viewmodels | Separate inspect and use actions | Existing item-specific Autosync paths; not altered here; CLIENT_QA. |
| 36 Light armor, 37 Combat armor, 38 Heavy armor | Worn, not selected as a held item | No held Inspect identified | Wearable sync and pickup behavior already implemented; CLIENT_QA. |
| 19 12 gauge, 22 5.56, 27 .44, 28 7.62, 29 9 mm | Reserve ammunition, not held viewmodels | No held Inspect | Ammo/pickup synchronization already implemented; CLIENT_QA. |

Other local checks covered pickup/drop and weapon workstation routing; no additional visual fix
was made without a confirmed missing server event. Buttons without a card provider do not use
the keycard event. Their rendering and the complete item lifecycle remain CLIENT_QA.

## Automated checks

- `cargo fmt --all --check`: PENDING.
- `cargo clippy --workspace --all-targets -- -D warnings`: passed after one map-entry lint fix.
- `cargo test --workspace --no-fail-fast`: PENDING.
- `cargo build --release -p slrusted`: PENDING.
- Focused tests passed for configuration, active-round reload, Remote Admin, inspection,
  door and panel callbacks, firearms/shot queues, lockers, generators and warhead panels.

## Changes and manual acceptance

Implementation commits: `ab84430` (AppData), `fd41ab5` (diagnostics/tests), `68ef8d8`
(inspect), `766de08` (doors), and `17c3c91` (other confirmed card readers). Implementation
HEAD before this report is `17c3c91`; use `git log -1` for the final report commit's HEAD.
Changed paths are listed by `git diff --stat 408b9f9..HEAD`.

Changed files:

- Configuration: `crates/sl-config/src/{lib,gameplay,reload}.rs`,
  `crates/slrusted/src/main.rs`, `crates/sl-game/src/admin/{mod,commands/shared}.rs`.
- Item and interaction logic: `crates/sl-game/src/{doors,generators,inventory,keycards,lockers,session,warhead}.rs`,
  `crates/sl-game/src/firearms/{animator,inspector,mod}.rs`,
  `crates/sl-game/src/session/{admin,firearms,objectives,warhead}.rs`.
- Tests: `crates/slrusted/tests/server_ops.rs` and
  `crates/sl-game/tests/{doors,firearms,generators,item_inspection,lockers,warhead}.rs`.
- Documentation: `README.md`, `PLAN.md`, `docs/items.md`, `docs/server-operations.md` and
  this report.

With the official 14.2.9 client, the owner should check:

1. Edit a temporary Roaming `config_gameplay.txt` for the actual process account and port;
   verify the logged sources, live reload, next-map seed and the effective countdowns. Confirm
   Remote Admin membership and permissions after `config reload`.
2. Draw each keycard and firearm, inspect repeatedly, cancel via item switch, shoot/reload/aim,
   drop and pick up the item, and observe the holder and a spectator including a late joiner.
3. Use sufficient and insufficient selected cards on protected doors, repeat during denial
   cooldown, try empty hands and an unselected inventory card, and test two players and latency.
   Check Chaos card text/LEDs, plus protected lockers, generator and warhead reader.
4. Check flashlight, radio, medicines, grenades, pickups and weapon workstations visually;
   retest door and blast-door collision while opening, closing and changing items.

No official graphical client was launched in this work. All visual results remain unverified.
