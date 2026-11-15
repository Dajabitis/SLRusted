//! A Class-D's model hitboxes from roles.json: shots from the front find the head, the body and
//! the legs at their heights, and miss beside the model. Needs the extracted data (skipped
//! otherwise).

use std::path::Path;

use sl_game::damage::Hitbox;
use sl_game::hitboxes::ModelHitboxes;
use sl_game::roles::role;
use sl_game::spawnpoints::{HumanRoleData, base_role};

#[test]
fn class_d_hitboxes() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/world/roles.json");
    if !path.exists() {
        eprintln!("skipped: extracted data missing");
        return;
    }
    let roles: Vec<HumanRoleData> =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let class_d = base_role(&roles, role::CLASS_D as i32).unwrap();
    let movement = class_d.movement.as_ref().unwrap();
    let model = ModelHitboxes::new(
        movement
            .model
            .as_ref()
            .expect("roles.json has no model hitboxes: regenerate it (extract.py ... identities)"),
    )
    .unwrap();
    // The capsule's center 0.9 m above the floor; level shots from 5 m away at a height above
    // the floor, at a player facing the shooter (yaw 180) and facing away (yaw 0).
    let center = [0.0, 0.9, 0.0];
    let shot = |height: f32, yaw: f32| {
        model
            .raycast(center, yaw, [0.0, height, -5.0], [0.0, 0.0, 1.0], 10.0)
            .map(|h| Hitbox::from_type(h.kind))
    };
    for yaw in [0.0, 180.0] {
        assert_eq!(shot(1.65, yaw), Some(Hitbox::Headshot), "head, yaw {yaw}");
        assert_eq!(shot(1.2, yaw), Some(Hitbox::Body), "chest, yaw {yaw}");
        assert_eq!(shot(0.4, yaw), Some(Hitbox::Limb), "legs, yaw {yaw}");
    }
    assert_eq!(shot(2.3, 0.0), None, "over the head");
    assert!(
        model
            .raycast(center, 0.0, [1.0, 1.2, -5.0], [0.0, 0.0, 1.0], 10.0)
            .is_none(),
        "beside the model"
    );
}
