//! Throwable item requests and networked HE/flashbang projectiles.

use std::collections::HashMap;
use std::sync::Arc;

use mirror_proto::{NetworkReader, NetworkWriter, RemoteCall, function_hash, message_id, pack};
use serde::Deserialize;
use serde_json::json;
use sl_mapgen::curve::AnimationCurve;
use sl_mapgen::data::AnimationCurveData;
use sl_mapgen::pickups::{PickupSource, SpawnedPickup};
use sl_net::{ConnectionId, MirrorServer, server::RELIABLE, world::World};
use sl_physics::PhysicsWorld;
use sl_proto::{ObjectTemplate, Schema, Templates};

use crate::damage::Attacker;
use crate::effects::Effect;
use crate::geometry::{Vec3, add, dot, length, multiply, normalize_quaternion, rotate, scale, sub};
use crate::inventory::item;
use crate::objects::set_sync_var;
use crate::pickups::instantiate_pickup;
use crate::waypoints::{RelativePosition, Waypoints};

pub const REQUEST: &str = "InventorySystem.Items.ThrowableProjectiles.ThrowableNetworkHandler+ThrowableItemRequestMessage";
pub const AUDIO: &str =
    "InventorySystem.Items.ThrowableProjectiles.ThrowableNetworkHandler+ThrowableItemAudioMessage";
pub const EXPLOSION: &str = "Utils.ExplosionUtils+GrenadeExplosionMessage";
pub const PHYSICS_RPC: &str = "System.Void InventorySystem.Items.Pickups.ItemPickupBase::SendPhysicsModuleRpc(System.ArraySegment`1<System.Byte>)";

const TIMING_TOLERANCE: f64 = 0.8;
const SYNC_INTERVAL: f64 = 0.25;
const PHYSICS_STEP: f64 = 0.02;
const GRAVITY: Vec3 = [0.0, -9.81, 0.0];
const CONTACT_MARGIN: f32 = 0.003;

#[derive(Clone, Copy)]
pub(crate) struct ThrowPose {
    pub(crate) position: RelativePosition,
    pub(crate) rotation: [f32; 4],
    pub(crate) velocity: Vec3,
}

pub(crate) enum Request {
    Begin,
    Weak(ThrowPose),
    Full(ThrowPose),
    Cancel,
}

impl Request {
    pub(crate) fn read(payload: &[u8]) -> Option<(u16, Self)> {
        let mut r = NetworkReader::new(payload);
        let serial = r.read_u16().ok()?;
        let request = match r.read_u8().ok()? {
            0 => Self::Begin,
            mode @ (1 | 2) => {
                let mut q = [0.0; 4];
                for axis in &mut q {
                    *axis = f32::from(r.read_i8().ok()?) / 127.0;
                }
                let position = RelativePosition::read(&mut r).ok()?;
                let velocity = [r.read_f32().ok()?, r.read_f32().ok()?, r.read_f32().ok()?];
                if !velocity.into_iter().all(f32::is_finite) {
                    return None;
                }
                let pose = ThrowPose {
                    position,
                    rotation: normalize_quaternion(q),
                    velocity: limit_velocity(velocity),
                };
                if mode == 1 {
                    Self::Weak(pose)
                } else {
                    Self::Full(pose)
                }
            }
            3 => Self::Cancel,
            _ => return None,
        };
        (r.remaining() == 0).then_some((serial, request))
    }

    pub(crate) fn audio(&self, serial: u16) -> Vec<u8> {
        let code = match self {
            Self::Begin => 0,
            Self::Weak(_) => 1,
            Self::Full(_) => 2,
            Self::Cancel => 3,
        };
        let mut w = NetworkWriter::new();
        w.write_u16(serial).write_u8(code);
        pack(message_id(AUDIO), w.as_bytes())
    }
}

