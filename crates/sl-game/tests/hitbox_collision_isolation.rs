//! Regressions for the client report of hitboxes pushing players. The server keeps damage
//! hitboxes in a private query world (see `hitboxes.rs`); no map, door or chamber collider may be
//! authored on the `Hitbox` layer, and `Player` must not collide with it. Needs `data/` (skipped
//! otherwise). This proves the server invariant only; a Unity client is still required to decide
//! whether the reported contact came from client-side prediction or another source.

use std::path::Path;

use sl_physics::data::ColliderFile;

#[test]
fn player_never_collides_with_the_hitbox_layer() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/world/colliders.json");
    if !path.exists() {
        eprintln!("skipped: extracted data missing");
        return;
    }
    let data = ColliderFile::load(&path).unwrap();
    let player = data
        .layers
        .iter()
        .position(|name| name == "Player")
        .expect("regenerate colliders.json: Player layer missing");
    let hitbox = data
        .layers
        .iter()
        .position(|name| name == "Hitbox")
        .expect("regenerate colliders.json: Hitbox layer missing");
    let player_mask = data.collision_matrix[player];
    let hitbox_mask = data.collision_matrix[hitbox];
    assert_eq!(
        player_mask & (1 << hitbox),
        0,
        "Player collides with Hitbox (mask 0x{player_mask:08X})"
    );
    assert_eq!(
        hitbox_mask & (1 << player),
        0,
        "Hitbox collides with Player (mask 0x{hitbox_mask:08X})"
    );

    let mut on_hitbox = Vec::new();
    for (prefab, colliders) in &data.prefabs {
        for collider in colliders {
            if collider.layer as usize == hitbox {
                on_hitbox.push(format!("{prefab}:{}", collider.path));
            }
        }
    }
    assert!(
        on_hitbox.is_empty(),
        "world colliders were authored on the Hitbox layer: {on_hitbox:?}"
    );
}
