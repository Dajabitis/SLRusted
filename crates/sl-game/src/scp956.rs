//! SCP-956 (`Scp956Pinata`): the Christmas pinata NetworkBehaviour. Not a role: one object
//! per round, spawned by the `HolidaySpawner` roll. It hunts humans carrying an SCP-330 bag
//! (HasCandy) or under `Scp559Effect` (Child), locks them with the `Scp956Target` effect and
//! runs the timed hunt sequence: rotate 1-5 s, glide 6-13 s, `RpcAttack` at 13.3 s, kill at
//! 13.5 s. The kill scatters 20 candy pickups (one pink at 10%).

use mirror_proto::{NetworkWriter, RemoteCall, function_hash};
use rand::Rng;
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer};
use sl_proto::ObjectTemplate;

use crate::damage::{DamageHandler, KILL, Kind};
use crate::geometry::{Vec3, add, normalized, scale, sqr_distance, sub, yaw_rotation};
use crate::objects::{instantiate, set_sync_var};
use crate::roles::is_human;
use crate::scp330::Candy;

/// The `Scp956Pinata` component and its attack RPC.
pub const SCRIPT: &str = "Scp956Pinata";
const RPC_ATTACK: &str = "System.Void Scp956Pinata::RpcAttack()";

/// `Scp956Target.EffectReason`.
pub mod effect_reason {
    pub const NONE: u8 = 0;
    pub const CHILD: u8 = 254;
    pub const HAS_CANDY: u8 = 255;
}

/// The pinata's serialized AI settings (`Scp956Pinata` fields from identities.json).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PinataParams {
    pub change_position_cooldown: f32,
    pub hunting_time: f32,
    pub pinata_radius: f32,
    pub door_offset: f32,
    pub raycast_range: f32,
    pub raycast_height: f32,
    pub min_distance: f32,
    pub floor_height: f32,
    pub targetting_thickness: f32,
    pub targetting_range: f32,
    pub height_tolerance: f32,
    pub spawnable_zones: [i32; 3],
}

impl PinataParams {
    pub fn from_template(template: &ObjectTemplate) -> Option<Self> {
        let b = &template.behaviours[template.behaviour_index(SCRIPT)?];
        let f = |name: &str| b.settings.get(name)?.as_f64().map(|v| v as f32);
        let zones = b.settings.get("_spawnableZones")?.as_array()?;
        Some(Self {
            change_position_cooldown: f("_changePositionCooldown")?,
            hunting_time: f("_huntingTime")?,
            pinata_radius: f("_pinataRadius")?,
            door_offset: f("_doorOffset")?,
            raycast_range: f("_raycastRange")?,
            raycast_height: f("_raycastHeight")?,
            min_distance: f("_minDistance")?,
            floor_height: f("_floorHeight")?,
            targetting_thickness: f("_targettingThickness")?,
            targetting_range: f("_targettingRange")?,
            height_tolerance: f("_heightTolerance")?,
            spawnable_zones: [
                zones.first()?.as_i64()? as i32,
                zones.get(1)?.as_i64()? as i32,
                zones.get(2)?.as_i64()? as i32,
            ],
        })
    }
}

/// One human as the pinata's target scan sees it.
#[derive(Clone, Copy, Debug)]
pub struct TargetView {
    pub conn: ConnectionId,
    pub position: Vec3,
    /// `CheckSpawnCondition`: Child (Scp559Effect) or HasCandy (an SCP-330 bag).
    pub reason: u8,
    /// `CheckPlayer`: within the targetting range, visible, not in an elevator.
    pub eligible: bool,
}

/// What the session does for the pinata this frame.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Set a SyncVar by name (the session encodes it).
    SyncVar(&'static str, serde_json::Value),
    /// Enable/refresh `Scp956Target` at the reason intensity, or disable it (0).
    Target { conn: ConnectionId, intensity: u8 },
    /// `RpcAttack()` to everyone.
    AttackRpc,
    /// The kill: `Scp956DamageHandler` with the hunt direction.
    Kill {
        victim: ConnectionId,
        direction: Vec3,
    },
}

