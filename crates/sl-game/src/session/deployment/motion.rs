//! HelicopterRopeDeployer fixed updates. These nodes only determine the
//! horizontal starting point of the dummy's ground run.
use crate::geometry::{Vec3, add, dot, length, normalized, rotate, scale, sub};
use sl_physics::PhysicsWorld;

#[derive(serde::Deserialize)]
pub(super) struct Motion {
    lines: Vec<Line>,
    step: f32,
    gravity: Vec3,
    ground_mask: u32,
    toggle: f64,
    reference: Vec3,
    #[serde(skip)]
    start: Option<f64>,
    #[serde(skip)]
    frame: usize,
}

#[derive(serde::Deserialize)]
struct Line {
    anchors: Vec<Vec3>,
    direction: Vec3,
    delay: f32,
    packed: f32,
    ejection: f32,
    length: f32,
    segments: usize,
    iterations: usize,
    damping: f32,
    #[serde(skip)]
    nodes: Vec<Vec3>,
    #[serde(skip)]
    previous: Vec<Vec3>,
}

impl Motion {
    pub(super) fn place(&mut self, position: Vec3, rotation: [f32; 4], count: usize) -> bool {
        if self.lines.len() != count || self.step <= 0.0 {
            return false;
        }
        for line in &mut self.lines {
            if line.anchors.is_empty() || line.segments == 0 || line.length <= 0.0 {
                return false;
            }
            for a in &mut line.anchors {
                *a = add(position, rotate(rotation, *a));
            }
            line.direction = rotate(rotation, line.direction);
        }
        true
    }

    pub(super) fn flight(&mut self, time: f64) {
        self.start = (time > 0.0).then_some(time + self.toggle);
        self.frame = 0;
        for l in &mut self.lines {
            l.nodes.clear();
            l.previous.clear();
        }
    }

    /// PB2 arrival threshold is strict; the authored departure rope toggle is zero.
    pub(super) fn rope_deployed(&self, now: f64) -> bool {
        self.start.is_some_and(|start| now > start)
    }

    pub(super) fn tick(&mut self, now: f64) {
        let Some(start) = self.start else { return };
        let dt = self.step;
        while (self.frame + 1) as f64 * f64::from(dt) <= now - start {
            for line in &mut self.lines {
                if self.frame as f32 * dt < line.delay {
                    continue;
                }
                let anchor = line.anchors[self.frame.min(line.anchors.len() - 1)];
                if line.nodes.is_empty() {
                    line.eject(anchor, dt);
                }
                line.integrate(anchor, dt, self.gravity);
            }
            self.frame += 1;
        }
    }

    /// HelicopterCharacterDummy.GetRopeAlignedPosition at full descent.
    pub(super) fn run_distance(
        &self,
        index: usize,
        point: Vec3,
        physics: Option<&PhysicsWorld>,
    ) -> f32 {
        let line = &self.lines[index];
        let anchor = line.anchors[line.anchors.len() - 1];
        let end = line.nodes.last().copied().unwrap_or(anchor);
        let ground = physics
            .and_then(|p| p.raycast(end, [0.0, -1.0, 0.0], 3.0, self.ground_mask))
            .map_or(end, |hit| hit.point);
        let [dx, _, dz] = sub(point, ground);
        let [fx, _, fz] = normalized([dx, 0.0, dz]);
        let [x, y, z] = self.reference;
        let hand = [fz * x + fx * z, y, -fx * x + fz * z];
        let sample = line.sample(anchor[1] - ground[1] - y).unwrap_or(end);
        let [x, _, z] = sub(point, sub(sample, hand));
        x.hypot(z)
    }
}

impl Line {
    /// HelicopterRopeAnimator.StartDeploy and HelicopterVerletRope.ResetFoldedPose.
    fn eject(&mut self, anchor: Vec3, dt: f32) {
        let stride = self.length / self.segments as f32;
        let drop = self.packed.clamp(0.0, self.length) / self.segments as f32;
        let [x, _, z] = self.direction;
        let fold = scale(
            normalized([x, 0.0, z]),
            (stride * stride - drop * drop).max(0.0).sqrt(),
        );
        for i in 0..=self.segments {
            let mut node = add(anchor, [0.0, -drop * i as f32, 0.0]);
            if i % 2 != 0 {
                node = add(node, fold);
            }
            self.nodes.push(node);
            self.previous.push(if i == 0 {
                node
            } else {
                sub(node, scale(self.direction, self.ejection * dt))
            });
        }
    }

