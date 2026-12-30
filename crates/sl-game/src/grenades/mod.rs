//! Throwable item requests and networked HE, flashbang, SCP-018, SCP-2176 and the seasonal
//! `FlybyDetectorProjectile` projectiles.

pub mod flyby;
pub mod scp018;
pub mod scp2176;

use std::collections::HashMap;
use std::sync::Arc;

use mirror_proto::{NetworkReader, NetworkWriter, message_id, pack};
use serde::Deserialize;
use serde_json::json;
use sl_mapgen::curve::AnimationCurve;
use sl_mapgen::data::AnimationCurveData;
use sl_mapgen::pickups::{PickupSource, SpawnedPickup};
use sl_net::server::RELIABLE;
use sl_net::{ConnectionId, MirrorServer, world::World};
use sl_physics::dynamics::Motion;
use sl_physics::{Filter, PhysicsWorld};
use sl_proto::{ObjectTemplate, Schema, Templates};

use crate::damage::Attacker;
use crate::effects::Effect;
use crate::geometry::{Vec3, add, dot, length, multiply, normalize_quaternion, rotate, scale, sub};
use crate::inventory::item;
use crate::objects::set_sync_var;
use crate::pickups::{
    MIN_PHYSICS_WEIGHT, MotionSync, instantiate_pickup, publish_motion, write_relative_motion,
};
use crate::waypoints::{RelativePosition, Waypoints};

/// `ThrowableItemCancellationMessage`: the client takes the item back in hand.
const CANCELLATION: &str = "InventorySystem.Items.ThrowableProjectiles.ThrowableNetworkHandler+ThrowableItemCancellationMessage";

pub(crate) fn cancellation(serial: u16) -> Vec<u8> {
    let mut w = mirror_proto::NetworkWriter::new();
    w.write_u16(serial);
    mirror_proto::pack(mirror_proto::message_id(CANCELLATION), w.as_bytes())
}

pub const REQUEST: &str = "InventorySystem.Items.ThrowableProjectiles.ThrowableNetworkHandler+ThrowableItemRequestMessage";
pub const AUDIO: &str =
    "InventorySystem.Items.ThrowableProjectiles.ThrowableNetworkHandler+ThrowableItemAudioMessage";
pub const EXPLOSION: &str = "Utils.ExplosionUtils+GrenadeExplosionMessage";
pub use crate::pickups::PHYSICS_RPC;

const TIMING_TOLERANCE: f64 = 0.8;
pub(crate) const PHYSICS_STEP: f64 = 0.02;
pub(crate) const GRAVITY: Vec3 = [0.0, -9.81, 0.0];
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
    Inspect,
}

