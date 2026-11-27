//! Bounded load and regression scenarios through the sl-bot library against a private offline
//! server. Skipped without the extracted data or a built server binary.
//!
//! These are the automated counterparts of `sl-bot load`: a small client count, a short
//! steady-state window, join/leave churn and a round restart, asserting no unexpected
//! disconnects and no object-count leak.

use std::path::Path;
use std::time::{Duration, Instant};

use sl_bot::{Bot, ServerOptions, TestServer};

fn data() -> Option<std::path::PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let data = root.join("data");
    if !data.join("schema/schema.json").exists() || !data.join("world/identities.json").exists() {
        eprintln!("skipped: extracted data missing");
        return None;
    }
    let binary = root.join("target/release/slrusted.exe");
    if !binary.exists() {
        eprintln!("skipped: build the server first (cargo build --release -p slrusted)");
        return None;
    }
    Some(data)
}

fn load(data: &Path, clients: usize, seconds: f64, churn: bool) -> (usize, usize, Vec<String>) {
    let schema = sl_proto::Schema::load(&data.join("schema/schema.json")).unwrap();
    let templates =
        sl_proto::Templates::load(&schema, &data.join("world/identities.json")).unwrap();
    let mut options = ServerOptions::new(data);
    options.seed = 12345;
    options.slots = (clients + 2) as u32;
    options.settings =
        "[idle]\nidle_mode_enabled = false\n\n[roles]\nlate_join_time = 3600\n".into();
    let mut server = TestServer::start(options).unwrap();
    let mut bots: Vec<Bot> = Vec::new();
    let mut failures = 0;
    for i in 0..clients {
        match Bot::connect_with(
            server.addr,
            schema.clone(),
            templates.clone(),
            Duration::from_secs(20),
            || {
                for bot in &mut bots {
                    bot.poll()?;
                }
                Ok(())
            },
        )
        .and_then(|mut b| {
            b.wait_joined_with(Duration::from_secs(30), || {
                for bot in &mut bots {
                    bot.poll()?;
                }
                Ok(())
            })?;
            let _ = b.set_nick(&format!("LoadBot{i}"));
            Ok(b)
        }) {
            Ok(b) => bots.push(b),
            Err(e) => {
                eprintln!("client {i}: {e}");
                failures += 1;
            }
        }
        for b in &mut bots {
            let _ = b.poll();
        }
    }
    server.console("forcestart").unwrap();
    let deadline = Instant::now() + Duration::from_secs_f64(seconds);
    let objects_at_start = bots.first().map(|b| b.world.objects.len()).unwrap_or(0);
    let mut churn_at = Instant::now() + Duration::from_secs(4);
    let mut reconnects = 0;
    while Instant::now() < deadline {
        for b in &mut bots {
            let _ = b.poll();
        }
        if churn && Instant::now() >= churn_at && !bots.is_empty() {
            churn_at = Instant::now() + Duration::from_secs(4);
            let mut old = bots.pop().unwrap();
            old.disconnect();
            if let Ok(mut b) = Bot::connect_with(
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
            ) {
                let until = (Instant::now() + Duration::from_secs(15)).min(deadline);
                let mut joined = false;
                while Instant::now() < until {
                    let _ = b.poll();
                    for bot in &mut bots {
                        let _ = bot.poll();
                    }
                    if b.net_id != 0 && b.world.spawn_finished && b.player_id.is_some() {
                        joined = true;
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                if joined {
                    bots.push(b);
                    reconnects += 1;
                } else {
                    failures += 1;
                }
            } else {
                failures += 1;
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let unexpected: Vec<String> = bots.iter().filter_map(|b| b.disconnected.clone()).collect();
    let objects = bots.first().map(|b| b.world.objects.len()).unwrap_or(0);
    // A leak would show as unbounded object growth; allow a small delta for dropped items.
    assert!(
        objects as i64 - objects_at_start as i64 <= 16,
        "object count grew from {objects_at_start} to {objects}"
    );
    for b in &mut bots {
        b.disconnect();
    }
    server.stop().unwrap();
    (failures, reconnects, unexpected)
}

#[test]
fn two_clients_join_and_stay_connected() {
    let Some(data) = data() else { return };
    let (failures, _, unexpected) = load(&data, 2, 6.0, false);
    assert_eq!(failures, 0);
    assert!(unexpected.is_empty(), "{unexpected:?}");
}

#[test]
fn five_clients_with_reconnect_churn() {
    let Some(data) = data() else { return };
    let (failures, reconnects, unexpected) = load(&data, 5, 14.0, true);
    assert_eq!(failures, 0);
    assert!(reconnects >= 1, "expected at least one reconnect");
    assert!(unexpected.is_empty(), "{unexpected:?}");
}
