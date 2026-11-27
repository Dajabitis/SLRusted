//! The sl-bot command line: `join` (one interactive bot), `run` (scenarios), `load` (a bounded
//! multi-bot session). All modes target a local offline server only.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use sl_bot::{Bot, Scenario, ServerOptions, TestServer};

fn usage() -> ! {
    eprintln!(
        "usage:
  sl-bot run --data DIR [--binary PATH] [--report DIR] SCENARIO.toml...
  sl-bot join --data DIR [--binary PATH] [--seed N] [--nick NAME] [--seconds N]
  sl-bot load --data DIR [--binary PATH] [--clients N] [--seconds N] [--seed N]
              [--churn] [--report DIR]

All modes start a private offline server on loopback (or join --server ADDR).
The bot is a protocol test client, not a game client: no rendering, no physics,
no production authentication."
    );
    std::process::exit(2);
}

struct Args {
    mode: String,
    data: PathBuf,
    binary: Option<PathBuf>,
    report: Option<PathBuf>,
    seed: i32,
    nick: String,
    seconds: f64,
    clients: usize,
    churn: bool,
    restart: bool,
    server_addr: Option<String>,
    files: Vec<PathBuf>,
}

fn parse_args() -> Args {
    let mut args = Args {
        mode: String::new(),
        data: PathBuf::from("data"),
        binary: None,
        report: None,
        seed: 12345,
        nick: "SLBot".into(),
        seconds: 30.0,
        clients: 1,
        churn: false,
        restart: false,
        server_addr: None,
        files: Vec::new(),
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "run" | "join" | "load" if args.mode.is_empty() => args.mode = arg,
            "--data" => args.data = it.next().map(PathBuf::from).unwrap_or_else(|| usage()),
            "--binary" => {
                args.binary = Some(it.next().map(PathBuf::from).unwrap_or_else(|| usage()))
            }
            "--report" => {
                args.report = Some(it.next().map(PathBuf::from).unwrap_or_else(|| usage()))
            }
            "--seed" => {
                args.seed = it
                    .next()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or_else(|| usage())
            }
            "--nick" => args.nick = it.next().unwrap_or_else(|| usage()),
            "--seconds" => {
                args.seconds = it
                    .next()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or_else(|| usage())
            }
            "--clients" => {
                args.clients = it
                    .next()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or_else(|| usage())
            }
            "--churn" => args.churn = true,
            "--restart" => args.restart = true,
            "--server" => args.server_addr = Some(it.next().unwrap_or_else(|| usage())),
            "--help" | "-h" => usage(),
            other if other.starts_with('-') => usage(),
            _ => args.files.push(PathBuf::from(arg)),
        }
    }
    if args.mode.is_empty() {
        usage();
    }
    args
}

fn load_data(data: &std::path::Path) -> (sl_proto::Schema, sl_proto::Templates) {
    let schema = sl_proto::Schema::load(&data.join("schema/schema.json"))
        .unwrap_or_else(|e| panic!("schema: {e} (run tools/schema-extract)"));
    let templates = sl_proto::Templates::load(&schema, &data.join("world/identities.json"))
        .unwrap_or_else(|e| panic!("templates: {e} (run tools/asset-extract)"));
    (schema, templates)
}

fn write_report(dir: &Option<PathBuf>, name: &str, value: &serde_json::Value) {
    let Some(dir) = dir else { return };
    let _ = std::fs::create_dir_all(dir);
    let path = dir.join(format!("{name}.json"));
    match std::fs::write(&path, serde_json::to_string_pretty(value).unwrap()) {
        Ok(()) => eprintln!("report: {}", path.display()),
        Err(e) => eprintln!("report write failed: {e}"),
    }
}

