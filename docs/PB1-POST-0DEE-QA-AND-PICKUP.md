# PB1: changes after the 0dee3264 QA candidate

The deployed RC is unchanged. This note describes the local `71444f6a`
integration slice. Each row identifies the focused offline test and source
commit; it does not claim a workspace rerun or client acceptance on this HEAD.

| Change | Focused evidence |
|---|---|
| Round display time starts at the lobby countdown transition `Timer = -1`, before role assignment. It does not start players or assign roles earlier. | `18a252bc` (source `ffcea635`), `round_lifecycle::late_join_disconnect_reconnect_and_summary_restart_follow_the_session_path`. |
| SCP-1576 transmission uses the item's wall-clock stopwatch; its serial-scoped global cooldown begins after transmission and advances in level time. | `28dbdb34` (source `5b4a8f00`), `scp1576::pb1_headset_global_cooldown_counts_level_time_after_transmitting`. |
| Rust pickup spawn accepts an explicit initial rotation. | `71444f6a` (source `35dfb0a9`), `slforge_sdk::pickup_pose_tests::explicit_rotation_reaches_initial_pickup_motion_and_default_stays_upright`. |

On the owner thread, `Game::spawn_pickup_with_rotation(&mut self, kind: ItemType, position: [f32; 3], rotation: [f32; 4]) -> Result<Pickup>`
takes world-space position and a unit quaternion in `[x, y, z, w]` order.
It does not normalize or pin the object in place. The former
`spawn_pickup(kind, position)` still spawns it upright; ABI22 is unchanged.

```rust
use sl_game::slforge_sdk::{Game, ItemType, Pickup, Result};

fn drop_medkit(game: &mut Game<'_>, position: [f32; 3]) -> Result<Pickup> {
    let q = std::f32::consts::FRAC_1_SQRT_2;
    game.spawn_pickup_with_rotation(ItemType::MEDKIT, position, [0.0, q, 0.0, q])
}
```

**Stock-client QA remains NOT RUN:** shotgun unload/reload and animation,
Outline recipient/lifecycle visuals, and AudioLog positional playback,
mid-clip join and cooldown. Offline wire/timing tests do not establish any
of those client results.
