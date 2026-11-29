//! Policy controller: mode, health, budget fraction and worker quota.
//!
//! The controller changes at most one actuator per decision window and never starts a task
//! itself. Its output is advisory; the owner applies it only at a safe execution boundary.

use std::time::Duration;

use crate::capacity::{CpuCapacity, EffectiveCapacity, ExternalCpuBudget};
use crate::types::{
    BudgetChangeReason, ConfigError, Diagnostic, Fraction, SubsystemId, Timestamp, micros,
};

// Policy constants are tunables of the control loop, not gameplay values. None of them change
// physics, protocol timing or which mandatory systems run.
/// Weight of the newest completion in the cost EMA (25%).
pub const DEFAULT_COST_ALPHA: Fraction = Fraction::from_permille(250);
pub const DEFAULT_DECISION_INTERVAL: Duration = Duration::from_millis(50);
pub const DEFAULT_COOLDOWN: Duration = Duration::from_millis(200);
pub const DEFAULT_HEADROOM: Fraction = Fraction::from_permille(150);
pub const DEFAULT_ENTER_PRESSURE: Fraction = Fraction::from_permille(700);
pub const DEFAULT_EMERGENCY_PRESSURE: Fraction = Fraction::from_permille(900);
pub const DEFAULT_EXIT_PRESSURE: Fraction = Fraction::from_permille(350);
pub const DEFAULT_MAX_CHANGE: Fraction = Fraction::from_permille(125);
pub const DEFAULT_MAX_SHARE: Fraction = Fraction::from_permille(400);
pub const DEFAULT_MAX_QUEUE_DEPTH: usize = 4096;
pub const DEFAULT_MAX_UNKNOWN_PROBES: usize = 4;
pub const DEFAULT_IDLE_WINDOWS: u8 = 4;
pub const DEFAULT_RECOVERY_WINDOWS: u8 = 3;

/// Share of the window budget reserved for each priority class. Sums to `1.0`.
pub const PRIORITY_RESERVE: [Fraction; 4] = [
    Fraction::from_permille(400),
    Fraction::from_permille(300),
    Fraction::from_permille(200),
    Fraction::from_permille(100),
];

/// Overload state. Degradation is immediate; recovery needs stable windows and a cooldown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Health {
    #[default]
    Normal,
    Degraded,
    Emergency,
}

impl Health {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Degraded => "Degraded",
            Self::Emergency => "Emergency",
        }
    }
}

impl std::fmt::Display for Health {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// Policy regime.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PolicyMode {
    /// Control loop active within detected capacity.
    #[default]
    Auto,
    /// Control loop active, but every actuator is clamped to operator bounds.
    BoundedHybrid,
    /// Operator-owned budget; measurements and diagnosis stay active, automatic changes stop.
    Fixed,
}

impl PolicyMode {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::BoundedHybrid => "BoundedHybrid",
            Self::Fixed => "Fixed",
        }
    }
}

impl std::fmt::Display for PolicyMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// Allowed control range for `Auto`/`BoundedHybrid`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ControlBounds {
    pub min_workers: usize,
    pub max_workers: usize,
    pub min_fraction: Fraction,
    pub max_fraction: Fraction,
}

impl Default for ControlBounds {
    fn default() -> Self {
        Self {
            min_workers: 1,
            max_workers: usize::MAX,
            min_fraction: Fraction::from_permille(250),
            max_fraction: Fraction::ONE,
        }
    }
}

/// Operator-owned budget used by [`PolicyMode::Fixed`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FixedPolicy {
    pub worker_quota: usize,
    pub fraction: Fraction,
}

impl Default for FixedPolicy {
    fn default() -> Self {
        Self {
            worker_quota: 1,
            fraction: Fraction::from_permille(750),
        }
    }
}

