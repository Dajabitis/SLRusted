# Alpha 5 release candidate · Windows x64 · 14 December 2026

**Historical local candidate (14 December 2026).** This record does not identify the current PB2 package; use the exact current release manifest and shipped INSTALLATION.md for installation. The server checks below do not replace original-client acceptance. The owner checklist is `CLIENT_QA_REQUIRED.md`. No public release or Central Server check is implied.

## Which executable to use

- File: `D:\SLRusted-Alpha5-win-x64-36a42348\slrusted.exe` (21,202,944 bytes).
- Version: `slrusted 0.1.0-alpha.5`; source: `36a42348d097e741994ae0eb12bcf7348ded0058` on `integration/alpha5-slforge-unified`.
- SHA-256 of **the EXE**: `D4D3BCDF7504BE0C7419E9DD10A9FBC9A2950C94F229855AF1363D243B9D1CEE`.

`BUILD.txt`, `version.log`, `strict-sha.txt` and `gate-sha.txt` agree on the source. The hash of the installed file matches its `SHA256SUMS.txt` entry. Later documentation commits do not identify a different binary. Keep this folder together with its matching private data and host files.

### Offline launch (PowerShell)

```powershell
Set-Location -LiteralPath 'D:\SLRusted-Alpha5-win-x64-36a42348'
Get-FileHash -Algorithm SHA256 .\slrusted.exe
```

Compare the hash above before starting. Run **one** launcher at a time:

- `.\start-off.cmd` starts the baseline with `off.toml` and `AppData-off`.
- `.\start-on.cmd` enables SLForge ABI 22 and RoundHooksPlugin with `on.toml` and `AppData-on`; it needs the .NET 8 x64 runtime.

Type `quit` in the server console and wait for exit before switching. Both launchers use `--offline`, UDP `127.0.0.1:7777`, 20 slots, 120 TPS, seed `424242` and the package's `data` directory. `on` means plugins, not online play. Both configs disable listing and key refresh and set `late_join_time = 3600` for local checks.

## Recorded results

All log paths below are relative to `D:\unified-check\four`. This is a record of the existing run, not a new build, test run or review.

- `release.log` records an optimized Release build. `start-off.log` and `start-on.log` each show an offline loopback listener at 120 TPS and `exit=0`.
- `gates.log` records successful ABI table checks, formatting and strict Clippy for the affected packages. This does not claim a workspace-wide Clippy run.
- `strict.log` and `gate.log`: the strict workspace run exited 0. Cargo reported **2,402 ok, 0 failed, 9 ignored**. Of those 2,402, **14 returned early with a skip message**. This leaves 2,388 `ok` results without a reported internal skip, not 2,402 verified comparisons. `strict_release_workspace_fixtures` ran successfully (line 6425); it does not guarantee every optional input.
- The recorded workspace command was `cargo test --locked --workspace --jobs 2 --no-fail-fast -- --show-output` (strict fixture mode, `SLRUSTED_STRICT_FIXTURES=1`).

### Five corrected cases

These are individual `test … ... ok` results, not just entries in the test list. None of the five emitted a skip. The first four went from `FAILED` in `before.log` to `ok` in `after.log`; the adjacent map comparison went from `FAILED` in `adjacent.log` to `ok` in `pair.log`.

| Test | Final `strict.log` line | Evidence |
| --- | ---: | --- |
| `guard_gets_a_loadout_and_its_keycard_opens_doors` | 3548 | Guard inventory and door permission check. |
| `host_player_matches` | 4191 | Host snapshot, previously mismatched `PlayerEffectsController`. |
| `fresh_player_matches` | 4193 | Fresh player snapshot, previously mismatched effect count. |
| `layouts_match_official_server` | 5480 | Lines 5485–5486: one seed, 448 room identities, 134 exact connector matches, no fallback matches. |
| `map_objects_match_the_official_server` | 3797 | Lines 3802–3811: 582/582 objects matched and 713 identical components after the Surface panel and generator initialization fixes. |

The paired object comparison still lists **45 known differences**: 6 `BreakableDoor`, 7 `PryableDoor`, 32 `WallableSmallNodeRoomConnector`. They are existing exceptions, not 45 additional matches or test skips. The result is not proof of byte-for-byte parity.

### Multiplayer acceptance

`multi.ps1` uses the packaged binary identified by `path.txt`. Each saved `multiplayer-acceptance.json` reports success with all 92 steps passing. `gate.log` records exit 0 for each run.

| Report | Seed | Steps | Elapsed |
| --- | ---: | ---: | ---: |
| `run1\multiplayer-acceptance.json` | 424242 | 92/92 | 62.976 s |
| `run2\multiplayer-acceptance.json` | 424242 | 92/92 | 63.171 s |
| `run3\multiplayer-acceptance.json` | 424242 | 92/92 | 63.544 s |

