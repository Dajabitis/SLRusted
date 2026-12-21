//! Starts the server binary in offline mode and joins it with a LiteNetLib client speaking the
//! game's protocol: the preauth challenge, the scene and seed, Ready + AddPlayer, then the spawn
//! of the scene objects, the host and the client's own player. Skipped without extracted data.

use std::net::SocketAddr;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

// Each test spawns a server and loads the extracted map. Running them at once can starve the
// 5-second LiteNetLib inactivity timeout, which looks like a protocol failure in the reload test.
// The mutex serializes this binary's threads; `LiveServerLock` also serializes against the
// `server_ops` binary, whose live servers otherwise starve this one's sockets.
static SERVER_TEST: Mutex<()> = Mutex::new(());

fn smoke_data() -> std::path::PathBuf {
    std::env::var_os("SLRUSTED_TEST_DATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"))
}

fn server_test_guard() -> (LiveServerLock, std::sync::MutexGuard<'static, ()>) {
    let mutex = SERVER_TEST
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    // Tuple drops in order: the lock directory goes away before the mutex wakes the
    // next thread, which would otherwise race `create_dir` against `remove_dir`.
    (LiveServerLock::acquire(), mutex)
}

#[path = "../../../tools/sl-bot/src/local_schema_version.rs"]
mod local_schema_version;
use local_schema_version::schema_version;

use litenet::{Config, DataReader, DataWriter, DeliveryMethod, Event, UdpHost};
use mirror_proto::{
    Batcher, Message, NetworkReader, NetworkWriter, RemoteCall, function_hash, message_id, pack,
    unbatch, unpack,
};

#[path = "support/graceful_server.rs"]
mod graceful_server;
use graceful_server::{LiveServerLock, Server};

/// `CustomLiteNetLib4MirrorTransport`'s request: client type, version, challenge id and reply.
fn request([major, minor, patch]: [u8; 3], challenge: Option<(i32, &[u8])>) -> Vec<u8> {
    let mut w = DataWriter::new();
    w.put_u8(0)
        .put_u8(major)
        .put_u8(minor)
        .put_u8(patch)
        .put_bool(false);
    match challenge {
        None => {
            w.put_i32(0);
        }
        Some((id, reply)) => {
            w.put_i32(id).put_bytes_with_length(reply);
        }
    }
    w.into_bytes()
}

fn connect(data: &Path, settings: &str) -> (Server, UdpHost, litenet::PeerId, Instant) {
    connect_logging(data, settings, None)
}

/// Like [`connect`], but the server's stdout (where its console log goes) is written to
/// `log` instead of being inherited.
fn connect_logging(
    data: &Path,
    settings: &str,
    log: Option<&Path>,
) -> (Server, UdpHost, litenet::PeerId, Instant) {
    // A port that is free right now: bind to port 0 and let the system pick one.
    let port = std::net::UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    // A config of its own, listening on loopback only.
    let config = std::env::temp_dir().join(format!("slrusted-smoke-{port}.toml"));
    std::fs::write(&config, settings).unwrap();
    let output = log.map(|path| std::fs::File::create(path).unwrap());
    let child = Command::new(env!("CARGO_BIN_EXE_slrusted"))
        .arg("--config")
        .arg(&config)
        .args([
            "--bind",
            "127.0.0.1",
            "--offline",
            "--port",
            &port.to_string(),
            "--seed",
            "12345",
            "--data",
        ])
        .arg(data)
        // Remote Admin files and server logs go to a temporary app folder.
        .arg("-appdatapath")
        .arg(std::env::temp_dir().join(format!("slrusted-smoke-{port}")))
        .stderr(match &output {
            Some(file) => Stdio::from(file.try_clone().unwrap()),
            None => Stdio::inherit(),
        })
        .stdout(match output {
            Some(file) => Stdio::from(file),
            None => Stdio::inherit(),
        })
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let server = Server(child);
    let server_addr: SocketAddr = ([127, 0, 0, 1], port).into();
    let (client, peer, deadline) = connect_client(server_addr, data);
    (server, client, peer, deadline)
}

fn connect_client(server_addr: SocketAddr, data: &Path) -> (UdpHost, litenet::PeerId, Instant) {
    let schema =
        sl_proto::Schema::load(&data.join("schema/schema.json")).expect("local test schema");
    let version =
        schema_version(schema.game_version.as_deref()).expect("validated local game version");
    let mut client = UdpHost::bind("127.0.0.1:0".parse().unwrap(), Config::default()).unwrap();

    // Preauthentication: the first request is answered with a challenge (repeat until the
    // server is up).
    let deadline = Instant::now() + Duration::from_secs(40);
    let mut challenge = None;
    while challenge.is_none() && Instant::now() < deadline {
        client.host.connect(server_addr, &request(version, None));
        challenge = client
            .run_until(
                Duration::from_millis(500),
                Duration::from_millis(5),
                |_, e| match e {
                    Event::Disconnected { data, .. } if data.first() == Some(&13) => {
                        let mut r = DataReader::new(&data[1..]);
                        let (_mode, id) = (r.get_u8().unwrap(), r.get_i32().unwrap());
                        Some((id, r.get_bytes_with_length().unwrap()))
                    }
                    _ => None,
                },
            )
            .unwrap();
    }
    let (id, bytes) = challenge.expect("challenge");
    let peer = client
        .host
        .connect(server_addr, &request(version, Some((id, &bytes))))
        .unwrap();

    (client, peer, deadline)
}

fn send_reliable(host: &mut litenet::Host, peer: litenet::PeerId, messages: &[Vec<u8>]) {
    let mut batch = Batcher::new(usize::MAX);
    for message in messages {
        batch.add_message(message, 0.0);
    }
    host.send(
        peer,
        0,
        DeliveryMethod::ReliableOrdered,
        &batch.take_batch().unwrap(),
    )
    .unwrap();
}

