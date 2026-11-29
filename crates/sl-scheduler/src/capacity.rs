//! CPU-capacity detection and the external budget interface.
//!
//! Detection is advisory: it reads affinity and Linux cgroup files, then converts everything to
//! integer core-equivalents. It never sets affinity, creates threads or changes OS scheduling.
//! A host coordinator can override the result through [`ExternalCpuBudget`], which is the only
//! supported way to account for several server instances sharing one VPS.

use std::fmt;
use std::time::Duration;

use crate::types::{ConfigError, Fraction, micros};

const ONE_MILLION: u32 = 1_000_000;

/// CPU capacity available to this process, expressed in core-equivalents (`1_000_000` = one core).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CpuCapacity {
    pub logical_cpus: usize,
    pub core_micros: u32,
}

impl CpuCapacity {
    #[must_use]
    pub fn new(logical_cpus: usize, core_micros: u32) -> Self {
        Self {
            logical_cpus: logical_cpus.max(1),
            core_micros: core_micros.max(1),
        }
    }

    /// Reads affinity and, on Linux, cgroup CPU quota plus cpuset. Any unreadable source is
    /// ignored; the result is always at least one core-equivalent.
    #[must_use]
    pub fn detect() -> Self {
        let logical = std::thread::available_parallelism()
            .map_or(1, |n| n.get())
            .max(1);
        let mut core_micros = scaled_ratio(logical as u64, 1).unwrap_or(ONE_MILLION);

        if let Some(cpuset) = cpuset_count().and_then(|n| scaled_ratio(n as u64, 1)) {
            core_micros = core_micros.min(cpuset);
        }
        if let Some(quota) = cgroup_quota_micros() {
            core_micros = core_micros.min(quota);
        }

        Self::new(logical, core_micros.max(1))
    }

    /// Applies the external budget and reserved headroom, then derives a per-window core budget.
    #[must_use]
    pub fn effective(
        self,
        external: Option<ExternalCpuBudget>,
        headroom: Fraction,
        window: Duration,
    ) -> EffectiveCapacity {
        let mut core_micros = self.core_micros;
        let mut max_workers = self.logical_cpus;
        if let Some(budget) = external {
            core_micros = mul_micros(core_micros, budget.fraction);
            if let Some(limit) = budget.max_workers {
                max_workers = max_workers.min(limit);
            }
        }
        core_micros = mul_micros(core_micros, headroom.complement());

        // A tiny quota may produce less than one core. Keep one worker slot so mandatory work
        // still has an execution boundary; its overrun is reported explicitly.
        let workers_by_capacity = core_micros.div_ceil(ONE_MILLION).max(1) as usize;
        let max_workers = max_workers.max(1).min(workers_by_capacity);
        let window_ns = ((micros(window) as u128 * 1_000).min(u64::MAX as u128)) as u64;
        let budget_ns = ((window_ns as u128 * core_micros as u128) / ONE_MILLION as u128)
            .min(u64::MAX as u128) as u64;

        EffectiveCapacity {
            core_micros,
            max_workers,
            budget_ns,
        }
    }
}

impl fmt::Display for CpuCapacity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}.{:06} cores of {} logical",
            self.core_micros / ONE_MILLION,
            self.core_micros % ONE_MILLION,
            self.logical_cpus
        )
    }
}

/// CPU budget published by a future host coordinator.
///
/// `fraction` is the share of this process's detected capacity. `max_workers` is an optional
/// hard cap on concurrently active Rust workers; `revision` lets the scheduler explain a change.
/// The engine accepts this value on a decision boundary only, never mid-task.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExternalCpuBudget {
    pub fraction: Fraction,
    pub max_workers: Option<usize>,
    pub revision: u64,
}

impl ExternalCpuBudget {
    pub fn new(
        fraction: Fraction,
        max_workers: Option<usize>,
        revision: u64,
    ) -> Result<Self, ConfigError> {
        if fraction == Fraction::ZERO {
            return Err(ConfigError::EmptyFraction);
        }
        if max_workers == Some(0) {
            return Err(ConfigError::ZeroBudget);
        }
        Ok(Self {
            fraction,
            max_workers,
            revision,
        })
    }

    /// A coordinator that only knows a share and does not cap worker slots.
    pub fn share(fraction: Fraction, revision: u64) -> Result<Self, ConfigError> {
        Self::new(fraction, None, revision)
    }
}

/// Capacity after the external budget, headroom and window length are applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EffectiveCapacity {
    pub core_micros: u32,
    pub max_workers: usize,
    pub budget_ns: u64,
}