/// The server-side pinata (`Scp956Pinata`'s SyncVars and AI timers).
#[derive(Clone, Debug)]
pub struct Pinata {
    pub net_id: u32,
    template: ObjectTemplate,
    pub spawned: bool,
    pub sync_pos: Vec3,
    pub sync_rot: f32,
    pub flying: bool,
    carpincho: u8,
    respawn_timer: f32,
    sequence_timer: f32,
    spawn_pos: Vec3,
    initial_pos: Vec3,
    initial_rot: f32,
    found_target: Option<ConnectionId>,
    attack_triggered: bool,
    /// `_hasBeenGiftSpawned`: the Naughty gift's pinata never despawns or relocates.
    gift_spawned: bool,
}

impl Pinata {
    /// Spawns the object (`NetworkServer.Spawn(Instantiate(prefab))`) hidden at the origin.
    pub fn spawn(
        template: &ObjectTemplate,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Option<Self> {
        let mut object = instantiate(template);
        object.position = [0.0; 3];
        let net_id = world.spawn(server, object, None, now);
        Some(Self {
            net_id,
            template: template.clone(),
            spawned: false,
            sync_pos: [0.0; 3],
            sync_rot: 0.0,
            flying: false,
            carpincho: 0,
            respawn_timer: 0.0,
            sequence_timer: 0.0,
            spawn_pos: [0.0; 3],
            initial_pos: [0.0; 3],
            initial_rot: 0.0,
            found_target: None,
            attack_triggered: false,
            gift_spawned: false,
        })
    }

    fn sync(&self, name: &'static str, value: serde_json::Value) -> Action {
        Action::SyncVar(name, value)
    }

    fn set_spawned(&mut self, spawned: bool, out: &mut Vec<Action>) {
        if self.spawned != spawned {
            self.spawned = spawned;
            out.push(self.sync("_spawned", serde_json::json!(spawned)));
        }
    }

    fn set_pos(&mut self, pos: Vec3, out: &mut Vec<Action>) {
        if self.sync_pos != pos {
            self.sync_pos = pos;
            out.push(self.sync(
                "_syncPos",
                serde_json::json!({"x": pos[0], "y": pos[1], "z": pos[2]}),
            ));
        }
    }

    fn set_rot(&mut self, rot: f32, out: &mut Vec<Action>) {
        if self.sync_rot != rot {
            self.sync_rot = rot;
            out.push(self.sync("_syncRot", serde_json::json!(rot)));
        }
    }

    fn set_flying(&mut self, flying: bool, out: &mut Vec<Action>) {
        if self.flying != flying {
            self.flying = flying;
            out.push(self.sync("_flying", serde_json::json!(flying)));
        }
    }

    /// `Scp956Pinata.UpdateAi`: the target scan, the hunt sequence and the despawn check.
    /// `visible` answers `CheckVisibility` against every first person player; `spawn_pos`
    /// runs `TryGetSpawnPos` (the session owns the doors and the collision world).
    pub fn update(
        &mut self,
        p: &PinataParams,
        targets: &[TargetView],
        dt: f32,
        visible: impl Fn(Vec3) -> bool,
        mut try_spawn_pos: impl FnMut() -> Option<Vec3>,
        rng: &mut impl Rng,
    ) -> Vec<Action> {
        let mut out = Vec::new();
        self.respawn_timer -= dt;
        if !self.spawned && !self.gift_spawned {
            if self.respawn_timer <= 0.0 {
                match try_spawn_pos() {
                    Some(pos) => {
                        self.carpincho = rng.gen_range(0..255);
                        out.push(self.sync("_carpincho", serde_json::json!(self.carpincho)));
                        self.set_pos(pos, &mut out);
                        self.spawn_pos = pos;
                        self.set_rot(rng.r#gen::<f32>() * 360.0, &mut out);
                        self.set_spawned(true, &mut out);
                        self.set_flying(false, &mut out);
                        self.respawn_timer = p.hunting_time;
                    }
                    None => self.respawn_timer = p.change_position_cooldown,
                }
            }
            return out;
        }
        // The target scan: enable/refresh or disable Scp956Target on every human.
        let mut active: Vec<(ConnectionId, Vec3)> = Vec::new();
        for t in targets {
            if t.reason != effect_reason::NONE && t.eligible {
                active.push((t.conn, t.position));
                out.push(Action::Target {
                    conn: t.conn,
                    intensity: t.reason,
                });
                self.respawn_timer = p.hunting_time;
            } else {
                out.push(Action::Target {
                    conn: t.conn,
                    intensity: 0,
                });
            }
        }
        if self.respawn_timer < 0.0 {
            // TryDespawn: only when nobody can see the pinata.
            if !visible(self.sync_pos) {
                self.set_spawned(false, &mut out);
                self.respawn_timer = p.change_position_cooldown;
            }
            return out;
        }
        // Keep or reacquire the hunt target (the closest affected one).
        let keep = self
            .found_target
            .filter(|c| active.iter().any(|(a, _)| a == c));
        match keep {
            Some(c) => self.found_target = Some(c),
            None => {
                self.found_target = None;
                let mut best: Option<(f32, ConnectionId)> = None;
                for &(conn, pos) in &active {
                    let d = sqr_distance(pos, self.sync_pos);
                    if best.is_none_or(|(b, _)| d <= b) {
                        best = Some((d, conn));
                    }
                }
                let Some((_, target)) = best else {
                    return out;
                };
                self.found_target = Some(target);
                self.sequence_timer = 0.0;
                self.initial_rot = self.sync_rot;
                self.initial_pos = self.sync_pos;
                self.attack_triggered = false;
            }
        }
        let Some(target_pos) = active
            .iter()
            .find(|(c, _)| Some(*c) == self.found_target)
            .map(|(_, p)| *p)
        else {
            return out;
        };
        self.sequence_timer += dt;
        // Rotate towards the target over 1..5 s (LerpAngle is not clamped in the game).
        let dir = normalized(sub(target_pos, self.sync_pos));
        let angle = dir[0].atan2(dir[2]).to_degrees();
        let t = (self.sequence_timer - 1.0) / 4.0;
        self.set_rot(lerp_angle(self.initial_rot, angle, t), &mut out);
        if self.sequence_timer < 6.0 {
            return out;
        }
        // Glide to just in front of the target over 6..13 s; fly when the heights differ.
        let forward = crate::geometry::rotate(yaw_rotation(self.sync_rot), [0.0, 0.0, 1.0]);
        let flat = normalized([forward[0], 0.0, forward[2]]);
        let mut goal = sub(target_pos, flat);
        if (self.spawn_pos[1] - target_pos[1]).abs() < p.height_tolerance {
            goal[1] = self.spawn_pos[1];
            self.set_flying(false, &mut out);
        } else {
            goal[1] = target_pos[1];
            self.set_flying(true, &mut out);
        }
        let t = (self.sequence_timer - 6.0) / 7.0;
        let pos = add(
            self.initial_pos,
            scale(sub(goal, self.initial_pos), t.clamp(0.0, 1.0)),
        );
        self.set_pos(pos, &mut out);
        if self.sequence_timer >= 13.3 && !self.attack_triggered {
            out.push(Action::AttackRpc);
            self.attack_triggered = true;
        }
        if self.sequence_timer >= 13.5 {
            if let Some(victim) = self.found_target {
                out.push(Action::Kill {
                    victim,
                    direction: dir,
                });
            }
            self.found_target = None;
        }
        out
    }

    /// `SpawnBehindTarget` (the Naughty gift's `ItemType.None` reward): appear 2 m behind
    /// the victim, hunt them immediately, never despawn.
    pub fn spawn_behind_target(
        &mut self,
        p: &PinataParams,
        target: ConnectionId,
        position: Vec3,
        forward: Vec3,
        rng: &mut impl Rng,
    ) -> Vec<Action> {
        let mut out = vec![Action::Target {
            conn: target,
            intensity: effect_reason::CHILD,
        }];
        self.found_target = Some(target);
        let pos = sub(position, scale(forward, 2.0));
        self.set_pos(pos, &mut out);
        self.spawn_pos = pos;
        self.initial_pos = pos;
        let rot = rng.r#gen::<f32>() * 360.0;
        self.set_rot(rot, &mut out);
        self.initial_rot = rot;
        self.respawn_timer = p.hunting_time;
        self.attack_triggered = false;
        self.sequence_timer = 0.0;
        self.set_spawned(true, &mut out);
        self.gift_spawned = true;
        out
    }

    /// Applies an `Action::SyncVar` to the networked object.
    pub fn apply_sync(
        &self,
        schema: &sl_proto::Schema,
        world: &mut World,
        name: &str,
        value: serde_json::Value,
    ) {
        if let Some(object) = world.get_mut(self.net_id) {
            let _ = set_sync_var(schema, &self.template, object, SCRIPT, name, value);
        }
    }

    /// The `RpcAttack()` call.
    pub fn attack_rpc(&self) -> RemoteCall {
        RemoteCall {
            net_id: self.net_id,
            component_index: self.template.behaviour_index(SCRIPT).unwrap_or(0) as u8,
            function_hash: function_hash(RPC_ATTACK),
            payload: NetworkWriter::new().into_bytes(),
        }
    }

    /// `Scp956DamageHandler(direction)`: an instant kill with the scatter velocity.
    pub fn kill_handler(direction: Vec3) -> DamageHandler {
        DamageHandler {
            attacker: None,
            damage: KILL,
            kind: Kind::Scp956 { direction },
        }
    }
}

/// `Mathf.LerpAngle` (unclamped t, as `UpdateAi` passes it).
fn lerp_angle(a: f32, b: f32, t: f32) -> f32 {
    let delta = (b - a).rem_euclid(360.0);
    let delta = if delta > 180.0 { delta - 360.0 } else { delta };
    a + delta * t
}

/// `Scp956DamageHandler.ApplyDamage`: 20 candy pickups, the first pink at 10%, the rest
/// `Random.Range(1, 7)` (the six normal colors), all thrown at `(dir * 3 + up) * 9`.
pub fn scatter_candies(direction: Vec3, rng: &mut impl Rng) -> (Vec<Candy>, Vec3) {
    let mut pink = i32::from(rng.r#gen::<f32>() < 0.1);
    let mut candies = Vec::with_capacity(20);
    for _ in 0..20 {
        let candy = if pink > 0 {
            pink -= 1;
            Candy::Pink
        } else {
            // Random.Range(1, 7): Rainbow..Blue, never Pink or Black.
            Candy::from_id(rng.gen_range(1..7)).unwrap_or(Candy::Rainbow)
        };
        candies.push(candy);
    }
    let velocity = scale(add(scale(direction, 3.0), [0.0, 1.0, 0.0]), 9.0);
    (candies, velocity)
}

/// Whether a role can be a pinata target (`CheckSpawnCondition` requires `HumanRole`).
pub fn targetable(role_id: i8) -> bool {
    is_human(role_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> PinataParams {
        PinataParams {
            change_position_cooldown: 15.0,
            hunting_time: 20.0,
            pinata_radius: 0.5,
            door_offset: 0.75,
            raycast_range: 12.0,
            raycast_height: 0.575,
            min_distance: 1.0,
            floor_height: 0.9,
            targetting_thickness: 0.105,
            targetting_range: 10.0,
            height_tolerance: 0.4,
            spawnable_zones: [1, 2, 3],
        }
    }

    fn pinata() -> Pinata {
        // A template is only needed for spawn/apply; the AI works on the state alone.
        Pinata {
            net_id: 1,
            template: ObjectTemplate {
                scene_id: 0,
                asset_id: 0,
                server_only: false,
                object: "SCP-956".into(),
                local_scale: [1.0; 3],
                local_position: [0.0; 3],
                local_rotation: [0.0, 0.0, 0.0, 1.0],
                net_id_waypoint: false,
                colliders: Vec::new(),
                behaviours: Vec::new(),
            },
            spawned: false,
            sync_pos: [0.0; 3],
            sync_rot: 0.0,
            flying: false,
            carpincho: 0,
            respawn_timer: 0.0,
            sequence_timer: 0.0,
            spawn_pos: [0.0; 3],
            initial_pos: [0.0; 3],
            initial_rot: 0.0,
            found_target: None,
            attack_triggered: false,
            gift_spawned: false,
        }
    }

    #[test]
    fn lerp_angle_takes_the_short_way() {
        assert!((lerp_angle(350.0, 10.0, 0.5) - 360.0).abs() < 1e-3);
        assert!((lerp_angle(10.0, 350.0, 0.5) - 0.0).abs() < 1e-3);
    }

    #[test]
    fn scatter_is_twenty_candies_with_the_kill_velocity() {
        let mut rng = rand::thread_rng();
        let (candies, velocity) = scatter_candies([0.0, 0.0, 1.0], &mut rng);
        assert_eq!(candies.len(), 20);
        assert_eq!(velocity, [0.0, 9.0, 27.0]);
        assert!(candies.iter().all(|c| *c != Candy::Black));
    }

    #[test]
    fn hunt_sequence_attacks_then_kills() {
        let mut p = pinata();
        let params = params();
        let mut rng = rand::thread_rng();
        // Spawn at the origin.
        let out = p.update(
            &params,
            &[],
            0.1,
            |_| false,
            || Some([0.0, 0.0, 0.0]),
            &mut rng,
        );
        assert!(p.spawned);
        assert!(
            out.iter()
                .any(|a| matches!(a, Action::SyncVar("_spawned", _)))
        );
        // A candy carrier 5 m ahead becomes the target.
        let targets = [TargetView {
            conn: 2,
            position: [0.0, 0.0, 5.0],
            reason: effect_reason::HAS_CANDY,
            eligible: true,
        }];
        let mut actions = Vec::new();
        // 14 s of frames at 0.1 s: the kill lands at 13.5 s into the sequence.
        for _ in 0..140 {
            actions.extend(p.update(&params, &targets, 0.1, |_| true, || None, &mut rng));
        }
        assert!(actions.iter().any(|a| matches!(a, Action::AttackRpc)));
        assert!(
            actions
                .iter()
                .any(|a| matches!(a, Action::Kill { victim: 2, .. }))
        );
        assert!(actions.iter().any(|a| matches!(
            a,
            Action::Target {
                conn: 2,
                intensity: 255
            }
        )));
    }

    #[test]
    fn despawn_needs_no_observer() {
        let mut p = pinata();
        let params = params();
        let mut rng = rand::thread_rng();
        p.update(&params, &[], 0.1, |_| false, || Some([0.0; 3]), &mut rng);
        assert!(p.spawned);
        // The hunting time passes with no targets; an observer keeps it spawned.
        let out = p.update(&params, &[], 25.0, |_| true, || None, &mut rng);
        assert!(p.spawned);
        assert!(!out.iter().any(
            |a| matches!(a, Action::SyncVar("_spawned", v) if v == &serde_json::json!(false))
        ));
        // Unobserved: it despawns and waits the relocation cooldown.
        let out = p.update(&params, &[], 0.1, |_| false, || None, &mut rng);
        assert!(!p.spawned);
        assert!(out.iter().any(
            |a| matches!(a, Action::SyncVar("_spawned", v) if v == &serde_json::json!(false))
        ));
    }
}
