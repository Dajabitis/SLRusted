//! Fixed-work diagnostic scenarios for the offline Session harness.

use super::*;

const PRIME: u8 = 0;
const FULL_THROW: u8 = 2;
const IDENTITY_QUATERNION_BYTES: [u8; 4] = [0, 0, 0, 127];

#[derive(Default, PartialEq, Eq)]
pub(super) struct Settings {
    pub dummies: usize,
    pub scp018: usize,
    pub he: usize,
    pub settle: usize,
    pub recovery: usize,
    pub dense: bool,
    pub rapier_counters: bool,
}

impl Settings {
    pub fn has_projectiles(&self) -> bool {
        self.scp018 > 0 || self.he > 0
    }

    pub fn validate(&self, args: &Args) -> Result<(), String> {
        if self.has_projectiles() && args.players == 0 {
            return Err("projectiles require at least one simulated player".into());
        }
        if !args.physics && (self.has_projectiles() || args.pickups > 0 || self.rapier_counters) {
            return Err("stress pickups and projectiles require --physics".into());
        }
        Ok(())
    }
}

fn spawn_dummies(round: &mut Round, count: usize, now: f64) -> Result<(), String> {
    let mut rng = StdRng::seed_from_u64(7);
    for index in 0..count {
        let nickname = format!("Dummy-{index}");
        let (conn, handle) = round
            .players
            .spawn_dummy(&mut round.world, &mut round.server, &nickname, now)
            .map_err(|e| e.to_string())?;
        round.session.on_player_added(conn);
        round.session.set_nickname(conn, nickname);
        round
            .session
            .set_scp079_ids(conn, handle.player_id, handle.net_id);
        round.session.set_role(
            conn,
            role::CLASS_D,
            &round.players,
            &mut round.world,
            &mut round.server,
            now,
            &mut rng,
        );
    }
    Ok(())
}

fn throw_projectiles(
    round: &mut Round,
    kind: i32,
    count: usize,
    dense: bool,
    now: f64,
) -> Result<(), String> {
    if count == 0 {
        return Ok(());
    }
    let (conn, _) = round.ready.first().ok_or("no thrower")?;
    let conn = *conn;
    let initial_position = round
        .session
        .role(conn)
        .ok_or("thrower has no role")?
        .position;
    let mut request = mirror_proto::NetworkWriter::new();
    for index in 0..count {
        let position = if dense {
            initial_position
        } else {
            let [x, y, z] = round.rooms[index % round.rooms.len()];
            [x, y + 1.0, z]
        };
        if !round
            .session
            .teleport(conn, position, &mut round.server, now)
        {
            return Err("failed to position thrower".into());
        }
        let pose = round
            .session
            .fpc_state(conn)
            .ok_or("thrower has no pose")?
            .position;
        let inventory = round.session.inventories_mut().ok_or("no inventory")?;
        inventory.give(
            conn,
            kind,
            1,
            &round.players,
            &mut round.world,
            &mut round.server,
            now,
        );
        let (serial, _) = inventory
            .items(conn)
            .into_iter()
            .find(|&(_, item)| item == kind)
            .ok_or("give did not create a throwable")?;
        round
            .session
            .on_select_item(
                conn,
                &serial.to_le_bytes(),
                &round.players,
                &mut round.world,
                &mut round.server,
                now,
            )
            .ok_or("throwable was not selected")?;

        let before = round.world.objects().count();
        for action in [PRIME, FULL_THROW] {
            request.clear();
            request.write_u16(serial).write_u8(action);
            if action == FULL_THROW {
                request.write_bytes(&IDENTITY_QUATERNION_BYTES);
                pose.write(&mut request);
                request.write_f32(0.0).write_f32(0.0).write_f32(0.0);
            }
            let at = if action == PRIME { now - 2.0 } else { now };
            if !round.session.on_throwable(
                conn,
                request.as_bytes(),
                &round.players,
                &mut round.world,
                &mut round.server,
                at,
            ) {
                return Err("invalid throw request".into());
            }
        }
        if round.world.objects().count() != before + 1 {
            return Err(format!("throw {index} did not add one projectile"));
        }
        // Consume the completed throw via StripCommand without advancing the projectile clocks.
        round.session.strip(
            conn,
            &round.players,
            &mut round.world,
            &mut round.server,
            now,
        );
    }
    assert!(
        round
            .session
            .teleport(conn, initial_position, &mut round.server, now)
    );
    Ok(())
}

struct ProjectileProbe {
    scp018: u32,
    he: u32,
    fuse_component: usize,
    fuse_field: usize,
}