/// Complete operator configuration of the policy engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PolicyConfig {
    pub mode: PolicyMode,
    pub decision_interval: Duration,
    pub cooldown: Duration,
    pub headroom: Fraction,
    pub enter_pressure: Fraction,
    pub emergency_pressure: Fraction,
    pub exit_pressure: Fraction,
    pub max_change_per_step: Fraction,
    pub priority_reserve: [Fraction; 4],
    pub max_share_per_subsystem: Fraction,
    pub auto_bounds: ControlBounds,
    pub hybrid_bounds: ControlBounds,
    pub fixed: FixedPolicy,
    pub max_queue_depth: usize,
    pub max_unknown_probes: usize,
    pub idle_windows: u8,
    pub recovery_windows: u8,
}

impl Default for PolicyConfig {
    fn default() -> Self {
        let hybrid_bounds = ControlBounds {
            max_workers: 4,
            max_fraction: Fraction::from_permille(750),
            ..ControlBounds::default()
        };
        Self {
            mode: PolicyMode::Auto,
            decision_interval: DEFAULT_DECISION_INTERVAL,
            cooldown: DEFAULT_COOLDOWN,
            headroom: DEFAULT_HEADROOM,
            enter_pressure: DEFAULT_ENTER_PRESSURE,
            emergency_pressure: DEFAULT_EMERGENCY_PRESSURE,
            exit_pressure: DEFAULT_EXIT_PRESSURE,
            max_change_per_step: DEFAULT_MAX_CHANGE,
            priority_reserve: PRIORITY_RESERVE,
            max_share_per_subsystem: DEFAULT_MAX_SHARE,
            auto_bounds: ControlBounds::default(),
            hybrid_bounds,
            fixed: FixedPolicy::default(),
            max_queue_depth: DEFAULT_MAX_QUEUE_DEPTH,
            max_unknown_probes: DEFAULT_MAX_UNKNOWN_PROBES,
            idle_windows: DEFAULT_IDLE_WINDOWS,
            recovery_windows: DEFAULT_RECOVERY_WINDOWS,
        }
    }
}

impl PolicyConfig {
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.decision_interval.is_zero() {
            return Err(ConfigError::ZeroWindow);
        }
        if self.headroom >= Fraction::ONE {
            return Err(ConfigError::EmptyFraction);
        }
        if self.max_change_per_step == Fraction::ZERO {
            return Err(ConfigError::EmptyFraction);
        }
        if self.exit_pressure >= self.enter_pressure
            || self.enter_pressure >= self.emergency_pressure
        {
            return Err(ConfigError::InvalidThreshold);
        }
        if self.max_queue_depth == 0 {
            return Err(ConfigError::ZeroQueueLimit);
        }
        let reserve_total = self
            .priority_reserve
            .iter()
            .fold(Fraction::ZERO, |sum, &v| sum.saturating_add(v));
        if self.priority_reserve.contains(&Fraction::ZERO) || reserve_total != Fraction::ONE {
            return Err(ConfigError::InvalidThreshold);
        }
        Ok(())
    }
}

/// Inputs used by one controller step.
#[derive(Clone, Copy, Debug)]
pub struct ControlContext<'a> {
    pub now: Timestamp,
    pub pressure: Fraction,
    pub source: Option<SubsystemId>,
    pub queue_len: usize,
    pub lock_wait: Duration,
    pub capacity: EffectiveCapacity,
    pub external: Option<ExternalCpuBudget>,
    pub config: &'a PolicyConfig,
}

/// Mutable controller state. It is owned by the policy engine; the engine is not `Sync`.
#[derive(Clone, Debug)]
pub struct Controller {
    mode: PolicyMode,
    health: Health,
    fraction: Fraction,
    worker_quota: usize,
    last_change: Timestamp,
    recovery_streak: u8,
    idle_streak: u8,
    last_pressure: Fraction,
}

impl Controller {
    #[must_use]
    pub fn new(
        mode: PolicyMode,
        capacity: CpuCapacity,
        now: Timestamp,
        config: &PolicyConfig,
    ) -> Self {
        let effective = capacity.effective(None, config.headroom, config.decision_interval);
        let (fraction, worker_quota) = initial_controls(mode, config, effective);
        Self {
            mode,
            health: Health::Normal,
            fraction,
            worker_quota,
            last_change: Timestamp::from_micros(now.get().saturating_sub(micros(config.cooldown))),
            recovery_streak: 0,
            idle_streak: 0,
            last_pressure: Fraction::ZERO,
        }
    }

