# Rust SLForge: find the player's current room

In a Rust owner-thread hook, read the player's room just before applying
room-based plugin logic rather than caching the last room:

```rust
use sl_game::slforge_sdk::{Game, Player, Result};

fn room_anchor(game: &Game<'_>, player: Player) -> Result<Option<[f32; 3]>> {
    player.current_room(game)?.map(|room| room.position(game)).transpose()
}
```

This uses the authoritative Session position and native room resolver, as
managed `Player.TryGetRoom` already does. It is not a nearest-room guess.
No current room is `Ok(None)`. A stale player returns `Error::Stale`;
resolve a fresh player on the owner thread after role change or reconnect.
The returned Room is scene-scoped and must not be used across a new round's
scene. Room position is its origin, not a safe teleport destination.
No ABI22 or managed code changes are required.

Targeted fixture: `cargo test --offline --locked --jobs 2 -p sl-game --test custom_items -- public_api::rust_player_current_room_uses_authoritative_position_and_life --exact`
with the shared Cargo target, verified PB1 data and `SLRUSTED_STRICT_FIXTURES=1`.
