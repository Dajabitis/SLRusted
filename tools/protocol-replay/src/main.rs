//! The protocol-replay command line: `replay` runs fixtures, `compare` diffs two message hex
//! strings, `record` captures a local offline session's batches into a fixture.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use protocol_replay::{Fixture, Record, Verdict, hex_encode};

fn usage() -> ! {
    eprintln!(
        "usage:
  protocol-replay replay --data DIR FIXTURE.json...
  protocol-replay compare HEX_A HEX_B
  protocol-replay record --data DIR [--seed N] [--seconds N] [--out FIXTURE.json]

Replays allowed reference messages against the local decoders and a sans-IO server.
Only synthetic fixtures or locally captured traffic from your own test server."
    );
    std::process::exit(2);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(mode) = args.first().map(String::as_str) else {
        usage()
    };
    let mut data = PathBuf::from("data");
    let mut seed = 12345i32;
    let mut seconds = 8.0f64;
    let mut out: Option<PathBuf> = None;
    let mut positional: Vec<String> = Vec::new();
    let mut it = args[1..].iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--data" => data = it.next().map(PathBuf::from).unwrap_or_else(|| usage()),
            "--seed" => {
                seed = it
                    .next()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or_else(|| usage())
            }
            "--seconds" => {
                seconds = it
                    .next()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or_else(|| usage())
            }
            "--out" => out = Some(it.next().map(PathBuf::from).unwrap_or_else(|| usage())),
            "--help" | "-h" => usage(),
            other if other.starts_with('-') => usage(),
            other => positional.push(other.to_string()),
        }
    }
    match mode {
        "replay" => {
            if positional.is_empty() {
                usage();
            }
            let schema = sl_proto::Schema::load(&data.join("schema/schema.json"))
                .unwrap_or_else(|e| panic!("schema: {e}"));
            let mut failed = 0;
            for file in &positional {
                let fixture = Fixture::load(&PathBuf::from(file)).unwrap_or_else(|e| panic!("{e}"));
                let report = protocol_replay::replay(&fixture, &schema);
                eprintln!("=== {} ===", fixture.name);
                for r in &report.records {
                    eprintln!(
                        "  [{}] {} {} {:?}: {}",
                        r.index,
                        r.dir,
                        r.label.as_deref().unwrap_or("-"),
                        r.verdict,
                        r.detail
                    );
                }
                if report.ok() {
                    eprintln!("PASS {} ({} records)", fixture.name, report.records.len());
                } else {
                    eprintln!("FAIL {} ({} violations)", fixture.name, report.violations);
                    failed += 1;
                }
            }
            std::process::exit(if failed == 0 { 0 } else { 1 });
        }
        "compare" => {
            if positional.len() != 2 {
                usage();
            }
            let a =
                protocol_replay::hex_decode(&positional[0]).unwrap_or_else(|| panic!("bad hex A"));
            let b =
                protocol_replay::hex_decode(&positional[1]).unwrap_or_else(|| panic!("bad hex B"));
            let verdict = protocol_replay::compare(&a, &b);
            println!("{verdict:?}");
            std::process::exit(if verdict == Verdict::Violation { 1 } else { 0 });
        }
        "record" => {
            // Capture a local offline session's server-to-client batches as a fixture.
            let schema = sl_proto::Schema::load(&data.join("schema/schema.json"))
                .unwrap_or_else(|e| panic!("schema: {e}"));
            let templates = sl_proto::Templates::load(&schema, &data.join("world/identities.json"))
                .unwrap_or_else(|e| panic!("templates: {e}"));
            let mut options = sl_bot::ServerOptions::new(&data);
            options.seed = seed;
            let server = sl_bot::TestServer::start(options).unwrap_or_else(|e| panic!("{e}"));
            let mut bot =
                sl_bot::Bot::connect(server.addr, schema, templates, Duration::from_secs(40))
                    .unwrap_or_else(|e| panic!("{e}"));
            bot.capture = Some(Vec::new());
            bot.wait_joined(Duration::from_secs(60))
                .unwrap_or_else(|e| panic!("{e}"));
            let deadline = Instant::now() + Duration::from_secs_f64(seconds);
            while Instant::now() < deadline {
                bot.poll().unwrap();
                std::thread::sleep(Duration::from_millis(10));
            }
            let records: Vec<Record> = bot
                .capture
                .take()
                .unwrap_or_default()
                .into_iter()
                .enumerate()
                .map(|(i, batch)| Record {
                    dir: "s2c".into(),
                    hex: hex_encode(&batch),
                    timestamp: None,
                    label: Some(format!("batch {i}")),
                })
                .collect();
            let fixture = Fixture {
                name: format!("local-session-seed-{seed}"),
                description: "Captured from a local offline test server (no personal data).".into(),
                records,
            };
            let json = serde_json::to_string_pretty(&fixture).unwrap();
            match out {
                Some(path) => {
                    std::fs::write(&path, json).unwrap();
                    eprintln!(
                        "wrote {} ({} batches)",
                        path.display(),
                        fixture.records.len()
                    );
                }
                None => println!("{json}"),
            }
            bot.disconnect();
            server.stop().unwrap_or_else(|e| panic!("{e}"));
        }
        _ => usage(),
    }
}
