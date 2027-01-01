//! The answers of the `rspark` commands.

use std::fmt::Write as _;
use std::time::Instant;

use super::plugins::{Usages, add_usage, rows};
use super::{Rspark, WINDOWS};

impl Rspark {
    /// The text of `rspark tps`.
    pub fn tps_text(&self, now: Instant, idle: bool) -> String {
        let up = now.saturating_duration_since(self.started.unwrap_or(now));
        let mut out = format!("TPS (the server aims for {}):", self.tickrate);
        for (name, window) in WINDOWS {
            let mut ticks = 0;
            let mut busy: Vec<u64> = self
                .ticks
                .iter()
                .rev()
                .take_while(|tick| now.saturating_duration_since(tick.at) < window)
                .inspect(|tick| ticks += u32::from(tick.is_tick))
                .map(|tick| tick.busy_ns)
                .collect();
            if busy.is_empty() {
                continue;
            }
            let tps = f64::from(ticks) / window.min(up).as_secs_f64().max(1.0);
            busy.sort_unstable();
            let _ = write!(
                out,
                "\n- last {name}: {tps:.1} TPS, a tick takes {} (95% below {}, slowest {})",
                ms(percentile(&busy, 50)),
                ms(percentile(&busy, 95)),
                ms(percentile(&busy, 100)),
            );
            if window >= up {
                break;
            }
        }
        let _ = write!(out, "\nA tick may take {}.", ms(self.budget_ns()));
        if idle {
            out.push_str("\nNobody is here, so the server idles with fewer ticks.");
        }
        out
    }

    /// The text of `rspark health`.
    pub fn health_text(&self) -> String {
        let health = &self.health;
        let or_unknown =
            |value: Option<String>| value.unwrap_or_else(|| "not known here".to_owned());
        format!(
            "CPU: {}\nMemory: {}\nPlayers: {}\nObjects: {}",
            or_unknown(
                health
                    .cpu_percent
                    .map(|cpu| format!("{cpu:.0}% of one core"))
            ),
            or_unknown(
                health
                    .memory_bytes
                    .map(|bytes| format!("{:.0} MB", bytes as f64 / 1_000_000.0))
            ),
            health.players,
            health.objects,
        )
    }

    /// The text of `rspark plugins`.
    pub fn plugins_text(&self) -> String {
        let mut usages = Usages::new();
        let mut ticks = 0;
        for second in &self.seconds {
            ticks += u64::from(second.ticks);
            for (plugin, operations) in &second.usages {
                for (operation, usage) in operations {
                    add_usage(&mut usages, plugin, operation, *usage);
                }
            }
        }
        let rows = rows(&usages);
        if rows.is_empty() || ticks == 0 {
            return "No plugin did anything in the last minute.".to_owned();
        }
        let mut out = "Plugins in the last minute, per tick:".to_owned();
        for row in rows {
            let per_tick = row.usage_ns / ticks;
            let _ = write!(
                out,
                "\n- {}: {} ({}), longest {} in {}",
                row.name,
                ms(per_tick),
                percent(per_tick, self.budget_ns()),
                ms(row.longest.0),
                row.longest.1,
            );
        }
        let _ = write!(
            out,
            "\n100% is the {} a tick may take.",
            ms(self.budget_ns())
        );
        out
    }
}

/// Nearest rank; `sorted` is not empty.
pub(super) fn percentile(sorted: &[u64], percent: usize) -> u64 {
    let rank = (sorted.len() * percent).div_ceil(100).max(1);
    sorted[rank - 1]
}

pub(super) fn ms(ns: u64) -> String {
    let ms = ns as f64 / 1_000_000.0;
    if ns == 0 {
        "0 ms".to_owned()
    } else if ns < 1000 {
        "< 0.001 ms".to_owned()
    } else if ms < 0.1 {
        format!("{ms:.3} ms")
    } else {
        format!("{ms:.2} ms")
    }
}

pub(super) fn percent(part: u64, whole: u64) -> String {
    format!("{:.1}%", part as f64 / whole.max(1) as f64 * 100.0)
}
