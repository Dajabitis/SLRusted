//! Where the time of a tick goes: its parts, the plugins, and their methods.

use std::fmt::Write as _;

use super::super::parts::Part;
use super::super::plugins::{BESIDES_METHODS, Host, PluginRow, rows};
use super::super::recording::Report;
use super::super::text::percent;
use super::{Side, class, escape, help, host_class, info, marked, method, ms};

/// A call of a plugin this long is marked, and one of [`TOO_LONG_NS`] more so. The page names both.
const LONG_NS: u64 = 2_000_000;
const TOO_LONG_NS: u64 = 5_000_000;

/// The parts that took any time, the longest first. The plugins are there whenever one of them ran.
fn parts(report: &Report) -> Vec<(Part, u64)> {
    let ran = !report.recording.usages.is_empty();
    let mut parts: Vec<(Part, u64)> = Part::ALL
        .into_iter()
        .map(|part| (part, part.time(&report.recording.pieces)))
        .filter(|(part, ns)| *ns > 0 || *part == Part::Plugins && ran)
        .collect();
    parts.sort_by_key(|(_, ns)| std::cmp::Reverse(*ns));
    parts
}

/// The parts of a tick in one bar as long as a tick may take.
pub(super) fn tick(report: &Report) -> String {
    let parts = parts(report);
    let ticks = report.recording.ticks.len().max(1) as f64;
    let used = parts.iter().map(|(_, ns)| *ns).sum::<u64>() as f64 / ticks / 1e6;
    let budget = 1000.0 / f64::from(report.tickrate);
    let mut out = "<div class=\"tick\">\n".to_owned();
    for (part, ns) in parts {
        let width = ns as f64 / ticks / 1e6 / budget.max(used) * 100.0;
        // Only where the name fits.
        let name = if width > 10.0 { part.name() } else { "" };
        let _ = writeln!(
            out,
            "  <span class=\"{}\" title=\"{}\" style=\"width: {width:.2}%\">{name}</span>",
            class(part),
            part.name(),
        );
    }
    let left = if used <= budget {
        format!("{:.1} ms free of {budget:.1}", budget - used)
    } else {
        format!(
            "{:.1} ms more than the {budget:.1} it may take",
            used - budget
        )
    };
    let _ = write!(
        out,
        "</div>\n<div class=\"ends\">{}{}</div>",
        help(
            &format!("{used:.2} ms used"),
            "How long a tick took on average.",
            Side::Left
        ),
        help(
            &left,
            "What is left before the server falls below its TPS.",
            Side::Right
        ),
    );
    out
}

/// A row of the table.
struct Row {
    name: String,
    ns: u64,
    /// How often it ran and the longest time, where that is known.
    calls: Option<(u64, u64)>,
    /// What the row above took, which the bar is a part of.
    of: u64,
}

/// The parts of the tick, and what is in them.
pub(super) fn tree(report: &Report) -> String {
    let recording = &report.recording;
    let all: u64 = recording.pieces.iter().sum();
    let ticks = recording.ticks.len().max(1) as u64;
    let plugins = rows(&recording.usages);
    let mut out = String::new();
    for (part, ns) in parts(report) {
        let row = Row {
            name: help(part.name(), info(part), Side::Left),
            ns,
            calls: None,
            of: all,
        };
        let row = cells(&row, all, ticks);
        let class = class(part);
        let inside = if part == Part::Plugins {
            hosts(&plugins, all, ticks)
        } else {
            pieces(report, part, ns, all, ticks)
        };
        let _ = if inside.is_empty() {
            writeln!(out, "<div class=\"row part {class}\">{row}</div>")
        } else {
            writeln!(
                out,
                "<details class=\"{class}\">\n<summary class=\"row part\">{row}</summary>\n\
                 <div class=\"in\">\n{inside}</div>\n</details>"
            )
        };
    }
    out
}