fn main() {
    let args = parse_args();
    match args.mode.as_str() {
        "run" => {
            if args.files.is_empty() {
                usage();
            }
            let mut failed = 0;
            for file in &args.files {
                let scenario = Scenario::load(file).unwrap_or_else(|e| panic!("{e}"));
                eprintln!("=== {} (seed {}) ===", scenario.name, scenario.seed);
                let report = sl_bot::scenario::run(&scenario, &args.data, args.binary.clone());
                for step in &report.steps {
                    eprintln!(
                        "  [{}] {} {} ({} ms, {} attempts){}",
                        if step.ok { "ok" } else { "FAIL" },
                        step.index,
                        step.action,
                        step.millis,
                        step.attempts,
                        step.error
                            .as_ref()
                            .map(|e| format!(": {e}"))
                            .unwrap_or_default()
                    );
                }
                write_report(
                    &args.report,
                    &file.file_stem().unwrap().to_string_lossy(),
                    &report.to_json(),
                );
                if report.ok {
                    eprintln!("PASS {} ({} ms)", scenario.name, report.millis);
                } else {
                    eprintln!("FAIL {} ({} ms)", scenario.name, report.millis);
                    failed += 1;
                }
            }
            std::process::exit(if failed == 0 { 0 } else { 1 });
        }
        "join" => {
            let (schema, templates) = load_data(&args.data);
            let server = if args.server_addr.is_none() {
                let mut options = ServerOptions::new(&args.data);
                options.seed = args.seed;
                options.binary = args.binary.clone();
                Some(TestServer::start(options).unwrap_or_else(|e| panic!("{e}")))
            } else {
                None
            };
            let addr = match (&server, &args.server_addr) {
                (Some(s), _) => s.addr,
                (None, Some(a)) => a.parse().unwrap_or_else(|e| panic!("--server: {e}")),
                _ => usage(),
            };
            let mut bot = Bot::connect(addr, schema, templates, Duration::from_secs(40))
                .unwrap_or_else(|e| panic!("{e}"));
            bot.wait_joined(Duration::from_secs(60))
                .unwrap_or_else(|e| panic!("{e}"));
            let _ = bot.set_nick(&args.nick);
            eprintln!(
                "joined: net id {}, player id {:?}, {} objects, seed {:?}",
                bot.net_id,
                bot.player_id,
                bot.world.objects.len(),
                bot.world.seed
            );
            let deadline = Instant::now() + Duration::from_secs_f64(args.seconds);
            while Instant::now() < deadline && bot.disconnected.is_none() {
                bot.poll().unwrap();
                std::thread::sleep(Duration::from_millis(10));
            }
            eprintln!(
                "after {} s: role {:?}, health {:?}, {} events, disconnected {:?}",
                args.seconds,
                bot.role.as_ref().map(|r| r.role),
                bot.health(),
                bot.events.len(),
                bot.disconnected
            );
            bot.disconnect();
            if let Some(server) = server {
                server.stop().unwrap_or_else(|e| panic!("{e}"));
            }
        }
        "load" => {
            let (schema, templates) = load_data(&args.data);
            let mut options = ServerOptions::new(&args.data);
            options.seed = args.seed;
            options.slots = (args.clients + 2) as u32;
            options.binary = args.binary.clone();
            options.settings =
                "[idle]\nidle_mode_enabled = false\n\n[roles]\nlate_join_time = 3600\n".into();
            let mut server = TestServer::start(options).unwrap_or_else(|e| panic!("{e}"));
            let started = Instant::now();
            // The join phase gets its own budget (each client up to ~6 s); the requested
            // --seconds governs the steady-state phase after the round starts.
            let join_deadline = started + Duration::from_secs(30 + 8 * args.clients as u64);
            let mut bots: Vec<Bot> = Vec::new();
            let mut joins = 0usize;
            let mut failures = 0usize;
            let mut reconnects = 0usize;
            // Join all clients.
            for i in 0..args.clients {
                if Instant::now() > join_deadline {
                    eprintln!("join budget exhausted at client {i}");
                    failures += args.clients - i;
                    break;
                }
                match Bot::connect_with(
                    server.addr,
                    schema.clone(),
                    templates.clone(),
                    Duration::from_secs(15),
                    || {
                        for bot in &mut bots {
                            bot.poll()?;
                        }
                        Ok(())
                    },
                )
                .and_then(|mut b| {
                    b.wait_joined_with(Duration::from_secs(20), || {
                        for bot in &mut bots {
                            bot.poll()?;
                        }
                        Ok(())
                    })?;
                    let _ = b.set_nick(&format!("LoadBot{i}"));
                    Ok(b)
                }) {
                    Ok(bot) => {
                        bots.push(bot);
                        joins += 1;
                    }
                    Err(e) => {
                        eprintln!("client {i} failed to join: {e}");
                        failures += 1;
                    }
                }
                // Keep the already joined clients alive while the rest connect.
                for bot in &mut bots {
                    let _ = bot.poll();
                }
            }
            server.console("forcestart").unwrap();
            eprintln!("{joins}/{} clients joined, round started", args.clients);
            let deadline = Instant::now() + Duration::from_secs_f64(args.seconds);
            let objects_at_start = bots.first().map(|b| b.world.objects.len()).unwrap_or(0);
            let mut role_changes = 0usize;
            let mut activity_at = Instant::now() + Duration::from_secs(4);
            let activity_roles = ["Scientist", "FacilityGuard", "ClassD"];
            let mut churn_at = Instant::now() + Duration::from_secs(8);
            let mut restarts = 0usize;
            let mut restart_at = Instant::now() + Duration::from_secs(10);
            while Instant::now() < deadline {
                for bot in &mut bots {
                    if let Err(e) = bot.poll() {
                        eprintln!("poll: {e}");
                    }
                }
                // A round restart under load: every bot must survive the scene reload and
                // receive a fresh player object on the same connection.
                if args.restart && Instant::now() >= restart_at {
                    restart_at = Instant::now() + Duration::from_secs(15);
                    let old_ids: Vec<u32> = bots.iter().map(|b| b.net_id).collect();
                    if server.console("roundrestart").is_ok() {
                        let reload_deadline =
                            (Instant::now() + Duration::from_secs(30)).min(deadline);
                        let mut reloaded = false;
                        while Instant::now() < reload_deadline {
                            for bot in &mut bots {
                                let _ = bot.poll();
                            }
                            reloaded = bots.iter().enumerate().all(|(i, b)| {
                                b.net_id != 0 && b.net_id != old_ids[i] && b.world.spawn_finished
                            });
                            if reloaded {
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(20));
                        }
                        if reloaded {
                            restarts += 1;
                        } else {
                            eprintln!("round restart did not complete for every bot");
                            failures += 1;
                        }
                    }
                }
                // Bounded role-change activity: cycle one bot's role every few seconds.
                if Instant::now() >= activity_at && !bots.is_empty() {
                    activity_at = Instant::now() + Duration::from_secs(4);
                    let bot = &bots[role_changes % bots.len()];
                    if let Some(id) = bot.player_id {
                        let role = activity_roles[role_changes % activity_roles.len()];
                        if server.console(&format!("/forceclass {id} {role}")).is_ok() {
                            role_changes += 1;
                        }
                    }
                }
                if args.churn && Instant::now() >= churn_at && !bots.is_empty() {
                    // One reconnect per cycle: drop the last client and rejoin it. The
                    // reconnect handshake gets its own deadline, then normal polling resumes.
                    churn_at = Instant::now() + Duration::from_secs(8);
                    let mut old = bots.pop().unwrap();
                    old.disconnect();
                    let reconnect_deadline =
                        (Instant::now() + Duration::from_secs(20)).min(deadline);
                    match Bot::connect_with(
                        server.addr,
                        schema.clone(),
                        templates.clone(),
                        Duration::from_secs(10),
                        || {
                            for bot in &mut bots {
                                bot.poll()?;
                            }
                            Ok(())
                        },
                    ) {
                        Ok(mut b) => {
                            // Poll the joined bots while the new one handshakes.
                            let mut joined = false;
                            while Instant::now() < reconnect_deadline {
                                let _ = b.poll();
                                for bot in &mut bots {
                                    let _ = bot.poll();
                                }
                                if b.net_id != 0 && b.world.spawn_finished && b.player_id.is_some()
                                {
                                    joined = true;
                                    break;
                                }
                                std::thread::sleep(Duration::from_millis(10));
                            }
                            if joined {
                                bots.push(b);
                                reconnects += 1;
                            } else {
                                eprintln!("reconnect handshake timed out");
                                failures += 1;
                            }
                        }
                        Err(e) => {
                            eprintln!("reconnect failed: {e}");
                            failures += 1;
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            let alive = bots.iter().filter(|b| b.disconnected.is_none()).count();
            let unexpected: Vec<String> =
                bots.iter().filter_map(|b| b.disconnected.clone()).collect();
            let roles = bots
                .iter()
                .filter(|b| b.role.as_ref().is_some_and(|r| r.role >= 0))
                .count();
            let objects = bots.first().map(|b| b.world.objects.len()).unwrap_or(0);
            // Session/object leak heuristics: every bot still sees a sane object count, and
            // the first bot's count did not grow without bound over the run.
            let object_growth = objects as i64 - objects_at_start as i64;
            let report = serde_json::json!({
                "clients": args.clients,
                "seconds": args.seconds,
                "seed": args.seed,
                "churn": args.churn,
                "joins": joins,
                "reconnects": reconnects,
                "role_changes": role_changes,
                "round_restarts": restarts,
                "alive_at_end": alive,
                "with_role": roles,
                "objects_seen": objects,
                "objects_at_start": objects_at_start,
                "object_growth": object_growth,
                "failures": failures,
                "unexpected_disconnects": unexpected,
                "duration_ms": started.elapsed().as_millis() as u64,
            });
            eprintln!("{}", serde_json::to_string_pretty(&report).unwrap());
            write_report(&args.report, &format!("load-{}", args.clients), &report);
            for bot in &mut bots {
                bot.disconnect();
            }
            server.stop().unwrap_or_else(|e| panic!("{e}"));
            if failures > 0 || !unexpected.is_empty() {
                std::process::exit(1);
            }
        }
        _ => usage(),
    }
}
