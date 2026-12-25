//! What map objects do to players.

use rand::Rng;

use super::indicators::look;
use super::{MapEditor, User};
use crate::files::map::Body;
use crate::math::transform::Transform;
use crate::math::{Vec3, add, conjugate, rotate};

/// A player's capsule: half its height without the caps, and its radius.
const HALF_HEIGHT: f32 = 0.7;
const RADIUS: f32 = 0.3;

#[derive(Clone, Debug, PartialEq)]
pub struct Teleported {
    pub user: User,
    pub position: Vec3,
    /// Pitch and yaw.
    pub look: [f32; 2],
}

impl MapEditor {
    /// A random spawnpoint of the loaded maps for a role: its position and yaw.
    pub fn player_spawn(&self, role: &str) -> Option<(Vec3, f32)> {
        let points: Vec<_> = self
            .maps
            .values()
            .flat_map(|map| &map.live)
            .filter(|live| {
                matches!(&live.object, Some(Body::PlayerSpawn { roles })
                    if roles.iter().any(|r| r.eq_ignore_ascii_case(role)))
            })
            .flat_map(|live| &live.frames)
            .collect();
        let at = points.get(rand::thread_rng().gen_range(0..points.len().max(1)))?;
        Some((at.position, look(at)[1]))
    }

    /// `TeleportObject.OnTriggerEnter`: players who just stepped into a teleport.
    pub fn enter_teleports(&mut self, players: &[(User, Vec3)], now: f64) -> Vec<Teleported> {
        let mut entered = Vec::new();
        let mut inside = std::collections::HashSet::new();
        for live in self.maps.values().flat_map(|map| &map.live) {
            let Some(Body::Teleport { targets, cooldown }) = &live.object else {
                continue;
            };
            for (room, at) in live.frames.iter().enumerate() {
                for &(user, position) in players {
                    if !touches(at, live.scale, position) {
                        continue;
                    }
                    let key = (live.id.clone(), room, user);
                    if !self.inside.contains(&key) {
                        entered.push((user, live.id.clone(), targets.clone(), *cooldown));
                    }
                    inside.insert(key);
                }
            }
        }
        self.inside = inside;
        let mut out: Vec<Teleported> = Vec::new();
        for (user, id, targets, cooldown) in entered {
            if targets.is_empty()
                || out.iter().any(|t| t.user == user)
                || self
                    .teleported
                    .get(&(id.clone(), user))
                    .is_some_and(|until| *until > now)
            {
                continue;
            }
            let target = &targets[rand::thread_rng().gen_range(0..targets.len())];
            let at = self
                .maps
                .values()
                .flat_map(|map| &map.live)
                .find(|l| l.id == *target && matches!(l.object, Some(Body::Teleport { .. })))
                .and_then(|live| live.frames.first());
            let Some(at) = at else {
                continue;
            };
            let until = now + f64::from(cooldown);
            self.teleported.insert((id, user), until);
            self.teleported.insert((target.clone(), user), until);
            out.push(Teleported {
                user,
                position: at.position,
                look: look(at),
            });
        }
        out
    }
}

/// Whether a player standing at `position` touches a trigger of this `PrimitiveType`.
pub fn reaches(shape: i32, at: &Transform, scale: Vec3, position: Vec3) -> bool {
    let [x, y, z] = scale.map(f32::abs);
    // Unity's colliders: a sphere or capsule stays round however it is scaled.
    let (radius, half) = match shape {
        0 => (x.max(y).max(z) / 2.0, 0.0),
        1 | 2 => (x.max(z) / 2.0, (y - x.max(z) / 2.0).max(0.0)),
        _ => return touches(at, scale, position),
    };
    let axis = rotate(at.rotation, [0.0, half, 0.0]);
    let point = |v: Vec3, by: f32| -> Vec3 { std::array::from_fn(|i| v[i] + by * axis[i]) };
    let up = |by: f32| add(position, [0.0, by, 0.0]);
    let reach = radius + RADIUS;
    let trigger = [point(at.position, -1.0), point(at.position, 1.0)];
    distance_squared(trigger, [up(-HALF_HEIGHT), up(HALF_HEIGHT)]) <= reach * reach
}

/// Between the closest points of two lines from end to end.
fn distance_squared(a: [Vec3; 2], b: [Vec3; 2]) -> f32 {
    let minus = |a: Vec3, b: Vec3| -> Vec3 { std::array::from_fn(|i| a[i] - b[i]) };
    let dot = |a: Vec3, b: Vec3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let (along, body, apart) = (minus(a[1], a[0]), minus(b[1], b[0]), minus(a[0], b[0]));
    let (aa, bb, ab) = (dot(along, along), dot(body, body), dot(along, body));
    let (ad, bd) = (dot(along, apart), dot(body, apart));
    let crossing = aa * bb - ab * ab;
    let mut s = if crossing > 1e-6 {
        ((ab * bd - ad * bb) / crossing).clamp(0.0, 1.0)
    } else {
        0.0
    };
    // The player's line always has a length.
    let t = ((ab * s + bd) / bb).clamp(0.0, 1.0);
    if aa > 1e-6 {
        s = ((ab * t - ad) / aa).clamp(0.0, 1.0);
    }
    let gap: Vec3 = std::array::from_fn(|i| apart[i] + s * along[i] - t * body[i]);
    dot(gap, gap)
}

/// Whether a player standing at `position` (the middle of the body) touches the object's box.
pub(super) fn touches(at: &Transform, scale: Vec3, position: Vec3) -> bool {
    let inverse = conjugate(at.rotation);
    let local = |height: f32| {
        let point = [position[0], position[1] + height, position[2]];
        rotate(inverse, std::array::from_fn(|i| point[i] - at.position[i]))
    };
    let (from, to) = (local(-HALF_HEIGHT), local(HALF_HEIGHT));
    // The body's axis against the box grown by the body's radius.
    let (mut enter, mut leave) = (0.0f32, 1.0f32);
    for axis in 0..3 {
        let half = scale[axis].abs() / 2.0 + RADIUS;
        let step = to[axis] - from[axis];
        if step.abs() < 1e-6 {
            if from[axis].abs() > half {
                return false;
            }
            continue;
        }
        let (a, b) = ((-half - from[axis]) / step, (half - from[axis]) / step);
        enter = enter.max(a.min(b));
        leave = leave.min(a.max(b));
    }
    enter <= leave
}