    /// HelicopterVerletRope.FixedUpdate with uniform deployed segments.
    fn integrate(&mut self, anchor: Vec3, dt: f32, gravity: Vec3) {
        let drag = (-self.damping * dt).exp();
        let stride = self.length / self.segments as f32;
        self.previous[0] = self.nodes[0];
        self.nodes[0] = anchor;
        for i in 1..=self.segments {
            let p = self.nodes[i];
            let delta = scale(sub(p, self.previous[i]), drag);
            self.nodes[i] = add(add(p, delta), scale(gravity, dt * dt));
            self.previous[i] = p;
        }
        for _ in 0..self.iterations {
            for i in 0..self.segments {
                let v = sub(self.nodes[i + 1], self.nodes[i]);
                let len = length(v);
                let mut correction = if len < 1e-5 {
                    let old = sub(self.previous[i + 1], self.previous[i]);
                    let axis = if dot(old, old) > 1e-10 {
                        normalized(old)
                    } else {
                        [0.0, -1.0, 0.0]
                    };
                    sub(v, scale(axis, stride))
                } else {
                    scale(v, 1.0 - stride / len)
                };
                if i > 0 {
                    correction = scale(correction, 0.5);
                    self.nodes[i] = add(self.nodes[i], correction);
                }
                self.nodes[i + 1] = sub(self.nodes[i + 1], correction);
            }
            let mut limit = 0.0;
            for p in &mut self.nodes[1..] {
                limit += stride;
                let delta = sub(*p, anchor);
                if dot(delta, delta) > limit * limit {
                    *p = add(anchor, scale(normalized(delta), limit));
                }
            }
        }
    }

