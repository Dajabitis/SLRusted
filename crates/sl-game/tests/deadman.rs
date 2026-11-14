use sl_game::deadman::{Conditions, DeadmanSwitch, PRIMARY_WAVE_FLOOR};

#[test]
fn exhausted_primary_waves_activate_after_timer_and_minis_extend_the_countdown() {
    let mut dms = DeadmanSwitch::new(240.0);
    let eligible = Conditions {
        enabled: true,
        ntf_wave_exists: true,
        chaos_wave_exists: true,
        ntf_respawn_tokens: 0,
        chaos_respawn_tokens: 0,
        warhead_detonated: false,
    };
    dms.on_wave_spawned(true);
    assert_eq!(dms.countdown(), 240.0);
    dms.set_countdown(100.0);
    dms.on_wave_spawned(false);
    assert_eq!(dms.countdown(), PRIMARY_WAVE_FLOOR);
    dms.on_wave_spawned(true);
    assert_eq!(dms.countdown(), 240.0);
    assert!(!dms.update(240.0, eligible));
    assert!(dms.update(0.01, eligible));
}
