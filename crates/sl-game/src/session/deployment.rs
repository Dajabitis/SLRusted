//! Dedicated-server state of HelicopterSequenceSpawner and HelicopterCharacterDummy.
mod motion;

use super::{ConnectionId, MirrorServer, ObjectTemplate, Players, Session, Wave, World};
use crate::effects::Effect;
use crate::geometry::{Vec3, add, dot, rotate, sub};
use mirror_proto::{NetworkWriter, RemoteCall, function_hash};
use rand::Rng;
use sl_net::server::RELIABLE;

const SPAWNER: &str = "PlayerRoles.FirstPersonControl.Spawnpoints.SpawnSequences.NtfHelicopter.HelicopterSequenceSpawner";
const DEPLOY: &str = "System.Void PlayerRoles.FirstPersonControl.Spawnpoints.SpawnSequences.NtfHelicopter.HelicopterSequenceSpawner::RpcDeployPlayerDummy(ReferenceHub,System.Byte,System.Byte)";
const CLEANUP: &str = "System.Void PlayerRoles.FirstPersonControl.Spawnpoints.SpawnSequences.NtfHelicopter.HelicopterSequenceSpawner::RpcCleanupRemainingDummies()";

#[derive(serde::Deserialize)]
struct Rig {
    motion: motion::Motion,
    waiting: Vec3,
    points: Vec<Vec3>,
    ropes: Vec<Vec3>,
    hover: Vec3,
    rotation: [f32; 4],
    delay: [f32; 2],
    durations: [f32; 3],
    speed: f32,
    acceleration: f32,
    move_time: f32,
}

pub(super) struct Deployment {
    rig: Rig,
    net_id: u32,
    component: u8,
    right: Vec3,
    free: Vec<usize>,
    clock: usize,
    forward: bool,
    cooldown: f32,
    waiting: Vec<ConnectionId>,
    active: Vec<Dummy>,
    running: bool,
    started: bool,
    invalidated: bool,
}

struct Dummy {
    owner: Option<ConnectionId>,
    rope: usize,
    point: Vec3,
    distance: f32,
    speed: f32,
    moved: bool,
    phase: Phase,
}

enum Phase {
    Jump(f32),
    Descend(f32),
    Ground,
    Restore(f32),
    Idle,
}

impl Dummy {
    /// HelicopterCharacterDummy.LateUpdate advances at most one phase per frame.
    fn advance(&mut self, rig: &Rig, dt: f32, physics: Option<&sl_physics::PhysicsWorld>) -> bool {
        let [jump, descend, restore] = rig.durations;
        match &mut self.phase {
            Phase::Jump(t) => {
                *t += dt;
                if *t >= jump {
                    self.phase = Phase::Descend(0.0);
                }
            }
            Phase::Descend(t) => {
                *t += dt;
                if *t >= descend {
                    self.distance = rig.motion.run_distance(self.rope, self.point, physics);
                    self.phase = Phase::Ground;
                }
            }
            Phase::Ground => {
                let distance = self.distance;
                if !(0.01..=225.0).contains(&distance) {
                    self.phase = Phase::Restore(0.0);
                } else {
                    let target = rig.speed.min((2.0 * rig.acceleration * distance).sqrt());
                    let change = rig.acceleration * dt;
                    self.speed += (target - self.speed).clamp(-change, change);
                    self.distance = (distance - self.speed * dt).max(0.0);
                }
                if !self.moved && (distance / rig.speed < rig.move_time || distance <= 0.01) {
                    self.moved = true;
                    return true;
                }
            }
            Phase::Restore(t) => {
                *t += dt;
                if *t >= restore {
                    self.phase = Phase::Idle;
                }
            }
            Phase::Idle => {}
        }
        false
    }
}

fn payload(id: i32, rope: u8, point: u8) -> Vec<u8> {
    let mut writer = NetworkWriter::new();
    crate::fpc::write_player_id(&mut writer, id);
    writer.write_u8(rope).write_u8(point);
    writer.into_bytes()
}