fn wait_for_local_player(client: &mut UdpHost, peer: litenet::PeerId) -> u32 {
    let mut scene = false;
    let mut seed = false;
    let mut sent = false;
    let seed_id = message_id("MapGeneration.SeedSynchronizer+SeedMessage");
    client
        .run_until(
            Duration::from_secs(10),
            Duration::from_millis(5),
            |client, event| {
                let Event::Receive { data, .. } = event else {
                    return None;
                };
                for msg in unbatch(&data).unwrap().1 {
                    if unpack(msg).unwrap().0 == seed_id {
                        seed = true;
                    }
                    match Message::decode(msg).unwrap() {
                        Some(Message::Scene { .. }) => scene = true,
                        Some(Message::Spawn(s)) if s.is_local_player => return Some(s.net_id),
                        _ => {}
                    }
                }
                if scene && seed && !sent {
                    send_reliable(
                        client,
                        peer,
                        &[Message::Ready.encode(), Message::AddPlayer.encode()],
                    );
                    sent = true;
                }
                None
            },
        )
        .unwrap()
        .expect("local player")
}

#[test]
fn voice_and_transmitter_position_are_relayed_over_udp() {
    use std::io::Write;

    use mirror_proto::{NetworkWriter, pack};
    use sl_game::{
        fpc::write_player_id,
        roles::role,
        voice::{self, Channel},
    };

    let _guard = server_test_guard();
    let data = smoke_data();
    if !data.join("schema/schema.json").exists() || !data.join("world/identities.json").exists() {
        return;
    }
    let (mut server, mut first, peer, _) = connect(&data, "");
    let first_id = wait_for_local_player(&mut first, peer);
    let address = first.host.peer_addr(peer).unwrap();
    let (mut second, second_peer, _) = connect_client(address, &data);
    let second_id = wait_for_local_player(&mut second, second_peer);
    assert_ne!(first_id, second_id);

    let stdin = server.0.stdin.as_mut().unwrap();
    // Remote Admin commands from the console take player ids (the host is 1).
    writeln!(stdin, "/forceclass 2 FacilityGuard\n/forceclass 3 ClassD").unwrap();
    stdin.flush().unwrap();
    let role_sync = message_id("PlayerRoles.RoleSyncInfo");
    // Console commands drain after physics initialization. Keep both UDP peers alive
    // while a cold debug build loads the collision world.
    first
        .run_until(Duration::from_secs(40), Duration::from_millis(5), |_, e| {
            second.poll().unwrap();
            let Event::Receive { data, .. } = e else {
                return None;
            };
            for msg in unbatch(&data).unwrap().1 {
                let (id, payload) = unpack(msg).unwrap();
                if id == role_sync {
                    let mut r = NetworkReader::new(payload);
                    if r.read_u32().unwrap() == second_id && r.read_i8().unwrap() == role::CLASS_D {
                        return Some(());
                    }
                }
            }
            None
        })
        .unwrap()
        .expect("both roles assigned");

    let frame = |speaker, opus: &[u8]| {
        let mut w = NetworkWriter::new();
        write_player_id(&mut w, speaker);
        w.write_u8(Channel::Radio as u8)
            .write_u16(opus.len() as u16)
            .write_bytes(opus);
        pack(message_id(voice::MESSAGE), w.as_bytes())
    };
    // Player IDs start at one for the host, then two and three for the clients.
    let valid = frame(2, &[0xf8, 0xff, 0xfe]);
    send_reliable(
        &mut first.host,
        peer,
        &[frame(3, &[0xf8, 0xff, 0xfd]), valid.clone()],
    );
    first.flush().unwrap();
    let mut audio = false;
    let mut position = false;
    let deadline = Instant::now() + Duration::from_secs(5);
    while !(audio && position) && Instant::now() < deadline {
        first.poll().unwrap();
        while first.host.poll_event().is_some() {}
        second.poll().unwrap();
        while let Some(e) = second.host.poll_event() {
            let Event::Receive { data, .. } = e else {
                continue;
            };
            for msg in unbatch(&data).unwrap().1 {
                let (id, payload) = unpack(msg).unwrap();
                if id == message_id(voice::MESSAGE) {
                    assert_eq!(
                        msg, valid,
                        "only the real speaker's radio frame is forwarded"
                    );
                    audio = true;
                } else if id == message_id(voice::RADIO_POSITION) {
                    let mut r = NetworkReader::new(payload);
                    assert_eq!(sl_game::fpc::read_player_id(&mut r).unwrap(), 2);
                    assert!(r.read_u8().unwrap() >= 32);
                    assert_eq!(r.remaining(), 0);
                    position = true;
                }
            }
        }
        first.flush().unwrap();
        second.flush().unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        audio && position,
        "radio audio={audio}, transmitter waypoint={position}"
    );
    writeln!(stdin, "quit").unwrap();
    stdin.flush().unwrap();
    assert!(server.0.wait().unwrap().success());
}

#[test]
fn client_reloads_the_facility_three_times_on_the_same_connection() {
    exercise_round_reloads(None, None, false, false);
}