    #[must_use]
    pub const fn mode(&self) -> PolicyMode {
        self.mode
    }

    #[must_use]
    pub const fn health(&self) -> Health {
        self.health
    }

    #[must_use]
    pub const fn fraction(&self) -> Fraction {
        self.fraction
    }

    #[must_use]
    pub const fn worker_quota(&self) -> usize {
        self.worker_quota
    }

    #[must_use]
    pub const fn last_pressure(&self) -> Fraction {
        self.last_pressure
    }

    /// Switches regime on a decision boundary. The change is reported by the engine.
    pub fn set_mode(&mut self, mode: PolicyMode, capacity: CpuCapacity, config: &PolicyConfig) {
        self.mode = mode;
        let effective = capacity.effective(None, config.headroom, config.decision_interval);
        let (fraction, quota) = initial_controls(mode, config, effective);
        self.fraction = fraction;
        self.worker_quota = quota.min(effective.max_workers);
    }

    /// Advances health and (unless mode is `Fixed`) at most one actuator per call.
    pub fn step(&mut self, ctx: &ControlContext<'_>) -> Vec<Diagnostic> {
        let mut diagnostics = Vec::new();
        self.last_pressure = ctx.pressure;
        let config = ctx.config;

        let previous_health = self.health;
        let mut worsened = false;
        if ctx.pressure >= config.emergency_pressure {
            self.health = Health::Emergency;
        } else if ctx.pressure >= config.enter_pressure {
            self.health = Health::Degraded;
        } else if ctx.pressure <= config.exit_pressure {
            let cooldown_ready =
                ctx.now.get().saturating_sub(self.last_change.get()) >= micros(config.cooldown);
            if cooldown_ready {
                self.recovery_streak = self.recovery_streak.saturating_add(1);
            }
            if cooldown_ready && self.recovery_streak >= config.recovery_windows {
                self.health = match self.health {
                    Health::Emergency => Health::Degraded,
                    _ => Health::Normal,
                };
                self.recovery_streak = 0;
                self.last_change = ctx.now;
            }
        } else {
            self.recovery_streak = 0;
        }
        if self.health > previous_health {
            worsened = true;
            self.last_change = ctx.now;
        }
        if self.health != previous_health {
            diagnostics.push(Diagnostic::HealthChanged {
                from: previous_health,
                to: self.health,
                pressure: ctx.pressure,
                subsystem: ctx.source,
            });
        }
        if ctx.queue_len == 0 && ctx.pressure <= config.exit_pressure {
            self.idle_streak = self.idle_streak.saturating_add(1);
        } else {
            self.idle_streak = 0;
        }

        if self.mode == PolicyMode::Fixed {
            self.apply_fixed(ctx, &mut diagnostics);
            return diagnostics;
        }

        let bounds = self.bounds(ctx);
        let raw_target = self.target_fraction(ctx, &bounds);
        let target = clamp_fraction(raw_target, bounds.min_fraction, bounds.max_fraction);
        if target != raw_target && target != self.fraction {
            diagnostics.push(Diagnostic::BudgetChanged {
                from: self.fraction,
                to: target,
                reason: BudgetChangeReason::BoundedHybrid,
            });
        }

        let max_step = config.max_change_per_step;
        let limited = if target > self.fraction {
            self.fraction.saturating_add(max_step).min(target)
        } else {
            self.fraction.saturating_sub(max_step).max(target)
        };
        if limited != target && limited != self.fraction {
            diagnostics.push(Diagnostic::BudgetChanged {
                from: self.fraction,
                to: limited,
                reason: BudgetChangeReason::RateLimit,
            });
        }

        let cooldown_ready =
            ctx.now.get().saturating_sub(self.last_change.get()) >= micros(config.cooldown);
        let fraction_changed = if limited != self.fraction && (cooldown_ready || worsened) {
            let from = self.fraction;
            self.fraction = limited;
            self.last_change = ctx.now;
            diagnostics.push(Diagnostic::BudgetChanged {
                from,
                to: limited,
                reason: self.budget_change_reason(ctx, worsened),
            });
            true
        } else {
            if limited != self.fraction && !worsened {
                diagnostics.push(Diagnostic::Cooldown {
                    wanted_change: BudgetChangeReason::Pressure,
                });
            }
            false
        };

        // One actuator per decision: worker quota moves only when the fraction stayed put.
        if !fraction_changed {
            let desired = self.desired_workers(ctx, &bounds);
            let step = if desired > self.worker_quota {
                self.worker_quota.saturating_add(1).min(desired)
            } else {
                self.worker_quota.saturating_sub(1).max(desired)
            };
            let can_change = (cooldown_ready || worsened) && step != self.worker_quota;
            if can_change {
                let from = self.worker_quota;
                self.worker_quota = step;
                self.last_change = ctx.now;
                let reason = if ctx.lock_wait >= config.decision_interval / 4 && step > from {
                    BudgetChangeReason::LockContention
                } else {
                    self.budget_change_reason(ctx, worsened)
                };
                diagnostics.push(Diagnostic::WorkersChanged {
                    from,
                    to: step,
                    reason,
                });
            }
        }
        diagnostics
    }

