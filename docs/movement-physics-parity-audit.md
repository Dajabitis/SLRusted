# Movement/physics parity audit: FPC timing and corner overrides (2026-11-27)

Scope: SCP:SL **14.2.9**, Unity 6000.0.43f1. The authoritative reference was the decompiled
`Assembly-CSharp.dll` from the dedicated-server installation, read outside the repository.
The tests use locally extracted `data/world` and `data/schema`; `data/` is git-ignored and is not
part of the change. No official game client was launched: client verification remains with the
owner (see `CLIENT_QA_REQUIRED`).

## Finding

A proven timing mismatch existed in the server's FPC motor. While `IdleMode` is active, Unity
advances simulation (and therefore `Time.deltaTime`) at `0.01x` wall-clock, but Rust passed a
wall-clock `dt` into the motor. Gravity, stamina, crouch interpolation, step offset and the
horizontal follow limit therefore ran up to **100x** too fast. A legal client could end up
outside the server's own continuous pose and receive `FpcPositionOverrideMessage`.

This was not proven to be the only cause of the originally reported sharp-corner rollback: no
client trace with seed, coordinates and timestamps was supplied. It is a real, reproducible
server-side defect and is fixed; sharp-corner and timing regressions were added to bound the
remaining server-side risk.

## Original 14.2.9 mechanics

- `FpcSyncData` serializes movement state, a custom bit, optional rotation and an optional
  `RelativePosition`. It has **no timestamp and no position history**, so latency compensation
  by rewinding the motor would be an SLRusted-specific invention rather than parity.
- `FpcMotor.DesiredMove` works on the server's own `Position` and the last received position:
  - horizontal gap below `0.03` m: no move;
  - gap minus `0.5` m below `_lastMaxSpeed` and vertical gap below
    `max(JumpSpeed, |MoveDirection.y|)`: move horizontally toward the client;
  - otherwise: override the client's position, at most once per `0.4` s.
- `FpcMotor.UpdatePosition` projects the desired horizontal move onto the ground plane, and
  `GetFrameMove`/`Move` scale it by **`Time.deltaTime`**, clamp it to the received delta and pass
  it to `CharacterController.Move`. Gravity and fall velocity also use `Time.deltaTime`.
- `IdleMode` slows Unity time to `0.01x` while network and wall time continue normally.

## Rust path

1. `Session::on_fpc_from_client` validates `SyncData` and stores the requested state, relative
   position and jump bit in `Motor::receive`; rotation is applied immediately.
2. The main loop polls packets, derives `simulation_now`/`simulation_dt` from the scaled Unity
   clock, and calls `Session::update_with_doors` on gameplay ticks.
3. `update_movement` → `update_motor` computes role/inventory/effect speed, stamina, crouch,
   gravity and noclip/locks. `motor::follow` applies the `0.5` m tolerance and speed cap;
   `motor::sweep` moves the capsule against colliders and slides along them; `Vertical::step`
   applies gravity, jumps, ground and fall damage.
4. `Follow::Rejected` sets the override flag subject to the `0.4` s cooldown, and
   `FpcPositionOverrideMessage` is sent.

The previous `update_with_doors` call computed `dt` from wall time and passed it both to
systems that intentionally use wall time (for example SCP-3114 subroutines) and to
`update_movement`. The fix keeps the wall `dt` for the former and gives the motor
`simulation_dt.max(0.0)`, matching `Time.deltaTime`.

## Fix

`crates/sl-game/src/session.rs`:

```rust
let motor_dt = simulation_dt.max(0.0) as f32;
self.update_movement(players, world, server, motor_dt, now);
```

No override threshold was enlarged, collision checks were not disabled, client positions are not
trusted blindly, and no unbounded latency history was introduced.

## Evidence

### Timing regression

`crates/sl-game/tests/motor_timing.rs` builds a real generated Facility and drives actual
`SyncData` packets through `Session`. The simulated client samples its own
`CharacterController.Move` path with the **same** capsule and `sweep` as the server, so it cannot
walk through walls.

Before the fix, one idle tick of `0.2` s wall / `0.002` s simulation at seed `12345`,
Class-D sprint speed `5.4`, start `[31.317142, 100.87158, 79.23]`:

```text
idle: corrections=0 moved=0.664  (expected about 0.011)
```

