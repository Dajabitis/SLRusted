//! The decontamination's data from `identities.json`: the controller's phases, as the game
//! serializes them. Needs the extracted data (skipped otherwise).

use std::path::Path;

use sl_game::decontamination::{Decontamination, DecontaminationData, function, status};

#[test]
fn identities_carry_the_controller_phases() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/world/identities.json");
    if !path.exists() {
        eprintln!("skipped: extracted data missing");
        return;
    }
    let data = DecontaminationData::load(&path).unwrap();
    // The official server's serialized phases: five announcements, the checkpoints open at
    // 11.25 min and the final one at 11.75 min.
    assert_eq!(data.phases.len(), 7);
    assert!((data.phases[0].time_trigger - 0.7).abs() < 1e-4);
    assert!(data.phases[0].announcement);
    assert_eq!(data.phases[5].function, function::OPEN_CHECKPOINTS);
    assert!(!data.phases[5].announcement);
    assert_eq!(data.phases[6].function, function::FINAL);
    assert!(data.phases[6].announcement);

    // The override applies on the first update; the config's disable comes through `Start`.
    let mut d = Decontamination::new(None, data, false);
    assert!(d.override_is(status::NONE));
    d.set_override(status::FORCED);
    assert!(d.override_is(status::FORCED));
}
