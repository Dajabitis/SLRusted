//! How long the ticks took, second by second.

use std::fmt::Write as _;

use super::super::recording::Report;
use super::{Side, clock, help, short};

/// The chart in its own units; the page scales it.
const WIDTH: f64 = 860.0;
const HEIGHT: f64 = 220.0;
const LEFT: f64 = 52.0;
const BOTTOM: f64 = 24.0;
const TOP: f64 = 10.0;
const TIP_WIDTH: f64 = 146.0;
const TIP_GAP: f64 = 12.0;
/// Labels of the axis that are closer to each other would touch.
const LABEL_HEIGHT: f64 = 13.0;
/// Seconds between the labels below the chart, of which there are [`MOST_LABELS`] and the first.
const LABEL_STEPS: [usize; 11] = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900];
const MOST_LABELS: usize = 6;
/// More points than this would be closer together than their line is wide.
const MOST_POINTS: usize = 240;

/// A stretch of the recording: when it began, and its ticks in milliseconds.
struct Stretch {
    second: usize,
    /// `None` while the server idled.
    tps: Option<f64>,
    average: f64,
    slowest: f64,
}

fn stretches(report: &Report) -> Vec<Stretch> {
    let points = &report.recording.points;
    let step = points.len().div_ceil(MOST_POINTS).max(1);
    let last = points.chunks(step).count().saturating_sub(1);
    points
        .chunks(step)
        .enumerate()
        .map(|(index, chunk)| {
            let ticks: u32 = chunk.iter().map(|point| point.ticks).sum();
            let passes: u32 = chunk.iter().map(|point| point.passes).sum();
            let idle = chunk.iter().any(|point| point.idle);
            let busy: u64 = chunk.iter().map(|point| point.busy_ns).sum();
            let slowest = chunk.iter().map(|point| point.slowest_ns).max();
            let start = index * step;
            // The last one may have ended early.
            let seconds = if index == last {
                (report.lasted.as_secs_f64() - start as f64).clamp(0.001, chunk.len() as f64)
            } else {
                chunk.len() as f64
            };
            Stretch {
                second: start,
                tps: (!idle).then(|| f64::from(ticks) / seconds),
                average: busy as f64 / f64::from(passes.max(1)) / 1e6,
                slowest: slowest.unwrap_or(0) as f64 / 1e6,
            }
        })
        .collect()
}

pub(super) fn chart(report: &Report) -> String {
    let stretches = stretches(report);
    if stretches.len() < 2 {
        return "<p class=\"quiet\">Too short for a chart.</p>".to_owned();
    }
    let budget = 1000.0 / f64::from(report.tickrate);
    let highest = stretches.iter().map(|s| s.slowest).fold(budget, f64::max);
    let step = nice_step(highest * 1.05 / 4.0);
    let top = (highest * 1.05 / step).ceil() * step;
    let bottom = HEIGHT - BOTTOM;
    let y = |value: f64| bottom - value / top * (bottom - TOP);
    let gap = (WIDTH - LEFT) / (stretches.len() - 1) as f64;
    let x = |index: usize| LEFT + index as f64 * gap;

    let mut out = "<figure>\n  <figcaption>\n".to_owned();
    for (class, info) in [
        ("average", "How long a tick took on average in that second."),
        (
            "slowest",
            "The longest tick of that second. A high one can be felt as lag.",
        ),
    ] {
        let _ = writeln!(
            out,
            "    <span><i style=\"background: var(--{class})\"></i>{}</span>",
            help(class, info, Side::Left)
        );
    }
    let _ = writeln!(
        out,
        "  </figcaption>\n  \
         <svg viewBox=\"0 0 {WIDTH} {HEIGHT}\" role=\"img\" aria-label=\"Tick time in milliseconds\">"
    );
    for line in 0..=(top / step).round() as usize {
        let value = line as f64 * step;
        let at = y(value);
        let _ = writeln!(
            out,
            "    <line class=\"grid\" x1=\"{LEFT}\" x2=\"{WIDTH}\" y1=\"{at:.1}\" y2=\"{at:.1}\"/>\n    \
             <text x=\"{}\" y=\"{:.1}\" text-anchor=\"end\">{value} ms</text>",
            LEFT - 8.0,
            at + 4.0,
        );
    }
    let limit = y(budget);
    let _ = writeln!(
        out,
        "    <rect class=\"zone\" x=\"{LEFT}\" y=\"{TOP}\" width=\"{}\" height=\"{:.1}\"/>",
        WIDTH - LEFT,
        limit - TOP
    );
    if limit - TOP > 3.0 * LABEL_HEIGHT {
        let _ = writeln!(
            out,
            "    <text class=\"max\" x=\"{}\" y=\"{}\" text-anchor=\"end\">too long</text>",
            WIDTH - 8.0,
            TOP + 16.0
        );
    }
    let lines = [
        ("slowest", (|s| s.slowest) as fn(&Stretch) -> f64),
        ("average", |s| s.average),
    ]
    .map(|(class, value)| {
        let points: Vec<String> = stretches
            .iter()
            .enumerate()
            .map(|(index, stretch)| format!("{:.1},{:.1}", x(index), y(value(stretch))))
            .collect();
        (class, points.join(" "))
    });
    for (class, points) in &lines {
        let _ = writeln!(
            out,
            "    <polygon class=\"under-{class}\" points=\"{LEFT},{bottom} {points} {WIDTH},{bottom}\"/>"
        );
    }
    for (class, points) in &lines {
        let _ = writeln!(out, "    <polyline class=\"{class}\" points=\"{points}\"/>");
    }
    // Beside its line, unless a number of the axis is there already.
    let nearest = (budget / step).round() * step;
    let (label_x, label_y) = if (y(nearest) - limit).abs() < LABEL_HEIGHT {
        (WIDTH - 8.0, limit - 5.0)
    } else {
        (LEFT - 8.0, limit + 4.0)
    };
    let _ = writeln!(
        out,
        "    <line class=\"limit\" x1=\"{LEFT}\" x2=\"{WIDTH}\" y1=\"{limit:.1}\" y2=\"{limit:.1}\"/>\n    \
         <text class=\"max limit-label\" x=\"{label_x}\" y=\"{label_y:.1}\" text-anchor=\"end\">{} ms</text>",
        short(budget)
    );
    let seconds = stretches[stretches.len() - 1].second;
    let apart = LABEL_STEPS
        .into_iter()
        .find(|step| seconds / step <= MOST_LABELS)
        .unwrap_or(LABEL_STEPS[LABEL_STEPS.len() - 1]);
    for second in (0..=seconds).step_by(apart) {
        let at = LEFT + second as f64 / seconds as f64 * (WIDTH - LEFT);
        let anchor = match second {
            0 => "start",
            _ if WIDTH - at < 16.0 => "end",
            _ => "middle",
        };
        let _ = writeln!(
            out,
            "    <line class=\"grid\" x1=\"{at:.1}\" x2=\"{at:.1}\" y1=\"{bottom}\" y2=\"{}\"/>\n    \
             <text x=\"{at:.1}\" y=\"{}\" text-anchor=\"{anchor}\">{}</text>",
            bottom + 4.0,
            HEIGHT - 6.0,
            clock(second as u64)
        );
    }
    for (index, stretch) in stretches.iter().enumerate() {
        let from = (x(index) - gap / 2.0).max(LEFT);
        let to = (x(index) + gap / 2.0).min(WIDTH);
        let _ = writeln!(
            out,
            "    <g class=\"point\">\n      \
             <rect class=\"hover\" x=\"{from:.1}\" y=\"{TOP}\" width=\"{:.1}\" height=\"{:.1}\"/>\n\
             {}    </g>",
            to - from,
            bottom - TOP,
            tip(stretch, x(index), y(stretch.average), y(stretch.slowest)),
        );
    }
    out.push_str("  </svg>\n</figure>");
    out
}