impl ProjectileProbe {
    fn new(templates: &Templates) -> Result<Self, String> {
        let find = |name: &str| {
            templates
                .prefabs
                .values()
                .find(|template| template.object == name)
                .ok_or_else(|| format!("missing benchmark projectile prefab {name}"))
        };
        let scp018 = find("Scp018Projectile")?;
        let (fuse_component, fuse_field) = scp018
            .behaviours
            .iter()
            .enumerate()
            .find_map(|(i, b)| b.sync_var_index("_syncTargetTime").map(|field| (i, field)))
            .ok_or("missing SCP-018 fuse field")?;
        Ok(Self {
            scp018: scp018.asset_id,
            he: find("HegProjectile")?.asset_id,
            fuse_component,
            fuse_field,
        })
    }

    fn counts(&self, world: &World) -> (usize, usize, usize) {
        let (mut scp018, mut activated, mut he) = (0, 0, 0);
        for (_, object) in world.objects() {
            if object.asset_id == self.scp018 {
                scp018 += 1;
                let fuse = object.components[self.fuse_component]
                    .state()
                    .sync_vars
                    .get(self.fuse_field);
                if mirror_proto::NetworkReader::new(fuse)
                    .read_f64()
                    .is_ok_and(|until| until > 0.0)
                {
                    activated += 1;
                }
            } else if object.asset_id == self.he {
                he += 1;
            }
        }
        (scp018, activated, he)
    }
}

fn population(round: &Round, label: &str, probe: &ProjectileProbe, now: f64) {
    let (scp018, activated, he) = probe.counts(&round.world);
    let (bodies, awake, steps, parallel_steps) = round
        .session
        .physics()
        .and_then(|world| world.dynamics())
        .map_or((0, 0, 0, 0), |d| {
            let steps = d.step_counts();
            (
                d.body_count(),
                d.active_body_count(),
                steps.sequential + steps.parallel,
                steps.parallel,
            )
        });
    let mut islands = 0;
    let mut contact_pairs = 0;
    let mut active_pairs = 0;
    if let Some(d) = round.session.physics().and_then(|p| p.dynamics()) {
        (contact_pairs, active_pairs) = d.contact_pair_counts();
        islands = d.item_island_count();
        let [broad, final_broad, narrow] = d.last_collision_costs();
        let (detection, solver) = d.last_step_costs();
        if !detection.is_zero() {
            println!(
                "RAPIER_LAST {label} broad_us={} final_broad_us={} narrow_us={} detection_us={} solver_us={}",
                broad.as_micros(),
                final_broad.as_micros(),
                narrow.as_micros(),
                detection.as_micros(),
                solver.as_micros(),
            );
        }
    }
    #[cfg(feature = "profiling")]
    if sl_profiling::counting_allocator_installed() {
        let a = sl_profiling::allocation_snapshot();
        println!(
            "ALLOC {label} alloc={} realloc={} free={} allocated={} freed={} live={}",
            a.allocations,
            a.reallocations,
            a.deallocations,
            a.bytes_allocated,
            a.bytes_freed,
            a.live_bytes
        );
    }
    let (queued, queued_bytes) = round.server.transmit_queue();
    let (_, buffered_bytes) = round.server.batcher_buffers();
    println!(
        "POP {label} sim={now:.6} objects={} dummies={} pickups={} scp018={scp018} scp018_activated={activated} he={he} bodies={bodies} awake={awake} steps={steps} parallel_steps={parallel_steps} contact_pairs={contact_pairs} active_pairs={active_pairs} item_islands={islands} mirror_queue={queued} mirror_queue_bytes={queued_bytes} mirror_buffered_bytes={buffered_bytes} replication_slots={}",
        round.world.objects().count(),
        round.players.dummies().len(),
        round.session.pickup_views(&round.world).len(),
        round.world.plan_slots(),
    );
}