**276/276** is the sum of three runs of the same suite, not 276 distinct scenarios or a run of the original game client.

## The 14 internal skips

The line number points to the skip message in `strict.log`, directly below the test's stdout heading. A combined file guard identifies a missing **set**, not necessarily which file was missing. Paths are relative to the checkout; keep captures private. The first 11 cases are in `crates/sl-game/tests`, the last three in `crates/sl-mapgen/tests`.

For the table, **world data** means matching `data/schema/schema.json` and `data/world/{identities,mapgen,colliders}.json`. **Walk data** also needs `data/world/{roles,items}.json`. The **12345 pair** means `data/oracle-12345/map_12345.json` and `data/oracle-12345/spawns.json` from the same Dedicated reference. Older or differently named capture directories do not by themselves satisfy these guards.

| # | Line | Test | Why it stopped | Needed fixture |
| ---: | ---: | --- | --- | --- |
| 1 | 2938 | `connector_walls::hcz_door_wall_panels_match_the_official_server` | Extracted data or seed dump incomplete. | World data and the 12345 pair. |
| 2 | 3123 | `door_curves_oracle::lcz_streamed_positions_match_unity_recorded_animator_state` | No private Unity door recording configured. | `SLRUSTED_DOOR_ORACLE` pointing to a `sloracle-door-animation-v1` recording and `SLRUSTED_DOOR_IDENTITIES` pointing to matching LCZ curves. |
| 3 | 3153 | `door_physics::lcz_native_curves_drive_actual_panel_colliders` | Regenerated private curves not supplied. | `SLRUSTED_DOOR_IDENTITIES` with streamed door curves and matching schema, mapgen and colliders. |
| 4 | 3156 | `door_physics::lcz_door_state_machine_matches_unity_open_close_and_reversals` | No private door Oracle configured. | `SLRUSTED_DOOR_ORACLE` with open, close and reversal samples, matching `SLRUSTED_DOOR_IDENTITIES` and world data. |
| 5 | 3159 | `door_physics::walking_through_the_open_ez_gate_is_not_corrected` | No matching embedded keycard gate. | Seed 12345 walk data with `Keycard Pryable GateDoor` in `EZ_GateA` and `room_embedded=true`. |
| 6 | 3162 | `door_physics::walking_through_the_open_surface_gate_is_not_corrected` | No matching embedded unsecured gate. | Seed 12345 walk data with `Unsecured Pryable GateDoor` in `Outside` and `room_embedded=true`. |
| 7 | 3516 | `integration_doors_mapgeo::hcz_bitmasks_match_the_oracle_with_animated_doors` | Seed-specific dump unavailable. | The 12345 pair and world data for animated doors. |
| 8 | 3967 | `motor_ground_oracle::grounded_height_matches_native_character_controller` | No private ground contact recording configured. | `SLRUSTED_FPC_GROUND_ORACLE` pointing to a `sloracle-fpc-contacts-v1` CharacterController trace. |
| 9 | 3997 | `motor_timing::replay_native_dummy_motor_inputs_on_the_same_facility` | Native dummy reference absent. | `data/research/round52-reference/fpc-dummy-v1.json` (`sloracle-fpc-dummy-v1`) and walk data for that facility. |
| 10 | 5055 | `scp953_dragger_reference::native_active_grapple_dragger_force_and_torque` | Native input pair not configured. | `SCP953_NATIVE_TRACE` and corresponding extracted `SCP953_RIG`. |
| 11 | 5085 | `scp953_solver_reference::spawn_all_bodies_and_measure_free_running_error` | Local native inputs not configured. | Matching `SCP953_NATIVE_TRACE`, `SCP953_SCENE`, `SCP953_RIG` and `data/world/{mapgen,colliders}.json` for that scene. |
| 12 | 5464 | `hazards_oracle::hazards_match_official_server_when_always_spawning` | Map data or always-spawn capture set unavailable. | `data/world/mapgen.json` and `data/oracle-hazards/map_*.json` captured with `sinkhole_spawn_chance: 100`. |
| 13 | 5467 | `hazards_oracle::spawn_chance_threshold` | No usable map and hazard reference pair. | `data/world/mapgen.json` and at least one `data/oracle-hazards/map_*.json` whose seed has hazard spawnpoints. |
| 14 | 5502 | `pickups_oracle::items_follow_distribution_rules` | World, schema or pickup capture set incomplete. | `data/world/{mapgen,items}.json`, `data/schema/schema.json` and `data/oracle-items/map_*.json` with pickup capture. |

Rows 5–6 describe missing matches in the generated content, not simply two unset variables. The reported skip does not establish whether the export or the selector is responsible.

**Separate Cargo ignores (9):** one live Central Server key test, three opt-in benchmarks, one manual UDP stress test and four managed-host fixture tests (legacy ABI, custom items, gameplay and public API). They are outside the 2,402 `ok` results. No live service was needed for this documentation update.