    fn apply_fixed(&mut self, ctx: &ControlContext<'_>, diagnostics: &mut Vec<Diagnostic>) {
        let fraction = ctx.config.fixed.fraction.min(Fraction::ONE);
        let workers = ctx
            .config
            .fixed
            .worker_quota
            .min(ctx.capacity.max_workers)
            .max(1);
        if fraction != self.fraction {
            diagnostics.push(Diagnostic::BudgetChanged {
                from: self.fraction,
                to: fraction,
                reason: BudgetChangeReason::Fixed,
            });
            self.fraction = fraction;
        }
        if workers != self.worker_quota {
            diagnostics.push(Diagnostic::WorkersChanged {
                from: self.worker_quota,
                to: workers,
                reason: BudgetChangeReason::Fixed,
            });
            self.worker_quota = workers;
        }
    }

    fn bounds(&self, ctx: &ControlContext<'_>) -> ControlBounds {
        let base = match self.mode {
            PolicyMode::Auto => ctx.config.auto_bounds,
            PolicyMode::BoundedHybrid => ctx.config.hybrid_bounds,
            PolicyMode::Fixed => ctx.config.auto_bounds,
        };
        let mut max_workers = base.max_workers.min(ctx.capacity.max_workers);
        if let Some(external) = ctx.external
            && let Some(limit) = external.max_workers
        {
            max_workers = max_workers.min(limit);
        }
        ControlBounds {
            min_workers: base.min_workers.min(max_workers),
            max_workers,
            min_fraction: base.min_fraction,
            max_fraction: base.max_fraction,
        }
    }

    fn target_fraction(&self, ctx: &ControlContext<'_>, bounds: &ControlBounds) -> Fraction {
        let config = ctx.config;
        let mut target = Fraction::ONE.saturating_sub(config.headroom);
        match self.health {
            Health::Emergency => target = bounds.min_fraction,
            Health::Degraded => {
                let penalty = config.max_change_per_step.mul_fraction(ctx.pressure);
                target = target.saturating_sub(penalty).max(bounds.min_fraction);
            }
            Health::Normal => {}
        }
        if self.idle_streak >= config.idle_windows {
            target = target.min(bounds.min_fraction);
        }
        target
    }

