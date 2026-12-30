//! PB2 VoiceLineManagerSubroutine: the client, not the server, owns playback and subtitles.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    io,
    path::Path,
};

use mirror_proto::NetworkWriter;
use rand::{Rng, seq::SliceRandom};
use serde::Deserialize;

use crate::damage::scp953_damage;

pub(crate) const FILE_NAME: &str = "scp953-voice-v1.json";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Template {
    version: u8,
    pub sync_index: u8,
    global_cooldown: f64,
    lines: Vec<Option<Line>>,
    spawn: Spawn,
    grapple: Pool,
    kill: Kill,
    pain: Pain,
    cassie: Cassie,
    pub teammate: Teammate,
}

#[derive(Debug, Deserialize)]
struct Line {
    takes: Vec<f64>,
    repeat: i32,
}
#[derive(Debug, Deserialize)]
struct Spawn {
    index: u8,
    delay: f32,
    lines: Vec<u16>,
}
#[derive(Debug, Deserialize)]
struct Pool {
    index: u8,
    lines: Vec<u16>,
}
#[derive(Debug, Deserialize)]
struct Kill {
    index: u8,
    rules: Vec<KillRule>,
}
#[derive(Debug, Deserialize)]
struct KillRule {
    lines: Vec<u16>,
    conditions: u8,
    prevent_next: f32,
    items: Vec<i32>,
    roles: Vec<i8>,
    teams: Vec<u8>,
}
#[derive(Debug, Deserialize)]
struct Pain {
    index: u8,
    absolute_cooldown: f64,
    heavy_cooldown: f64,
    heavy_threshold: f32,
    heavy_decay: f32,
    health_threshold: f32,
    low_health: Vec<u16>,
    shield_break: Vec<u16>,
    generic: Vec<u16>,
}
#[derive(Debug, Deserialize)]
struct Cassie {
    index: u8,
    ntf: Vec<u16>,
    termination: Vec<u16>,
    warhead: Vec<u16>,
}
#[derive(Debug, Deserialize)]
pub(crate) struct Teammate {
    index: u8,
    pub radius: f32,
    damage_cooldown: f64,
    near_speed: f32,
    far_speed: f32,
    invalidation: f32,
    pub roles: Vec<TeammateRole>,
}
#[derive(Debug, Deserialize)]
pub(crate) struct TeammateRole {
    pub role: i8,
    lines: Vec<u16>,
}

impl Template {
    pub fn load(path: &Path, expected_index: u8) -> io::Result<Self> {
        Self::parse(&std::fs::read(path)?, expected_index).map_err(io::Error::other)
    }

    fn parse(bytes: &[u8], expected_index: u8) -> Result<Self, String> {
        let v: Self = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let valid_pool = |pool: &[u16]| {
            !pool.is_empty()
                && pool
                    .iter()
                    .all(|&id| v.lines.get(usize::from(id)).is_some_and(Option::is_some))
        };
        let trigger_slots = [
            v.spawn.index,
            v.grapple.index,
            v.kill.index,
            v.pain.index,
            v.cassie.index,
            v.teammate.index,
        ];
        let bounded = [
            v.spawn.delay,
            v.pain.heavy_threshold,
            v.pain.heavy_decay,
            v.teammate.radius,
            v.teammate.near_speed,
            v.teammate.far_speed,
            v.teammate.invalidation,
        ];
        if v.version != 1
            || v.sync_index == 0
            || v.sync_index != expected_index
            || trigger_slots.iter().any(|&i| i > 6)
            || trigger_slots.into_iter().collect::<HashSet<_>>().len() != 6
            || v.lines.is_empty()
            || v.lines.len() > usize::from(u16::MAX) + 1
            || v.lines.iter().flatten().any(|line| {
                line.takes.is_empty()
                    || line.takes.len() > 256
                    || line.repeat < -1
                    || line.takes.iter().any(|d| !d.is_finite() || *d < 0.0)
            })
            || bounded.into_iter().any(|x| !x.is_finite() || x <= 0.0)
            || [
                v.global_cooldown,
                v.pain.absolute_cooldown,
                v.pain.heavy_cooldown,
                v.teammate.damage_cooldown,
            ]
            .into_iter()
            .any(|x| !x.is_finite() || x < 0.0)
            || !(0.0..=1.0).contains(&v.pain.health_threshold)
            || ![
                &v.spawn.lines,
                &v.grapple.lines,
                &v.pain.low_health,
                &v.pain.shield_break,
                &v.pain.generic,
                &v.cassie.ntf,
                &v.cassie.termination,
                &v.cassie.warhead,
            ]
            .into_iter()
            .all(|p| valid_pool(p))
            || v.kill.rules.is_empty()
            || v.kill.rules.iter().any(|r| {
                !valid_pool(&r.lines)
                    || !(0.0..=1.0).contains(&r.prevent_next)
                    || r.conditions & !0x7e != 0
            })
            || v.teammate.roles.is_empty()
            || v.teammate.roles.iter().any(|r| !valid_pool(&r.lines))
        {
            return Err("invalid or mismatched SCP-953 PB2 voice metadata".into());
        }
        Ok(v)
    }
}