impl Deployment {
    pub(super) fn load(
        net_id: u32,
        t: &ObjectTemplate,
        position: Vec3,
        rotation: [f32; 4],
    ) -> Option<Self> {
        let index = t.behaviour_index(SPAWNER)?;
        let mut rig: Rig =
            serde_json::from_value(t.behaviours[index].settings.get("deployment")?.clone()).ok()?;
        if !(1..=256).contains(&rig.ropes.len())
            || !(1..=256).contains(&rig.points.len())
            || rig.delay[0] < 0.0
            || rig.delay[0] > rig.delay[1]
            || rig.speed <= 0.0
            || rig.acceleration <= 0.0
            || rig.durations.iter().any(|d| *d <= 0.0)
        {
            return None;
        }
        if !rig.motion.place(position, rotation, rig.ropes.len()) {
            return None;
        }
        let world = |p| add(position, rotate(rotation, p));
        rig.waiting = world(rig.waiting);
        for p in &mut rig.points {
            *p = world(*p);
        }
        for r in &mut rig.ropes {
            *r = world(add(rig.hover, rotate(rig.rotation, *r)));
        }
        let right = rotate(rotation, rotate(rig.rotation, [1.0, 0.0, 0.0]));
        Some(Self {
            rig,
            net_id,
            component: index.try_into().ok()?,
            right,
            free: vec![],
            clock: 0,
            forward: rand::random(),
            cooldown: 0.0,
            waiting: vec![],
            active: vec![],
            running: false,
            started: false,
            invalidated: false,
        })
    }

    fn rpc(
        &self,
        world: &World,
        server: &mut MirrorServer,
        now: f64,
        signature: &str,
        payload: Vec<u8>,
    ) {
        world.send_rpc(
            server,
            RemoteCall {
                net_id: self.net_id,
                component_index: self.component,
                function_hash: function_hash(signature),
                payload,
            },
            true,
            RELIABLE,
            now,
        );
    }

    /// GetNearestUnoccupiedSpawnpoint compares lateral separation only.
    fn next(&mut self) -> (usize, usize) {
        let n = self.rig.ropes.len();
        self.clock = (self.clock + if self.forward { 1 } else { n - 1 }) % n;
        if self.free.is_empty() {
            self.free.extend(0..self.rig.points.len());
        }
        let anchor = self.rig.ropes[self.clock];
        let distance = |i: usize| dot(self.right, sub(self.rig.points[i], anchor)).abs();
        let mut best = 0;
        for i in 1..self.free.len() {
            if distance(self.free[i]) < distance(self.free[best]) {
                best = i;
            }
        }
        (self.clock, self.free.remove(best))
    }

    pub(super) fn forget(&mut self, conn: ConnectionId) {
        self.waiting.retain(|c| *c != conn);
        // Already deployed dummies finish their animation even after disconnect.
        for dummy in &mut self.active {
            if dummy.owner == Some(conn) {
                dummy.owner = None;
            }
        }
    }

    pub(super) fn flight(&mut self, time: f64) {
        self.rig.motion.flight(time);
    }

    pub(super) fn invalidate(&mut self) {
        if self.started {
            self.invalidated = true;
        }
    }
}

impl Session {
    pub(super) fn rappelling(&self, c: ConnectionId) -> bool {
        self.effects
            .active(c, Effect::Rappelling, self.simulation_now)
    }

    pub(super) fn ntf_ropes_deployed(&self, now: f64) -> bool {
        self.deployment
            .as_ref()
            .is_some_and(|d| d.rig.motion.rope_deployed(now))
    }

