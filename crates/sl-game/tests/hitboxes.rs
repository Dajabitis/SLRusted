//! A Class-D's model hitboxes from roles.json: shots from the front find the head, the body and
//! the legs at their heights, and miss beside the model. Needs the extracted data (skipped
//! otherwise).

use std::path::Path;

use serde::Deserialize;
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

#[derive(Deserialize)]
struct PoseOracle {
    models: Vec<OracleModel>,
}

#[derive(Deserialize)]
struct OracleModel {
    role: i32,
    scenarios: Vec<OracleScenario>,
}

#[derive(Deserialize)]
struct OracleScenario {
    name: String,
    airborne_frames: Option<usize>,
    frames: Vec<OracleFrame>,
}

#[derive(Deserialize)]
struct OracleFrame {
    frame: usize,
    matrices: Vec<[f32; 12]>,
    #[serde(default)]
    rays: Vec<OracleRay>,
}

#[derive(Deserialize)]
struct OracleRay {
    origin: [f32; 3],
    hitbox: i16,
    distance: f32,
}

#[test]
fn animated_class_d_hitboxes_match_native_server_rays() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let path = root.join("oracle-hitboxes/hitbox_poses.json");
    let roles = root.join("world/roles.json");
    if !path.exists() || !roles.exists() {
        eprintln!("skipped: need SLORACLE_HITBOXES capture and extracted roles.json");
        return;
    }
    let oracle: PoseOracle = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let roles: Vec<HumanRoleData> = serde_json::from_slice(&std::fs::read(roles).unwrap()).unwrap();
    let mut data = base_role(&roles, i32::from(role::CLASS_D))
        .unwrap()
        .movement
        .as_ref()
        .unwrap()
        .model
        .clone()
        .expect("regenerate roles.json for model hitboxes");
    // The oracle isolates the Animator with an identity root and keeps the prefab scale.
    data.local_position = [0.0; 3];
    data.local_rotation = [0.0, 0.0, 0.0, 1.0];
    let model = ModelHitboxes::new(&data).unwrap();
    let class_d = oracle
        .models
        .iter()
        .find(|m| m.role == i32::from(role::CLASS_D))
        .unwrap();
    let mut shots = 0;
    let mut pose_changed_a_hit = false;
    for name in [
        "standing",
        "forward_walk",
        "backward_walk",
        "left_walk",
        "right_walk",
        "forward_sprint",
        "standing_airborne",
        "standing_landing",
    ] {
        let mut scenarios = class_d
            .scenarios
            .iter()
            .filter(|s| s.name == name)
            .peekable();
        assert!(
            scenarios.peek().is_some(),
            "regenerate the hitbox oracle with {name}"
        );
        for scenario in scenarios {
            let first = &scenario.frames[0];
            if let Some(start) = scenario.airborne_frames {
                let air = class_d
                    .scenarios
                    .iter()
                    .find(|s| s.name == "standing_airborne")
                    .unwrap();
                assert_eq!(
                    first.matrices, air.frames[start].matrices,
                    "landing entry at frame {start}"
                );
            }
            for frame in &scenario.frames {
                for ray in &frame.rays {
                    let cast = |matrices| {
                        model.raycast_in_pose(
                            [0.0; 3],
                            0.0,
                            matrices,
                            ray.origin,
                            [0.0, 0.0, 1.0],
                            10.0,
                        )
                    };
                    let hit = cast(&frame.matrices);
                    let index = hit.map_or(-1, |h| i16::from(h.index));
                    assert_eq!(
                        index, ray.hitbox,
                        "{name} frame {} {:?}",
                        frame.frame, ray.origin
                    );
                    if let Some(hit) = hit {
                        assert!(
                            (hit.distance - ray.distance).abs() < 0.01,
                            "{name} frame {} {:?}: {hit:?} vs {}",
                            frame.frame,
                            ray.origin,
                            ray.distance
                        );
                    }
                    pose_changed_a_hit |=
                        cast(&first.matrices).map_or(-1, |h| i16::from(h.index)) != index;
                    shots += 1;
                }
            }
        }
    }
    assert!(shots > 100, "regenerate the hitbox oracle with native rays");
    assert!(
        pose_changed_a_hit,
        "the same ray should find a different hitbox as the pose moves"
    );
}