#[derive(Clone, Debug, Default)]
struct Interaction {
    progress: f32,
    elapsed: f32,
    completed: bool,
    line: Option<u16>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct State {
    elapsed: f32,
    spawn_attempted: bool,
    cooldown_until: f64,
    grapple_line: usize,
    line_history: HashMap<u16, VecDeque<usize>>,
    pool_history: HashMap<usize, VecDeque<usize>>,
    health_line_played: bool,
    damage: f32,
    last_pain: Option<f64>,
    last_revealed_damage: f64,
    heard_ntf: bool,
    heard_warhead: bool,
    pending_ntf: Option<u16>,
    pending_termination: Option<u16>,
    interactions: HashMap<i8, Interaction>,
}

fn choose(n: usize, repeats: i32, history: &mut VecDeque<usize>) -> usize {
    let other = n.saturating_sub(1);
    let count = if repeats < 0 {
        ((1.0 - 0.6 * 0.95_f32.powf(other as f32)) * other as f32).ceil() as usize
    } else {
        repeats as usize
    }
    .min(other);
    let candidates: Vec<_> = (0..n).filter(|i| !history.contains(i)).collect();
    let picked = *candidates
        .choose(&mut rand::thread_rng())
        .expect("validated nonempty pool");
    if count > 0 {
        if history.len() >= count {
            history.pop_front();
        }
        history.push_back(picked);
    }
    picked
}

pub(crate) struct Damage {
    pub health: f32,
    pub max_health: f32,
    pub health_loss: f32,
    pub shield: f32,
    pub max_shield: f32,
    pub shield_loss: f32,
    pub disguised: bool,
}

impl State {
    fn pool(&mut self, pool: &[u16]) -> u16 {
        let id = pool.as_ptr() as usize;
        pool[choose(pool.len(), -1, self.pool_history.entry(id).or_default())]
    }

    fn play(&mut self, t: &Template, trigger: u8, id: u16, now: f64) -> Option<Vec<u8>> {
        let line = t.lines.get(usize::from(id))?.as_ref()?;
        let pain = trigger == t.pain.index;
        if !pain && now < self.cooldown_until {
            return None;
        }
        let take = choose(
            line.takes.len(),
            line.repeat,
            self.line_history.entry(id).or_default(),
        );
        self.cooldown_until = now
            + if pain {
                line.takes.iter().copied().fold(0.0, f64::max)
            } else {
                t.global_cooldown
            };
        let mut writer = NetworkWriter::new();
        // Manager payload: authored trigger slot, native priority, registry slot, take.
        writer
            .write_u8(trigger)
            .write_i8(0)
            .write_u16(id)
            .write_u8(take as u8);
        Some(writer.into_bytes())
    }

    pub fn start(&mut self, now: f64) {
        self.last_pain = Some(now);
    }

    pub fn tick(&mut self, t: &Template, dt: f32, now: f64) -> Option<Vec<u8>> {
        self.damage = (self.damage - dt * t.pain.heavy_decay).clamp(0.0, t.pain.heavy_threshold);
        if self.spawn_attempted {
            return None;
        }
        self.elapsed += dt;
        if self.elapsed < t.spawn.delay {
            return None;
        }
        self.spawn_attempted = true;
        self.play(
            t,
            t.spawn.index,
            *t.spawn.lines.choose(&mut rand::thread_rng())?,
            now,
        )
    }

    pub fn grapple(&mut self, t: &Template, now: f64) -> Option<Vec<u8>> {
        let id = t.grapple.lines[self.grapple_line];
        self.grapple_line = (self.grapple_line + 1) % t.grapple.lines.len();
        self.play(t, t.grapple.index, id, now)
    }