After the fix, the same case:

```text
idle: corrections=0 moved=0.008
```

### Legal walks

All cases below produced `corrections=0`. The largest horizontal lag was `0.023` m.

| Case | Seed | Start | Result |
|---|---:|---|---|
| Straight | 12345 | `[31.317142, 100.87158, 79.23]` | lag 0.004 m |
| 90° turn | 12345 | same | lag 0.023 m |
| Reverse | 12345 | same | lag 0.003 m |
| Zigzag | 12345 | same | lag 0.003 m |
| Wall corner | 12345 | same | lag 0.023 m |
| 90° turn | 777 | `[31.32286, 100.87158, 79.23]` | lag 0.003 m |
| Wall corner | 2024 | `[35.068573, 100.871574, 70.77]` | lag 0.003 m |

Network/timing matrix at seed `12345`: 30 Hz packets, 60 Hz with 20 ms delay, 60 Hz with 50 ms
delay + 50 ms jitter, 20 Hz with every 7th packet dropped, 60 Hz with every 5th duplicated, and
30 Hz packets on a 10 Hz server tick. Every case produced `corrections=0`, lag at most
`0.023` m.

`motor.rs::a_two_plane_corner_turn_never_rejects_a_legal_client` also sweeps a 90-step turn at a
concave two-plane corner (30 Hz, 5.4 m/s) with both normals active: no `Follow::Rejected`, lag
below 0.5 m. The previously suspected “double projection” of an already projected vector was
examined and rejected as a root cause; no production code was changed for it.

### Negative controls

- 10 m teleport from `[31.317142, 100.87158, 79.23]`: `corrections=1`.
- 6 m per tick speed hack: `corrections=1`.
- 0.2 s packet gap followed by legal movement: `corrections=0`, recovery lag `0.004` m.
- Existing `door_physics.rs` regressions cover walking through open and closing doors,
  including a room-embedded door, and confirm closed doors still block.

## Final verification

All checks were run from this worktree with exit codes captured directly:

| Check | Exit | Result |
|---|---:|---|
| `cargo fmt --all --check` | 0 | clean |
| `cargo clippy --workspace --all-targets -- -D warnings` | 0 | no warnings |
| `cargo test --workspace --no-fail-fast` | 0 | 1071 passed, 0 failed, 1 ignored across 157 result summaries |
| `cargo build --release -p slrusted` | 0 | built |
| `git diff --check` | 0 | no whitespace errors |

The new `motor_timing` suite ran all five tests in the workspace pass; no tests were filtered
out. This is server-side evidence only; see `CLIENT_QA_REQUIRED`.

## Limits

- The packet delay, jitter, loss, duplication and tick-rate variations are deterministic local
  simulations. They are not a real network, a real Unity client or proof of input timing.
- `FpcSyncData` has no timestamp; the harness cannot reproduce the client's frame scheduling or
  animator-driven camera/contact changes.
- The original corner report lacked `SLRUSTED_MOTOR_TRACE=1` output. The audit proves a timing
  bug and shows legal corners pass after the fix, but cannot claim the client-observed event was
  definitively caused by it.
- Tests needing `data/` skip when it is absent. No extracted assets or decompiled code were
  added to git.

## CLIENT_QA_REQUIRED

The owner should run the official 14.2.9 client against this worktree:

1. Build this checkout, regenerate local data if stale, and start with
   `SLRUSTED_MOTOR_TRACE=1` set in the environment.
2. Check seeds `12345`, `777` and `2024` as Class-D: straight walk, 90° turns around room walls
   and door frames, reverse, zigzag, a concave corner, and a walk through an open then closing
   door. Record seed, coordinates and trace lines for any correction.
3. Repeat immediately after an idle-mode → active transition; this is the case the `dt` fix
   changes. Confirm no false override or one-frame jump.
4. Repeat with sprint, crouch, jump, a drop and an elevator ride. Confirm stamina and fall
   damage advance at normal speed after idle.
5. Negative checks: a real teleport/speed hack must still be overridden and walls must still
   block. Do not accept a build that passes only the positive cases.

Known flaky tests (SCP-079/Micro-HID reward and the Facility-reload smoke test) must be tracked
separately from these regressions; they are not evidence for or against this fix.