fn limit_velocity(velocity: Vec3) -> Vec3 {
    let max_axis = velocity.into_iter().map(f32::abs).fold(0.0, f32::max);
    if max_axis <= f32::EPSILON {
        return [0.0; 3];
    }
    // Scale first so even a finite f32::MAX claim cannot overflow the norm.
    let direction = velocity.map(|axis| axis / max_axis);
    let norm = length(direction);
    if max_axis > 10.0 / norm {
        scale(direction, 10.0 / norm)
    } else {
        velocity
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RawConfig {
    projectile: RawProjectile,
    weak: ThrowSettings,
    full: ThrowSettings,
    throw_time: f64,
    cancel_time: f64,
    pin_time: f64,
    remove_time: f64,
}

#[derive(Clone, Debug, Deserialize)]
struct RawProjectile {
    asset_id: u32,
    fields: serde_json::Value,
    curves: HashMap<String, AnimationCurveData>,
    radius: f32,
    bounciness: f32,
    dynamic_friction: f32,
    linear_damping: f32,
    angular_damping: f32,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct ThrowSettings {
    start_velocity: f32,
    upwards_factor: f32,
    start_torque: Axes,
}

#[derive(Clone, Copy, Debug, Deserialize)]
struct Axes {
    x: f32,
    y: f32,
    z: f32,
}

impl ThrowSettings {
    pub(crate) fn impulse(self, pose: ThrowPose) -> (Vec3, Vec3) {
        let forward = rotate(pose.rotation, [0.0, 0.0, 1.0]);
        let up = rotate(pose.rotation, [0.0, 1.0, 0.0]);
        let aim = add(
            forward,
            scale(up, self.upwards_factor * (1.0 - forward[1].abs())),
        );
        let Axes { x, y, z } = self.start_torque;
        (
            add(scale(aim, self.start_velocity), pose.velocity),
            [x, y, z],
        )
    }
}

pub(crate) struct Config {
    template: ObjectTemplate,
    component: u8,
    raw: RawConfig,
    fuse: f64,
    pub(crate) blast: Blast,
}

pub(crate) enum Blast {
    He(He),
    Flash(Flash),
}

pub(crate) struct He {
    pub(crate) radius: f32,
    pub(crate) scp_multiplier: f32,
    pub(crate) shield_multiplier: f32,
    pub(crate) force: f32,
    pub(crate) lift: f32,
    damage: AnimationCurveData,
    duration: AnimationCurveData,
    effects: [(Effect, f32); 3],
    min_duration: f32,
}

pub(crate) struct Flash {
    pub(crate) radius: f32,
    pub(crate) mask: u32,
    blind_time: f32,
    surface_distance: f32,
    extra_blur: f32,
    min_duration: f32,
    facing: AnimationCurveData,
    turned: AnimationCurveData,
    facing_deafen: AnimationCurveData,
    turned_deafen: AnimationCurveData,
}

impl He {
    pub(crate) fn damage_at(&self, distance: f32) -> f32 {
        evaluate(&self.damage, distance)
    }

    pub(crate) fn effects_at(&self, distance: f32) -> impl Iterator<Item = (Effect, f32)> + '_ {
        let scale = evaluate(&self.duration, distance);
        self.effects
            .into_iter()
            .map(move |(effect, seconds)| (effect, seconds * scale))
            .filter(|&(_, seconds)| seconds >= self.min_duration)
    }
}

impl Flash {
    pub(crate) fn effects_at(
        &self,
        distance: f32,
        facing: bool,
        surface: bool,
    ) -> [(Effect, f32); 3] {
        let distance = if surface {
            distance / self.surface_distance
        } else {
            distance
        };
        let blind = evaluate(if facing { &self.facing } else { &self.turned }, distance);
        let blur = if facing {
            blind
        } else {
            evaluate(&self.turned_deafen, distance)
        };
        let deaf = if facing {
            evaluate(&self.facing_deafen, distance)
        } else {
            blur * self.blind_time
        };
        [
            (
                Effect::Flashed,
                if blind > self.min_duration {
                    blind * self.blind_time
                } else {
                    0.0
                },
            ),
            (
                Effect::Deafened,
                if deaf > self.min_duration { deaf } else { 0.0 },
            ),
            (
                Effect::Blurred,
                if distance <= 10.0 {
                    blur * (self.blind_time + self.extra_blur)
                } else {
                    0.0
                },
            ),
        ]
    }
}

fn evaluate(data: &AnimationCurveData, distance: f32) -> f32 {
    // Validated when resolving the asset.
    AnimationCurve::new(data)
        .expect("projectile curve")
        .evaluate(distance)
}

impl Config {
    fn resolve(item: i32, raw: RawConfig, templates: &Templates) -> Option<Self> {
        let p = &raw.projectile;
        let template = templates.prefabs.get(&p.asset_id)?.clone();
        let component = template.behaviours.iter().position(|b| {
            b.sync_var_index("Info").is_some() && b.sync_var_index("_syncTargetTime").is_some()
        })? as u8;
        let field = |name: &str| {
            let value = p.fields.get(name)?.as_f64()? as f32;
            value.is_finite().then_some(value)
        };
        let curve = |name: &str| {
            let data = p.curves.get(name)?;
            AnimationCurve::new(data).ok()?;
            Some(data.clone())
        };
        let blast = match item {
            item::GRENADE_HE => Blast::He(He {
                radius: field("MaxRadius")?,
                scp_multiplier: field("ScpDamageMultiplier")?,
                shield_multiplier: field("_humeShieldMultipler")?,
                force: field("_rigidbodyBaseForce")?,
                lift: field("_rigidbodyLiftForce")?,
                damage: curve("_playerDamageOverDistance")?,
                duration: curve("_effectDurationOverDistance")?,
                effects: [
                    (Effect::Burned, field("_burnedDuration")?),
                    (Effect::Deafened, field("_deafenedDuration")?),
                    (Effect::Concussed, field("_concussedDuration")?),
                ],
                min_duration: field("_minimalDuration")?,
            }),
            item::GRENADE_FLASH => {
                let facing = curve("_blindingOverDistance")?;
                Blast::Flash(Flash {
                    radius: facing.keys.last()?.time,
                    mask: p.fields["BlindingMask"].as_i64()? as u32,
                    blind_time: field("BlindTime")?,
                    surface_distance: field("_surfaceZoneDistanceIntensifier")?,
                    extra_blur: field("_additionalBlurDuration")?,
                    min_duration: field("_minimalEffectDuration")?,
                    facing,
                    turned: curve("_turnedAwayBlindingDistance")?,
                    facing_deafen: curve("_deafenDurationOverDistance")?,
                    turned_deafen: curve("_turnedAwayDeafenDurationOverDistance")?,
                })
            }
            _ => return None,
        };
        let fuse = f64::from(field("_fuseTime")?);
        Some(Self {
            template,
            component,
            raw,
            fuse,
            blast,
        })
    }

    pub(crate) fn ready_at(&self, begin: f64) -> f64 {
        begin + self.raw.throw_time * TIMING_TOLERANCE
    }

    pub(crate) fn cancel_at(&self, now: f64) -> f64 {
        now + self.raw.cancel_time * TIMING_TOLERANCE
    }

    pub(crate) fn pin_at(&self, begin: f64) -> f64 {
        begin + self.raw.pin_time
    }

    pub(crate) fn remove_at(&self, now: f64) -> f64 {
        now + self.raw.remove_time
    }

    pub(crate) fn settings(&self, full: bool) -> ThrowSettings {
        if full { self.raw.full } else { self.raw.weak }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Held {
    Priming { serial: u16, item: i32, since: f64 },
    Cancelling { serial: u16, until: f64 },
    Thrown { serial: u16, remove: f64 },
}

impl Held {
    pub(crate) fn serial(self) -> u16 {
        match self {
            Self::Priming { serial, .. }
            | Self::Cancelling { serial, .. }
            | Self::Thrown { serial, .. } => serial,
        }
    }
}

#[derive(Default)]
pub(crate) struct Grenades {
    pub(crate) configs: HashMap<i32, Arc<Config>>,
    pub(crate) held: HashMap<ConnectionId, Held>,
    active: Vec<Projectile>,
}

#[derive(Clone)]
pub(crate) struct Projectile {
    pub(crate) owner: ConnectionId,
    pub(crate) attacker: Attacker,
    pub(crate) item: i32,
    pub(crate) position: Vec3,
    net_id: u32,
    rotation: [f32; 4],
    velocity: Vec3,
    angular: Vec3,
    end: f64,
    simulated: f64,
    next_sync: f64,
    sequence: u8,
    resting: bool,
}

impl Grenades {
    pub(crate) fn load(&mut self, raw: HashMap<i32, RawConfig>, templates: &Templates) -> usize {
        self.configs = raw
            .into_iter()
            .filter_map(|(item, raw)| {
                Some((item, Arc::new(Config::resolve(item, raw, templates)?)))
            })
            .collect();
        self.configs.len()
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn spawn(
        &mut self,
        owner: ConnectionId,
        attacker: Attacker,
        item: i32,
        serial: u16,
        weight: Option<f32>,
        position: Vec3,
        rotation: [f32; 4],
        velocity: Vec3,
        angular: Vec3,
        schema: &Schema,
        waypoints: &Waypoints,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let Some(config) = self.configs.get(&item) else {
            return false;
        };
        let pickup = SpawnedPickup {
            item_type: item,
            position,
            rotation,
            weight,
            locked: true,
            source: PickupSource::Spawnpoint(String::new()),
            deferred: None,
        };
        let end = now + config.fuse;
        let mut projectile = Projectile {
            owner,
            attacker,
            item,
            position,
            net_id: 0,
            rotation,
            velocity,
            angular,
            end,
            simulated: now,
            next_sync: now + SYNC_INTERVAL,
            sequence: 0,
            resting: false,
        };
        let Ok(mut object) =
            instantiate_pickup(schema, &config.template, &pickup, serial, waypoints)
        else {
            return false;
        };
        let component = config.component as usize;
        if set_sync_var(
            schema,
            &config.template,
            &mut object,
            &config.template.behaviours[component].script,
            "_syncTargetTime",
            json!(end),
        )
        .is_err()
        {
            return false;
        }
        let state = object.components[component].state_mut();
        let Some(list) = state.lists.first_mut() else {
            return false;
        };
        let Some(bytes) = projectile.snapshot(waypoints) else {
            return false;
        };
        list.reset(bytes.into_iter().map(|b| vec![b]).collect());
        projectile.net_id = world.spawn(server, object, None, now);
        self.active.push(projectile);
        true
    }

    pub(crate) fn update(
        &mut self,
        physics: Option<&PhysicsWorld>,
        waypoints: &Waypoints,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        simulation_scale: f32,
    ) -> Vec<Projectile> {
        let flight_mask = physics
            .and_then(|p| {
                p.layers
                    .index("Grenade")
                    .map(|i| p.layers.colliding_with(i))
            })
            .unwrap_or(u32::MAX);
        let mut explosions = Vec::new();
        self.active.retain_mut(|p| {
            let config = &self.configs[&p.item];
            let due = now >= p.end;
            p.simulate(
                config,
                physics,
                flight_mask,
                now.min(p.end),
                simulation_scale,
            );
            if waypoints.relative(p.position).out_of_range {
                world.destroy(server, p.net_id, now);
                return false;
            }
            if due {
                explosions.push(p.clone());
                return false;
            }
            if now >= p.next_sync {
                p.next_sync = now + SYNC_INTERVAL;
                if let Some(bytes) = p.snapshot(waypoints) {
                    if let Some(object) = world.get_mut(p.net_id) {
                        object.position = p.position;
                        object.rotation = p.rotation;
                        object.components[config.component as usize]
                            .state_mut()
                            .lists[0]
                            .reset(bytes.iter().map(|&b| vec![b]).collect());
                    }
                    let mut w = NetworkWriter::new();
                    w.write_bytes_and_size(Some(&bytes));
                    world.send_rpc(
                        server,
                        RemoteCall {
                            net_id: p.net_id,
                            component_index: config.component,
                            function_hash: function_hash(PHYSICS_RPC),
                            payload: w.into_bytes(),
                        },
                        true,
                        RELIABLE,
                        now,
                    );
                }
            }
            true
        });
        explosions
    }
}

impl Projectile {
    pub(crate) fn explosion_message(&self, waypoints: &Waypoints) -> Vec<u8> {
        let mut w = NetworkWriter::new();
        w.write_u8(self.item as u8);
        waypoints.relative(self.position).write(&mut w);
        pack(message_id(EXPLOSION), w.as_bytes())
    }

    pub(crate) fn destroy(&self, world: &mut World, server: &mut MirrorServer, now: f64) {
        world.destroy(server, self.net_id, now);
    }

    fn snapshot(&mut self, waypoints: &Waypoints) -> Option<Vec<u8>> {
        let relative = waypoints.relative(self.position);
        if relative.out_of_range {
            return None;
        }
        let mut w = NetworkWriter::new();
        w.write_u8(self.sequence);
        self.sequence = self.sequence.wrapping_add(1);
        relative.write(&mut w);
        for axis in waypoints.relative_rotation(relative.waypoint, self.rotation) {
            w.write_i8((axis * 127.0).clamp(-127.0, 127.0) as i8);
        }
        if !self.resting {
            for axis in self.velocity.into_iter().chain(self.angular) {
                w.write_f32(axis);
            }
        }
        Some(w.into_bytes())
    }

    /// Swept sphere against the extracted map. PhysX contact manifolds and rigidbody-to-rigidbody
    /// collisions are outside this approximation.
    fn simulate(
        &mut self,
        config: &Config,
        physics: Option<&PhysicsWorld>,
        mask: u32,
        end: f64,
        simulation_scale: f32,
    ) {
        let p = &config.raw.projectile;
        while !self.resting && self.simulated + PHYSICS_STEP <= end + f64::EPSILON {
            self.simulated += PHYSICS_STEP;
            // `IdleMode.SetIdleMode` scales fixedDeltaTime along with timeScale.
            let dt = PHYSICS_STEP as f32 * simulation_scale;
            self.velocity = scale(
                add(self.velocity, scale(GRAVITY, dt)),
                (1.0 - p.linear_damping * dt).max(0.0),
            );
            let travel = scale(self.velocity, dt);
            let distance = length(travel);
            let hit = physics.and_then(|world| {
                world.sphere_cast(self.position, p.radius.max(0.05), travel, distance, mask)
            });
            if let Some(hit) = hit {
                self.position = add(self.position, scale(travel, hit.distance / distance));
                self.position = add(self.position, scale(hit.normal, CONTACT_MARGIN));
                let normal_velocity = scale(hit.normal, dot(self.velocity, hit.normal).min(0.0));
                let tangent = sub(self.velocity, normal_velocity);
                self.velocity = sub(
                    scale(tangent, 1.0 - p.dynamic_friction),
                    scale(normal_velocity, p.bounciness),
                );
                if hit.normal[1] > 0.5 && length(self.velocity) < 0.4 {
                    self.velocity = [0.0; 3];
                    self.angular = [0.0; 3];
                    self.resting = true;
                }
            } else {
                self.position = add(self.position, travel);
            }
            self.angular = scale(self.angular, (1.0 - p.angular_damping * dt).max(0.0));
            let speed = length(self.angular);
            if speed > f32::EPSILON {
                let (sine, cosine) = (speed * dt / 2.0).sin_cos();
                let [x, y, z] = scale(self.angular, sine / speed);
                self.rotation = normalize_quaternion(multiply([x, y, z, cosine], self.rotation));
            }
        }
    }
}
