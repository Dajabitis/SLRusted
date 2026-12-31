//! `spark`: how busy the server is and which plugin takes how much, see `sl_metrics::spark`.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use sl_admin::perm::SPARK;
use sl_metrics::spark::Spark;

use super::Entry;
use crate::admin::command::{CommandDef, Outcome, Registry};
use crate::admin::{Ctx, Sender};

pub fn commands() -> Vec<Entry> {
    vec![Entry::new(
        "SLRusted.SparkCommand",
        CommandDef::new("spark", "Shows what the server is busy with.", spark)
            .usage(&["tps/health/plugins/profiler"])
            .subcommands(subcommands),
    )]
}

fn subcommands() -> Registry {
    Registry::of([
        CommandDef::new("tps", "TPS and how long a tick takes.", tps),
        CommandDef::new("health", "CPU, memory, players and objects.", health),
        CommandDef::new("plugins", "How long each plugin takes.", plugins).aliases(&["pl"]),
        CommandDef::new("profiler", "Records for a report.", profiler)
            .aliases(&["prof"])
            .usage(&["start [seconds]/stop/cancel"]),
    ])
}

fn spark(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    if let Err(refused) = measured(sender, ctx) {
        return (false, refused);
    }
    subcommands().execute_parent(args, sender, ctx, |_, _, _| {
        let commands: Vec<_> = subcommands()
            .all()
            .iter()
            .map(|c| {
                let usage = c.usage.unwrap_or_default().join(" ");
                let space = if usage.is_empty() { "" } else { " " };
                format!("\n- spark {}{space}{usage}: {}", c.name, c.description)
            })
            .collect();
        (false, format!("Use one of these:{}", commands.concat()))
    })
}

/// The measurements, for someone who may see them.
fn measured(sender: &Sender, ctx: &Ctx) -> Result<Rc<RefCell<Spark>>, String> {
    ctx.check_named_permission(sender, SPARK)?;
    ctx.info.spark.clone().ok_or_else(|| {
        "spark is turned off, see enabled under [spark] in slrusted.toml.".to_owned()
    })
}

fn answer(sender: &Sender, ctx: &Ctx, text: impl FnOnce(&mut Spark) -> Outcome) -> Outcome {
    match measured(sender, ctx) {
        Ok(spark) => text(&mut spark.borrow_mut()),
        Err(refused) => (false, refused),
    }
}

fn tps(_: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    let idle = ctx.info.idle;
    answer(sender, ctx, |spark| {
        (true, spark.tps_text(Instant::now(), idle))
    })
}

fn health(_: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    answer(sender, ctx, |spark| (true, spark.health_text()))
}

fn plugins(_: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    answer(sender, ctx, |spark| (true, spark.plugins_text()))
}

fn profiler(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    let now = Instant::now();
    answer(sender, ctx, |spark| {
        match args.first().map(|arg| arg.to_ascii_lowercase()).as_deref() {
            Some("start") => start(args.get(1).copied(), spark, now),
            Some("stop") if spark.stop(now) => (
                true,
                "Stopped. The console says where the report is.".to_owned(),
            ),
            Some("cancel") if spark.cancel() => (true, "Stopped, without a report.".to_owned()),
            Some("stop" | "cancel") => (false, "Nothing is being recorded.".to_owned()),
            _ => match spark.recording(now) {
                Some((runs, left)) => (
                    true,
                    format!(
                        "Recording for {} s, and for {} s more unless you use \"spark profiler stop\".",
                        runs.as_secs(),
                        left.as_secs_f64().ceil()
                    ),
                ),
                None => (
                    false,
                    "Nothing is being recorded. Use \"spark profiler start [seconds]\".".to_owned(),
                ),
            },
        }
    })
}

fn start(seconds: Option<&str>, spark: &mut Spark, now: Instant) -> Outcome {
    let length = match seconds.map(str::parse::<u64>) {
        None => None,
        Some(Ok(seconds)) if seconds > 0 => Some(Duration::from_secs(seconds)),
        Some(_) => return (false, "The seconds have to be a whole number.".to_owned()),
    };
    match spark.start(now, length) {
        Ok(length) => (
            true,
            format!(
                "Recording for {} s. \"spark profiler stop\" ends it sooner.",
                length.as_secs()
            ),
        ),
        Err(refused) => (false, refused),
    }
}
