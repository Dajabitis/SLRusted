//! Side-effect-free cooldown state shared by gameplay systems.
//!
//! The clock is supplied by the caller. `Cooldown` never reads wall time and never touches a
//! player, world or network object, so `ready`/`trigger` can be computed away from the owner and
//! applied later in owner order.

/// A single deadline on the caller's simulation clock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cooldown {
    duration: f64,
    ready_at: f64,
}

impl Cooldown {
    /// A fresh cooldown is ready: the game initializes `_lastOverrideTime` to negative infinity.
    pub fn new(duration: f64) -> Self {
        debug_assert!(duration.is_finite() && duration >= 0.0);
        Self {
            duration,
            ready_at: f64::NEG_INFINITY,
        }
    }

    /// Rebuild a cooldown from a persisted last-use timestamp.
    pub fn from_last_use(duration: f64, last_use: f64) -> Self {
        debug_assert!(duration.is_finite() && duration >= 0.0);
        Self {
            duration,
            ready_at: last_use + duration,
        }
    }

    /// The duration set at construction.
    pub fn duration(&self) -> f64 {
        self.duration
    }

    /// The last moment the cooldown was triggered (negative infinity when never used).
    pub fn last_use(&self) -> f64 {
        self.ready_at - self.duration
    }

    /// The moment at which use becomes legal again.
    pub fn ready_at(&self) -> f64 {
        self.ready_at
    }

    /// The original `now - last_use >= duration` test, including its inclusive boundary.
    pub fn is_ready(&self, now: f64) -> bool {
        now.is_finite() && now >= self.ready_at
    }

    /// Seconds left, clamped at zero. Non-finite input never makes a cooldown ready.
    pub fn remaining(&self, now: f64) -> f64 {
        if !now.is_finite() {
            return self.duration.max(0.0);
        }
        (self.ready_at - now).max(0.0)
    }

    /// Consume the cooldown at `now`.
    pub fn trigger(&mut self, now: f64) {
        if now.is_finite() {
            self.ready_at = now + self.duration;
        }
    }

    /// Restore the never-used state (role/player/round reset).
    pub fn reset(&mut self) {
        self.ready_at = f64::NEG_INFINITY;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_cooldown_is_ready_on_the_first_finite_tick() {
        let cooldown = Cooldown::new(0.4);
        assert!(cooldown.is_ready(0.0));
        assert!(cooldown.is_ready(-100.0));
        assert_eq!(cooldown.last_use(), f64::NEG_INFINITY);
    }

    #[test]
    fn boundary_is_inclusive_like_the_original_expression() {
        let mut cooldown = Cooldown::new(0.4);
        cooldown.trigger(10.0);
        assert!(!cooldown.is_ready(10.39));
        assert!((cooldown.remaining(10.39) - 0.01).abs() < 1e-12);
        assert!(cooldown.is_ready(10.4));
        assert_eq!(cooldown.remaining(10.4), 0.0);
    }

    #[test]
    fn retrigger_restarts_the_deadline_and_reset_clears_it() {
        let mut cooldown = Cooldown::new(0.4);
        cooldown.trigger(1.0);
        cooldown.trigger(1.2);
        assert!(!cooldown.is_ready(1.5));
        assert!(cooldown.is_ready(1.6));
        cooldown.reset();
        assert!(cooldown.is_ready(1.5));
    }

    #[test]
    fn zero_duration_never_blocks_and_invalid_clock_is_rejected() {
        let mut cooldown = Cooldown::new(0.0);
        cooldown.trigger(f64::NAN);
        assert!(cooldown.is_ready(5.0));
        let cooldown = Cooldown::from_last_use(0.4, 2.0);
        assert!(!cooldown.is_ready(2.4 - f64::EPSILON));
        assert!(!cooldown.is_ready(f64::NAN));
        assert!(!cooldown.is_ready(f64::INFINITY));
        assert_eq!(cooldown.remaining(f64::NAN), 0.4);
    }
}