/// What a part was measured in, the longest first, if there is more than one.
fn pieces(report: &Report, part: Part, of: u64, all: u64, ticks: u64) -> String {
    let mut pieces = part.pieces(&report.recording.pieces);
    pieces.sort_by_key(|(_, ns)| std::cmp::Reverse(*ns));
    let mut out = String::new();
    for (piece, ns) in pieces {
        let Some((name, info)) = piece.named() else {
            continue;
        };
        let row = Row {
            name: help(name, info, Side::Left),
            ns,
            calls: None,
            of,
        };
        let _ = writeln!(
            out,
            "<div class=\"row piece\">{}</div>",
            cells(&row, all, ticks)
        );
    }
    out
}

/// The plugins by what runs them.
fn hosts(plugins: &[PluginRow], all: u64, ticks: u64) -> String {
    let mut out = String::new();
    let of_plugins = plugins.iter().map(|plugin| plugin.usage_ns).sum();
    for (host, name, info) in [
        (
            Host::LabApi,
            "LabAPI",
            "Plugins made for LabAPI, and the bridge that runs them.",
        ),
        (Host::SlForge, "SLForge", "Plugins made for SLForge itself."),
    ] {
        let plugins: Vec<&PluginRow> = plugins
            .iter()
            .filter(|plugin| plugin.host == host)
            .collect();
        if plugins.is_empty() {
            continue;
        }
        let ns = plugins.iter().map(|plugin| plugin.usage_ns).sum();
        let longest = plugins.iter().map(|plugin| plugin.longest.0).max();
        let row = Row {
            name: help(name, info, Side::Left),
            ns,
            calls: Some((
                plugins.iter().map(|plugin| calls(plugin)).sum(),
                longest.unwrap_or(0),
            )),
            of: of_plugins,
        };
        let _ = writeln!(
            out,
            "<details class=\"group {}\">\n<summary class=\"row\">{}</summary>\n<div class=\"in\">",
            host_class(host),
            cells(&row, all, ticks)
        );
        for of_host in plugins {
            plugin(&mut out, of_host, ns, all, ticks);
        }
        out.push_str("</div>\n</details>\n");
    }
    out
}

fn plugin(out: &mut String, plugin: &PluginRow, of: u64, all: u64, ticks: u64) {
    let row = Row {
        name: escape(&plugin.name),
        ns: plugin.usage_ns,
        calls: Some((calls(plugin), plugin.longest.0)),
        of,
    };
    let _ = writeln!(
        out,
        "<details class=\"plugin\">\n<summary class=\"row\">{}</summary>\n<div class=\"in\">",
        cells(&row, all, ticks)
    );
    for (name, calls, ns, longest) in &plugin.operations {
        let row = Row {
            name: method(name),
            ns: *ns,
            calls: Some((*calls, *longest)),
            of: plugin.usage_ns,
        };
        let _ = writeln!(
            out,
            "<div class=\"row method\">{}</div>",
            cells(&row, all, ticks)
        );
    }
    out.push_str("</div>\n</details>\n");
}

/// The methods of a plugin ran in the calls that its other time is of, so those do not count again.
fn calls(plugin: &PluginRow) -> u64 {
    let of = |besides: bool| {
        let operations = plugin.operations.iter();
        operations
            .filter(|(name, ..)| (name == BESIDES_METHODS) == besides)
            .map(|(_, calls, ..)| calls)
            .sum()
    };
    match of(false) {
        0 => of(true),
        calls => calls,
    }
}

fn cells(row: &Row, all: u64, ticks: u64) -> String {
    let share = percent(row.ns, all);
    let none = if share == "0.0%" {
        " class=\"none\""
    } else {
        ""
    };
    let (calls, average, longest) = match row.calls {
        Some((calls, longest)) => (
            calls.to_string(),
            ms(row.ns / calls.max(1)),
            marked(longest, LONG_NS, TOO_LONG_NS),
        ),
        None => Default::default(),
    };
    format!(
        "<b>{}</b><i{none}>{share}</i><i{none}>{}</i><i>{calls}</i><i>{average}</i><i>{longest}</i>\
         <span class=\"bar\"><span style=\"width: {:.1}%\"></span></span>",
        row.name,
        ms(row.ns / ticks),
        row.ns as f64 / row.of.max(1) as f64 * 100.0,
    )
}