    pub(super) fn ntf_spawnpoint(&self, now: f64, rng: &mut impl Rng) -> Option<(Vec3, bool)> {
        let d = self.deployment.as_ref()?;
        let deployed = d.rig.motion.rope_deployed(now);
        let point = if deployed {
            d.rig.waiting
        } else {
            d.rig.points[rng.gen_range(0..d.rig.points.len())]
        };
        Some((point, deployed))
    }

    pub(super) fn enqueue_ntf(
        &mut self,
        c: ConnectionId,
        players: &Players,
        world: &mut World,
        now: f64,
    ) {
        if let Some(d) = &mut self.deployment {
            d.started = true;
            d.running = true;
            d.waiting.push(c);
            self.ntf_return_at = None;
            self.effects
                .enable_until_disabled(c, Effect::Rappelling, now, players, world);
        }
    }

    pub(super) fn prepare_ntf(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let Some(mut d) = self.deployment.take() else {
            return;
        };
        if d.invalidated {
            // OnForceResetSequence releases any players still bound to the old sequence.
            for c in d
                .waiting
                .drain(..)
                .chain(d.active.drain(..).filter_map(|a| a.owner))
            {
                let point = d.rig.points[rand::thread_rng().gen_range(0..d.rig.points.len())];
                self.teleport(c, point, server, now);
                self.effects.disable(c, Effect::Rappelling, players, world);
            }
            d.rpc(world, server, now, CLEANUP, vec![]);
            d.forward = rand::random();
            d.clock = 0;
            d.free.clear();
            d.running = false;
            d.started = false;
            d.invalidated = false;
            d.cooldown = 0.0;
        }
        self.deployment = Some(d);
    }

    pub(super) fn tick_deployment(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        dt: f32,
    ) {
        if let Some(d) = &mut self.deployment {
            d.rig.motion.tick(now);
        }
        if !self.deployment.as_ref().is_some_and(|d| d.running) {
            return;
        }
        let Some(mut d) = self.deployment.take() else {
            return;
        };
        d.active.retain(|a| !matches!(a.phase, Phase::Idle));
        d.waiting.retain(|c| players.get(*c).is_some());
        let departing = d.active.is_empty() && d.waiting.is_empty();
        if departing {
            d.running = false;
        } else {
            d.cooldown = (d.cooldown - dt).max(0.0);
            if d.cooldown == 0.0
                && let Some(owner) = d.waiting.pop()
                && let Some(player) = players.get(owner)
            {
                let (rope, index) = d.next();
                d.cooldown = rand::thread_rng().gen_range(d.rig.delay[0]..=d.rig.delay[1]);
                let point = d.rig.points[index];
                d.active.push(Dummy {
                    owner: Some(owner),
                    rope,
                    point,
                    distance: 0.0,
                    speed: 0.0,
                    moved: false,
                    phase: Phase::Jump(0.0),
                });
                d.rpc(
                    world,
                    server,
                    now,
                    DEPLOY,
                    payload(player.player_id, rope as u8, index as u8),
                );
            }
            for dummy in &mut d.active {
                if dummy.advance(&d.rig, dt, self.physics.as_ref())
                    && let Some(owner) = dummy.owner
                {
                    self.teleport(owner, dummy.point, server, now);
                    self.give_spawn_protection(owner, players, world, now);
                }
                if matches!(dummy.phase, Phase::Idle)
                    && let Some(owner) = dummy.owner
                {
                    self.effects
                        .disable(owner, Effect::Rappelling, players, world);
                }
            }
        }
        self.deployment = Some(d);
        if departing {
            // sync_ntf_flight also stops the server-side rope solver on departure.
            // It must see the rig after the last crew member has been released.
            self.sync_ntf_flight(world, Wave::Ntf, -now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deployment_wire_uses_reference_hub_and_byte_indices() {
        assert_eq!(payload(511, 3, 13), [255, 255, 1, 3, 13]);
        // Mirror hashes in the December beta schema.
        assert_eq!(function_hash(DEPLOY), 16462);
        assert_eq!(function_hash(CLEANUP), 19234);
    }
}