fn run_phase(
    round: &mut Round,
    label: &str,
    ticks: usize,
    dt: f64,
    now: &mut f64,
    preparation: &mut Option<&mut dyn GameplayPreparation>,
) {
    let metrics = Metrics::default();
    metrics.set_enabled(true);
    let frame = Histogram::default();
    let mut bytes = 0;
    let start = Instant::now();
    let moving = std::env::var_os("SLRUSTED_P1B_MOVING").is_some();
    let crouch = std::env::var_os("SLRUSTED_BENCH_WALK_ONLY").is_none();
    let mut state = 0xcbf29ce484222325;
    let mut geometry = 0xcbf29ce484222325;
    let mut frames = Vec::with_capacity(if moving { ticks } else { 0 });
    let mut pose = mirror_proto::NetworkWriter::new();
    for tick in 0..ticks {
        *now += dt;
        let frame_start = Instant::now();
        if moving {
            round.move_players(tick, crouch);
        }
        round.step(*now, dt, &metrics, preparation);
        bytes += round.send_tick(*now, &metrics);
        let elapsed = frame_start.elapsed();
        frame.record(elapsed);
        if !moving {
            continue;
        }
        frames.push(elapsed.as_nanos());
        if let Some(physics) = round.session.physics() {
            replay_hash(&mut geometry, &physics.batch_stamp().revision.to_le_bytes());
        }
        for conn in round
            .ready
            .iter()
            .map(|(c, _)| *c)
            .chain(round.players.dummies().iter().copied())
        {
            if let (Some(role), Some(fpc)) =
                (round.session.role(conn), round.session.fpc_state(conn))
            {
                pose.clear();
                pose.write_i32(conn)
                    .write_i8(role.role)
                    .write_vector3(role.position);
                SyncData {
                    movement_state: fpc.movement_state,
                    position: Some(fpc.position),
                    rotation: Some((fpc.rot_h, fpc.rot_v)),
                    custom: fpc.grounded,
                }
                .write(&mut pose);
                replay_hash(&mut state, pose.as_bytes());
            }
        }
    }
    if moving && !frames.is_empty() {
        frames.sort_unstable();
        println!(
            "REPLAY {label} state={state:016x} geometry={geometry:016x} wire={:016x} exact_p99={}",
            round.movement_wire,
            frames[(frames.len() * 99).div_ceil(100) - 1]
        );
    }
    println!(
        "PHASE {label} ticks={ticks} sim_seconds={:.6} wall_seconds={:.6} mirror_bytes={bytes}",
        ticks as f64 * dt,
        start.elapsed().as_secs_f64()
    );
    for (probe, snap) in metrics.histograms() {
        if snap.count > 0 {
            println!("{label} {}", snap.format_us(probe.name()));
        }
    }
    report(&format!("{label} frame_with_send"), &frame);
}

pub(super) fn run(
    round: &mut Round,
    f: &Fixture,
    args: &Args,
    preparation: &mut Option<&mut dyn GameplayPreparation>,
) -> Result<(), String> {
    let dt = 1.0 / f64::from(args.tickrate);
    let mut now = 1.02;
    let probe = ProjectileProbe::new(&f.templates)?;
    if args.stress.rapier_counters {
        let view = round.session.resources_mut();
        let dynamics = view
            .physics
            .physics
            .as_mut()
            .and_then(sl_physics::PhysicsWorld::dynamics_mut)
            .ok_or("no Rapier profile in the collider export")?;
        dynamics.enable_profiling();
    }
    population(round, "baseline", &probe, now);
    spawn_dummies(round, args.stress.dummies, now)?;
    round.place_pickups(args.pickups, now, args.stress.dense)?;
    if args.stress.settle > 0 {
        run_phase(
            round,
            "settle",
            args.stress.settle,
            dt,
            &mut now,
            preparation,
        );
    }
    // Record a common launch timestamp. Priming timestamps never run in the
    // measured phase, whose simulation time advances by exactly dt.
    throw_projectiles(
        round,
        item::SCP018,
        args.stress.scp018,
        args.stress.dense,
        now,
    )?;
    throw_projectiles(
        round,
        item::GRENADE_HE,
        args.stress.he,
        args.stress.dense,
        now,
    )?;
    let (scp018, _, he) = probe.counts(&round.world);
    if (scp018, he) != (args.stress.scp018, args.stress.he) {
        return Err(format!(
            "loaded projectile counts differ: SCP-018={scp018}, HE={he}"
        ));
    }
    population(round, "loaded", &probe, now);
    run_phase(round, "load", args.ticks, dt, &mut now, preparation);
    population(round, "end_load", &probe, now);
    if args.stress.recovery > 0 {
        for conn in round.players.dummies().to_vec() {
            let net_id = round.players.get(conn).map(|player| player.net_id);
            round.session.on_disconnected(conn, net_id);
            round
                .players
                .on_disconnected(&mut round.world, &mut round.server, conn, now);
        }
        let start = Instant::now();
        let removed =
            round
                .session
                .cleanup_items(usize::MAX, &mut round.world, &mut round.server, now);
        println!(
            "CLEANUP pickups={removed} wall_seconds={:.6}",
            start.elapsed().as_secs_f64()
        );
        run_phase(
            round,
            "recovery",
            args.stress.recovery,
            dt,
            &mut now,
            preparation,
        );
        population(round, "end_recovery", &probe, now);
    }
    Ok(())
}
