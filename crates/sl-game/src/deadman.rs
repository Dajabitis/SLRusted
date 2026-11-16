//! Alpha Warhead Deadman's Switch countdown (`DeadmanSwitch`).

/// Times copied from `DeadmanSwitch` game constants.
pub const DEFAULT_ACTIVATION_TIME: f64 = 240.0;
pub const PRIMARY_WAVE_FLOOR: f64 = 210.0;
pub const MINI_WAVE_EXTENSION: f64 = 60.0;

/// Inputs sampled from the server's round, wave manager and Alpha Warhead.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Conditions {
    pub enabled: bool,
    pub ntf_wave_exists: bool,
    pub chaos_wave_exists: bool,
    pub ntf_respawn_tokens: i32,
    pub chaos_respawn_tokens: i32,
    pub warhead_detonated: bool,
}

/// Deadman's Switch timer and sequence state, independent of the Session driver.
#[derive(Clone, Debug)]
pub struct DeadmanSwitch {
    countdown: f64,
    max_countdown: f64,
    sequence_active: bool,
    force_countdown: bool,
}

impl Default for DeadmanSwitch {
    fn default() -> Self {
        Self::new(DEFAULT_ACTIVATION_TIME)
    }
}

impl DeadmanSwitch {
    pub fn new(activation_time: f64) -> Self {
        let activation_time =
            finite_nonnegative(activation_time).unwrap_or(DEFAULT_ACTIVATION_TIME);
        Self {
            countdown: activation_time,
            max_countdown: activation_time,
            sequence_active: false,
            force_countdown: false,
        }
    }

    pub fn countdown(&self) -> f64 {
        self.countdown
    }
    pub fn sequence_active(&self) -> bool {
        self.sequence_active
    }
    pub fn force_countdown(&self) -> bool {
        self.force_countdown
    }

    /// Mirrors `CountdownTimeLeft`'s upper clamp. Invalid values are ignored at this boundary.
    pub fn set_countdown(&mut self, seconds: f64) {
        if seconds.is_finite() {
            self.countdown = seconds.min(self.max_countdown);
        }
    }

    /// Mirrors `CountdownMaxTime` and `ReloadConfigs`.
    pub fn set_max_countdown(&mut self, seconds: f64) {
        if let Some(seconds) = finite_nonnegative(seconds) {
            self.max_countdown = seconds;
            self.countdown = seconds;
        }
    }

    /// Disabling the force toggle resets the countdown, as its property setter does in game.
    pub fn set_force_countdown(&mut self, force: bool) {
        if !force {
            self.reset(true);
        }
        self.force_countdown = force;
    }

    pub fn reset(&mut self, reset_sequence: bool) {
        self.countdown = self.max_countdown;
        if reset_sequence {
            self.sequence_active = false;
        }
    }

    /// WaveManager.OnWaveTrigger: minis add time; primary waves restore the 210s floor.
    pub fn on_wave_spawned(&mut self, mini: bool) {
        if mini {
            self.set_countdown(self.countdown + MINI_WAVE_EXTENSION);
        } else if !self.sequence_active && self.countdown < PRIMARY_WAVE_FLOOR {
            self.set_countdown(PRIMARY_WAVE_FLOOR);
        }
    }

    /// Advances one server frame and returns true exactly when the protocol should activate.
    /// A negative timer is intentional: game starts only after it becomes less than zero.
    pub fn update(&mut self, delta_seconds: f64, conditions: Conditions) -> bool {
        if !delta_seconds.is_finite()
            || delta_seconds < 0.0
            || conditions.warhead_detonated
            || self.sequence_active
        {
            return false;
        }
        let can_count = self.force_countdown
            || (conditions.enabled
                && conditions.ntf_wave_exists
                && conditions.chaos_wave_exists
                && conditions.ntf_respawn_tokens <= 0
                && conditions.chaos_respawn_tokens <= 0);
        if !can_count {
            return false;
        }
        self.countdown -= delta_seconds;
        if self.countdown < 0.0 {
            self.sequence_active = true;
            true
        } else {
            false
        }
    }

    /// An event rejection resets the timer; accepted starts mark the sequence active.
    pub fn activate(&mut self, allowed: bool) -> bool {
        if allowed {
            self.sequence_active = true;
            true
        } else {
            self.reset(true);
            false
        }
    }
}

fn finite_nonnegative(value: f64) -> Option<f64> {
    (value.is_finite() && value >= 0.0).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eligible() -> Conditions {
        Conditions {
            enabled: true,
            ntf_wave_exists: true,
            chaos_wave_exists: true,
            ntf_respawn_tokens: 0,
            chaos_respawn_tokens: 0,
            warhead_detonated: false,
        }
    }

    #[test]
    fn countdown_requires_both_zero_token_primary_waves_and_crosses_below_zero() {
        let mut dms = DeadmanSwitch::new(1.0);
        let mut conditions = eligible();
        conditions.chaos_respawn_tokens = 1;
        assert!(!dms.update(2.0, conditions));
        assert_eq!(dms.countdown(), 1.0);
        assert!(!dms.update(1.0, eligible()));
        assert!(dms.update(0.01, eligible()));
        assert!(dms.sequence_active());
        assert!(!dms.update(1.0, eligible()));
    }

    #[test]
    fn wave_spawn_adjusts_timer_and_force_disable_resets_it() {
        let mut dms = DeadmanSwitch::new(240.0);
        dms.set_countdown(100.0);
        dms.on_wave_spawned(false);
        assert_eq!(dms.countdown(), PRIMARY_WAVE_FLOOR);
        dms.set_countdown(10.0);
        dms.on_wave_spawned(true);
        assert_eq!(dms.countdown(), 70.0);
        dms.set_force_countdown(true);
        dms.set_countdown(2.0);
        dms.set_force_countdown(false);
        assert_eq!(dms.countdown(), 240.0);
    }

    #[test]
    fn force_mode_bypasses_wave_gate_but_not_detonation_or_sequence_guards() {
        let mut dms = DeadmanSwitch::new(0.0);
        dms.set_force_countdown(true);
        let mut conditions = Conditions {
            warhead_detonated: true,
            ..Conditions::default()
        };
        assert!(!dms.update(0.1, conditions));
        conditions.warhead_detonated = false;
        assert!(dms.update(0.1, conditions));
    }

    #[test]
    fn rejected_activation_resets_countdown() {
        let mut dms = DeadmanSwitch::new(12.0);
        dms.set_countdown(1.0);
        assert!(!dms.activate(false));
        assert_eq!(dms.countdown(), 12.0);
        assert!(dms.activate(true));
    }
}