#[test]
#[ignore = "requires pinned local stock data, exact host and scoped real C# witness package"]
fn installed_round_post_events_keep_successful_rebuild_order() {
    let path = |key| std::path::PathBuf::from(std::env::var_os(key).expect(key));
    assert!(path("SLRUSTED_TEST_DATA").is_dir());
    let case = std::env::var("SLFORGE_ROUND_POST_CASE").expect("explicit paired round witness case");
    let request_automatic = match case.as_str() {
        "named-request-auto" | "green-request-auto" => Some(true),
        "named-request-admin" | "green-request-admin" | "green-request-idle" |
        "green-request-off" | "named-request-idle" => Some(false),
        _ => None,
    };
    let round_restart_subscribed = match case.as_str() {
        "green-restart-active" => Some(true),
        "green-restart-idle" => Some(false),
        _ => None,
    };
    let (backend, delivers) = match case.as_str() {
        "named" | "named-request-auto" | "named-request-admin" | "named-request-idle" => ("named", true),
        "green" | "green-request-auto" | "green-request-admin" | "green-request-idle" |
        "green-request-off" | "green-restart-active" | "green-restart-idle" => ("greenfield", true),
        "green-off" => ("greenfield", false),
        _ => panic!("unknown round witness case"),
    };
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_ROUND_COHORT").ok().as_deref(),
        (backend == "greenfield" && delivers).then_some("1"),
    );
    let request_delivers = matches!(case.as_str(),
        "named-request-auto" | "named-request-admin" | "green-request-auto" | "green-request-admin");
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_ROUND_OBSERVATIONS").ok().as_deref(),
        matches!(case.as_str(), "green-request-auto" | "green-request-admin" | "green-request-idle").then_some("1"),
    );
    let log = path("SLFORGE_ROUND_POST_LOG");
    let server_log = path("SLFORGE_ROUND_POST_SERVER_LOG");
    assert!(log.is_absolute() && !log.exists() && log.parent().unwrap().is_dir());
    assert!(server_log.is_absolute() && !server_log.exists() && server_log.parent().unwrap().is_dir());
    // JSON quoting is valid for our absolute UTF-8 TOML basic strings.
    let quoted = |key| serde_json::to_string(path(key).canonicalize().unwrap().to_str().unwrap()).unwrap();
    let config = format!(
        "enabled = true\nmode = \"managed-only\"\nmanaged_backend = \"{backend}\"\nhost = {}\nnethost = {}\nplugins = {}\n",
        quoted("SLFORGE_ROUND_POST_HOST"), quoted("SLFORGE_NETHOST"), quoted("SLFORGE_ROUND_POST_PLUGINS"),
    );
    exercise_round_reloads(
        Some((&config, &server_log)),
        request_automatic,
        request_delivers,
        round_restart_subscribed.is_some(),
    );
    let rows = std::fs::read_to_string(&log).unwrap();
    let expected = if let Some(automatic) = request_automatic {
        let native = std::fs::read_to_string(&server_log).unwrap();
        let costs: Vec<_> = native.lines().filter(|line|
            line.contains("SLForge cost witness.local.round-post/round_restart_requested:")).collect();
        assert_eq!(costs.len(), usize::from(request_delivers), "{native}");
        if request_delivers {
            assert!(costs[0].contains("calls=1 ") && costs[0].ends_with("rejected=0 dropped=0"), "{native}");
        }
        if automatic {
            "enable\ntyped;29;1\ntyped;30;1\ntyped;62;1\ntyped;63;-\ndisable\n"
        } else {
            assert_eq!(native.lines().filter(|line| line.contains("Round restart forced.")).count(), 1,
                "the real administrative command must execute once");
            if request_delivers { "enable\ntyped;62;0\ntyped;63;-\ndisable\n" }
            else { "enable\ntyped;63;-\ndisable\n" }
        }
    } else if round_restart_subscribed == Some(false) {
        "enable\ntyped;29;1\ntyped;30;1\ntyped;29;1\ndisable\n"
    } else if delivers {
        "enable\ntyped;29;1\ntyped;30;1\ntyped;63;-\ntyped;29;1\ndisable\n"
    } else { "enable\ndisable\n" };
    assert_eq!(rows, expected, "exact managed order, payload and closed generation");
    if let Some(subscribed) = round_restart_subscribed {
        let native = std::fs::read_to_string(&server_log).unwrap();
        assert_round_post_costs(&native, subscribed);
        println!(
            "ROUND_RESTARTED_SUBSCRIBER_PROOF subscribed={subscribed} committed=1 charged={}",
            usize::from(subscribed),
        );
    }
    let callback_rows = match request_automatic {
        Some(true) => 4,
        Some(false) => 1 + usize::from(request_delivers),
        None if round_restart_subscribed == Some(false) => 3,
        None if delivers => 4,
        None => 0,
    };
    println!("ROUND_POST_RESULT case={case} scenes=2 committed_restarts=1 callback_rows={callback_rows}");
}

fn assert_round_post_costs(native: &str, restart_subscribed: bool) {
    for (operation, calls) in [
        ("round_started", 2),
        ("round_ended", 1),
        ("round_restarted", usize::from(restart_subscribed)),
    ] {
        let prefix = format!("SLForge cost witness.local.round-post/{operation}:");
        let costs: Vec<_> = native
            .lines()
            .filter_map(|line| line.split_once(prefix.as_str()).map(|(_, cost)| cost))
            .collect();
        assert_eq!(costs.len(), usize::from(calls != 0), "{operation}: {native}");
        if let Some(cost) = costs.first() {
            assert!(
                cost.starts_with(format!(" calls={calls} ").as_str())
                    && cost.ends_with("rejected=0 dropped=0"),
                "{operation}: {native}",
            );
        }
    }
}

#[path = "support/player_leaving_witness.rs"]
mod player_leaving_witness;

