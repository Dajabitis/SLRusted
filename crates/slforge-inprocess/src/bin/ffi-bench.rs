use std::hint::black_box;
use std::path::PathBuf;
use std::time::Instant;

use slforge_inprocess::Runtime;

#[inline(never)]
fn native_identity(value: i64) -> i64 {
    black_box(value)
}

fn report(name: &str, iterations: u64, seconds: f64, allocations: Option<i64>) {
    println!(
        "{name}: {:.2} ns/call; {:.0} calls/s; managed thread allocated bytes: {}",
        seconds * 1e9 / iterations as f64,
        iterations as f64 / seconds,
        allocations.map_or_else(|| "not measured".into(), |n| n.to_string())
    );
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let nethost = PathBuf::from(
        args.next()
            .ok_or("usage: ffi-bench NETHOST COMPONENT_DIR")?,
    );
    let dir = PathBuf::from(
        args.next()
            .ok_or("usage: ffi-bench NETHOST COMPONENT_DIR")?,
    );
    if args.next().is_some() {
        return Err("too many arguments".into());
    }
    // SAFETY: the benchmark requires the official nethost and this project's matching fixture.
    let runtime = unsafe {
        Runtime::load(
            &nethost,
            &dir.join("SLForge.InProcess.dll"),
            &dir.join("SLForge.InProcess.runtimeconfig.json"),
        )?
    };
    const ITERATIONS: u64 = 1_000_000;
    for _ in 0..10_000 {
        black_box(runtime.identity(black_box(7)));
        black_box(runtime.probe(0)?);
    }
    let start = Instant::now();
    for i in 0..ITERATIONS {
        black_box(native_identity(black_box(i as i64)));
    }
    report(
        "Rust -> Rust identity",
        ITERATIONS,
        start.elapsed().as_secs_f64(),
        None,
    );
    let start = Instant::now();
    for i in 0..ITERATIONS {
        black_box(runtime.identity(black_box(i as i64)));
    }
    report(
        "Rust -> C# identity",
        ITERATIONS,
        start.elapsed().as_secs_f64(),
        None,
    );
    let start = Instant::now();
    for _ in 0..ITERATIONS {
        black_box(runtime.probe(0)?);
    }
    report(
        "Rust -> C# -> Rust probe",
        ITERATIONS,
        start.elapsed().as_secs_f64(),
        None,
    );
    for (label, native) in [
        ("C# -> C# identity", false),
        ("C# -> Rust atomic callback", true),
    ] {
        let (ticks, frequency, allocations) =
            runtime.managed_benchmark(native, ITERATIONS as i32)?;
        report(
            label,
            ITERATIONS,
            ticks as f64 / frequency as f64,
            Some(allocations),
        );
    }
    println!(
        "Average elapsed time per call over one run; latency percentiles, native allocations and copied bytes are not measured. The round trip borrows a 16-byte result structure."
    );
    Ok(())
}