/// What is shown while the pointer is on a stretch: a line, its two points and their values.
fn tip(stretch: &Stretch, x: f64, average: f64, slowest: f64) -> String {
    let bottom = HEIGHT - BOTTOM;
    // Beside the line, on the side with more room.
    let left = if x < (LEFT + WIDTH) / 2.0 {
        x + TIP_GAP
    } else {
        x - TIP_GAP - TIP_WIDTH
    };
    let mut out = format!(
        "      <g class=\"tip\">\n        \
         <line x1=\"{x:.1}\" x2=\"{x:.1}\" y1=\"{TOP}\" y2=\"{bottom}\"/>\n        \
         <circle cx=\"{x:.1}\" cy=\"{slowest:.1}\" r=\"5\" fill=\"var(--slowest)\"/>\n        \
         <circle cx=\"{x:.1}\" cy=\"{average:.1}\" r=\"5\" fill=\"var(--average)\"/>\n        \
         <rect x=\"{left:.1}\" y=\"{TOP}\" width=\"{TIP_WIDTH}\" height=\"66\" rx=\"6\"/>\n        \
         <text class=\"when\" x=\"{:.1}\" y=\"{:.1}\">{}, {}</text>\n",
        left + 12.0,
        TOP + 19.0,
        clock(stretch.second as u64),
        match stretch.tps {
            Some(tps) => format!("{tps:.0} TPS"),
            None => "idle".to_owned(),
        }
    );
    for (row, (name, value)) in [("slowest", stretch.slowest), ("average", stretch.average)]
        .into_iter()
        .enumerate()
    {
        let at = TOP + 37.0 + row as f64 * 18.0;
        let _ = writeln!(
            out,
            "        <circle class=\"dot\" cx=\"{:.1}\" cy=\"{:.1}\" r=\"4\" fill=\"var(--{name})\"/>\
             <text x=\"{:.1}\" y=\"{at:.1}\">{name}</text>\
             <text class=\"val\" x=\"{:.1}\" y=\"{at:.1}\" text-anchor=\"end\">{value:.2} ms</text>",
            left + 16.0,
            at - 4.0,
            left + 27.0,
            left + TIP_WIDTH - 12.0
        );
    }
    out.push_str("      </g>\n");
    out
}

/// 1, 2 or 5 times a power of ten.
fn nice_step(least: f64) -> f64 {
    let power = 10f64.powf(least.log10().floor());
    [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|factor| factor * power)
        .find(|step| *step >= least)
        .unwrap_or(10.0 * power)
}
