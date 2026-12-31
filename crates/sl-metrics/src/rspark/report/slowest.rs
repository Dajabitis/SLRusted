//! The slowest ticks and why they were slow.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::super::parts::Part;
use super::super::recording::{Report, SlowTick};
use super::{class, clock, escape, host_class, marked, method, ms, short};

/// The slowest ticks by the second they were in, each second with its slowest one first.
pub(super) fn slowest(report: &Report) -> String {
    let budget = 1_000_000_000 / u64::from(report.tickrate);
    let mut moments: BTreeMap<u64, Vec<&SlowTick>> = BTreeMap::new();
    let mut longest = budget;
    for tick in &report.recording.slowest {
        longest = longest.max(tick.busy_ns());
        moments.entry(tick.after.as_secs()).or_default().push(tick);
    }
    let mut out = String::new();
    for (second, ticks) in moments {
        let because = Because::of(ticks[0]);
        let _ = writeln!(
            out,
            "<details class=\"slow {}\">\n<summary class=\"moment\"><b>{}</b><i>{}</i><i>{}</i>{}\
             <b class=\"because\">{}</b></summary>\n<div class=\"in\">",
            because.class,
            clock(second),
            ticks.len(),
            marked(ticks[0].busy_ns(), budget / 2, budget),
            took(ticks[0], &because, longest, budget),
            because.text,
        );
        for tick in ticks {
            let because = Because::of(tick);
            let _ = writeln!(
                out,
                "<div class=\"moment one {}\"><b></b><i></i><i>{}</i>{}\
                 <b class=\"because\"><span>{}</span><i>{}</i></b></div>",
                because.class,
                ms(tick.busy_ns()),
                took(tick, &because, longest, budget),
                because.text,
                ms(because.ns),
            );
        }
        out.push_str("</div>\n</details>\n");
    }
    let budget = budget as f64 / 1e6;
    let _ = write!(
        out,
        "<p class=\"key quiet\">Click a moment to see its ticks. The dashed line is the {0} ms a tick may take. \
         <mark class=\"long\">over {1} ms</mark> <mark class=\"too-long\">over {0} ms</mark></p>",
        short(budget),
        short(budget / 2.0)
    );
    out
}

/// Why a tick was slow: the part that took most of it, or the longest call of a plugin or piece of a part.
struct Because {
    class: &'static str,
    text: String,
    ns: u64,
    part_ns: u64,
}

impl Because {
    fn of(tick: &SlowTick) -> Self {
        let (part, part_ns) = Part::ALL
            .into_iter()
            .map(|part| (part, part.time(&tick.pieces)))
            .max_by_key(|(_, ns)| *ns)
            .unwrap_or((Part::Other, 0));
        match &tick.plugin {
            Some(call) if part == Part::Plugins => Self {
                class: host_class(call.host),
                text: format!(
                    "{} <span class=\"call\">{}</span>",
                    escape(&call.plugin),
                    method(&call.operation)
                ),
                ns: call.ns,
                part_ns,
            },
            _ => {
                let longest = part
                    .pieces(&tick.pieces)
                    .into_iter()
                    .max_by_key(|(_, ns)| *ns);
                let piece = longest.and_then(|(piece, ns)| Some((piece.named()?.0, ns)));
                Self {
                    class: class(part),
                    text: match piece {
                        Some((name, _)) => {
                            format!("{} <span class=\"call\">{name}</span>", part.name())
                        }
                        None => part.name().to_owned(),
                    },
                    ns: piece.map_or(part_ns, |(_, ns)| ns),
                    part_ns,
                }
            }
        }
    }
}

/// How long a tick took, with the part it was mostly busy with, and where the longest allowed one ends.
fn took(tick: &SlowTick, because: &Because, longest: u64, budget: u64) -> String {
    let percent = |ns: u64, of: u64| ns as f64 / of.max(1) as f64 * 100.0;
    format!(
        "<span class=\"length\"><span class=\"took\" style=\"width: {:.1}%\"><span style=\"width: {:.1}%\"></span></span>\
         <u style=\"left: {:.1}%\"></u></span>",
        percent(tick.busy_ns(), longest),
        percent(because.part_ns, tick.busy_ns()),
        percent(budget, longest),
    )
}