fn exercise_round_reloads(
    witness: Option<(&str, &Path)>,
    request_automatic: Option<bool>,
    request_delivers: bool,
    capture_round_restart_costs: bool,
) {
    use std::io::Write;

    use mirror_proto::function_hash;
    use sl_game::{roles::role, round_end};

    let _guard = server_test_guard();
    let data = smoke_data();
    if !data.join("schema/schema.json").exists() || !data.join("world/identities.json").exists() {
        assert!(witness.is_none(), "pinned stock test inputs missing");
        return;
    }
    let slots = if witness.is_some() { 2 } else { 4 };
    let need_class_ds = match request_automatic { Some(true) => 1, Some(false) => 0, None => slots };
    let extra = witness.map_or("enabled = false\n", |(config, _)| config);
    let config = format!(
        "[gameplay]\nend_round_on_one_player = true\nauto_round_restart_time = 5\n[central_server]\nlisting = false\nrefresh_keys = false\n[metrics]\nenabled = false\n[slforge]\n{extra}",
    );
    let (mut server, mut client, peer, _) = connect_logging(&data, &config, witness.map(|(_, log)| log));
    let deadline = Instant::now() + Duration::from_secs(120);
    let seed_id = message_id("MapGeneration.SeedSynchronizer+SeedMessage");
    let role_sync = message_id("PlayerRoles.RoleSyncInfo");
    let restart_id = message_id("RoundRestarting.RoundRestartMessage");
    let progress_id =
        message_id("NetworkSceneManagement.ServerSceneProgressSynchronizer+ServerSceneMessage");
    let (mut current_progress, mut completed_scenes) = (None, 0);
    let mut scenes = 0;
    let mut seeds = 0;
    let mut ready_sent = 0;
    let mut players = Vec::new();
    let mut class_ds = 0;
    let mut reloads = 0;
    let (mut shown, mut dimmed, mut restart, mut not_ready) = (false, false, false, false);
    let ready = || {
        let mut batch = Batcher::new(usize::MAX);
        batch.add_message(&Message::Ready.encode(), 0.0);
        batch.add_message(&Message::AddPlayer.encode(), 0.0);
        batch.take_batch().unwrap()
    };

    while Instant::now() < deadline
        && (class_ds < need_class_ds || players.len() < slots || completed_scenes < slots)
    {
        client.poll().unwrap();
        while let Some(event) = client.host.poll_event() {
            let data = match event {
                Event::Receive { data, .. } => data,
                Event::Disconnected {
                    peer, reason, data, ..
                } => {
                    panic!("scene reload disconnected client {peer}: {reason:?} {data:?}")
                }
                _ => continue,
            };
            for msg in unbatch(&data).unwrap().1 {
                let (id, payload) = unpack(msg).unwrap();
                if id == progress_id {
                    assert!(scenes > 0);
                    assert_eq!(payload.len(), 1);
                    match payload[0] {
                        0 => {
                            assert_ne!(current_progress, Some(255));
                            current_progress = Some(0);
                        }
                        255 => {
                            if current_progress != Some(255) {
                                if scenes > 1 {
                                    assert_eq!(
                                        current_progress,
                                        Some(0),
                                        "reload did not reset progress"
                                    );
                                }
                                completed_scenes += 1;
                            }
                            current_progress = Some(255);
                        }
                        _ => panic!("server invented a fractional loading value"),
                    }
                    continue;
                }
                if id == seed_id {
                    seeds += 1;
                    assert_eq!(NetworkReader::new(payload).read_i32().unwrap(), 12345);
                } else if id == restart_id {
                    assert_eq!(dimmed, request_automatic != Some(false));
                    assert!(!restart);
                    assert_eq!(payload, [0]); // 15.0 RoundRestartType.RegularRestart, no extra data.
                    restart = true;
                } else if id == role_sync {
                    let mut r = NetworkReader::new(payload);
                    let net_id = r.read_u32().unwrap();
                    if players.last() == Some(&net_id) && r.read_i8().unwrap() == role::CLASS_D {
                        class_ds += 1;
                        assert_eq!(class_ds, players.len());
                    }
                }
                match Message::decode(msg).unwrap() {
                    Some(Message::Scene { scene_name, .. }) => {
                        assert_eq!(scene_name.as_deref(), Some("Assets/_Scenes/Facility.unity"));
                        if scenes > 0 {
                            assert!(not_ready);
                            reloads += 1;
                            (shown, dimmed, restart, not_ready) = (false, false, false, false);
                        }
                        current_progress = None;
                        scenes += 1;
                    }
                    Some(Message::NotReady) => {
                        assert!(restart);
                        not_ready = true;
                        // Model PB1's genuine early lifecycle pair on the same connection.
                        // Do not resend it on the subsequent Scene+seed.
                        client
                            .host
                            .send(peer, 0, DeliveryMethod::ReliableOrdered, &ready())
                            .unwrap();
                        ready_sent += 1;
                    }
                    Some(Message::Spawn(spawn)) if spawn.is_local_player => {
                        assert_eq!(ready_sent, players.len() + 1);
                        if let Some(previous) = players.last() {
                            assert!(spawn.net_id > *previous, "new scene gets fresh identities");
                        }
                        players.push(spawn.net_id);
                        let cmd = match (request_automatic, players.len()) {
                            (Some(false), 1) => Some("roundrestart"),
                            (Some(true), 1) | (None, _) => Some("forcestart"),
                            _ => None,
                        };
                        if let Some(cmd) = cmd {
                            let stdin = server.0.stdin.as_mut().unwrap();
                            writeln!(stdin, "{cmd}").unwrap();
                            stdin.flush().unwrap();
                        }
                    }
                    Some(Message::Rpc(call))
                        if call.function_hash == function_hash(round_end::SHOW) =>
                    {
                        assert_eq!(class_ds, players.len());
                        assert!(!shown);
                        assert_eq!(call.payload.len(), 85);
                        assert_eq!(call.payload[64], round_end::Winner::ChaosInsurgency as u8);
                        shown = true;
                    }
                    Some(Message::Rpc(call))
                        if call.function_hash == function_hash(round_end::DIM) =>
                    {
                        assert!(shown && !dimmed);
                        dimmed = true;
                    }
                    _ => {}
                }
            }
        }
        if scenes == seeds && scenes > ready_sent {
            client
                .host
                .send(peer, 0, DeliveryMethod::ReliableOrdered, &ready())
                .unwrap();
            ready_sent += 1;
        }
        client.flush().unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!((scenes, seeds, players.len(), class_ds), (slots, slots, slots, need_class_ds));
    assert_eq!(reloads, slots - 1);
    assert_eq!(completed_scenes, slots, "every scene needs its own completion");
    if request_automatic.is_some() || capture_round_restart_costs {
        let managed_log = std::path::PathBuf::from(
            std::env::var_os("SLFORGE_ROUND_POST_LOG").expect("managed log"),
        );
        let server_log = witness.expect("round post witness").1;
        let mut wait_for_rows = |path: &Path, marker: &str, count: usize| {
            let until = Instant::now() + Duration::from_secs(30);
            while Instant::now() < until {
                if std::fs::read_to_string(path).is_ok_and(|text| {
                    text.lines().filter(|line| line.contains(marker)).count() >= count
                }) {
                    return;
                }
                client.poll().unwrap();
                client.flush().unwrap();
                std::thread::sleep(Duration::from_millis(5));
            }
            panic!("missing {count} rows for {marker} in {}", path.display());
        };
        let operation = if capture_round_restart_costs {
            // Both active and idle subscribe to #29. Wait for the second
            // scene's callback so the cost snapshot does not race its dispatch.
            wait_for_rows(&managed_log, "typed;29;1", 2);
            "round_started"
        } else {
            wait_for_rows(&managed_log, "typed;63;-", 1);
            if request_delivers { "round_restart_requested" } else { "round_restarted" }
        };
        let stdin = server.0.stdin.as_mut().unwrap();
        writeln!(stdin, "slforge costs").unwrap();
        stdin.flush().unwrap();
        wait_for_rows(server_log, &format!("SLForge cost witness.local.round-post/{operation}:"), 1);
    }
    let stdin = server.0.stdin.as_mut().unwrap();
    writeln!(stdin, "quit").unwrap();
    stdin.flush().unwrap();
    assert!(server.0.wait().unwrap().success());
}

/// Stock PB1 finishes scene loading only after it has a local hub in ReadyClient mode.
/// Unlike a synthetic bot join, this also checks the PB1 progress and synced identity bytes.
#[test]
fn pb1_loopback_scene_progress_and_offline_local_identity() {
    let _guard = server_test_guard();
    let data = smoke_data();
    for file in [
        "schema/schema.json",
        "world/identities.json",
        "world/colliders.json",
    ] {
        assert!(
            data.join(file).is_file(),
            "missing required PB1 input: {file}"
        );
    }
    let started = chrono::Utc::now().timestamp();
    let (mut server, mut client, peer, _) = connect(
        &data,
        "[network]\nonline = false\n[central_server]\nlisting = false\nrefresh_keys = false\n[metrics]\nenabled = false\n[slforge]\nenabled = false\n",
    );
    let progress_id =
        message_id("NetworkSceneManagement.ServerSceneProgressSynchronizer+ServerSceneMessage");
    let seed_id = message_id("MapGeneration.SeedSynchronizer+SeedMessage");
    let (mut scene, mut progress, mut seed, mut sent_ready) = (false, None, false, false);
    let mut snapshot_finished = false;
    let mut local_net_id = None;
    let mut identity_synced = false;
    let has_offline_id = |net_id, payload: &[u8]| {
        (started..=chrono::Utc::now().timestamp()).any(|second| {
            let raw = format!("ID_Offline_{net_id}_{second}");
            let digest: String = sl_crypto::password::sha512(raw.as_bytes())
                .iter()
                .map(|b| format!("{b:02X}"))
                .collect();
            let mut field = NetworkWriter::new();
            field.write_string(Some(&digest));
            let field = field.as_bytes();
            payload.windows(field.len()).any(|window| window == field)
        })
    };
    client
        .run_until(
            Duration::from_secs(20),
            Duration::from_millis(5),
            |client, event| {
                let Event::Receive { data, .. } = event else {
                    return None;
                };
                for raw in unbatch(&data).unwrap().1 {
                    let (id, payload) = unpack(raw).unwrap();
                    if id == progress_id {
                        assert!(scene, "progress must follow the Mirror scene announcement");
                        assert_eq!(payload.len(), 1);
                        assert!(matches!(payload[0], 0 | 255));
                        assert_ne!((progress, payload[0]), (Some(255), 0));
                        progress = Some(payload[0]);
                    } else if id == seed_id {
                        assert!(scene);
                        assert_eq!(payload, 12345_i32.to_le_bytes());
                        seed = true;
                    } else {
                        match Message::decode(raw).unwrap() {
                            Some(Message::Scene { scene_name, .. }) => {
                                assert_eq!(
                                    scene_name.as_deref(),
                                    Some("Assets/_Scenes/Facility.unity")
                                );
                                scene = true;
                            }
                            Some(Message::ObjectSpawnFinished) => snapshot_finished = true,
                            Some(Message::Spawn(spawn)) if spawn.is_local_player => {
                                assert!(sent_ready && snapshot_finished);
                                local_net_id = Some(spawn.net_id);
                                identity_synced |= spawn
                                    .payload
                                    .as_ref()
                                    .is_some_and(|p| has_offline_id(spawn.net_id, p));
                            }
                            Some(Message::EntityState { net_id, payload })
                                if local_net_id == Some(net_id) =>
                            {
                                identity_synced |= has_offline_id(net_id, &payload);
                            }
                            _ => {}
                        }
                    }
                }
                // Deliberately model a slower local scene load: the server must deliver
                // the terminal progress to a peer that has not sent Ready yet.
                if scene && seed && progress == Some(255) && !sent_ready {
                    send_reliable(
                        client,
                        peer,
                        &[Message::Ready.encode(), Message::AddPlayer.encode()],
                    );
                    sent_ready = true;
                }
                (progress == Some(255) && identity_synced).then_some(())
            },
        )
        .unwrap();
    assert_eq!(
        progress,
        Some(255),
        "PB1 server load progress never completed"
    );
    assert!(
        identity_synced,
        "local hub did not receive the vanilla offline identity"
    );
    use std::io::Write;
    let stdin = server.0.stdin.as_mut().unwrap();
    writeln!(stdin, "quit").unwrap();
    stdin.flush().unwrap();
    assert!(server.0.wait().unwrap().success());
}

#[test]
fn client_joins_the_server_binary() {
    let _guard = server_test_guard();
    let data = smoke_data();
    if !data.join("schema/schema.json").exists() || !data.join("world/identities.json").exists() {
        eprintln!("skipped: extracted data missing");
        return;
    }
    let (mut server, mut client, peer, deadline) = connect(&data, "");

    let seed_id = message_id("MapGeneration.SeedSynchronizer+SeedMessage");
    let item_data: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(data.join("world/items.json")).unwrap())
            .unwrap();
    let pickup_assets: std::collections::HashSet<u32> = item_data["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["pickup"]["asset_id"].as_u64().map(|a| a as u32))
        .collect();
    let mut pickup_spawns = 0;
    let collectable_assets: std::collections::HashMap<u32, i32> = item_data["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["category"] == 1)
        .filter_map(|i| {
            Some((
                i["pickup"]["asset_id"].as_u64()? as u32,
                i["item_type"].as_i64()? as i32,
            ))
        })
        .collect();
    // Several keycard types share one pickup prefab; the type comes from PickupSyncInfo,
    // not from the asset id used to recognize its scene object.
    let keycard_types: std::collections::HashSet<i32> = item_data["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["category"] == 1)
        .map(|i| i["item_type"].as_i64().unwrap() as i32)
        .collect();
    let schema = sl_proto::Schema::load(&data.join("schema/schema.json")).unwrap();
    let templates =
        sl_proto::Templates::load(&schema, &data.join("world/identities.json")).unwrap();
    let facility = sl_mapgen::MapGenerator::new(
        &sl_mapgen::MapGenData::load(data.join("world/mapgen.json")).unwrap(),
    )
    .unwrap()
    .generate(12345);
    let (client_map, _) = sl_game::map::map_objects(&facility, &templates);
    let mut collect_target = None;
    let (mut scene, mut seed, mut sent_ready) = (false, None, false);
    let mut spawns = Vec::new();
    let mut finished = false;
    let mut own_net_id = 0;
    while Instant::now() < deadline && spawns.iter().all(|(_, local): &(u64, bool)| !local) {
        client.poll().unwrap();
        while let Some(event) = client.host.poll_event() {
            let Event::Receive { data, .. } = event else {
                continue;
            };
            for m in unbatch(&data).unwrap().1 {
                if unpack(m).unwrap().0 == seed_id {
                    seed = Some(NetworkReader::new(unpack(m).unwrap().1).read_i32().unwrap());
                    continue;
                }
                match Message::decode(m).unwrap() {
                    Some(Message::Scene { scene_name, .. }) => {
                        scene = scene_name.as_deref() == Some("Assets/_Scenes/Facility.unity")
                    }
                    Some(Message::Spawn(s)) => {
                        if let Some(o) = client_map
                            .get((s.net_id as usize).wrapping_sub(templates.scene.len() + 1))
                        {
                            assert_eq!(s.asset_id, o.object.asset_id);
                        }
                        if collect_target.is_none()
                            && let Some(&item_type) = collectable_assets.get(&s.asset_id)
                        {
                            collect_target = Some((s.net_id, item_type, s.position));
                        }
                        if pickup_assets.contains(&s.asset_id) {
                            pickup_spawns += 1;
                        }
                        if s.is_local_player {
                            own_net_id = s.net_id;
                        }
                        spawns.push((s.scene_id, s.is_local_player))
                    }
                    Some(Message::ObjectSpawnFinished) => finished = true,
                    _ => {}
                }
            }
        }
        if scene && seed.is_some() && !sent_ready {
            let mut b = Batcher::new(usize::MAX);
            b.add_message(&Message::Ready.encode(), 0.0);
            b.add_message(&Message::AddPlayer.encode(), 0.0);
            client
                .host
                .send(
                    peer,
                    0,
                    DeliveryMethod::ReliableOrdered,
                    &b.take_batch().unwrap(),
                )
                .unwrap();
            sent_ready = true;
        }
        client.flush().unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(scene, "SceneMessage");
    assert_eq!(seed, Some(12345));
    assert!(finished, "ObjectSpawnFinished");
    assert!(pickup_spawns > 0, "floor pickups reach the joining client");
    // The eight scene objects, the host, then our own player.
    let scene_objects = spawns.iter().filter(|(id, _)| *id != 0).count();
    assert_eq!(scene_objects, 8);
    // Then the host, the facility's objects, and last our own player.
    let local: Vec<usize> = spawns
        .iter()
        .enumerate()
        .filter(|(_, (_, l))| *l)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(
        local,
        vec![spawns.len() - 1],
        "exactly one local player, spawned last"
    );
    assert!(
        spawns.len() > 8 + 2 + 300,
        "map objects spawned ({} spawns)",
        spawns.len()
    );

    // The round: `forcestart` in the server console, then our role arrives (offline players are
    // ready clients, and a lone player is Class-D) with its position near a waypoint.
    use std::io::Write;
    let stdin = server.0.stdin.as_mut().unwrap();
    stdin
        .write_all(
            b"forcestart
",
        )
        .unwrap();
    stdin.flush().unwrap();
    let role_sync = message_id("PlayerRoles.RoleSyncInfo");
    let mut own_role = None;
    let deadline = Instant::now() + Duration::from_secs(30);
    while own_role.is_none() && Instant::now() < deadline {
        client.poll().unwrap();
        while let Some(event) = client.host.poll_event() {
            let Event::Receive { data, .. } = event else {
                continue;
            };
            for m in unbatch(&data).unwrap().1 {
                let (id, payload) = unpack(m).unwrap();
                if id != role_sync {
                    continue;
                }
                let mut r = NetworkReader::new(payload);
                if r.read_u32().unwrap() == own_net_id {
                    own_role = Some((r.read_i8().unwrap(), r.read_u8().unwrap()));
                }
            }
        }
        client.flush().unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }
    let (role, waypoint) = own_role.expect("RoleSyncInfo for our player");
    assert_eq!(role, 1, "Class-D");
    assert!(
        waypoint >= 32,
        "position relative to a NetIdWaypoint (got waypoint {waypoint})"
    );

    // The timed RA effect sends native force and clear packets even without a deployed jar.
    let stdin = server.0.stdin.as_mut().unwrap();
    writeln!(stdin, "/effect Hypothermia 100 0.5 2").unwrap();
    stdin.flush().unwrap();
    let forced_id = message_id(
        "InventorySystem.Items.Usables.Scp244.Hypothermia.Hypothermia+ForcedHypothermiaMessage",
    );
    let mut forced = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(5);
    while forced.len() < 2 && Instant::now() < deadline {
        client.poll().unwrap();
        while let Some(event) = client.host.poll_event() {
            let Event::Receive { data, .. } = event else {
                continue;
            };
            for message in unbatch(&data).unwrap().1 {
                let (id, payload) = unpack(message).unwrap();
                if id == forced_id {
                    let mut reader = NetworkReader::new(payload);
                    let active = reader.read_bool().unwrap();
                    let exposure = reader.read_f32().unwrap();
                    assert_eq!(sl_game::fpc::read_player_id(&mut reader).unwrap(), 2);
                    assert_eq!(reader.remaining(), 0);
                    forced.push((active, exposure));
                }
            }
        }
        client.flush().unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(forced, [(true, 1.0), (false, 0.0)]);

    // forceclass (a Remote Admin command) from the console: our player becomes a scientist.
    let stdin = server.0.stdin.as_mut().unwrap();
    stdin
        .write_all(
            b"/forceclass 2 Scientist
",
        )
        .unwrap();
    stdin.flush().unwrap();
    let mut new_role = None;
    let deadline = Instant::now() + Duration::from_secs(30);
    while new_role.is_none() && Instant::now() < deadline {
        client.poll().unwrap();
        while let Some(event) = client.host.poll_event() {
            let Event::Receive { data, .. } = event else {
                continue;
            };
            for m in unbatch(&data).unwrap().1 {
                let (id, payload) = unpack(m).unwrap();
                let mut r = NetworkReader::new(payload);
                if id == role_sync && r.read_u32().unwrap() == own_net_id {
                    new_role = Some(r.read_i8().unwrap());
                }
            }
        }
        client.flush().unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(new_role, Some(6), "Scientist");

    // Repeated role changes must reach the owner, including the spectator's private
    // spawn data and reinforcement humans' public position / unit-name prefix.
    for expected in [2, 13, 11, 12, 4, 8, 18, 19, 20, 0, 1] {
        writeln!(server.0.stdin.as_mut().unwrap(), "/forceclass 2 {expected}").unwrap();
        server.0.stdin.as_mut().unwrap().flush().unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut changed = false;
        while !changed && Instant::now() < deadline {
            client.poll().unwrap();
            while let Some(event) = client.host.poll_event() {
                let Event::Receive { data, .. } = event else {
                    continue;
                };
                for m in unbatch(&data).unwrap().1 {
                    let (id, payload) = unpack(m).unwrap();
                    if id != role_sync {
                        continue;
                    }
                    let mut r = NetworkReader::new(payload);
                    if r.read_u32().unwrap() != own_net_id {
                        continue;
                    }
                    assert_eq!(r.read_i8().unwrap(), expected);
                    // 15.0 PlayerRoleBase.Serialize writes the flag byte to the owner
                    // before public/private role data; /forceclass uses RoleSpawnFlags.All.
                    assert_eq!(r.read_u8().unwrap(), 0xff, "owner spawn flags");
                    if expected == 2 {
                        assert_eq!(r.read_u8().unwrap(), 0, "no death screen");
                    } else {
                        if sl_game::roles::uses_unit_names(expected) {
                            assert_eq!(r.read_u8().unwrap(), 0, "unit name id");
                        }
                        let position = sl_game::waypoints::RelativePosition::read(&mut r).unwrap();
                        assert!(
                            position.waypoint >= 32,
                            "role {expected} has a map spawnpoint"
                        );
                        r.read_u16().unwrap(); // yaw
                    }
                    changed = true;
                }
            }
            client.flush().unwrap();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(changed, "role {expected} was not synchronized");
    }

    // Walking there would take a while and the server's motor rejects a client jumping across
    // the map: teleport next to a floor keycard from the console, wait for the position
    // override, then use the game's actual search messages over UDP.
    let (target, _, position) = collect_target.expect("a floor keycard");
    let stdin = server.0.stdin.as_mut().unwrap();
    writeln!(
        stdin,
        "tp 2 {} {} {}",
        position[0], position[1], position[2]
    )
    .unwrap();
    stdin.flush().unwrap();
    let override_id =
        message_id("PlayerRoles.FirstPersonControl.NetworkMessages.FpcPositionOverrideMessage");
    let mut moved = false;
    let deadline = Instant::now() + Duration::from_secs(5);
    while !moved && Instant::now() < deadline {
        client.poll().unwrap();
        while let Some(event) = client.host.poll_event() {
            if let Event::Receive { data, .. } = event {
                moved |= unbatch(&data)
                    .unwrap()
                    .1
                    .into_iter()
                    .any(|m| unpack(m).unwrap().0 == override_id);
            }
        }
        client.flush().unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(moved, "teleported next to the keycard");
    let mut b = Batcher::new(usize::MAX);
    let mut w = mirror_proto::NetworkWriter::new();
    w.write_u8(42)
        .write_u32(target)
        .write_f64(0.0)
        .write_f64(0.0);
    b.add_message(
        &mirror_proto::pack(message_id(sl_game::pickups::SEARCH_REQUEST), w.as_bytes()),
        0.0,
    );
    client
        .host
        .send(
            peer,
            0,
            DeliveryMethod::ReliableOrdered,
            &b.take_batch().unwrap(),
        )
        .unwrap();
    let refresh = mirror_proto::function_hash(
        "System.Void InventorySystem.Inventory::TargetRefreshItems(InventorySystem.Items.Identifiers.ItemIdentifier[])",
    );
    let (mut promise, mut collected, mut destroyed) = (false, false, false);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !(promise && collected && destroyed) && Instant::now() < deadline {
        client.poll().unwrap();
        while let Some(event) = client.host.poll_event() {
            let Event::Receive { data, .. } = event else {
                continue;
            };
            for m in unbatch(&data).unwrap().1 {
                let (id, payload) = unpack(m).unwrap();
                if id == message_id(sl_game::pickups::SEARCH_SESSION) {
                    let mut r = NetworkReader::new(payload);
                    if r.read_u32().unwrap() == target {
                        let start = r.read_f64().unwrap();
                        assert!(r.read_f64().unwrap() > start);
                        promise = true;
                    }
                }
                match Message::decode(m).unwrap() {
                    Some(Message::ObjectDestroy { net_id }) if net_id == target => destroyed = true,
                    Some(Message::Rpc(call)) if call.function_hash == refresh => {
                        let mut r = NetworkReader::new(&call.payload);
                        for _ in 0..r.read_array_len().unwrap().unwrap_or(0) {
                            let t = r.read_i32().unwrap();
                            let serial = r.read_u16().unwrap();
                            if keycard_types.contains(&t) && serial != 0 {
                                collected = true;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        client.flush().unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        promise && collected && destroyed,
        "pickup flow: promise={promise}, inventory={collected}, destroyed={destroyed}"
    );
}

/// `VoiceChatPrivacySettings.VcPrivacyMessage`, `Scp1344NetworkHandler.Scp1344StatusMessage` and
/// `NicknameSync.CmdSetNick` reach their handlers instead of the "not handled yet" log line.
#[test]
fn client_messages_are_handled_without_log_lines() {
    use std::io::Write;

    let _guard = server_test_guard();
    let data = smoke_data();
    if !data.join("schema/schema.json").exists() || !data.join("world/identities.json").exists() {
        eprintln!("skipped: extracted data missing");
        return;
    }
    let log = std::env::temp_dir().join(format!(
        "slrusted-client-messages-{}.log",
        std::process::id()
    ));
    let (mut server, mut client, peer, deadline) = connect_logging(&data, "", Some(&log));

    // Join up to the local player, the way `client_joins_the_server_binary` does.
    let seed_id = message_id("MapGeneration.SeedSynchronizer+SeedMessage");
    let (mut scene, mut seed, mut sent_ready, mut own_net_id) = (false, None, false, 0);
    while Instant::now() < deadline && own_net_id == 0 {
        client.poll().unwrap();
        while let Some(event) = client.host.poll_event() {
            let Event::Receive { data, .. } = event else {
                continue;
            };
            for m in unbatch(&data).unwrap().1 {
                if unpack(m).unwrap().0 == seed_id {
                    seed = Some(NetworkReader::new(unpack(m).unwrap().1).read_i32().unwrap());
                    continue;
                }
                match Message::decode(m).unwrap() {
                    Some(Message::Scene { scene_name, .. }) => {
                        scene = scene_name.as_deref() == Some("Assets/_Scenes/Facility.unity")
                    }
                    Some(Message::Spawn(s)) if s.is_local_player => own_net_id = s.net_id,
                    _ => {}
                }
            }
        }
        if scene && seed.is_some() && !sent_ready {
            let mut b = Batcher::new(usize::MAX);
            b.add_message(&Message::Ready.encode(), 0.0);
            b.add_message(&Message::AddPlayer.encode(), 0.0);
            client
                .host
                .send(
                    peer,
                    0,
                    DeliveryMethod::ReliableOrdered,
                    &b.take_batch().unwrap(),
                )
                .unwrap();
            sent_ready = true;
        }
        client.flush().unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_ne!(own_net_id, 0, "the local player did not spawn");

    let schema = sl_proto::Schema::load(&data.join("schema/schema.json")).unwrap();
    let templates =
        sl_proto::Templates::load(&schema, &data.join("world/identities.json")).unwrap();
    let nickname_component = templates
        .prefabs
        .values()
        .find(|prefab| prefab.object == "Player")
        .and_then(|prefab| prefab.behaviour_index("NicknameSync"))
        .expect("the player prefab has NicknameSync") as u8;
    let mut nick = NetworkWriter::new();
    nick.write_string(Some("ClientNick"));
    let mut b = Batcher::new(usize::MAX);
    b.add_message(
        &pack(
            message_id("Dialogs.DialogStateMessage"),
            &[0xf0, 0, 4, 0, 3, 0, 4, 0, 3],
        ),
        0.0,
    );
    b.add_message(
        &pack(
            message_id("VoiceChat.VoiceChatPrivacySettings+VcPrivacyMessage"),
            &[1 | 2 | 4],
        ),
        0.0,
    );
    b.add_message(
        &pack(
            message_id("InventorySystem.Items.Usables.Scp1344.Scp1344StatusMessage"),
            &[0, 0, 0],
        ),
        0.0,
    );
    b.add_message(
        &Message::Command(RemoteCall {
            net_id: own_net_id,
            component_index: nickname_component,
            function_hash: function_hash("System.Void NicknameSync::CmdSetNick(System.String)"),
            payload: nick.into_bytes(),
        })
        .encode(),
        0.0,
    );
    client
        .host
        .send(
            peer,
            0,
            DeliveryMethod::ReliableOrdered,
            &b.take_batch().unwrap(),
        )
        .unwrap();
    // All payloads deserialize without disconnecting the caller.
    let until = Instant::now() + Duration::from_secs(1);
    while Instant::now() < until {
        client.poll().unwrap();
        while let Some(event) = client.host.poll_event() {
            assert!(
                !matches!(event, Event::Disconnected { .. }),
                "the server disconnected over a valid client message"
            );
        }
        client.flush().unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }

    let stdin = server.0.stdin.as_mut().unwrap();
    writeln!(stdin, "quit").unwrap();
    stdin.flush().unwrap();
    assert!(server.0.wait().unwrap().success());

    let text = std::fs::read_to_string(&log).unwrap();
    assert!(
        !text.contains("has no usable settings"),
        "invalid phone registration"
    );
    for name in [
        "Dialogs.DialogStateMessage",
        "VoiceChatPrivacySettings+VcPrivacyMessage",
        "Scp1344StatusMessage",
        "NicknameSync::CmdSetNick(System.String)",
    ] {
        assert!(
            !text.contains(&format!("{name} (not handled yet")),
            "{name} still reaches the unhandled log:\n{text}"
        );
    }
}