    pub fn kill(
        &mut self,
        t: &Template,
        kind: u8,
        role: i8,
        team: u8,
        item: i32,
        now: f64,
    ) -> Option<Vec<u8>> {
        if kind == scp953_damage::GRAPPLED {
            return None;
        }
        let mut rules = Vec::new();
        let mut rng = rand::thread_rng();
        for r in &t.kill.rules {
            let has = |flag| r.conditions & flag != 0;
            if (has(2) && kind != scp953_damage::POUNCE)
                || (has(4) && kind != scp953_damage::SLASH)
                || r.items.contains(&item) != has(8)
                || r.roles.contains(&role) != has(16)
                || r.teams.contains(&team) != has(32)
            {
                continue;
            }
            rules.push(r);
            if rng.gen_range(0.0_f32..1.0) < r.prevent_next {
                break;
            }
        }
        let id = self.pool(&rules.choose(&mut rng)?.lines);
        self.play(t, t.kill.index, id, now)
    }

    pub fn pain(&mut self, t: &Template, d: Damage, now: f64) -> Option<Vec<u8>> {
        if !d.disguised {
            self.last_revealed_damage = now;
        }
        self.damage += d.health_loss + d.shield_loss;
        let since = now - self.last_pain.unwrap_or(now);
        if d.health <= 0.0 || d.disguised || since < t.pain.absolute_cooldown {
            return None;
        }
        let previous_health = d.health + d.health_loss;
        let threshold = d.max_health * t.pain.health_threshold;
        let previous_shield = d.shield + d.shield_loss;
        let broke_shield = d.shield_loss > 0.0 && d.shield == 0.0;
        let from_full_shield = (previous_shield - d.max_shield).abs()
            < (1e-6 * previous_shield.abs().max(d.max_shield.abs())).max(f32::EPSILON);
        let lines =
            if !self.health_line_played && d.health <= threshold && previous_health > threshold {
                self.health_line_played = true;
                &t.pain.low_health
            } else if since > t.pain.heavy_cooldown && self.damage >= t.pain.heavy_threshold {
                &t.pain.generic
            } else if broke_shield {
                &t.pain.shield_break
            } else if from_full_shield && d.shield_loss > 0.0 {
                &t.pain.generic
            } else {
                return None;
            };
        self.last_pain = Some(now);
        let id = self.pool(lines);
        self.play(t, t.pain.index, id, now)
    }

    pub fn cassie(&mut self, t: &Template, ntf: bool, now: f64) -> Option<Vec<u8>> {
        if ntf && self.heard_ntf {
            return None;
        }
        let pending = if ntf {
            self.pending_ntf
        } else {
            self.pending_termination
        };
        let id = pending.unwrap_or_else(|| {
            self.pool(if ntf {
                &t.cassie.ntf
            } else {
                &t.cassie.termination
            })
        });
        let sent = self.play(t, t.cassie.index, id, now);
        if ntf {
            self.heard_ntf = sent.is_some();
            self.pending_ntf = sent.is_none().then_some(id);
        } else {
            self.pending_termination = sent.is_none().then_some(id);
        }
        sent
    }

    pub fn warhead(&mut self, t: &Template, now: f64) -> Option<Vec<u8>> {
        if std::mem::replace(&mut self.heard_warhead, true) {
            return None;
        }
        let id = self.pool(&t.cassie.warhead);
        self.play(t, t.cassie.index, id, now)
    }

