//! Use the existing synthetic session harness with the live owner-controlled preparation runtime.
//! Set SLRUSTED_BENCH_WORKERS to a nonzero worker limit, or omit it for the sequential control.

#[allow(dead_code)]
#[path = "../../sl-game/examples/session_bench.rs"]
mod session_bench;
#[allow(dead_code)]
#[path = "../src/tick_runtime.rs"]
mod tick_runtime;

use sl_config::{RuntimeMode, RuntimeSettings};
use sl_dependencies::OwnerToken;
use sl_game::session::GameplayPreparation;

fn log(message: String) {
    println!("{message}");
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = session_bench::Args::parse()?;
    let workers = std::env::var("SLRUSTED_BENCH_WORKERS")
        .ok()
        .map(|n| n.parse::<usize>())
        .transpose()?
        .unwrap_or(0);
    if workers > sl_worker_pool::MAX_WORKERS {
        return Err("worker limit exceeds the runtime maximum".into());
    }
    let mut runtime = tick_runtime::TickRuntime::start(
        RuntimeSettings {
            mode: if workers == 0 {
                RuntimeMode::Sequential
            } else {
                RuntimeMode::Fixed
            },
            workers,
            positions_min_entries: 4096,
            hitboxes_min_players: 64,
            ..RuntimeSettings::default()
        },
        args.tickrate,
        Vec::new,
    )?;
    let owner = OwnerToken::new();
    let mut preparation = runtime
        .as_mut()
        .and_then(|runtime| runtime.query_executor(&owner));
    session_bench::run(
        args,
        preparation
            .as_mut()
            .map(|worker| worker as &mut dyn GameplayPreparation),
    )?;
    if let Some(runtime) = runtime {
        println!("{}", runtime.report());
    }
    Ok(())
}
