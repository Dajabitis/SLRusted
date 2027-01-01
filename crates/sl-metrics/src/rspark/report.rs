//! The report of a recording: one HTML file that needs nothing else, not even scripts.

mod chart;
mod slowest;
mod table;

use std::fmt::Write as _;

use super::parts::Part;
use super::plugins::Host;
use super::recording::Report;
use super::text::{self, percentile};

const TEMPLATE: &str = include_str!("report.html");

/// What the report says about itself.
#[derive(Clone, Debug)]
pub struct Heading {
    pub date: String,
    pub version: String,
}

pub(super) fn html(report: &Report, heading: &Heading) -> String {
    let values = [
        ("date", escape(&heading.date)),
        ("version", escape(&heading.version)),
        ("lasted", length(report.lasted.as_secs())),
        ("idle", idle(report)),
        ("summary", summary(report)),
        ("chart", chart::chart(report)),
        ("tick", table::tick(report)),
        ("tree", table::tree(report)),
        ("slowest", slowest::slowest(report)),
    ];
    let mut out = String::with_capacity(TEMPLATE.len() * 4);
    let mut rest = TEMPLATE;
    // Once over the template, so that nothing in a plugin's name is taken for a place to fill.
    while let Some((before, after)) = rest.split_once("{{") {
        out.push_str(before);
        let Some((name, after)) = after.split_once("}}") else {
            break;
        };
        if let Some((_, value)) = values.iter().find(|(known, _)| *known == name) {
            out.push_str(value.trim_end_matches('\n'));
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Why there were fewer ticks than there should be, when nobody was on.
fn idle(report: &Report) -> String {
    let idled = report.idled();
    if idled.is_zero() {
        return String::new();
    }
    let when = if report.tps().is_none() {
        "the whole time".to_owned()
    } else {
        format!("for {}", length(idled.as_secs_f64().round() as u64))
    };
    format!(
        "<p class=\"idle\"><b>The server idled {when}, as nobody was on.</b> It makes only a few ticks \
         then, which is no lag. Each pass of its loop counts as a tick here. To see how busy it really \
         gets, record while people play.</p>"
    )
}

fn summary(report: &Report) -> String {
    let recording = &report.recording;
    let mut ticks = recording.ticks.clone();
    ticks.sort_unstable();
    let (tps, tps_info) = match report.tps() {
        Some(tps) => (
            format!("{tps:.1} of {}", report.tickrate),
            "Ticks the server made in a second, and how many it should make.",
        ),
        None => (
            "idle".to_owned(),
            "Nobody was on, so the server made only a few ticks, as it should.",
        ),
    };
    let mut tiles = vec![("network", "TPS", tps_info, tps)];
    if !ticks.is_empty() {
        tiles.extend([
            (
                "game",
                "Usual tick",
                "Half of the ticks were faster than this.",
                ms(percentile(&ticks, 50)),
            ),
            (
                "game",
                "95% are below",
                "Only 5 of 100 ticks took longer than this.",
                ms(percentile(&ticks, 95)),
            ),
            (
                "plugins",
                "Slowest tick",
                "The longest tick of the recording.",
                ms(percentile(&ticks, 100)),
            ),
        ]);
    }
    tiles.push((
        "other",
        "Most players",
        "The most players that were on at once. Dummies do not count.",
        recording.most_players.to_string(),
    ));
    let mut out = String::new();
    for (index, (class, name, info, value)) in tiles.into_iter().enumerate() {
        let side = if index < 3 { Side::Left } else { Side::Right };
        let _ = writeln!(
            out,
            "  <div class=\"{class}\"><small>{}</small><strong>{value}</strong></div>",
            help(name, info, side)
        );
    }
    out
}

/// The side of the word that its description lines up with, so that it stays on the page.
#[derive(Clone, Copy)]
enum Side {
    Left,
    Right,
}

/// A word that says more when the pointer or the focus is on it.
fn help(text: &str, info: &str, side: Side) -> String {
    let class = match side {
        Side::Left => "help",
        Side::Right => "help right",
    };
    format!(
        "<span class=\"{class}\" tabindex=\"0\">{text}<span class=\"info\">{info}</span></span>"
    )
}

/// The colour of a part.
fn class(part: Part) -> &'static str {
    match part {
        Part::Game => "game",
        Part::Plugins => "plugins",
        Part::Network => "network",
        Part::Other => "other",
        Part::Messages | Part::NewRound => "rest",
    }
}

fn info(part: Part) -> &'static str {
    match part {
        Part::Game => "The game itself: players, doors, items, SCPs and physics.",
        Part::Messages => "Handling what players sent: moves, shots, clicks.",
        Part::Network => "Receiving from and sending to the players.",
        Part::Plugins => "All plugins together, those for LabAPI and those for SLForge.",
        Part::NewRound => "Making the facility of the next round.",
        Part::Other => "The rest: the console, checks of the server and preparing data.",
    }
}

fn host_class(host: Host) -> &'static str {
    match host {
        Host::LabApi => "labapi",
        Host::SlForge => "slforge",
    }
}

/// `Class.Method()` with the class set apart. What has no method has the name of its event.
fn method(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((class, method)) => format!("<span>{}.</span>{}", escape(class), escape(method)),
        None => escape(name),
    }
}

fn marked(ns: u64, long: u64, too_long: u64) -> String {
    let class = match ns {
        ns if ns >= too_long => "too-long",
        ns if ns >= long => "long",
        _ => return ms(ns),
    };
    format!("<mark class=\"{class}\">{}</mark>", ms(ns))
}

/// `16.7`, but `20`.
fn short(value: f64) -> String {
    let text = format!("{value:.1}");
    text.strip_suffix(".0").unwrap_or(&text).to_owned()
}

fn ms(ns: u64) -> String {
    escape(&text::ms(ns))
}

fn clock(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn length(seconds: u64) -> String {
    match (seconds / 60, seconds % 60) {
        (0, seconds) => format!("{seconds} s"),
        (minutes, 0) => format!("{minutes} min"),
        (minutes, seconds) => format!("{minutes} min {seconds} s"),
    }
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}