    pub fn teammate(
        &mut self,
        t: &Template,
        cfg: &TeammateRole,
        dist: f32,
        may_speak: bool,
        dt: f32,
        now: f64,
    ) -> Option<Vec<u8>> {
        let v = self.interactions.entry(cfg.role).or_default();
        if v.completed {
            return None;
        }
        if v.progress < 1.0 {
            let ratio = (dist / t.teammate.radius).clamp(0.0, 1.0);
            let per_second =
                t.teammate.near_speed + (t.teammate.far_speed - t.teammate.near_speed) * ratio;
            v.progress = (v.progress + dt * per_second).min(1.0);
        } else {
            v.elapsed += dt;
        }
        if v.progress < 1.0 {
            return None;
        }
        let line = *v.line.get_or_insert_with(|| {
            *cfg.lines
                .choose(&mut rand::thread_rng())
                .expect("validated line pool")
        });
        let expired = v.elapsed >= t.teammate.invalidation;
        v.completed = expired;
        if !may_speak || now - self.last_revealed_damage < t.teammate.damage_cooldown {
            return None;
        }
        let sent = self.play(t, t.teammate.index, line, now);
        if sent.is_some() {
            self.interactions
                .get_mut(&cfg.role)
                .expect("known interaction")
                .completed = true;
        }
        sent
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mirror_proto::NetworkReader;

    fn load_fixture() -> Template {
        let path = Path::new(
            &std::env::var_os("SLRUSTED_PB2_VOICE_WORLD").expect("private PB2 voice metadata"),
        )
        .join(FILE_NAME);
        Template::load(&path, 22).expect("PB2 voice metadata")
    }

    fn assert_wire(t: &Template, data: &[u8], trigger: u8, pool: &[u16]) {
        let mut r = NetworkReader::new(data);
        assert_eq!(r.read_u8().unwrap(), trigger);
        assert_eq!(r.read_i8().unwrap(), 0);
        let id = r.read_u16().unwrap();
        assert!(pool.contains(&id), "line {id} not in trigger pool");
        assert!(
            usize::from(r.read_u8().unwrap())
                < t.lines[usize::from(id)].as_ref().unwrap().takes.len()
        );
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    #[ignore = "requires locally exported stock PB2 voice metadata"]
    fn pb2_scp953_voice_start_grapple_and_frequency() {
        let t = load_fixture();
        let mut s = State::default();
        assert!(s.tick(&t, 0.25, 1.0).is_none());
        assert_wire(
            &t,
            &s.tick(&t, 0.25, 2.0).unwrap(),
            t.spawn.index,
            &t.spawn.lines,
        );
        assert!(s.tick(&t, 1.0, 3.0).is_none());
        assert!(
            s.grapple(&t, 21.999).is_none(),
            "shared voice cooldown is network time"
        );
        assert_wire(
            &t,
            &s.grapple(&t, 22.0).unwrap(),
            t.grapple.index,
            &t.grapple.lines[1..],
        );
        assert_wire(
            &t,
            &s.grapple(&t, 42.0).unwrap(),
            t.grapple.index,
            &t.grapple.lines[..1],
        );
    }

    #[test]
    #[ignore = "requires locally exported stock PB2 voice metadata"]
    fn pb2_scp953_voice_stock_other_events_and_registrar_validation() {
        let t = load_fixture();
        let mut s = State::default();
        let classified = t
            .kill
            .rules
            .iter()
            .flat_map(|r| r.lines.iter().copied())
            .collect::<Vec<_>>();
        let mut kill_played = false;
        for role in [1, 6, 15, 11] {
            for item in [-1, 15, 20, 23] {
                assert!(
                    s.kill(
                        &t,
                        scp953_damage::GRAPPLED,
                        role,
                        crate::roles::team_of(role),
                        item,
                        0.0
                    )
                    .is_none()
                );
                let mut s = State::default();
                if let Some(bytes) = s.kill(
                    &t,
                    scp953_damage::SLASH,
                    role,
                    crate::roles::team_of(role),
                    item,
                    0.0,
                ) {
                    assert_wire(&t, &bytes, t.kill.index, &classified);
                    kill_played = true;
                }
            }
        }
        assert!(kill_played);
        s.start(0.0);
        assert_wire(
            &t,
            &s.cassie(&t, true, 1.0).unwrap(),
            t.cassie.index,
            &t.cassie.ntf,
        );
        assert!(s.cassie(&t, true, 60.0).is_none(), "first wave only");
        let d = || Damage {
            health: 99.0,
            max_health: 100.0,
            health_loss: 0.0,
            shield: 0.0,
            max_shield: 100.0,
            shield_loss: 100.0,
            disguised: false,
        };
        assert_wire(
            &t,
            &s.pain(&t, d(), 10.0).unwrap(),
            t.pain.index,
            &t.pain.shield_break,
        );
        assert!(
            s.pain(&t, d(), 10.0).is_none(),
            "impact throttle still applies to pain"
        );
        assert_wire(
            &t,
            &s.warhead(&t, 60.0).unwrap(),
            t.cassie.index,
            &t.cassie.warhead,
        );
        assert!(s.warhead(&t, 81.0).is_none(), "first warhead reaction only");
        assert_wire(
            &t,
            &s.cassie(&t, false, 81.0).unwrap(),
            t.cassie.index,
            &t.cassie.termination,
        );
        let role = &t.teammate.roles[0];
        assert!(s.teammate(&t, role, 0.0, false, 6.0, 102.0).is_none());
        assert_wire(
            &t,
            &s.teammate(&t, role, 0.0, true, 0.5, 103.0).unwrap(),
            t.teammate.index,
            &role.lines,
        );
        assert!(s.teammate(&t, role, 0.0, true, 6.0, 130.0).is_none());

        let path =
            Path::new(&std::env::var_os("SLRUSTED_PB2_VOICE_WORLD").unwrap()).join(FILE_NAME);
        let raw = std::fs::read(path).unwrap();
        assert!(Template::parse(&raw, 21).is_err());
        let mut bad: serde_json::Value = serde_json::from_slice(&raw).unwrap();
        bad["grapple"]["lines"] = serde_json::json!([65535]);
        assert!(Template::parse(&serde_json::to_vec(&bad).unwrap(), 22).is_err());
    }
}