impl Request {
    pub(crate) fn read(payload: &[u8]) -> Option<(u16, Self)> {
        let mut r = NetworkReader::new(payload);
        let serial = r.read_u16().ok()?;
        let request = match r.read_u8().ok()? {
            0 => Self::Begin,
            mode @ (1 | 2) => {
                let q = crate::geometry::read_low_precision_quaternion(&mut r).ok()?;
                let position = RelativePosition::read(&mut r).ok()?;
                let velocity = [r.read_f32().ok()?, r.read_f32().ok()?, r.read_f32().ok()?];
                if !velocity.into_iter().all(f32::is_finite) {
                    return None;
                }
                let pose = ThrowPose {
                    position,
                    rotation: q,
                    velocity: limit_velocity(velocity),
                };
                if mode == 1 {
                    Self::Weak(pose)
                } else {
                    Self::Full(pose)
                }
            }
            3 => Self::Cancel,
            4 => Self::Inspect,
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
            Self::Inspect => 4,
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
    pub(crate) projectile: RawProjectile,
    pub(crate) weak: ThrowSettings,
    pub(crate) full: ThrowSettings,
    pub(crate) throw_time: f64,
    pub(crate) cancel_time: f64,
    pub(crate) pin_time: f64,
    pub(crate) remove_time: f64,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RawProjectile {
    pub(crate) asset_id: u32,
    pub(crate) fields: serde_json::Value,
    pub(crate) curves: HashMap<String, AnimationCurveData>,
    pub(crate) radius: f32,
    pub(crate) bounciness: f32,
    pub(crate) dynamic_friction: f32,
    pub(crate) linear_damping: f32,
    pub(crate) angular_damping: f32,
    #[serde(default)]
    pub(crate) layer: Option<u8>,
    #[serde(default)]
    pub(crate) root_layer: Option<u8>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct ThrowSettings {
    start_velocity: f32,
    upwards_factor: f32,
    start_torque: Axes,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(crate) struct Axes {
    x: f32,
    y: f32,
    z: f32,
}

impl From<Axes> for Vec3 {
    fn from(axes: Axes) -> Self {
        [axes.x, axes.y, axes.z]
    }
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
    pub(crate) template: ObjectTemplate,
    pub(crate) component: u8,
    pub(crate) raw: RawConfig,
    pub(crate) fuse: f64,
    pub(crate) blast: Blast,
}

pub(crate) enum Blast {
    He(He),
    /// `FlybyDetectorProjectile`: a precomputed parabola swept for player hitboxes.
    Flyby(flyby::Config),
    Flash(Flash),
    Scp018(scp018::Config),
    Scp2176(scp2176::Config),
}

pub(crate) struct He {
    pub(crate) radius: f32,
    pub(crate) scp_multiplier: f32,
    pub(crate) shield_multiplier: f32,
    pub(crate) force: f32,
    pub(crate) lift: f32,
    pub(crate) damage: AnimationCurveData,
    pub(crate) door_damage: Option<AnimationCurveData>,
    /// `DetectionMask`: the layers `Physics.OverlapSphere` looks at for doors and destructibles.
    pub(crate) detection_mask: u32,
    pub(crate) duration: AnimationCurveData,
    pub(crate) effects: [(Effect, f32); 3],
    pub(crate) min_duration: f32,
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

    pub(crate) fn door_damage_at(&self, distance: f32) -> f32 {
        self.door_damage
            .as_ref()
            .map_or(0.0, |c| evaluate(c, distance))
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
    ) -> impl Iterator<Item = (Effect, f32)> {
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
        // A failed PB1 predicate means no application, not a duration of zero:
        // StatusEffectBase treats an actual non-positive duration as indefinite.
        [
            (blind > self.min_duration).then_some((Effect::Flashed, blind * self.blind_time)),
            (deaf > self.min_duration).then_some((Effect::Deafened, deaf)),
            (distance <= 10.0)
                .then_some((Effect::Blurred, blur * (self.blind_time + self.extra_blur))),
        ]
        .into_iter()
        .flatten()
    }
}

pub(crate) fn evaluate(data: &AnimationCurveData, distance: f32) -> f32 {
    AnimationCurve::new(data)
        .expect("projectile curve")
        .evaluate(distance)
}

impl Config {
    fn resolve(item: i32, raw: RawConfig, templates: &Templates) -> Option<Self> {
        let p = &raw.projectile;
        let template = templates.prefabs.get(&p.asset_id)?.clone();
        let flyby_kind = match item {
            item::SNOWBALL => Some(flyby::Kind::Snowball),
            item::COAL => Some(flyby::Kind::Coal),
            item::SPECIAL_COAL => Some(flyby::Kind::SpecialCoal),
            _ => None,
        };
        // The flyby projectiles have no `_syncTargetTime`; their flight is synced through
        // `PhysicsModuleSyncData` instead.
        let component = template.behaviours.iter().position(|b| {
            b.sync_var_index("Info").is_some()
                && (flyby_kind.is_some() || b.sync_var_index("_syncTargetTime").is_some())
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
                door_damage: curve("_doorDamageOverDistance"),
                detection_mask: p.fields["DetectionMask"].as_i64()? as u32,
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
            item::SCP018 => Blast::Scp018(scp018::Config::resolve(p)?),
            item::SCP2176 => Blast::Scp2176(scp2176::Config::resolve(p)?),
            _ if flyby_kind.is_some() => Blast::Flyby(flyby::Config::resolve(p, flyby_kind?)?),
            _ => return None,
        };
        let fuse = f64::from(field("_fuseTime").unwrap_or(0.0));
        Some(Self {
            template,
            component,
            raw,
            fuse,
            blast,
        })
    }

    pub(crate) fn ready_at(&self, begin: f64, speed_mult: f32) -> f64 {
        let mult = f64::from(speed_mult.max(1e-4));
        begin + (self.raw.throw_time / mult) * TIMING_TOLERANCE
    }

    pub(crate) fn cancel_at(&self, now: f64, speed_mult: f32) -> f64 {
        let mult = f64::from(speed_mult.max(1e-4));
        now + (self.raw.cancel_time / mult) * TIMING_TOLERANCE
    }

    pub(crate) fn pin_at(&self, begin: f64, speed_mult: f32) -> f64 {
        let mult = f64::from(speed_mult.max(1e-4));
        begin + self.raw.pin_time / mult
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
    Priming {
        serial: u16,
        item: i32,
        since: f64,
        speed_mult: f32,
    },
    Cancelling {
        serial: u16,
        until: f64,
    },
    Thrown {
        serial: u16,
        remove: f64,
    },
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
    pub(crate) active: Vec<Projectile>,
    /// Scratch reused by `Session::scp018_flyby`; taken out while damage is applied.
    pub(crate) scp018_flyby_scratch: Vec<ConnectionId>,
    /// Scratch reused by `Session::update_grenades_prepared` for `scp018_damaged` pruning.
    pub(crate) scp018_active_scratch: std::collections::HashSet<u32>,
    /// The colliders each dropped SCP-018 or SCP-2176 touched in its last physics step.
    pub(crate) dropped_touching: HashMap<u32, Vec<usize>>,
}

#[derive(Clone)]
pub(crate) struct Projectile {
    pub(crate) owner: ConnectionId,
    pub(crate) attacker: Attacker,
    pub(crate) item: i32,
    pub(crate) serial: u16,
    pub(crate) position: Vec3,
    pub(crate) net_id: u32,
    pub(crate) rotation: [f32; 4],
    pub(crate) velocity: Vec3,
    pub(crate) angular: Vec3,
    pub(crate) end: f64,
    pub(crate) simulated: f64,
    pub(crate) resting: bool,
    rapier_body: bool,
    throw_mass: Option<f32>,
    motion_sync: MotionSync,
    pub(crate) scp018: Option<scp018::ProjectileState>,
    pub(crate) scp2176: Option<scp2176::ProjectileState>,
    /// The precomputed `TrajectoryPhysics` flight of a `FlybyDetectorProjectile`.
    pub(crate) flyby: Option<flyby::ProjectileState>,
    /// The `_syncTargetTime` last written to the pickup (`TimeGrenade.TargetTime`).
    synced_end: f64,
}

impl Projectile {
    pub(crate) fn weight(&self) -> Option<f32> {
        self.throw_mass
    }
}

/// A dropped SCP-018 or SCP-2176 at the start of a physics step.
pub(crate) struct DroppedThrowable {
    pub(crate) item: i32,
    pub(crate) net_id: u32,
    pub(crate) serial: u16,
    pub(crate) weight: f32,
    /// `PreviousOwner`; nobody for one that the map placed.
    pub(crate) owner: Option<(ConnectionId, Attacker)>,
    pub(crate) motion: Motion,
    /// Goes on with the sequence of the pickup: clients ignore an older number.
    pub(crate) motion_sync: MotionSync,
    pub(crate) step_start: f64,
}

/// An event of an activated SCP-018, drained by `Grenades::update` for the session.
pub(crate) struct Scp018Event {
    pub(crate) net_id: u32,
    pub(crate) item: i32,
    pub(crate) owner: ConnectionId,
    pub(crate) attacker: Attacker,
    pub(crate) event: scp018::Event,
}

/// One frame of a flying `FlybyDetectorProjectile` sweep, drained by `Grenades::update`.
pub(crate) struct FlybyEvent {
    pub(crate) net_id: u32,
    pub(crate) item: i32,
    pub(crate) owner: ConnectionId,
    pub(crate) attacker: Attacker,
    pub(crate) event: flyby::Event,
}

/// Whose a projectile is that nobody has thrown.
fn nobody() -> (ConnectionId, Attacker) {
    let nobody = Attacker {
        net_id: 0,
        player_id: 0,
        nickname: String::new(),
        role: crate::roles::role::NONE,
        unit_name_id: 0,
    };
    (-1, nobody)
}

/// Older asset exports only support the grenade-layer fallback.
fn flight_mask(physics: &PhysicsWorld, source_layer: Option<u8>) -> u32 {
    let layers = physics.layers();
    source_layer
        .filter(|&layer| usize::from(layer) < layers.collision_matrix.len())
        .or_else(|| layers.index("Grenade"))
        .map(|layer| layers.colliding_with(layer))
        .unwrap_or(u32::MAX)
}

impl Grenades {
    /// The flyby hook of a seasonal projectile, if the item resolved to one.
    pub(crate) fn flyby_config(&self, item: i32) -> Option<flyby::Config> {
        match &self.configs.get(&item)?.blast {
            Blast::Flyby(config) => Some(config.clone()),
            _ => None,
        }
    }

    /// `_alreadyHitPlayers.Add`: whether this connection is newly touched by the projectile.
    pub(crate) fn flyby_contact(&mut self, net_id: u32, conn: ConnectionId) -> bool {
        self.active
            .iter_mut()
            .find(|p| p.net_id == net_id)
            .and_then(|p| p.flyby.as_mut())
            .is_some_and(|state| state.already_hit.insert(conn))
    }

    pub(crate) fn load(&mut self, raw: HashMap<i32, RawConfig>, templates: &Templates) -> usize {
        self.configs = raw
            .into_iter()
            .filter_map(|(item, raw)| {
                Some((item, Arc::new(Config::resolve(item, raw, templates)?)))
            })
            .collect();
        self.configs.len()
    }

    /// `ProcessCollision` of a dropped `Scp018Projectile` or `Scp2176Projectile`. Their pickup is
    /// the same object as the thrown projectile, so a collision that is hard enough activates it
    /// too. Returns whether it left the pickups.
    pub(crate) fn activate_dropped(
        &mut self,
        dropped: DroppedThrowable,
        physics: &PhysicsWorld,
    ) -> bool {
        let Some(config) = self.configs.get(&dropped.item) else {
            return false;
        };
        let activation_velocity_sqr = match &config.blast {
            Blast::Scp018(cfg) => cfg.activation_velocity_sqr,
            Blast::Scp2176(_) => scp2176::ACTIVATE_VELOCITY_SQR,
            _ => return false,
        };
        let Some(step) = physics.dynamics().map(|dynamics| dynamics.fixed_step()) else {
            return false;
        };
        let dt = step as f32;
        let motion = dropped.motion;
        let p = &config.raw.projectile;
        let mask = flight_mask(physics, p.layer);
        let incoming = add(motion.velocity, scale(GRAVITY, dt));
        let touching: Vec<usize> =
            scp018::speculative_contacts(physics, mask, motion.position, incoming, p.radius, dt)
                .into_iter()
                .map(|(instance, ..)| instance)
                .collect();
        let before = self
            .dropped_touching
            .insert(dropped.net_id, touching.clone())
            .unwrap_or_default();
        // `OnCollisionEnter` comes once per collider, in the first step of the contact, and
        // `Collision.relativeVelocity` is from before the gravity of that step.
        if touching.iter().all(|instance| before.contains(instance))
            || dot(motion.velocity, motion.velocity) < activation_velocity_sqr
        {
            return false;
        }
        let Some(handoff) = scp018::speculative_handoff(
            physics,
            mask,
            config.template.asset_id,
            motion.position,
            incoming,
            motion.angular_velocity,
            p.radius,
            dropped.weight.max(MIN_PHYSICS_WEIGHT),
            p.bounciness,
            dt,
        ) else {
            return false;
        };
        let (owner, attacker) = dropped.owner.unwrap_or_else(nobody);
        let mut scp018 = None;
        let mut scp2176 = None;
        let mut end = f64::INFINITY;
        let position = handoff.activation.position;
        let velocity = handoff.activation.velocity;
        if let Blast::Scp018(cfg) = &config.blast {
            scp018::on_bounce(
                cfg,
                scp018.get_or_insert_default(),
                motion.velocity,
                handoff.activation,
                &mut end,
                config.fuse,
                dropped.step_start,
            );
        } else if scp2176::collide(
            scp2176.get_or_insert_default(),
            motion.velocity,
            config.fuse,
            &mut end,
            dropped.step_start,
        ) {
            // It shatters in this collision, not after its fuse.
            end = dropped.step_start;
        }
        self.active.push(Projectile {
            owner,
            attacker,
            item: dropped.item,
            serial: dropped.serial,
            position,
            net_id: dropped.net_id,
            rotation: motion.rotation,
            velocity,
            angular: handoff.spin,
            end,
            simulated: dropped.step_start + step,
            resting: false,
            rapier_body: false,
            throw_mass: Some(dropped.weight),
            motion_sync: dropped.motion_sync,
            scp018,
            scp2176,
            flyby: None,
            synced_end: 0.0,
        });
        true
    }

    /// A dropped `Scp018Projectile` or `Scp2176Projectile` that starts to count down where it is.
    pub(crate) fn start_dropped(&mut self, dropped: DroppedThrowable, end: f64) -> bool {
        let (scp018, scp2176) = match self.configs.get(&dropped.item).map(|c| &c.blast) {
            Some(Blast::Scp018(_)) => (Some(scp018::ProjectileState::default()), None),
            Some(Blast::Scp2176(_)) => (None, Some(scp2176::ProjectileState::default())),
            _ => return false,
        };
        let (owner, attacker) = dropped.owner.unwrap_or_else(nobody);
        self.active.push(Projectile {
            owner,
            attacker,
            item: dropped.item,
            serial: dropped.serial,
            position: dropped.motion.position,
            net_id: dropped.net_id,
            rotation: dropped.motion.rotation,
            velocity: dropped.motion.velocity,
            angular: dropped.motion.angular_velocity,
            end,
            simulated: dropped.step_start,
            resting: false,
            rapier_body: false,
            throw_mass: Some(dropped.weight),
            motion_sync: dropped.motion_sync,
            scp018,
            scp2176,
            flyby: None,
            synced_end: 0.0,
        });
        true
    }

    /// The closest projectile along the unit `direction` that moves without a rigid body.
    pub(crate) fn raycast(
        &self,
        origin: Vec3,
        direction: Vec3,
        max: f32,
        mask: u32,
    ) -> Option<(u32, f32, Vec3)> {
        self.active
            .iter()
            .filter(|p| !p.rapier_body)
            .filter_map(|p| {
                let raw = &self.configs.get(&p.item)?.raw.projectile;
                let is_on_layer = raw.layer.is_none_or(|layer| mask >> layer & 1 != 0);
                let to_center = crate::geometry::sub(p.position, origin);
                let along = dot(to_center, direction);
                let depth = raw.radius * raw.radius - (dot(to_center, to_center) - along * along);
                let distance = along - depth.max(0.0).sqrt();
                let at = add(origin, scale(direction, distance));
                let normal = crate::geometry::normalized(crate::geometry::sub(at, p.position));
                (is_on_layer && depth >= 0.0 && (0.0..=max).contains(&distance))
                    .then_some((p.net_id, distance, normal))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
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
        cooked: bool,
        physics: Option<&mut PhysicsWorld>,
    ) -> bool {
        let Some(config) = self.configs.get(&item) else {
            return false;
        };
        let pickup = SpawnedPickup {
            item_type: item,
            position,
            rotation,
            weight,
            // These throwable prefabs have `ThrowableItem._repickupable` disabled.
            locked: true,
            source: PickupSource::Spawnpoint(String::new()),
            deferred: None,
        };
        let (end, scp018_state, scp2176_state, flyby_state) = match &config.blast {
            Blast::Scp018(_) => (
                now + config.fuse,
                Some(scp018::ProjectileState::default()),
                None,
                None,
            ),
            Blast::Scp2176(_) => (
                now + config.fuse,
                None,
                Some(scp2176::ProjectileState::default()),
                None,
            ),
            Blast::Flyby(cfg) => {
                // `TrajectoryPhysics.ServerSetup`: the whole flight is resolved at the throw.
                let (end_position, duration, vertical) = match physics.as_deref() {
                    Some(world) => flyby::flight(
                        world,
                        cfg.collision_mask
                            .unwrap_or_else(|| flight_mask(world, None)),
                        position,
                        velocity,
                        cfg.radius,
                        waypoints,
                    ),
                    // Without a static world there is nothing to cast against; keep the pickup
                    // alive for a second so the sweep still runs.
                    None => (add(position, scale(velocity, 1.0)), 1.0, velocity[1]),
                };
                let state = flyby::ProjectileState::new(
                    cfg,
                    position,
                    end_position,
                    now,
                    now + duration,
                    vertical,
                    cooked,
                );
                (now + duration, None, None, Some(state))
            }
            _ => (now + config.fuse, None, None, None),
        };
        let mut projectile = Projectile {
            owner,
            attacker,
            item,
            serial,
            position,
            net_id: 0,
            rotation,
            velocity,
            angular,
            end,
            simulated: now,
            resting: false,
            rapier_body: false,
            throw_mass: weight,
            motion_sync: MotionSync::after_spawn(),
            scp018: scp018_state,
            scp2176: scp2176_state,
            flyby: flyby_state,
            synced_end: 0.0,
        };
        let Ok(mut object) =
            instantiate_pickup(schema, &config.template, &pickup, serial, waypoints)
        else {
            return false;
        };
        let component = config.component as usize;
        // `ThrowableItem.ServerThrow` spawns the prefab before calling `ServerActivate`.
        // Keep the native unset fuse in the spawn, then publish the deadline as a SyncVar delta.
        let script = &config.template.behaviours[component].script;
        if projectile.flyby.is_none()
            && set_sync_var(
                schema,
                &config.template,
                &mut object,
                script,
                "_syncTargetTime",
                json!(0.0),
            )
            .is_err()
        {
            return false;
        }
        if let Some(flight) = &projectile.flyby {
            let list = &mut object.components[component].state_mut().lists[0];
            list.reset_bytes(&flyby::sync_data(flight, waypoints));
        } else if waypoints.relative(position).out_of_range {
            return false;
        }
        projectile.net_id = world.spawn(server, object, None, now);
        let motion = waypoints.spawn_motion(projectile.motion());
        if matches!(config.blast, Blast::He(_) | Blast::Flash(_))
            && let Some(dynamics) = physics.and_then(PhysicsWorld::dynamics_mut)
            && dynamics.spawn_thrown_projectile(
                projectile.net_id,
                config.template.asset_id,
                motion,
                weight.unwrap_or_default().max(MIN_PHYSICS_WEIGHT),
            )
        {
            projectile.rapier_body = true;
        }
        if projectile.flyby.is_none()
            && end.is_finite()
            && let Some(object) = world.get_mut(projectile.net_id)
            && set_sync_var(
                schema,
                &config.template,
                object,
                script,
                "_syncTargetTime",
                json!(end),
            )
            .is_ok()
        {
            projectile.synced_end = end;
        }
        if sl_physics::dynamics::traced_item() == Some(projectile.net_id) {
            eprintln!(
                "grenade trace spawn id={} time={now:.6} fuse={end:.6} rapier={} motion={motion:?}",
                projectile.net_id, projectile.rapier_body
            );
        }
        self.active.push(projectile);
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn update(
        &mut self,
        mut physics: Option<&mut PhysicsWorld>,
        schema: &Schema,
        waypoints: &Waypoints,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        simulation_scale: f32,
    ) -> (
        Vec<(Projectile, RelativePosition)>,
        Vec<Scp018Event>,
        Vec<FlybyEvent>,
    ) {
        let mut explosions = Vec::new();
        let mut scp_events = Vec::new();
        let mut flyby_events = Vec::new();
        self.active.retain_mut(|p| {
            let config = &self.configs[&p.item];
            let trace = sl_physics::dynamics::traced_item() == Some(p.net_id);
            if p.flyby.is_some() {
                return update_flyby(
                    p,
                    config,
                    waypoints,
                    world,
                    server,
                    now,
                    simulation_scale,
                    &mut flyby_events,
                );
            }
            let dynamics = physics.as_deref_mut().and_then(PhysicsWorld::dynamics_mut);
            let force_explode = if p.rapier_body {
                let Some(motion) = dynamics.as_deref().and_then(|d| d.motion(p.net_id)) else {
                    if trace {
                        eprintln!("grenade trace remove id={} time={now:.6} cause=missing_body", p.net_id);
                    }
                    world.destroy(server, p.net_id, now);
                    return false;
                };
                p.position = motion.position;
                p.rotation = motion.rotation;
                p.velocity = motion.velocity;
                p.angular = motion.angular_velocity;
                p.resting = motion.sleeping;
                false
            } else if p.scp018.as_ref().is_some_and(|s| s.activated_at.is_some()) {
                false
            } else {
                let mask = physics.as_deref().map_or(u32::MAX, |world| {
                    flight_mask(world, config.raw.projectile.layer)
                });
                p.simulate(
                    config,
                    physics.as_deref(),
                    mask,
                    now.min(p.end),
                    simulation_scale,
                )
            };
            if let (Blast::Scp018(cfg), Some(state)) = (&config.blast, p.scp018.as_mut()) {
                // `Scp018Physics` builds its detection mask from the projectile root layer.
                let mask = physics.as_deref().map_or(u32::MAX, |world| {
                    flight_mask(world, config.raw.projectile.root_layer)
                });
                // `ProcessCollision` sends the sound before `SetupModule` can publish bounce data.
                for speed_squared in state.bounce_sounds.drain(..) {
                    world.send_rpc(
                        server,
                        scp018::bounce_rpc(p.net_id, config.component, speed_squared),
                        true,
                        RELIABLE,
                        now,
                    );
                }
                // `SetupModule` creates `Scp018Physics`, whose constructor precomputes the first
                // bounce and whose server update keeps sending the following ones.
                if state.prediction.is_none()
                    && let Some(activation) = state.activation.take()
                    && let Some(activation_time) = state.activated_at
                    && let Some(physics) = physics.as_deref()
                {
                    state.prediction = Some(scp018::Prediction::new(
                        cfg,
                        activation,
                        activation_time,
                        waypoints,
                        physics,
                        mask,
                    ));
                }
                if let Some(prediction) = state.prediction.as_mut()
                    && let Some(physics) = physics.as_deref()
                {
                    prediction.advance(
                        cfg,
                        physics,
                        mask,
                        waypoints,
                        world,
                        server,
                        p.net_id,
                        config.component,
                        now,
                    );
                    // The rigidbody is kinematic after `SetupModule`: both the server and the
                    // client read the transform from `Scp018Physics.Position`. Integrating with
                    // the standard solver as well made the ball drift away from its own RPCs.
                    let (position, bounce) = prediction.position(waypoints, now);
                    p.position = position;
                    if let Some((speed, point)) = bounce {
                        // `Scp018Physics.Position` calls `RegisterBounce` once per frame in
                        // which the queue advanced; it sets `_lastVelocity` before the damage.
                        state.last_velocity = speed;
                        state.events.push(scp018::Event::Bounce {
                            position: point,
                            damage: cfg.damage_at(speed),
                        });
                    }
                    if let Some(velocity) =
                        state.update_flyby(cfg, position, waypoints, now, simulation_scale)
                    {
                        p.velocity = velocity;
                    }
                }
            }
            let custom_physics = p.scp018.as_ref().is_some_and(|s| s.prediction.is_some());
            if let (Blast::Scp2176(cfg), Some(st)) = (&config.blast, &mut p.scp2176) {
                scp2176::sync_after_step(
                    cfg,
                    st,
                    p.net_id,
                    config.component,
                    &config.template,
                    schema,
                    world,
                    server,
                    now,
                );
            }
            if p.end.is_finite() && p.end != p.synced_end {
                // `TimeGrenade.Network_syncTargetTime`: SCP-018 / SCP-2176 set it when they
                // activate, unlike the HE and flash grenades whose fuse never changes.
                if let Some(object) = world.get_mut(p.net_id) {
                    let script = &config.template.behaviours[config.component as usize].script;
                    let _ = set_sync_var(
                        schema,
                        &config.template,
                        object,
                        script,
                        "_syncTargetTime",
                        json!(p.end),
                    );
                }
                p.synced_end = p.end;
            }
            if p.scp018.as_ref().is_some_and(|s| !s.events.is_empty()) {
                let attacker = p.attacker.clone();
                let events = std::mem::take(&mut p.scp018.as_mut().unwrap().events);
                for event in events {
                    scp_events.push(Scp018Event {
                        net_id: p.net_id,
                        item: p.item,
                        owner: p.owner,
                        attacker: attacker.clone(),
                        event,
                    });
                }
            }
            let (motion, relative) = if p.rapier_body {
                waypoints.project_physics(p.motion())
            } else {
                (p.motion(), waypoints.relative(p.position))
            };
            let out_of_range = relative.out_of_range;
            let despawned = world.get(p.net_id).is_none();
            let detonated = force_explode || now >= p.end;
            if out_of_range || despawned || detonated {
                if trace {
                    eprintln!("grenade trace exit id={} time={now:.6} fuse={:.6} out_of_range={out_of_range} despawned={despawned} detonated={detonated} relative={relative:?} position={:?}", p.net_id, p.end, motion.position);
                }
                if p.rapier_body
                    && let Some(dynamics) =
                        physics.as_deref_mut().and_then(PhysicsWorld::dynamics_mut)
                {
                    dynamics.remove(p.net_id);
                }
                if out_of_range {
                    world.destroy(server, p.net_id, now);
                } else if !despawned {
                    let mut explosion = p.clone();
                    explosion.position = motion.position;
                    explosions.push((explosion, relative));
                }
                return false;
            }
            if let Some(object) = world.get_mut(p.net_id) {
                object.position = motion.position;
                object.rotation = motion.rotation;
            }
            // After activation SCP-018's overriding RPC already carries custom bounce points.
            if !custom_physics {
                let is_scp018 = p.scp018.is_some();
                let rpc = if is_scp018 { scp018::RPC_PHYSICS } else { PHYSICS_RPC };
                if let Some(delivery) = p.motion_sync.observe_with_freeze_policy(motion, now, is_scp018) {
                    let mut snapshot = NetworkWriter::new();
                    write_relative_motion(
                        &mut snapshot,
                        p.motion_sync.next_sequence(),
                        motion,
                        delivery.frozen,
                        waypoints,
                        relative,
                    );
                    publish_motion(
                        world,
                        server,
                        p.net_id,
                        config.component,
                        rpc,
                        snapshot.as_bytes(),
                        delivery.snapshot_only,
                        now,
                    );
                }
            }
            true
        });
        (explosions, scp_events, flyby_events)
    }
}

/// `SingleTrajectoryProjectile.Update` + `TrajectoryPhysics.UpdateTrajectory` for one frame.
#[allow(clippy::too_many_arguments)]
fn update_flyby(
    projectile: &mut Projectile,
    config: &Config,
    waypoints: &Waypoints,
    world: &mut World,
    server: &mut MirrorServer,
    now: f64,
    simulation_scale: f32,
    events: &mut Vec<FlybyEvent>,
) -> bool {
    let Blast::Flyby(cfg) = &config.blast else {
        return false;
    };
    // `Time.deltaTime` follows the idle slowdown; the trajectory itself is driven by network
    // time, like `TrajectoryPhysics`.
    let dt = (now - projectile.simulated) as f32 * simulation_scale;
    projectile.simulated = now;
    let flight = projectile.flyby.as_mut().unwrap();
    // `FlybyDetectorProjectile.Update` decrements `_selfDamageDelay` after the
    // `AlreadyCollided` early return, then sweeps.
    if !flight.reached(now) {
        flight.self_damage -= dt;
    }
    if let Some(event) = flight.advance(now) {
        events.push(FlybyEvent {
            net_id: projectile.net_id,
            item: projectile.item,
            owner: projectile.owner,
            attacker: projectile.attacker.clone(),
            event,
        });
    }
    let reached = flight.reached(now);
    let position = if reached { flight.end } else { flight.previous };
    let destroy_at = flight.end_time + cfg.destroy_time;
    projectile.position = position;
    if let Some(object) = world.get_mut(projectile.net_id) {
        object.position = position;
    }
    if world.get(projectile.net_id).is_none() {
        return false;
    }
    if waypoints.relative(position).out_of_range || (reached && now >= destroy_at) {
        world.destroy(server, projectile.net_id, now);
        return false;
    }
    true
}

impl Projectile {
    pub(crate) fn explosion_message(&self, relative: RelativePosition) -> Vec<u8> {
        let mut w = NetworkWriter::new();
        w.write_u8(self.item as u8);
        relative.write(&mut w);
        pack(message_id(EXPLOSION), w.as_bytes())
    }

    pub(crate) fn destroy(&self, world: &mut World, server: &mut MirrorServer, now: f64) {
        world.destroy(server, self.net_id, now);
    }

    fn motion(&self) -> Motion {
        Motion {
            position: self.position,
            rotation: self.rotation,
            velocity: self.velocity,
            angular_velocity: self.angular,
            sleeping: self.resting,
        }
    }

    fn simulate(
        &mut self,
        config: &Config,
        physics: Option<&PhysicsWorld>,
        mask: u32,
        end: f64,
        simulation_scale: f32,
    ) -> bool {
        let p = &config.raw.projectile;
        let step = physics
            .and_then(PhysicsWorld::dynamics)
            .map_or(PHYSICS_STEP, sl_physics::dynamics::Dynamics::fixed_step);
        // Use the same fixed-step clock tolerance as Rapier. At normal network timestamps,
        // adding f64::EPSILON to `end` can round away and skip an exactly due step.
        let clock_tolerance = step * 1e-6;
        while !self.resting && self.simulated + step <= end + clock_tolerance {
            let step_start = self.simulated;
            self.simulated += step;
            let dt = step as f32 * simulation_scale;
            let from = self.position;
            // `Collision.relativeVelocity`, from before the gravity of this step.
            let approach = self.velocity;
            self.velocity = scale(
                add(self.velocity, scale(GRAVITY, dt)),
                (1.0 - p.linear_damping * dt).max(0.0),
            );
            let travel = scale(self.velocity, dt);
            let distance = length(travel);
            // `Collision.relativeVelocity` before the integrator's own response.
            let incoming = self.velocity;
            if let (Blast::Scp018(cfg), Some(state)) = (&config.blast, &mut self.scp018)
                && state.activated_at.is_none()
                && dot(approach, approach) >= cfg.activation_velocity_sqr
                && let Some(world) = physics
                && let Some(mass) = self
                    .throw_mass
                    .filter(|mass| mass.is_finite() && *mass > 0.0)
                && let Some(handoff) = scp018::speculative_handoff(
                    world,
                    mask,
                    config.template.asset_id,
                    from,
                    incoming,
                    self.angular,
                    p.radius,
                    mass,
                    p.bounciness,
                    dt,
                )
            {
                self.position = handoff.activation.position;
                self.velocity = handoff.activation.velocity;
                self.angular = handoff.spin;
                let [x, y, z] = scale(handoff.pose_spin, dt / 2.0);
                self.rotation = normalize_quaternion(multiply([x, y, z, 1.0], self.rotation));
                scp018::on_bounce(
                    cfg,
                    state,
                    approach,
                    handoff.activation,
                    &mut self.end,
                    config.fuse,
                    step_start,
                );
                // `Scp018Physics` owns the ball now; this solver has no part in its flight.
                break;
            }
            let hit = physics.and_then(|world| {
                world.sphere_cast(
                    self.position,
                    p.radius,
                    travel,
                    distance,
                    Filter::solid(mask),
                )
            });
            if let Some(hit) = hit {
                let contact = add(from, scale(travel, hit.distance / distance));
                self.position = add(contact, scale(hit.normal, CONTACT_MARGIN));
                let normal_speed = dot(self.velocity, hit.normal).min(0.0);
                let normal_velocity = scale(hit.normal, normal_speed);
                let tangent = sub(self.velocity, normal_velocity);
                let restitution = physics
                    .and_then(|world| {
                        world.pickup_restitution_at(
                            config.template.asset_id,
                            hit.instance,
                            -normal_speed,
                        )
                    })
                    .unwrap_or(p.bounciness);
                self.velocity = sub(
                    scale(tangent, 1.0 - p.dynamic_friction),
                    scale(normal_velocity, restitution),
                );
                if hit.normal[1] > 0.5 && length(self.velocity) < 0.4 {
                    self.velocity = [0.0; 3];
                    self.angular = [0.0; 3];
                    self.resting = true;
                }
                match (&config.blast, &mut self.scp018, &mut self.scp2176) {
                    (Blast::Scp018(cfg), Some(st), _) => {
                        let mut activation_velocity =
                            sub(tangent, scale(normal_velocity, restitution));
                        let mut spec_pos = scp018::speculative_position(
                            from,
                            activation_velocity,
                            hit.point,
                            hit.normal,
                            p.radius,
                            dt,
                            restitution > 0.0,
                        );
                        if let Some(world) = physics
                            && let Some(settings) =
                                world.dynamics().and_then(|d| d.contact_settings())
                            && let Some(mass) = self
                                .throw_mass
                                .filter(|mass| mass.is_finite() && *mass > 0.0)
                        {
                            // PhysX generates a speculative contact for every pair within
                            // this step's travel; the island solver resolves them in actor
                            // order (facility generation order here). A single nearest-hit
                            // reflection loses the second contact's normal/friction response
                            // (e.g. the PrisonChamber mesh behind the poster: the native
                            // outgoing velocity carries the chamber normal's tiny lateral
                            // component, and its reflection pre-empts the poster's).
                            let mut contacts = world.sphere_cast_all(
                                from,
                                p.radius,
                                travel,
                                distance,
                                Filter::solid(mask),
                            );
                            contacts.sort_by_key(|h| h.instance);
                            contacts.dedup_by_key(|h| h.instance);
                            let mut velocity = incoming;
                            let mut spin = self.angular;
                            let mut positional = None;
                            let mut applied = false;
                            for contact in &contacts {
                                let anchor = match world.instance(contact.instance).map(|i| i.shape)
                                {
                                    Some(sl_physics::Shape::Box) => {
                                        Some(scp018::FrictionAnchor::Box)
                                    }
                                    Some(sl_physics::Shape::Mesh(_)) => {
                                        Some(scp018::FrictionAnchor::Mesh)
                                    }
                                    _ => None,
                                };
                                let Some(anchor) = anchor else {
                                    continue;
                                };
                                // Mesh contact normals are generated in local space by
                                // PhysX; the world-space sweep normal loses the ~1e-6
                                // lateral components that produce the native lateral
                                // velocity at handoff.
                                let contact_normal = if distance > 0.0 {
                                    let impact_center =
                                        add(from, scale(travel, contact.distance / distance));
                                    world
                                        .mesh_contact_normal(contact.instance, impact_center)
                                        .unwrap_or(contact.normal)
                                } else {
                                    contact.normal
                                };
                                let closing = -dot(incoming, contact_normal);
                                let restitution_c = world
                                    .pickup_restitution_at(
                                        config.template.asset_id,
                                        contact.instance,
                                        closing.max(0.0),
                                    )
                                    .unwrap_or(p.bounciness);
                                let solved = world
                                    .sphere_contact_at(
                                        contact.instance,
                                        from,
                                        p.radius + scp018::FRICTION_OFFSET_THRESHOLD,
                                    )
                                    .and_then(|(point, normal)| {
                                        world
                                            .pickup_friction_at(
                                                config.template.asset_id,
                                                contact.instance,
                                            )
                                            .map(|friction| (point, normal, friction))
                                    })
                                    .and_then(|(point, normal, friction)| {
                                        scp018::speculative_contact_friction(
                                            velocity,
                                            spin,
                                            from,
                                            point,
                                            normal,
                                            p.radius,
                                            mass,
                                            restitution_c,
                                            dt,
                                            friction,
                                            settings,
                                            anchor,
                                        )
                                    });
                                if let Some([(pos_vel, pos_spin), (vel, spin2)]) = solved {
                                    velocity = vel;
                                    spin = spin2;
                                    positional = Some((pos_vel, pos_spin));
                                    applied = true;
                                } else {
                                    let vn = dot(velocity, contact_normal);
                                    if vn < 0.0 {
                                        velocity = sub(
                                            velocity,
                                            scale(contact_normal, (1.0 + restitution_c) * vn),
                                        );
                                        applied = true;
                                    }
                                }
                            }
                            if applied {
                                activation_velocity = velocity;
                                self.velocity = velocity;
                                self.angular = spin;
                                if let Some((pos_vel, pos_spin)) = positional {
                                    spec_pos = add(from, scale(pos_vel, dt));
                                    self.position = spec_pos;
                                    let half_step_spin = scale(pos_spin, dt / 2.0);
                                    let [x, y, z] = half_step_spin;
                                    self.rotation = normalize_quaternion(multiply(
                                        [x, y, z, 1.0],
                                        self.rotation,
                                    ));
                                } else {
                                    spec_pos = scp018::speculative_position(
                                        from,
                                        activation_velocity,
                                        hit.point,
                                        hit.normal,
                                        p.radius,
                                        dt,
                                        restitution > 0.0,
                                    );
                                }
                            }
                        }
                        #[cfg(test)]
                        if std::env::var_os("SLRUSTED_TRACE_NATIVE_018").is_some()
                            && st.activated_at.is_none()
                        {
                            eprintln!(
                                "handoff rust t={step_start:.6} from={from:?} hit_point={:?} hit_normal={:?} hit_dist={} p_radius={} restitution={} spec_pos={spec_pos:?} act_vel={activation_velocity:?}",
                                hit.point, hit.normal, hit.distance, p.radius, restitution
                            );
                        }
                        scp018::on_bounce(
                            cfg,
                            st,
                            approach,
                            scp018::Activation {
                                position: spec_pos,
                                velocity: activation_velocity,
                            },
                            &mut self.end,
                            config.fuse,
                            step_start,
                        );
                    }
                    (Blast::Scp2176(cfg), _, Some(st)) => {
                        if scp2176::on_bounce(
                            cfg,
                            st,
                            incoming,
                            config.fuse,
                            &mut self.position,
                            &mut self.velocity,
                            &mut self.end,
                            &mut self.resting,
                            &hit,
                            self.simulated,
                        ) {
                            return true;
                        }
                    }
                    _ => {}
                }
                // `ProcessCollision` replaced the module with `Scp018Physics`; the rest of this
                // frame and every later frame come from the predicted queue, not this solver.
                if matches!(&config.blast, Blast::Scp018(_))
                    && self
                        .scp018
                        .as_ref()
                        .is_some_and(|s| s.activated_at.is_some())
                {
                    break;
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
        false
    }
}