fn mul_micros(value: u32, fraction: Fraction) -> u32 {
    ((value as u64 * fraction.get() as u64) / ONE_MILLION as u64).min(u32::MAX as u64) as u32
}

fn scaled_ratio(numerator: u64, denominator: u64) -> Option<u32> {
    if denominator == 0 {
        return None;
    }
    Some(
        ((numerator as u128 * ONE_MILLION as u128 / denominator as u128).min(u32::MAX as u128))
            as u32,
    )
}

fn first_nonempty(path: &str) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_owned())
}

/// Number of CPUs in a Linux cpuset list such as `0-3,8,12-13`.
fn parse_cpu_list(text: &str) -> Option<usize> {
    let mut cpus = std::collections::BTreeSet::new();
    for part in text.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (start, end) = match part.split_once('-') {
            Some((a, b)) => (a.parse::<u32>().ok()?, b.parse::<u32>().ok()?),
            None => {
                let value = part.parse::<u32>().ok()?;
                (value, value)
            }
        };
        if end < start || end.saturating_sub(start) > 65_535 {
            return None;
        }
        for cpu in start..=end {
            cpus.insert(cpu);
        }
    }
    (!cpus.is_empty()).then_some(cpus.len())
}

fn cpuset_count() -> Option<usize> {
    for path in [
        "/sys/fs/cgroup/cpuset.cpus.effective",
        "/sys/fs/cgroup/cpuset/cpuset.cpus",
    ] {
        if let Some(text) = first_nonempty(path)
            && let Some(count) = parse_cpu_list(&text)
        {
            return Some(count);
        }
    }
    None
}

/// cgroup CPU quota expressed as core-equivalents; `max`/negative quotas mean unlimited.
fn cgroup_quota_micros() -> Option<u32> {
    if let Some(text) = first_nonempty("/sys/fs/cgroup/cpu.max") {
        let mut fields = text.split_whitespace();
        let quota = fields.next()?;
        let period = fields.next()?.parse::<u64>().ok()?;
        if quota == "max" {
            return None;
        }
        let quota = quota.parse::<u64>().ok()?;
        if quota == 0 || period == 0 {
            return None;
        }
        return scaled_ratio(quota, period);
    }

    let quota = first_nonempty("/sys/fs/cgroup/cpu/cpu.cfs_quota_us")?
        .parse::<i64>()
        .ok()?;
    let period = first_nonempty("/sys/fs/cgroup/cpu/cpu.cfs_period_us")?
        .parse::<u64>()
        .ok()?;
    if quota <= 0 || period == 0 {
        return None;
    }
    scaled_ratio(quota as u64, period)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cpuset_ranges_without_duplicates() {
        assert_eq!(parse_cpu_list("0-3,8,12-13"), Some(7));
        assert_eq!(parse_cpu_list("2"), Some(1));
        assert_eq!(parse_cpu_list(""), None);
        assert_eq!(parse_cpu_list("3-1"), None);
        assert_eq!(parse_cpu_list("x"), None);
    }

    #[test]
    fn effective_capacity_respects_external_budget_and_headroom() {
        let capacity = CpuCapacity::new(8, 4_000_000);
        let external = ExternalCpuBudget::share(Fraction::from_percent(50), 7).unwrap();
        let effective = capacity.effective(
            Some(external),
            Fraction::from_percent(10),
            Duration::from_millis(40),
        );
        // 4 cores * 50% * 90% = 1.8 cores, 40 ms per window.
        assert_eq!(effective.core_micros, 1_800_000);
        assert_eq!(effective.max_workers, 2);
        assert_eq!(effective.budget_ns, 72_000_000);
    }

    #[test]
    fn sub_core_budget_keeps_one_slot_but_zero_core_budget_time() {
        let capacity = CpuCapacity::new(4, 500_000);
        let effective = capacity.effective(None, Fraction::ZERO, Duration::from_millis(10));
        assert_eq!(effective.core_micros, 500_000);
        assert_eq!(effective.max_workers, 1);
        assert_eq!(effective.budget_ns, 5_000_000);
    }

    #[test]
    fn external_budget_validates_inputs() {
        assert_eq!(
            ExternalCpuBudget::share(Fraction::ZERO, 1).unwrap_err(),
            ConfigError::EmptyFraction
        );
        assert_eq!(
            ExternalCpuBudget::new(Fraction::ONE, Some(0), 1).unwrap_err(),
            ConfigError::ZeroBudget
        );
    }

    #[test]
    fn detect_never_reports_zero_capacity() {
        let capacity = CpuCapacity::detect();
        assert!(capacity.logical_cpus >= 1);
        assert!(capacity.core_micros >= 1);
    }
}
