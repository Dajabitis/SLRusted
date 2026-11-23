//! Microbenchmark of the per-tick replication path: World::entity_states over N objects with
//! O observers, nothing dirty (the steady state) and with a fraction dirty. Isolates the
//! serialization/cache cost from gameplay. Run in release:
//!
//! ```sh
//! cargo run --release -p sl-net --example replication_bench
//! ```

use std::time::Instant;

use mirror_proto::component::{ComponentState, SyncVars};
use sl_net::world::{NetObject, World};
use sl_net::{MirrorServer, ServerConfig};

fn object() -> NetObject {
    // A typical facility object: a few components, a handful of SyncVars each.
    let components = (0..3)
        .map(|c| {
            Box::new(ComponentState::new(
                SyncVars::new(vec![4], (0..4u8).map(|i| vec![c, i]).collect()),
                1,
            )) as Box<dyn mirror_proto::component::Component>
        })
        .collect();
    NetObject::new(0, 7, components)
}

fn main() {
    for &(objects, observers) in &[(450, 1), (450, 20), (450, 40), (950, 40)] {
        let mut server = MirrorServer::new(ServerConfig::default());
        let mut world = World::new();
        let mut ids = Vec::new();
        for _ in 0..objects {
            ids.push(world.spawn(&mut server, object(), None, 0.0));
        }
        for c in 1..=observers {
            server.on_connected(c, 0.0);
            server.set_ready(c);
            world.on_ready(&mut server, c, 0.0);
        }
        // Drain the spawn burst.
        server.flush(0.0);
        while server.poll_transmit().is_some() {}

        // Steady state: nothing dirty.
        let mut total = std::time::Duration::ZERO;
        let ticks = 2000;
        for tick in 0..ticks {
            let now = 1.0 + tick as f64 / 60.0;
            let start = Instant::now();
            for c in 1..=observers {
                let msgs = world.entity_states(c, now);
                std::hint::black_box(msgs);
            }
            total += start.elapsed();
        }
        println!(
            "objects={objects} observers={observers} clean: {:.1} us/tick (all observers)",
            total.as_secs_f64() * 1e6 / ticks as f64
        );

        // 10% of objects dirty each tick (a SyncVar change).
        let mut total = std::time::Duration::ZERO;
        for tick in 0..ticks {
            let now = 100.0 + tick as f64 / 60.0;
            for (i, &id) in ids.iter().enumerate() {
                if i % 10 == tick % 10 {
                    let o = world.get_mut(id).unwrap();
                    o.components[0]
                        .state_mut()
                        .sync_vars
                        .set(0, vec![(tick % 256) as u8]);
                }
            }
            let start = Instant::now();
            for c in 1..=observers {
                let msgs = world.entity_states(c, now);
                std::hint::black_box(msgs);
            }
            total += start.elapsed();
        }
        println!(
            "objects={objects} observers={observers} 10% dirty: {:.1} us/tick (all observers)",
            total.as_secs_f64() * 1e6 / ticks as f64
        );
    }
}
