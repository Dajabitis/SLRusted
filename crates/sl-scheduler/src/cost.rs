//! Measured task cost. There is no hard-coded cost table: estimates come only from completions.

use std::collections::HashMap;

use crate::types::{Completion, Fraction, TaskKind, micros};

/// Exponential moving average of execution and queue-wait time for one task kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CostEstimate {
    pub samples: u64,
    pub ema_ns: u64,
    pub wait_ema_ns: u64,
    pub last_ns: u64,
}

impl CostEstimate {
    #[must_use]
    pub const fn is_known(self) -> bool {
        self.samples > 0
    }
}

/// Per-kind cost model fed exclusively by measured completions.
#[derive(Clone, Debug)]
pub struct CostModel {
    alpha: Fraction,
    entries: HashMap<TaskKind, CostEstimate>,
}

impl CostModel {
    #[must_use]
    pub fn new(alpha: Fraction) -> Self {
        Self {
            alpha,
            entries: HashMap::new(),
        }
    }

    #[must_use]
    pub fn alpha(self) -> Fraction {
        self.alpha
    }

    /// Records one measured completion. A zero duration is a valid measurement; an inverted
    /// wait is impossible with `Duration`, so no sample can poison the average with negatives.
    pub fn observe(&mut self, completion: &Completion) {
        let duration_ns = micros(completion.duration).saturating_mul(1_000);
        let wait_ns = micros(completion.wait).saturating_mul(1_000);
        let entry = self.entries.entry(completion.kind).or_default();
        entry.samples = entry.samples.saturating_add(1);
        entry.ema_ns = ema(entry.ema_ns, duration_ns, self.alpha);
        entry.wait_ema_ns = ema(entry.wait_ema_ns, wait_ns, self.alpha);
        entry.last_ns = duration_ns;
    }

    #[must_use]
    pub fn estimate(&self, kind: TaskKind) -> Option<CostEstimate> {
        self.entries.get(&kind).copied()
    }

    #[must_use]
    pub fn known_ns(&self, kind: TaskKind) -> Option<u64> {
        self.estimate(kind)
            .filter(|estimate| estimate.is_known())
            .map(|e| e.ema_ns)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (TaskKind, CostEstimate)> + '_ {
        self.entries
            .iter()
            .map(|(&kind, &estimate)| (kind, estimate))
    }
}

fn ema(previous: u64, sample: u64, alpha: Fraction) -> u64 {
    if previous == 0 {
        return sample;
    }
    let a = alpha.get() as u128;
    let next = (sample as u128 * a + previous as u128 * (1_000_000 - a)) / 1_000_000;
    next.min(u64::MAX as u128) as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    use crate::types::{SubsystemId, TaskId};

    fn completion(kind: TaskKind, duration: Duration, wait: Duration) -> Completion {
        Completion {
            id: TaskId::new(1),
            subsystem: SubsystemId::new(1),
            kind,
            duration,
            wait,
        }
    }

    #[test]
    fn learns_cost_only_from_samples() {
        let mut model = CostModel::new(Fraction::from_percent(25));
        assert_eq!(model.known_ns(TaskKind::new(7)), None);
        model.observe(&completion(
            TaskKind::new(7),
            Duration::from_millis(10),
            Duration::from_millis(2),
        ));
        assert_eq!(model.known_ns(TaskKind::new(7)), Some(10_000_000));
        model.observe(&completion(
            TaskKind::new(7),
            Duration::from_millis(20),
            Duration::from_millis(4),
        ));
        assert_eq!(model.known_ns(TaskKind::new(7)), Some(12_500_000));
        assert_eq!(
            model.estimate(TaskKind::new(7)).unwrap().wait_ema_ns,
            2_500_000
        );
    }

    #[test]
    fn kinds_are_independent() {
        let mut model = CostModel::new(Fraction::ONE);
        model.observe(&completion(
            TaskKind::new(1),
            Duration::from_micros(5),
            Duration::ZERO,
        ));
        assert_eq!(model.known_ns(TaskKind::new(2)), None);
        assert_eq!(model.known_ns(TaskKind::new(1)), Some(5_000));
    }

    #[test]
    fn huge_samples_saturate() {
        let mut model = CostModel::new(Fraction::ONE);
        model.observe(&completion(
            TaskKind::new(1),
            Duration::from_secs(u64::MAX / 2),
            Duration::ZERO,
        ));
        model.observe(&completion(
            TaskKind::new(1),
            Duration::from_secs(u64::MAX / 2),
            Duration::ZERO,
        ));
        assert_eq!(model.known_ns(TaskKind::new(1)), Some(u64::MAX));
    }
}
