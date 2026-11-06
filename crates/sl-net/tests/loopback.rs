//! A LiteNetLib client speaking Mirror to the server over UDP on loopback.

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use litenet::{Config, DeliveryMethod, Event, UdpHost};
use mirror_proto::{Batcher, Message, unbatch};
use sl_net::driver::{NetDriver, NetHandler, RequestAnswer};
use sl_net::{ServerConfig, ServerEvent};

struct AcceptAll;

impl NetHandler for AcceptAll {
    fn connection_request(&mut self, _: SocketAddr, data: &[u8], _: usize) -> RequestAnswer {
        if data == b"let me in" {
            RequestAnswer::Accept
        } else {
            RequestAnswer::Reject {
                data: vec![1],
                force: true,
            }
        }
    }
}

fn messages(data: &[u8]) -> Vec<Message> {
    unbatch(data)
        .unwrap()
        .1
        .into_iter()
        .map(|m| Message::decode(m).unwrap().unwrap())
        .collect()
}

#[test]
fn client_reaches_ready_and_gets_time_snapshots() {
    let any: SocketAddr = "127.0.0.1:0".parse().unwrap();
    let mut server = NetDriver::bind(any, Config::default(), ServerConfig::default()).unwrap();
    let server_addr = server.local_addr().unwrap();
    let mut client = UdpHost::bind(any, Config::default()).unwrap();
    let peer = client.host.connect(server_addr, b"let me in").unwrap();

    let deadline = Instant::now() + Duration::from_secs(10);
    let (mut got_scene, mut sent_ready, mut snapshots) = (false, false, 0);
    let mut server_events = Vec::new();
    while Instant::now() < deadline && snapshots < 3 {
        server.poll(&mut AcceptAll).unwrap();
        while let Some(e) = server.mirror.poll_event() {
            server_events.push(e);
        }
        client.poll().unwrap();
        while let Some(event) = client.host.poll_event() {
            if let Event::Receive { data, .. } = event {
                for m in messages(&data) {
                    match m {
                        Message::Scene { scene_name, .. } => {
                            assert_eq!(scene_name.as_deref(), Some("Facility"));
                            got_scene = true;
                        }
                        Message::TimeSnapshot => snapshots += 1,
                        _ => {}
                    }
                }
            }
        }
        if got_scene && !sent_ready {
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
    assert!(got_scene, "no SceneMessage");
    assert_eq!(snapshots, 3, "time snapshots after Ready");
    assert_eq!(
        server_events,
        vec![
            ServerEvent::Connected(1),
            ServerEvent::Ready(1),
            ServerEvent::AddPlayer(1)
        ]
    );
    assert!(server.mirror.is_ready(1));
}
