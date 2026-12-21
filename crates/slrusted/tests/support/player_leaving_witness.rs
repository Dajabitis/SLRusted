//! A real local admission/leave/round replacement. Never emits PlayerLeaving from the test.
use super::*;
use std::io::Write;

fn input(server: &mut Server, cmd: &str) {
    let stdin = server.0.stdin.as_mut().unwrap();
    writeln!(stdin, "{cmd}").unwrap();
    stdin.flush().unwrap();
}

fn text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

fn wait_record(path: &Path, mut found: impl FnMut(&str) -> bool, client: &mut UdpHost) {
    let until = Instant::now() + Duration::from_secs(30);
    while Instant::now() < until {
        if found(&text(path)) {
            return;
        }
        client.poll().unwrap();
        client.flush().unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("expected native receipt missing: {}", path.display());
}

fn disconnect_count(log: &str) -> usize {
    log.lines()
        .filter(|l| l.contains("connection ") && l.ends_with(") disconnected"))
        .count()
}

fn parse_owner(line: &str, marker: &str) -> (i32, u32, i32, u64) {
    let row = line
        .strip_prefix(marker)
        .unwrap_or_else(|| panic!("expected {marker}, got {line}"));
    let fields = row.split(';').collect::<Vec<_>>();
    assert_eq!(fields.len(), 4);
    (
        fields[0].parse().unwrap(),
        fields[1].parse().unwrap(),
        fields[2].parse().unwrap(),
        fields[3].parse().unwrap(),
    )
}

#[test]
#[ignore = "requires exact local CLI, Host, witness and pinned PB1 assets"]
fn installed_player_leaving_orders_disconnect_and_round_replacement() {
    let _guard = server_test_guard();
    let path = |name| std::path::PathBuf::from(std::env::var_os(name).expect(name));
    let data = path("SLRUSTED_TEST_DATA").canonicalize().unwrap();
    assert!(
        data.join("schema/schema.json").is_file() && data.join("world/identities.json").is_file()
    );
    let case = std::env::var("SLFORGE_PLAYER_LEAVING_CASE").expect("explicit paired case");
    let (backend, delivers, joined_route, leaving_flag, arrival_flag) = match case.as_str() {
        "named" => ("named", true, true, false, false),
        "green" => ("greenfield", true, true, true, true),
        "green-leaving-only" => ("greenfield", true, false, true, false),
        "green-idle" => ("greenfield", false, false, true, false),
        "green-off" | "old-off" => ("greenfield", false, true, false, true),
        "old-requested" => ("greenfield", false, false, true, false),
        _ => panic!("unknown case"),
    };
    let flag = |name| std::env::var_os(name).is_some_and(|value| value == "1");
    assert_eq!(flag("SLFORGE_PRIVATE_PLAYER_LEAVING"), leaving_flag);
    assert_eq!(flag("SLFORGE_PRIVATE_PLAYER_ARRIVAL"), arrival_flag);
    let refused = case == "old-requested";
    let managed = path("SLFORGE_PLAYER_LEAVING_LOG");
    let native = path("SLFORGE_PLAYER_LEAVING_SERVER_LOG");
    for log in [&managed, &native] {
        assert!(log.is_absolute() && !log.exists() && log.parent().unwrap().is_dir());
    }
    assert_ne!(managed, native);
    let quoted =
        |key| serde_json::to_string(path(key).canonicalize().unwrap().to_str().unwrap()).unwrap();
    let config = format!(
        "[gameplay]\nend_round_on_one_player = false\n[central_server]\nlisting = false\nrefresh_keys = false\n[metrics]\nenabled = false\n[slforge]\nenabled = true\nmode = \"managed-only\"\nmanaged_backend = \"{backend}\"\nhost = {}\nnethost = {}\nplugins = {}\n",
        quoted("SLFORGE_PLAYER_LEAVING_HOST"),
        quoted("SLFORGE_NETHOST"),
        quoted("SLFORGE_PLAYER_LEAVING_PLUGINS"),
    );
    let (mut server, mut client, peer, _) = connect_logging(&data, &config, Some(&native));
    let first = wait_for_local_player(&mut client, peer);
    if refused {
        // This is a ready local game with the exact startup refusal and owner retirement,
        // not an arbitrary DLL/CLR/bootstrap failure.
        wait_record(
            &native,
            |s| {
                s.contains(
            "SLForge disabled: private Greenfield player leaving requested but its full event prefix is unsupported"
        ) && s.contains("SLForge: greenfield shutdown acknowledged")
            },
            &mut client,
        );
        assert_eq!(text(&managed), "enable\ndisable\n");
    } else {
        wait_record(
            &managed,
            |s| s.lines().next() == Some("enable"),
            &mut client,
        );
        if backend == "greenfield" {
            wait_record(
                &native,
                |s| s.contains("SLForge: greenfield startup complete"),
                &mut client,
            );
        }
    }
    let addr = client.host.peer_addr(peer).expect("same loopback server");

    // A genuine independent peer never transmits Ready/AddPlayer.
    let (mut bare, candidate, _) = connect_client(addr, &data);
    bare.run_until(Duration::from_secs(10), Duration::from_millis(5), |_, e| {
        matches!(e, Event::Connected { peer, .. } if peer == candidate).then_some(())
    })
    .unwrap()
    .expect("unregistered transport peer connected");
    bare.host.disconnect(candidate, &[]);
    bare.flush().unwrap();
    wait_record(&native, |s| disconnect_count(s) >= 1, &mut client);
    assert_eq!(disconnect_count(&text(&native)), 1);
    assert!(!text(&managed).lines().any(|r| r.starts_with("typed;")));

    // Request real console replacement, not a synthetic event. Keep the same
    // registered peer alive; stock early Ready+AddPlayer follows NotReady.
    input(&mut server, "roundrestart");
    let mut not_ready_seen = false;
    let second = client
        .run_until(
            Duration::from_secs(90),
            Duration::from_millis(5),
            |host, ev| {
                if let Event::Disconnected { peer: id, .. } = &ev {
                    assert_ne!(*id, peer, "round replacement lost the stock connection");
                }
                let Event::Receive { data, .. } = ev else {
                    return None;
                };
                for message in unbatch(&data).unwrap().1 {
                    match Message::decode(message).unwrap() {
                        Some(Message::NotReady) if !not_ready_seen => {
                            not_ready_seen = true;
                            send_reliable(
                                host,
                                peer,
                                &[Message::Ready.encode(), Message::AddPlayer.encode()],
                            );
                        }
                        Some(Message::Spawn(spawn))
                            if not_ready_seen && spawn.is_local_player && spawn.net_id != first =>
                        {
                            return Some(spawn.net_id);
                        }
                        _ => {}
                    }
                }
                None
            },
        )
        .unwrap()
        .expect("replacement local player");
    assert!(not_ready_seen && first != second);
    client.host.disconnect(peer, &[]);
    client.flush().unwrap();
    wait_record(&native, |s| disconnect_count(s) >= 2, &mut client);
    if !refused {
        input(&mut server, "slforge costs");
        wait_record(&native, |s| s.contains("SLForge cost "), &mut client);
    }
    input(&mut server, "quit");
    assert!(server.0.wait().unwrap().success());

    let native_log = text(&native);
    assert_eq!(disconnect_count(&native_log), 2);
    assert!(
        native_log.contains("Round restart forced.") || native_log.contains("forced round restart")
    );
    let managed_log = text(&managed);
    let rows = managed_log.lines().collect::<Vec<_>>();
    let joined = rows
        .iter()
        .filter(|r| r.starts_with("joined;"))
        .map(|r| parse_owner(r, "joined;"))
        .collect::<Vec<_>>();
    let leaving = rows
        .iter()
        .filter(|r| r.starts_with("typed;"))
        .map(|r| parse_owner(r, "typed;"))
        .collect::<Vec<_>>();
    assert_eq!(
        joined.len(),
        if joined_route { 2 } else { 0 },
        "{managed_log}"
    );
    assert_eq!(leaving.len(), if delivers { 2 } else { 0 }, "{managed_log}");
    assert_eq!(rows.first(), Some(&"enable"));
    assert_eq!(rows.last(), Some(&"disable"));
    assert_eq!(
        rows.len(),
        2 + joined.len() + leaving.len(),
        "{managed_log}"
    );
    if !joined.is_empty() && !leaving.is_empty() {
        assert_eq!(
            joined, leaving,
            "leaving must copy the exact previous player identity"
        );
        assert!(
            rows[1].starts_with("joined;")
                && rows[2].starts_with("typed;")
                && rows[3].starts_with("joined;")
                && rows[4].starts_with("typed;"),
            "{managed_log}"
        );
    }
    let identities = if delivers { &leaving } else { &joined };
    if !identities.is_empty() {
        assert_eq!((identities[0].1, identities[1].1), (first, second));
        assert_eq!(
            identities[0].0, identities[1].0,
            "round replaced the player, not the connection"
        );
        assert!(identities[0].3 > 0 && identities[1].3 > 0);
        assert_ne!(identities[0].3, identities[1].3);
        for (conn, net, player, _) in identities {
            assert!(native_log.contains(&format!(
                "player {player} joined on connection {conn} (net id {net})"
            )));
        }
    }
    let costs = native_log
        .lines()
        .filter(|l| l.contains("/player_leaving:"))
        .collect::<Vec<_>>();
    if delivers {
        assert_eq!(costs.len(), 1);
        assert!(
            costs[0].contains("witness.local.player-leaving/player_leaving: calls=2")
                && costs[0].contains("rejected=0 dropped=0"),
            "{}",
            costs[0]
        );
    } else {
        assert!(costs.is_empty());
    }
    println!(
        "PLAYER_LEAVING_WITNESS case={case} restart=1 disconnect=1 unregistered_disconnect=1 old_net={first} new_net={second}"
    );
}
