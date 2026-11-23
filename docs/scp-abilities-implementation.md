# SCP abilities implementation — 14.2.9

What was ported, how it is wired, what is autotested and what remains. Companion to
[scp-abilities-audit.md](scp-abilities-audit.md) (the per-ability original-vs-port table).

Base: `origin/main` `152e9a8`. Branch `feat/scp-abilities`, worktree `D:\SLRusted-scp`.
Every gameplay value was read from the decompiled 14.2.9 `Assembly-CSharp.dll` or the extracted
`data/world/roles.json` / `identities.json` / `colliders.json`; none from memory.

## Architecture

Each role follows the SCP-173 pattern:

- A pure module `crates/sl-game/src/scpNNN.rs`: `Params::from_roles` (reads the subroutine
  `SyncIndex` = position in `roles.json` `subroutines` + 1, and the serialized prefab fields),
  `Me`/`Target` input structs, an `Action` enum, and `on_command` / `update` returning
  `Vec<Action>`. No network or session access — fully unit-testable.
- A session integration `crates/sl-game/src/session/scpNNN.rs`: builds the inputs from the
  session state, dispatches `SubroutineMessage` by role in `Session::on_subroutine`, runs the
  actions (RPCs, damage, effects, teleports), and ticks the role in `update_with_doors`'s `tick`
  block.
- Role state spawns/resets in `change_role_inner` and is forgotten in `on_disconnected`.
- Speeds feed `session/movement.rs`'s `update_motor`; movement locks use the `FpcMotor`
  grace-period override path.

All ability traffic is `PlayerRoles.Subroutines.SubroutineMessage` (SyncIndex byte + player id +
role i8 + length-prefixed payload). Cooldowns serialize as f64 `NextUse` then f64 `InitialTime`.
Malformed client input returns `Err(ReadError)` → the sender is disconnected.

## Commits

| Commit | Role | Scope |
|---|---|---|
| `53aef5a` | SCP-049 | attack (CardiacArrest), sense, Doctor's Call, resurrection, corpse indicators, ZombieRole spawn data, zombie shield gate; shared `vision.rs`; curve evaluator accepts WeightedMode.Both |
| `9c7ecc8` | SCP-049-2 | claw attack, consume, bloodlust; `ModelHitboxes::overlap_sphere` + `sl_physics::data::sphere_overlaps_primitive` |
| `c19970d` | SCP-096 | face detection, rage cycle, slap, charge, Try Not To Cry; extractor writes the Head point; `Scp096DamageHandler` |
| `7d71d49` | SCP-173 | tantrum + Stained effect, hazard object, explosion/tesla destruction, stained-kill reward |
| `c15752d` | SCP-106 | attack/Corroding/pocket capture, stalk, sinkhole, Hunter's Atlas, vigor stat, HS gate, speeds; pocket dimension wired (`pd_exit_count`); extractor writes stalk speed + door passability |
| `bd61b09` | SCP-939 | claw, focus, lunge, amnestic cloud, damaged effect; `Scp939DamageHandler`, AmnesiaVision effect; extractor inlines the cloud instance balance |

### Disconnect / wire fixes (agent №6)

