//! The warhead's data from `identities.json`: the controller's scenarios and the activation
//! panel's colliders, as the game serializes them. Needs the extracted data (skipped otherwise).

use std::path::Path;

use sl_game::warhead::{Warhead, WarheadData};

#[test]
fn identities_carry_scenarios_and_panel_settings() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/world/identities.json");
    if !path.exists() {
        eprintln!("skipped: extracted data missing");
        return;
    }
    let data = WarheadData::load(&path).unwrap();
    let scenarios = data
        .scenarios
        .expect("no AlphaWarheadController in identities.json");
    // The official server's serialized scenarios: start 120..=70 by 10, resume 100..=30 by 10,
    // the deadman switch at 90 (+14).
    assert_eq!(scenarios.start.len(), 6);
    assert_eq!(scenarios.start[0].time, 120);
    assert_eq!(scenarios.start[5].time, 70);
    assert_eq!(scenarios.resume.len(), 8);
    assert_eq!(scenarios.resume[0].time, 100);
    assert_eq!(scenarios.resume[7].time, 30);
    let deadman = scenarios.deadman.expect("no DeadmanSwitchScenario");
    assert_eq!(deadman.time, 90);
    assert!((deadman.additional - 14.0).abs() < 1e-3);
    // The activation panel's colliders: the activator button, then the keycard reader.
    let panel = data
        .panel
        .expect("no AlphaWarheadActivationPanel in identities.json");
    assert_eq!(panel.activator_collider, 0);
    assert_eq!(panel.keycard_collider, 1);
    assert!((panel.denied_cooldown - 1.0).abs() < 1e-3);

    // The 90 s start scenario is the one the default config selects.
    let w = Warhead::new(
        None,
        WarheadData {
            scenarios: Some(scenarios),
            panel: Some(panel),
        },
        sl_game::warhead::Settings {
            tminus_start_duration: 90,
            ..Default::default()
        },
    );
    assert_eq!(w.time_to_detonate(), 90);
}
