//! Microbenchmark of the per-tick replication path: World::entity_states over N objects with
//! O observers, nothing dirty (the steady state) and with a fraction dirty. Isolates the
//! serialization/cache cost from gameplay. Both the legacy owned-Message path and the packed
//! emit path used by the server are measured. Run in release:
//!
//! ```sh
//! cargo run --release -p sl-net --example replication_bench
//! ```

use std::time::Instant;

use mirror_proto::component::{ComponentState, SyncVars};
use sl_net::world::{NetObject, World};
use sl_net::{ConnectionId, MirrorServer, ServerConfig};

const TICKS: u32 = 2000;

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

fn measure_owned(
    world: &mut World,
    observers: ConnectionId,
    base: f64,
    dirty: bool,
    ids: &[u32],
) -> f64 {
    let mut total = std::time::Duration::ZERO;
    for tick in 0..TICKS {
        let now = base + tick as f64 / 60.0;
        if dirty {
            mark_dirty(world, ids, tick);
        }
        let start = Instant::now();
        for c in 1..=observers {
            let msgs = world.entity_states(c, now);
            std::hint::black_box(msgs);
        }
        total += start.elapsed();
    }
    total.as_secs_f64() * 1e6 / TICKS as f64
}

fn measure_packed(
    world: &mut World,
    observers: ConnectionId,
    base: f64,
    dirty: bool,
    ids: &[u32],
) -> f64 {
    let mut total = std::time::Duration::ZERO;
    for tick in 0..TICKS {
        let now = base + tick as f64 / 60.0;
        if dirty {
            mark_dirty(world, ids, tick);
        }
        let start = Instant::now();
        let mut emit = |bytes: &[u8]| {
            std::hint::black_box(bytes);
        };
        for c in 1..=observers {
            world.entity_states_packed(c, now, &mut emit);
        }
        total += start.elapsed();
    }
    total.as_secs_f64() * 1e6 / TICKS as f64
}

fn mark_dirty(world: &mut World, ids: &[u32], tick: u32) {
    for (i, &id) in ids.iter().enumerate() {
        if i % 10 == tick as usize % 10 {
            let o = world.get_mut(id).unwrap();
            o.components[0]
                .state_mut()
                .sync_vars
                .set(0, vec![(tick % 256) as u8]);
        }
    }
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

        let clean = measure_owned(&mut world, observers, 1.0, false, &ids);
        println!(
            "objects={objects} observers={observers} clean: {clean:.1} us/tick (all observers, owned messages)"
        );
        let clean_packed = measure_packed(&mut world, observers, 200.0, false, &ids);
        println!(
            "objects={objects} observers={observers} clean: {clean_packed:.1} us/tick (all observers, packed emit)"
        );

        let dirty = measure_owned(&mut world, observers, 100.0, true, &ids);
        println!(
            "objects={objects} observers={observers} 10% dirty: {dirty:.1} us/tick (all observers, owned messages)"
        );
        let dirty_packed = measure_packed(&mut world, observers, 300.0, true, &ids);
        println!(
            "objects={objects} observers={observers} 10% dirty: {dirty_packed:.1} us/tick (all observers, packed emit)"
        );
    }
}
