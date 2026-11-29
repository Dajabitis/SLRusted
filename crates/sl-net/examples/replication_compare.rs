//! Common owned-message replication workload for comparing two source revisions.
//! Each observer is a real ready player. Timings include encoding, but not UDP.

use std::time::Instant;

use mirror_proto::component::{Component, ComponentState, SyncVars};
use sl_net::world::{NetObject, World};
use sl_net::{MirrorServer, ServerConfig};

const WARMUP: usize = 20;
const TICKS: usize = 100;

fn object() -> NetObject {
    let state = ComponentState::new(SyncVars::new(vec![1], vec![vec![0; 8]]), 0);
    NetObject::new(0, 7, vec![Box::new(state) as Box<dyn Component>])
}

fn collect(world: &mut World, observers: i32, now: f64) -> (usize, usize, u64) {
    let mut count = 0;
    let mut bytes = 0;
    let mut checksum = 0_u64;
    for conn in 1..=observers {
        for message in world.entity_states(conn, now) {
            let encoded = message.encode();
            count += 1;
            bytes += encoded.len();
            let mut hash = 0xcbf29ce484222325_u64;
            for byte in &encoded {
                hash = (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3);
            }
            checksum = checksum.wrapping_add(hash);
            std::hint::black_box(encoded);
        }
    }
    (count, bytes, checksum)
}

fn run(objects: usize, observers: i32, dirty_percent: usize) {
    let mut server = MirrorServer::new(ServerConfig::default());
    let mut world = World::new();
    let ids: Vec<_> = (0..objects)
        .map(|_| world.spawn(&mut server, object(), None, 0.0))
        .collect();
    for conn in 1..=observers {
        server.on_connected(conn, 0.0);
        world
            .add_player(&mut server, conn, NetObject::new(0, 99, vec![]), 0.0)
            .expect("unique connection");
    }
    for &id in &ids {
        assert_eq!(
            world.get(id).unwrap().observers().count(),
            observers as usize
        );
    }
    server.flush(0.0);
    while server.poll_transmit().is_some() {}

    // Establish and verify real fan-out and a subsequent clean tick before timing.
    for &id in &ids {
        world.get_mut(id).unwrap().components[0]
            .state_mut()
            .sync_vars
            .set(0, 1_u64.to_le_bytes().to_vec());
    }
    let (count, bytes, _) = collect(&mut world, observers, 1.0);
    assert_eq!(count, objects * observers as usize);
    assert!(bytes > 0);
    assert_eq!(collect(&mut world, observers, 2.0).0, 0);

    let mut samples = Vec::with_capacity(TICKS);
    let mut total_messages = 0;
    let mut total_bytes = 0;
    let mut checksum = 0_u64;
    for tick in 0..WARMUP + TICKS {
        let mut dirty = 0;
        for (index, &id) in ids.iter().enumerate() {
            if dirty_percent == 100 || (dirty_percent == 10 && (index + tick) % 10 == 0) {
                world.get_mut(id).unwrap().components[0]
                    .state_mut()
                    .sync_vars
                    .set(0, (tick as u64 + 2).to_le_bytes().to_vec());
                dirty += 1;
            }
        }
        let now = 3.0 + tick as f64 / 60.0;
        let start = Instant::now();
        let (count, bytes, hash) = collect(&mut world, observers, now);
        let elapsed = start.elapsed();
        assert_eq!(count, dirty * observers as usize);
        if tick >= WARMUP {
            samples.push(elapsed.as_nanos());
            total_messages += count;
            total_bytes += bytes;
            checksum = checksum.wrapping_add(hash);
        }
    }
    samples.sort_unstable();
    let rank = |p: usize| samples[(samples.len() * p).div_ceil(100) - 1];
    println!(
        "objects={objects} observers={observers} dirty={dirty_percent}% ticks={TICKS} p50_ns={} p95_ns={} p99_ns={} max_ns={} messages={total_messages} bytes={total_bytes} checksum={checksum:016x}",
        rank(50),
        rank(95),
        rank(99),
        samples[samples.len() - 1]
    );
}

fn main() {
    for &(objects, observers) in &[(450, 1), (950, 40)] {
        for dirty in [0, 10, 100] {
            run(objects, observers, dirty);
        }
    }
}