| Fix | Cause | Original | Files |
|---|---|---|---|
| SCP-049-2 attack disconnect ("General Error") | `on_attack` / `attack_sphere` read the camera quaternion as 4×f32 (16 bytes); `ScpAttackAbilityBase.ClientWriteCmd` writes a `LowPrecisionQuaternion` (4×i8/127, 4 bytes). A real 11-byte attack payload overran the 23-byte read → `ReadError` → disconnect | `ScpAttackAbilityBase.ServerProcessCmd` (`ReadLowPrecisionQuaternion`) | `scp0492.rs`, `session/scp0492.rs`, shared `geometry::read_low_precision_quaternion` / `write_low_precision_quaternion` (also used by 173 snap, 939 claw, grenades, ragdoll rotation) |
| SCP-939 secondary-lunge ragdoll desync | `Scp939DamageHandler.WriteAdditionalData` wrote the LungeSecondary hit position as a 12-byte `Vector3`; the original writes a `RelativePosition` (waypoint + 3×i16). Every ragdoll reader (`BasicRagdoll.Start` → `ReadRagdollData`) misaligned after a secondary lunge kill | `Scp939DamageHandler.WriteAdditionalData` (`WriteRelativePosition(_hitPos)`) | `damage.rs` (`Kind::Scp939.hit_position` now `RelativePosition`), `scp939.rs` (`Action::Damage.hit_position`) |
| SCP-939 damaged effect silent on shield hits | `on_damaged` lacked the `ShieldOverHealth` curve-match condition, so a shield-only hit (the common case) never played the damaged effect | `Scp939DamagedEffect.CheckDamagedConditions` (`Mathf.Approximately`) | `scp939.rs`, `session/scp939.rs` (passes the role's shield curve) |
| SCP-939 focus RPC waypoint | `focus_rpc` wrote a placeholder waypoint 0; the client resolves the frozen rotation against it, desyncing the focus aim | `Scp939FocusAbility.ServerWriteRpc` (`_relativeWaypoint`) | `scp939.rs` (`focus_rpc_payload`), `session/scp939.rs` (rewrites with the owner's waypoint) |

Diagnostics: `SLRUSTED_SCP_TRACE=1` logs every SCP subroutine command (connection, role, net id,
sync index, payload size) and every read failure that disconnects its sender (`Session::on_subroutine`).

### Follow-up fixes (un-skipped SCP-106 tests, damaged-effect curve)

Regenerating `roles.json` exposed that `roles.py` wrote subroutine AnimationCurves in the raw
Unity `m_Curve` form, which `AnimationCurveData` cannot deserialize — `Scp106Params::from_roles`
returned `None`, so the SCP-106 integration tests had silently skipped. Fixing the extractor
(`_plain` converts `m_Curve` to `keys`/`pre_infinity`/`post_infinity`) un-skipped them and revealed:

| Fix | Cause | Original | Files |
|---|---|---|---|
| Corroding never ticked | `Effects::enable` set the expiry/intensity but never started the tick timer, so a ticking effect enabled through it (Corroding) never dealt `OnTick` damage | `TickingEffectBase.Enabled` resets `_timeTillTick` on the 0→1 transition | `effects.rs` (`enable` restarts ticks when the effect was off) |
| Damaged effect silent on shield hits (curve) | the curve was evaluated at the raw health (2500), clamping to the last key; it is keyed by normalized health, and `me.hume_shield` is already the pre-damage shield | `Scp939DamagedEffect.CheckDamagedConditions` + `HsMax` (`NormalizedValue`) | `scp939.rs` (`Me.max_health`, normalize), `session/scp939.rs` |
| SCP-106 capture into the void (test) | the fixture had no waypoint near the pocket room (y −300); the capture's relative position overflowed i16 and clamped to −128 | `RelativePosition.TryCompressPosition` clamps | `tests/scp106.rs` (pocket waypoint anchor) |

`data/world/roles.json` must be regenerated (`tools/asset-extract/extract.py ... roles`).

## Tests

Unit tests live in each module; integration tests in `crates/sl-game/tests/scpNNN.rs` (they skip
when `data/` is missing). Counts:

| Role | Unit | Integration |
|---|---|---|
| SCP-049 | 12 | 9 |
| SCP-049-2 | 6 | 8 |
| SCP-096 | 6 | 7 |
| SCP-173 (tantrum) | — | 4 |
| SCP-106 | 8 | 7 |
| SCP-939 | 10 | 7 |

Regression tests added for the disconnect/wire fixes (each fails on the old code):

- `scp0492::claw_attack_accepts_the_clients_low_precision_quaternion` (integration): a real
  `LowPrecisionQuaternion` attack payload (90° yaw miss + identity hit) — the old 4×f32 read
  returned `Err` and disconnected.
- `damage::scp939_lunge_secondary_writes_the_hit_position_as_a_relative_position` (unit): asserts
  the exact wire bytes and that a client-style reader consumes them with no remainder.
- `damage::scp939_lunge_secondary_velocity_points_away_from_the_hit` (unit).
- `scp939::damaged_effect_fires_when_the_shield_matches_the_curve`,
  `..._stays_silent_when_the_shield_is_off_curve`, `..._fires_when_the_shield_breaks`,
  `..._does_not_fire_on_lethal_damage` (unit).
- `scp939::damaged_effect_fires_on_a_shield_only_hit`,
  `scp939::focus_rpc_carries_the_owners_waypoint` (integration).

`cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace --no-fail-fast` and `cargo build --release -p slrusted` all pass.

## Data regeneration

The extractors were extended; `data/world` must be regenerated with the current scripts:

- `roles.json`: SCP-096 Head point (`_head_point`), SCP-106 `_stalkSpeed`, SCP-939 cloud instance
  balance inlined into `Scp939AmnesticCloudAbility`.
- `identities.json`: `IScp106PassableDoor` flags (`scp106_passable`, `scp106_restrict_locked`).

```
python -I tools/asset-extract/extract.py "<SCPSL_Data>" data/world roles
python -I tools/asset-extract/extract.py "<SCPSL_Data>" data/world identities
```

`data/schema/schema.json` was regenerated with `tools/schema-extract` (14.2.9). `data/` is
git-ignored and never committed.

## Not ported (honest gaps)

- **SCP-079** — whole role (cameras, energy, tiers, facility control, recontainer). Not a
  supported role yet. Large multi-subsystem; left whole, not stubbed.
- **SCP-3114** — whole role (identity, disguise, fake model, strangle, dance, slap,
  ragdoll-to-bones). Holiday-only spawn; disguise tightly coupled to model/inventory. Left whole.
- **SCP-939 mimicry** (voice recorder/transmitter/environmental) and **ripples** — the Mimicry
  voice channel and privacy flags are stored, but recording/playback and the ripple triggers are
  not ported.
- **SCP-096 pry gate** (`Scp096PrygateAbility`).
- **SCP-049 / SCP-049-2 / SCP-096 / SCP-106 / SCP-939 chase themes** — client-side music, no
  server state.
- **SCP-049-2 growl** — the 14.2.9 prefab's `_sounds` array is empty, so the original never sends
  it; deliberately not ported.
- **SCP-173 hitbox precision** — upright capsule approximation; per-bone hitboxes not ported.
- **SCP-106 pocket item manager** — modeled (`pocket_dimension.rs`) but not wired to spawned
  pickups.
- **Seasonal** (SCP-1507/956/2536) — not normal-round roles.

No role here is client-verified; the owner tests with the game client. See the manual checklist
in the final report.