    fn desired_workers(&self, ctx: &ControlContext<'_>, bounds: &ControlBounds) -> usize {
        let core_ns = ctx.capacity.core_micros as u64 * self.fraction.get() as u64;
        let mut desired = (core_ns / 1_000_000).max(1) as usize;
        if !core_ns.is_multiple_of(1_000_000) {
            desired = desired.saturating_add(1);
        }
        if self.idle_streak >= ctx.config.idle_windows {
            desired = bounds.min_workers;
        }
        // Peripheral lock contention is not a reason to grow the Rust worker pool.
        if ctx.lock_wait >= ctx.config.decision_interval / 4 {
            desired = desired.min(self.worker_quota);
        }
        desired.clamp(bounds.min_workers, bounds.max_workers)
    }

    fn budget_change_reason(&self, ctx: &ControlContext<'_>, worsened: bool) -> BudgetChangeReason {
        if worsened {
            BudgetChangeReason::Pressure
        } else if self.health != Health::Normal {
            BudgetChangeReason::Recovery
        } else if self.idle_streak >= ctx.config.idle_windows {
            BudgetChangeReason::Idle
        } else {
            BudgetChangeReason::Recovery
        }
    }
}

fn clamp_fraction(value: Fraction, min: Fraction, max: Fraction) -> Fraction {
    value.max(min).min(max)
}

