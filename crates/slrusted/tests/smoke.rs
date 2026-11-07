//! Starts the server binary in offline mode and joins it with a LiteNetLib client speaking the
//! game's protocol: the preauth challenge, the scene and seed, Ready + AddPlayer, then the spawn
//! of the scene objects, the host and the client's own player. Skipped without extracted data.

use std::net::SocketAddr;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use litenet::{Config, DataReader, DataWriter, DeliveryMethod, Event, UdpHost};
use mirror_proto::{Batcher, Message, NetworkReader, message_id, unbatch, unpack};

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// `CustomLiteNetLib4MirrorTransport`'s request: client type, version, challenge id and reply.
fn request(challenge: Option<(i32, &[u8])>) -> Vec<u8> {
    let mut w = DataWriter::new();
    w.put_u8(0).put_u8(14).put_u8(2).put_u8(9).put_bool(false);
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

#[test]
fn client_joins_the_server_binary() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    if !data.join("schema/schema.json").exists() || !data.join("world/identities.json").exists() {
        eprintln!("skipped: extracted data missing");
        return;
    }
    // A port that is free right now: bind to port 0 and let the system pick one.
    let port = std::net::UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    // A config of its own (created with the defaults), listening on loopback only.
    let config = std::env::temp_dir().join(format!("slrusted-smoke-{port}.toml"));
    let _ = std::fs::remove_file(&config);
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
        .arg(&data)
        .stdout(Stdio::inherit())
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut server = Server(child);
    let server_addr: SocketAddr = ([127, 0, 0, 1], port).into();
    let mut client = UdpHost::bind("127.0.0.1:0".parse().unwrap(), Config::default()).unwrap();

    // Preauthentication: the first request is answered with a challenge (repeat until the
    // server is up).
    let deadline = Instant::now() + Duration::from_secs(40);
    let mut challenge = None;
    while challenge.is_none() && Instant::now() < deadline {
        client.host.connect(server_addr, &request(None));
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
        .connect(server_addr, &request(Some((id, &bytes))))
        .unwrap();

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
                        scene = scene_name.as_deref() == Some("Facility")
                    }
                    Some(Message::Spawn(s)) => {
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

    // forceclass from the console: our player becomes a scientist.
    let stdin = server.0.stdin.as_mut().unwrap();
    stdin
        .write_all(
            b"forceclass 1 Scientist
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
        writeln!(server.0.stdin.as_mut().unwrap(), "forceclass 1 {expected}").unwrap();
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
                    if expected == 2 {
                        assert_eq!(r.read_u8().unwrap(), 0, "no death screen");
                    } else {
                        if matches!(expected, 4 | 11..=13) {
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
}
