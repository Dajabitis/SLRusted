# Final integration: `integration/slrusted-final`

This report records how the finished agent branches were combined into one buildable, tested
branch, what was recovered from interrupted work, where conflicts were resolved by hand, and what
is still missing. Nothing here was merged or pushed to `main`.

## Outcome

- Branch: `integration/slrusted-final`, created from `main` at `152e9a8`.
- Worktree: `D:\SLRusted-final` (the shared `D:\SLRusted\target` cache is used for builds; the
  `data/` junction points at the usual local extracted data, which is git-ignored).
- 13 merge commits, 128 commits in total on top of `152e9a8` (the tip includes the door/gate collision series).
- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace --no-fail-fast` (1019 passed, 0 failed, 1 ignored, 148 suites) and
  `cargo build --release -p slrusted` all pass.
- The official Unity client was **not** verified: the client install on this machine is IL2CPP and
  the protocol/timing checks below come from the Rust server, its own client emulator (`sl-bot`),
  the protocol replay tools and the extracted assets. Manual in-client verification is still
  required (see `STATUS.md`, "Ручная проверка официальным клиентом").

## Included branches

| Source branch | Source HEAD | Merge commit |
| --- | --- | --- |
| `feat/protocol-audit` | `7984b58` | `d7ce9dc` |
| `feat/perf-release` | `7063d3c` | `1643bad` |
| `feat/testing-lab` | `e0307d9` | `2b9b7f6` |
| `feat/server-ops` | `fca4c88` | `6c5138d` (brace fix `d8507b1`) |
| `feat/scp-abilities` | `696eb0f` | `bfb542a` |
| `feat/weapons` | `e52f529` | `9d120be` |
| `feat/scp079` | `d792000` | `e9147db` (duplicate `Session::room_count` removed in `5e735aa`) |
| `feat/scp3114` | `14fff14` | `9caef9b` |
| `feat/ra-complete` | `630c0bc` | `21299dd` |
| `feat/swarm-17` | `ce4aad1` | `5de345c` |
| `feat/admin-toys` | `4e11b32` | `d884f6e` |
| `integration/sprint9` | `3aa987b` | `8d8c2c1` |

`integration/sprint9` contained only `feat/protocol-audit` on top of `main`, so its content was
already in through `d7ce9dc`; the merge records ancestry and changes no files.

`feat/admin-toys` is fully contained in the assembled tree: its commits are older than
`integration/doors-914-mapgeo` (already in `main`) and its only unique patch, the SSS
null-plaintext fix (`deddfd8`), is present in `main` as `a2605cf`. The merge was resolved with
`--ours` on the ten conflicted files and is content-neutral; it is kept so that the branch is
recorded as merged.

Already in `main` before this work, therefore not merged again: `fix/map-geometry` (`c13b833`),
`scp914-animation` (`633f9c3`), `integration/doors-914-mapgeo` (`6ed2fd3`).

Out of scope and left unmerged: `codex/facility-events` (`991a85e`, a 35-line Pocket World trigger
extraction helper) — it is not part of the finished agent work and does not affect the server build.

## Recovered WIP

- `feat/scp-abilities`: the interrupted SCP-939 work is committed as `696eb0f` on the branch and
  arrived through `bfb542a`. It compiles and is covered by the SCP-939 suites; the remaining
  mimicry/ripple pieces are still listed as unfinished below (this was known WIP, not silently
  dropped).
- `feat/scp3114`: the interrupted SCP-2536 work was repaired on the branch and committed as
  `14fff14` (25 compile errors: `GiftGateContext` lifetime, `Health` no longer `Copy`, borrow
  split in `give_gift_item`, `inventory::is_keycard` and keycard constants, `Scp173::clear_cooldowns`,
  50/50 StarterCard, missing `SpeedBoost` arm). It is included through `9caef9b`.
- `feat/swarm-17`: the interrupted SCP-244 work is committed as `ce4aad1` and included through
  `5de345c`.
- `feat/scp3114` also contains the recovered SCP-956/559/1507/2536 holiday objects and the
  `gameplay.active_holiday` gate.
- The unexplained probes `zz_probe.rs` / `zz_probe2.rs` from agent #25 were deliberately not
  adopted; they are not part of the final tree.

## Conflicts resolved by hand

- **`feat/server-ops`** (`6c5138d`): unbalanced brace in `sl-config/src/lib.rs` after the config
  merge, fixed in `d8507b1`.
- **`feat/scp-abilities`** (`bfb542a`), **`feat/weapons`** (`9d120be`), **`feat/scp079`**
  (`e9147db`): documentation unions plus code overlaps in `doors`, `inventory`, `firearms`,
  `effects` and `session`; each was resolved by combining both behaviours, not by picking a side.
  The SCP-079 merge left two `Session::room_count` definitions (`facility.rs` and
  `session/scp079.rs`); the one in `session/scp079.rs` was removed in `5e735aa`.
- **`feat/scp3114`** (`9caef9b`) — the largest resolution: `lib.rs`, `zones.rs`,
  `sl-mapgen/curve.rs`, `sl-config`, `effects.rs` (`ALL` is now 42 effects), `damage.rs` (both
  `RagdollRecord` and `RagdollInfo` kept; took the `spawn_at` refactor and moved the corpse data to
  `geometry::write_low_precision_quaternion`), `inventory.rs` (`tape_requests` inside `Inventories`,
  both `set_config_limits`/`take_tape_requests` and `owner_of`/`has_item`), `voice.rs`
  (`scp079_can_transmit` + `scp3114_disguised`), `session/movement.rs` (flamingo → 049 → … speed
  chain, `strangle_locked` folded into `movement_locked`), `main.rs` (all SCP constructors),
  `tools/asset-extract/roles.py`, and ten blocks in `session.rs` (fields, voice flags, disconnect,
  player added, role change, dispatch with the SCP-3114/flamingo early returns, death ragdoll with
  `spawn_with_unit_name` plus the 049 kill, damaged handlers). `AddReason::Scp2536` was then added
  to the revolver and shotgun ammo paths to match `ItemAddReason.Scp2536` in the decompiled game.
- **`feat/ra-complete`** (`21299dd`): `Cargo.lock` (kept `rand 0.8.8` and added `regex`),
  `admin/commands/gameplay.rs` (kept the SCP-079 experience commands and the RA additions),
  `admin/mod.rs`, `session.rs` (kept both late-join blocks without the duplicated `started`),
  `tools/asset-extract/extract.py` (usage string, `seasonal` and `cassie` targets), plus
  `PLAN.md`, `README.md` and `STATUS.md`. The new `Ctx::query` field was propagated to all eight
  test fixtures; two duplicated `let started = self.started_at?;` bindings were collapsed.
- **`feat/admin-toys`** (`d884f6e`): documentation, `admin_toys.rs`, `session.rs`,
  `session/sss.rs`, `spawnpoints.rs` and both extractors resolved to the `main` side after checking
  that the branch changes nothing unique there (its diff against `152e9a8` in those files is
  deletions only).
- **`feat/swarm-17`**, **`integration/sprint9`**: merged without conflicts.

## Extracted data used for verification

`data/` is git-ignored and was not committed. The typetree generator cannot load the IL2CPP client
install on this machine, so the dedicated server installation
(`SCP Secret Laboratory Dedicated Server/SCPSL_Data`, Mono assemblies) was used as the extraction
source:

- `identities.json` and `roles.json` were regenerated: the old `identities.json` predated the
  SCP-956/559/2536 behaviour extraction, which made `seasonal_objects::pinata_params_come_from_the_prefab`
  fail on missing settings.
- `seasonal.json` was generated for the first time (4 spawnables, 171 spawnpoints in 57 rooms), so
  the holiday fixtures in `seasonal_objects` now run instead of skipping.
- `mapgen.json`, `colliders.json`, `items.json`, `cassie.json` and `elevators.json` were already
  regenerated by the source branches on 2025-11-23 and were reused unchanged.

## Verification

Run from `D:\SLRusted-final` with the shared target directory:

| Check | Result |
| --- | --- |
| `cargo fmt --all --check` | clean |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| `cargo test --workspace --no-fail-fast` | 1019 passed, 0 failed, 1 ignored (148 suites) |
| `cargo build --release -p slrusted` | `target/release/slrusted.exe`, 15.5 MB |
| `sl-bot` smoke (`tools/sl-bot/tests/load.rs`) | `two_clients_join_and_stay_connected`, `five_clients_with_reconnect_churn` passed |

The single ignored test is `live_central_server_token_key` ("talks to the real Central Server"),
which needs the live authentication service.

Coverage relevant to this integration, all green

- SCP-079 (`scp079`, unit tests plus the `Ctx::query` RA paths), SCP-939 (`scp939`), SCP-106
  (`scp106`), SCP-3114 (`scp3114`), SCP-244 (`scp244` unit tests and `special_items`), SCP-1507
  and the seasonal objects (`scp1507`, `seasonal_objects`, `seasonal_colliders`);
- weapons and Micro-HID (`firearms`, `microhid`, `revolver`, `shotgun`, `disruptor`, `scp127`,
  `jailbird`, `scp1509`), inventory (`inventory`, `item_states`, `items_oracle`, `ammo_armor`);
- grenades and the seasonal projectiles (`grenades`, `flyby`: the precomputed flight, the swept
  hitboxes, the snowball's 15/30/60 direct damage and the special coal's teleport onto the nearest
  SCP);
- the SCP-079 HID-stopped reward (`scp079`: the `CycleController.OnPhaseChanged` wind-down event
  and the holder's death both call `HidStoppedReward`, with its readiness, room-mark, nearby-SCP
  and damage-cooldown gates);
- Remote Admin (`disarm_commands`, `name_scale_commands`, `keycard_commands`, `loadout_commands`,
  `enkey_commands`, `cassie_commands`, `admin_toys*`, `remote_admin` unit tests), Query Server
  (`server_ops`), authentication/pre-authentication (`auth`, `auth_flow`, `preauth`), SSS
  (`sss_examples`, including the null-plaintext response);
- door and gate collision (`door_physics`: the wall/embedded doors, the closing door, the open and
  closed walks through the `Outside` and `EZ_GateA` pryable gates, the panel travel of the opening
  door and the interrupt thresholds, `motor`: the facility walk with fall damage);
- late join and round lifecycle (`round_lifecycle`, `late_join` cases in `client_messages`),
  round restart/soak (`soak`), fragmentation and limits (`litenet` `limits`,
  `incomplete_fragment_assembly_times_out`), protocol decoders (`schema_decoders`,
  `protocol`/`replay`).

## Not implemented / still open

- The Marshmallow Man item's swing/RPC/hitreg/damage core, SCP death CASSIE and evil cackle
  (`TraumatizedByEvil`, 5 m, public cooldown RPC) are ported, and SCP-021-J marks held instances
  evil. Its direct AHP-on-kill, 3 HP/s evil regeneration, auto-select, interaction blockers,
  `AllowDropping` gate, public holster RPC and `ScpOverride` door permission are ported. An
  active `MarshmallowEffect` applies 0.75 damage, 1.55 movement and no sprint, and its
  `1 -> 255` transition at `TimeLeft <= 1.1` requests the equipped item's holster (`0 -> 255`
  does not). Its cackle audio, effect-driven item removal lifecycle, friendly-fire modifier,
  `SugarCrave` and item creation remain open.
- SCP-939 mimicry (voice recording/playback) and the ripples/audio-visibility layer; SCP-096 pry
  gate.
- CASSIE death-of-SCP announcements for handlers other than Marshmallow Man, Halloween content,
  Hubert Moon and the remaining seasonal CASSIE lines.
- Remaining Remote Admin commands: `dummies`, `visualizecolliders`, `audiopooldebug` (the last
  two are client-side), `externallookup` (Central Server), `stripdown`, `subscribe`/`unsubscribe`
  (see `docs/remote-admin-audit.md`). The admin commands added after this report (`elevator`,
  `setconfig`, `reloadconfig`, `remoteconsole`, `redirect`, `rids`, `line`, `stare`, `096state`,
  `scp3114history`, spawn protection and `friendlyfiredetector`) are listed in `STATUS.md`.
- Global bans/badges and the full Central Server registration/heartbeat flow
  (`docs/central-server-gaps.md`); the badge/authenticator parsers exist, their application to
  players does not.
- SCP-330 seasonal candy variants, the seasonal projectiles' client-only pieces (the
  destroyed-projectile fragments, `RpcStopProjectile`/`RpcBonk` and the holiday-gated `Snowed`
  effect; the extractor now exports the prefab data, but `data/world/items.json` still needs
  regeneration and runtime wiring), SCP-244 target state during door movement,
  coffee/other interactive object audit.
- Full damage/effect matrix between roles, remaining `IInventoryRole` restrictions (including
  SCP-3114 item locks), window/glass destruction from all damage sources, and the remaining
  death-screen/ragdoll handlers.
- Official-client verification of cameras, GUI, sounds and timings; two-player physics, elevator
  passengers and late-join scenarios under online authentication.
- The reported "gate looks open but the server still blocks/pushes me": the closed-gate
  tunnelling it is most likely caused by is fixed (the movement sweeps read the 1/256 m network
  copy of the pose), but the symptom itself was not reproduced by the server-side walks and
  needs the official client. The gate animation curve is also still linearized between its
  extracted endpoints. See `docs/door-collision-stability.md`.

## Final state

- Last integration commit before this report: `af06768` ("cargo fmt after the integration merges").
- Follow-up ports on the same branch: `676dfdd` (report and HID reward status), `ccdbbe6` (the
  remaining Remote Admin commands), `9ae34da` (the friendly fire detector), `13d8195` (black candy
  teleport, Anti-SCP-207 death save, Vitality), the seasonal projectile port, the SCP-079
  HID-stopped reward, the SCP-1853 `CardiacArrest`/`RageTarget` dangers, the grenade chain
  reactions and the door/gate collision stabilization (`9a04dac`..`d45885b`).
- `git log --oneline` lists the full series above; the branch tip is the newest commit.
- Push: `git push -u origin integration/slrusted-final` (no force push). Remote branch:
  `origin/integration/slrusted-final`. `main` was not touched.