fn initial_controls(
    mode: PolicyMode,
    config: &PolicyConfig,
    capacity: EffectiveCapacity,
) -> (Fraction, usize) {
    match mode {
        PolicyMode::Auto => (
            Fraction::ONE.saturating_sub(config.headroom),
            capacity.max_workers,
        ),
        PolicyMode::BoundedHybrid => (
            clamp_fraction(
                Fraction::ONE.saturating_sub(config.headroom),
                config.hybrid_bounds.min_fraction,
                config.hybrid_bounds.max_fraction,
            ),
            config
                .hybrid_bounds
                .min_workers
                .min(capacity.max_workers)
                .max(1),
        ),
        PolicyMode::Fixed => (
            config.fixed.fraction,
            config.fixed.worker_quota.min(capacity.max_workers).max(1),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::micros;

    fn ctx<'a>(
        config: &'a PolicyConfig,
        now: Timestamp,
        pressure: Fraction,
        capacity: EffectiveCapacity,
    ) -> ControlContext<'a> {
        ControlContext {
            now,
            pressure,
            source: Some(SubsystemId::new(3)),
            queue_len: 1,
            lock_wait: Duration::ZERO,
            capacity,
            external: None,
            config,
        }
    }

    fn capacity() -> EffectiveCapacity {
        CpuCapacity::new(4, 4_000_000).effective(None, Fraction::ZERO, Duration::from_millis(50))
    }

    #[test]
    fn degrading_is_immediate_and_recovery_is_slow() {
        let config = PolicyConfig::default();
        let mut controller = Controller::new(
            PolicyMode::Auto,
            CpuCapacity::new(4, 4_000_000),
            Timestamp::from_micros(0),
            &config,
        );
        let start = Timestamp::from_micros(micros(config.cooldown) + 1);
        controller.step(&ctx(&config, start, config.emergency_pressure, capacity()));
        assert_eq!(controller.health(), Health::Emergency);

        for i in 1..=config.recovery_windows {
            let now = Timestamp::from_micros(start.get() + i as u64 * 300_000);
            controller.step(&ctx(&config, now, config.exit_pressure, capacity()));
        }
        assert_eq!(controller.health(), Health::Degraded);
        for i in 1..=config.recovery_windows {
            let now = Timestamp::from_micros(
                start.get() + (config.recovery_windows + i) as u64 * 300_000,
            );
            controller.step(&ctx(&config, now, config.exit_pressure, capacity()));
        }
        assert_eq!(controller.health(), Health::Normal);
    }

    #[test]
    fn hysteresis_prevents_flapping_at_the_threshold() {
        let config = PolicyConfig::default();
        let mut controller = Controller::new(
            PolicyMode::Auto,
            CpuCapacity::new(4, 4_000_000),
            Timestamp::from_micros(0),
            &config,
        );
        let between = Fraction::from_permille(500);
        let start = 1_000_000;
        controller.step(&ctx(
            &config,
            Timestamp::from_micros(start),
            config.enter_pressure,
            capacity(),
        ));
        assert_eq!(controller.health(), Health::Degraded);
        for i in 1..=6 {
            controller.step(&ctx(
                &config,
                Timestamp::from_micros(start + i * 100_000),
                between,
                capacity(),
            ));
        }
        assert_eq!(controller.health(), Health::Degraded);
    }

    #[test]
    fn rate_limit_and_cooldown_hold_the_actuator() {
        let config = PolicyConfig::default();
        let mut controller = Controller::new(
            PolicyMode::Auto,
            CpuCapacity::new(4, 4_000_000),
            Timestamp::from_micros(0),
            &config,
        );
        let before = controller.fraction();
        controller.step(&ctx(
            &config,
            Timestamp::from_micros(micros(config.cooldown) + 1),
            config.emergency_pressure,
            capacity(),
        ));
        let after = controller.fraction();
        assert!(after < before);
        assert!(before.get() - after.get() <= config.max_change_per_step.get());
    }

    #[test]
    fn fixed_mode_ignores_pressure() {
        let config = PolicyConfig {
            mode: PolicyMode::Fixed,
            fixed: FixedPolicy {
                worker_quota: 2,
                fraction: Fraction::from_permille(600),
            },
            ..PolicyConfig::default()
        };
        let mut controller = Controller::new(
            PolicyMode::Fixed,
            CpuCapacity::new(4, 4_000_000),
            Timestamp::from_micros(0),
            &config,
        );
        controller.step(&ctx(
            &config,
            Timestamp::from_micros(10_000_000),
            config.emergency_pressure,
            capacity(),
        ));
        assert_eq!(controller.fraction(), Fraction::from_permille(600));
        assert_eq!(controller.worker_quota(), 2);
        assert_eq!(controller.health(), Health::Emergency);
    }

    #[test]
    fn bounded_hybrid_clamps_to_operator_bounds() {
        let config = PolicyConfig {
            mode: PolicyMode::BoundedHybrid,
            hybrid_bounds: ControlBounds {
                max_workers: 2,
                max_fraction: Fraction::from_permille(500),
                ..ControlBounds::default()
            },
            ..PolicyConfig::default()
        };
        let mut controller = Controller::new(
            PolicyMode::BoundedHybrid,
            CpuCapacity::new(8, 8_000_000),
            Timestamp::from_micros(0),
            &config,
        );
        assert!(controller.fraction() <= Fraction::from_permille(500));
        assert!(controller.worker_quota() <= 2);
        controller.step(&ctx(
            &config,
            Timestamp::from_micros(1_000_000),
            Fraction::ZERO,
            CpuCapacity::new(8, 8_000_000).effective(
                None,
                Fraction::ZERO,
                Duration::from_millis(50),
            ),
        ));
        assert!(controller.fraction() <= Fraction::from_permille(500));
    }

    #[test]
    fn idle_downshifts_after_several_windows() {
        let config = PolicyConfig::default();
        let mut controller = Controller::new(
            PolicyMode::Auto,
            CpuCapacity::new(4, 4_000_000),
            Timestamp::from_micros(0),
            &config,
        );
        let mut idle = ctx(
            &config,
            Timestamp::from_micros(micros(config.cooldown) + 1),
            Fraction::ZERO,
            capacity(),
        );
        idle.queue_len = 0;
        for i in 0..20 {
            idle.now = Timestamp::from_micros(micros(config.cooldown) + 1 + i * 300_000);
            controller.step(&idle);
        }
        assert_eq!(controller.worker_quota(), config.auto_bounds.min_workers);
        assert_eq!(controller.fraction(), config.auto_bounds.min_fraction);
    }

    #[test]
    fn config_validates_threshold_order() {
        let config = PolicyConfig {
            exit_pressure: Fraction::from_permille(700),
            ..PolicyConfig::default()
        };
        assert_eq!(config.validate(), Err(ConfigError::InvalidThreshold));
    }
}