    fn sample(&self, distance: f32) -> Option<Vec3> {
        let f = (distance / (self.length / self.segments as f32)).clamp(0.0, self.segments as f32);
        let i = (f as usize).min(self.segments - 1);
        let a = *self.nodes.get(i)?;
        Some(add(a, scale(sub(self.nodes[i + 1], a), f - i as f32)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pb2_rope_deployment_uses_strict_arrival_phase() {
        let mut motion = Motion {
            lines: Vec::new(),
            step: 0.02,
            gravity: crate::grenades::GRAVITY,
            ground_mask: 0,
            toggle: 12.0,
            reference: [0.0; 3],
            start: None,
            frame: 0,
        };
        assert!(!motion.rope_deployed(10.0));
        motion.flight(10.0);
        assert!(!motion.rope_deployed(21.999));
        assert!(!motion.rope_deployed(22.0));
        assert!(motion.rope_deployed(22.001));
        motion.flight(-25.0);
        assert!(!motion.rope_deployed(25.0));
        assert!(!motion.rope_deployed(26.0));
        motion.flight(0.0);
        assert!(!motion.rope_deployed(100.0));
    }

    #[test]
    fn spent_ntf_ropes_stop_until_the_next_flight() {
        use crate::objects::instantiate;
        use crate::player::PlayerFactory;
        use crate::players::Players;
        use crate::respawn::Wave;
        use crate::roles::role;
        use crate::session::{NTF_ANIMATOR, Session};
        use crate::spawnpoints::RoleSpawnpoints;
        use sl_net::{MirrorServer, world::World};
        use sl_proto::{Schema, Templates};
        use std::{path::PathBuf, sync::Arc};

        let root = std::env::var_os("SLRUSTED_TEST_DATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"));
        let schema = root.join("schema/schema.json");
        let identities = root.join("world/identities.json");
        if !schema.exists() || !identities.exists() {
            assert!(
                std::env::var_os("SLRUSTED_STRICT_FIXTURES").is_none(),
                "missing NTF fixtures"
            );
            eprintln!("skipped: missing NTF fixtures");
            return;
        }
        let schema = Arc::new(Schema::load(&schema).unwrap());
        let templates = Templates::load(&schema, &identities).unwrap();
        let (_, template) = templates
            .nested
            .iter()
            .find(|((room, _), t)| {
                room == "SurfaceZone_ArtPass" && t.behaviour_index(NTF_ANIMATOR).is_some()
            })
            .expect("stock NTF flight");
        let index = template.behaviour_index(NTF_ANIMATOR).unwrap();
        let field = template.behaviours[index]
            .sync_var_index("_syncTime")
            .unwrap();
        let mut world = World::new();
        let mut server = MirrorServer::new(Default::default());
        let id = world.spawn(&mut server, instantiate(template), None, 0.0);
        let mut players = Players::new(
            PlayerFactory::new(schema.clone(), &templates, Default::default(), 0).unwrap(),
            "flight-test".into(),
        );
        let mut rng = rand::thread_rng();
        let mut session = Session::new(
            Default::default(),
            schema,
            RoleSpawnpoints::new(&[], &Default::default(), &mut rng),
            Default::default(),
            None,
            20,
        );
        session.register_facility_object(
            id,
            template,
            [0.0; 3],
            template.local_rotation,
            None,
            &mut world,
        );
        let mut ready = Vec::new();
        for name in ["NTF1", "NTF2"] {
            let (c, _) = players
                .spawn_dummy(&mut world, &mut server, name, 0.0)
                .unwrap();
            session.on_player_added(c);
            session.set_role(
                c,
                role::SPECTATOR,
                &players,
                &mut world,
                &mut server,
                0.0,
                &mut rng,
            );
            ready.push((c, name.to_owned()));
        }
        session.trigger_wave_animation(Wave::Ntf, &mut world, &mut server, 10.0);
        assert_eq!(
            session.force_spawn_wave(Wave::Ntf, &players, &mut world, &mut server, &ready, 24.1),
            2
        );
        assert!(
            ready
                .iter()
                .all(|(c, _)| session.effect_intensity(*c, "Rappelling") == 1)
        );
        let mut saw_active_solver = false;
        let mut now = 24.1;
        for _ in 0..1200 {
            now += 1.0 / 120.0;
            session.update(&players, &mut world, &mut server, &[], now);
            let d = session.deployment.as_ref().unwrap();
            if !d.running {
                break;
            }
            assert!(d.rig.motion.start.is_some());
            saw_active_solver |=
                !d.active.is_empty() && d.rig.motion.lines.iter().any(|l| !l.nodes.is_empty());
        }
        assert!(saw_active_solver);
        let departure = (-now).to_le_bytes();
        for at in [now, now + 5.0] {
            if at > now {
                session.update(&players, &mut world, &mut server, &[], at);
            }
            let d = session.deployment.as_ref().unwrap();
            assert!(!d.running && d.active.is_empty() && d.waiting.is_empty());
            assert!(d.rig.motion.start.is_none());
            assert_eq!(d.rig.motion.frame, 0);
            assert!(
                d.rig
                    .motion
                    .lines
                    .iter()
                    .all(|l| l.nodes.is_empty() && l.previous.is_empty())
            );
            assert_eq!(
                world.get(id).unwrap().components[index]
                    .state()
                    .sync_vars
                    .get(field),
                departure
            );
            assert!(
                ready
                    .iter()
                    .all(|(c, _)| session.effect_intensity(*c, "Rappelling") == 0)
            );
        }

        session.trigger_wave_animation(Wave::Ntf, &mut world, &mut server, now + 10.0);
        let next = session
            .deployment
            .as_ref()
            .unwrap()
            .rig
            .motion
            .start
            .unwrap();
        session.update(&players, &mut world, &mut server, &[], next + 1.0);
        let d = session.deployment.as_ref().unwrap();
        assert!(d.rig.motion.frame > 0 && d.rig.motion.lines.iter().any(|l| !l.nodes.is_empty()));
        assert!(!d.running && d.waiting.is_empty() && d.active.is_empty());
    }

    #[test]
    fn deployed_line_respects_anchor_and_reach_after_ejection() {
        let mut line = Line {
            anchors: vec![[0.0; 3]],
            direction: [1.0, 0.0, 0.0],
            delay: 0.0,
            packed: 0.2,
            ejection: 3.0,
            length: 4.0,
            segments: 8,
            iterations: 4,
            damping: 1.0,
            nodes: Vec::new(),
            previous: Vec::new(),
        };
        let step = 0.02;
        line.eject([0.0; 3], step);
        assert_eq!(line.sample(0.0), Some([0.0; 3]));
        assert_eq!(line.sample(4.0), Some([0.0, -0.2, 0.0]));
        let anchor = [0.1, 1.0, 0.0];
        for _ in 0..100 {
            line.integrate(anchor, step, crate::grenades::GRAVITY);
        }
        assert_eq!(line.sample(0.0), Some(anchor));
        let end = line.sample(4.0).unwrap();
        assert!(end[1] < anchor[1] && length(sub(end, anchor)) <= line.length + 1e-5);
        assert_ne!(end[0], anchor[0]);
    }
}
