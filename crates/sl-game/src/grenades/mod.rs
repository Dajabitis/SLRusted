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
use sl_net::{ConnectionId, MirrorServer, world::World};
use sl_physics::PhysicsWorld;
use sl_physics::dynamics::Motion;
use sl_proto::{ObjectTemplate, Schema, Templates};

use crate::damage::Attacker;
use crate::effects::Effect;
use crate::geometry::{Vec3, add, dot, length, multiply, normalize_quaternion, rotate, scale, sub};
use crate::inventory::item;
use crate::objects::set_sync_var;
use crate::pickups::{
    MIN_PHYSICS_WEIGHT, MotionSync, PHYSICS_SYNC_INTERVAL, instantiate_pickup, publish_motion,
    write_motion, write_relative_motion,
};
use crate::waypoints::{RelativePosition, Waypoints};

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
}

#[derive(Clone)]
pub(crate) struct Projectile {
    pub(crate) owner: ConnectionId,
    pub(crate) attacker: Attacker,
    pub(crate) item: i32,
    #[allow(dead_code)]
    pub(crate) serial: u16,
    pub(crate) position: Vec3,
    pub(crate) net_id: u32,
    pub(crate) rotation: [f32; 4],
    pub(crate) velocity: Vec3,
    pub(crate) angular: Vec3,
    pub(crate) end: f64,
    pub(crate) simulated: f64,
    pub(crate) next_sync: f64,
    pub(crate) sequence: u8,
    pub(crate) resting: bool,
    motion_sync: Option<MotionSync>,
    pub(crate) scp018: Option<scp018::ProjectileState>,
    pub(crate) scp2176: Option<scp2176::ProjectileState>,
    /// The precomputed `TrajectoryPhysics` flight of a `FlybyDetectorProjectile`.
    pub(crate) flyby: Option<flyby::ProjectileState>,
    /// The `_syncTargetTime` last written to the pickup (`TimeGrenade.TargetTime`).
    synced_end: f64,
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

/// The layers a thrown projectile flies through: `Grenade`'s collision matrix row.
pub(crate) fn flight_mask(physics: &PhysicsWorld) -> u32 {
    physics
        .layers()
        .index("Grenade")
        .map(|i| physics.layers().colliding_with(i))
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
        let locked = !matches!(config.blast, Blast::Scp2176(_));
        let pickup = SpawnedPickup {
            item_type: item,
            position,
            rotation,
            weight,
            locked,
            source: PickupSource::Spawnpoint(String::new()),
            deferred: None,
        };
        let (end, scp018_state, scp2176_state, flyby_state) = match &config.blast {
            Blast::Scp018(cfg) => (
                cfg.initial_end(now, config.fuse),
                Some(scp018::ProjectileState::default()),
                None,
                None,
            ),
            Blast::Scp2176(cfg) => (
                cfg.initial_end(now, config.fuse),
                None,
                Some(scp2176::ProjectileState::default()),
                None,
            ),
            Blast::Flyby(cfg) => {
                // `TrajectoryPhysics.ServerSetup`: the whole flight is resolved at the throw.
                let (end_position, duration, vertical) = match physics.as_deref() {
                    Some(world) => flyby::flight(
                        world,
                        flight_mask(world),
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
            next_sync: now + PHYSICS_SYNC_INTERVAL,
            sequence: 0,
            resting: false,
            motion_sync: None,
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
        let sync_end = if end.is_finite() { end } else { 0.0 };
        projectile.synced_end = sync_end;
        // `TimeGrenade.Network_syncTargetTime` only exists on the timed grenades; the flyby
        // projectiles sync their whole flight through `PhysicsModuleSyncData` instead.
        if projectile.flyby.is_none()
            && set_sync_var(
                schema,
                &config.template,
                &mut object,
                &config.template.behaviours[component].script,
                "_syncTargetTime",
                json!(sync_end),
            )
            .is_err()
        {
            return false;
        }
        let bytes = match &projectile.flyby {
            Some(flight) => Some(flyby::sync_data(flight, waypoints)),
            None => projectile.snapshot(waypoints),
        };
        let Some(bytes) = bytes else {
            return false;
        };
        let state = object.components[component].state_mut();
        let Some(list) = state.lists.first_mut() else {
            return false;
        };
        list.reset_bytes(&bytes);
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
            projectile.motion_sync = Some(MotionSync::after_spawn(now));
        }
        if sl_physics::dynamics::traced_item() == Some(projectile.net_id) {
            eprintln!(
                "grenade trace spawn id={} time={now:.6} fuse={end:.6} rapier={} motion={motion:?}",
                projectile.net_id,
                projectile.motion_sync.is_some()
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
        let flight_mask = physics.as_deref().map(flight_mask).unwrap_or(u32::MAX);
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
            let force_explode = if p.motion_sync.is_some() {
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
            } else {
                p.simulate(
                    config,
                    physics.as_deref(),
                    flight_mask,
                    now.min(p.end),
                    simulation_scale,
                )
            };
            if let (Blast::Scp018(cfg), Some(state)) = (&config.blast, p.scp018.as_mut()) {
                // `SetupModule` creates `Scp018Physics`, whose constructor precomputes the first
                // bounce and whose server update keeps sending the following ones.
                if state.prediction.is_none()
                    && let Some(activation) = state.activation.take()
                    && let Some(physics) = physics.as_deref()
                {
                    state.prediction = Some(scp018::Prediction::new(
                        cfg,
                        config.raw.projectile.radius,
                        activation,
                        now,
                        waypoints,
                        physics,
                        flight_mask,
                    ));
                    // `Update` seeds `_prevFlybyPos` and returns without sweeping on the first
                    // frame after the module replacement.
                    state.flyby_position = None;
                    state.flyby_time = now;
                }
                if let Some(prediction) = state.prediction.as_mut()
                    && let Some(physics) = physics.as_deref()
                {
                    prediction.advance(
                        cfg,
                        config.raw.projectile.radius,
                        physics,
                        flight_mask,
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
                    let previous = state.flyby_position;
                    let elapsed = now - state.flyby_time;
                    let velocity = match previous {
                        Some(from) if elapsed > 0.0 => {
                            scale(sub(position, from), (1.0 / elapsed) as f32)
                        }
                        // `RecreatedVelocity` on the setup frame: keep the seeded rigidbody
                        // velocity instead of dividing by a zero or frame-sized delta.
                        _ => p.velocity,
                    };
                    state.flyby_position = Some(position);
                    state.flyby_time = now;
                    p.position = position;
                    p.velocity = velocity;
                    if let Some((speed, point)) = bounce {
                        // `Scp018Physics.Position` calls `RegisterBounce` once per frame in
                        // which the queue advanced; it sets `_lastVelocity` before the damage.
                        state.last_velocity = speed;
                        state.events.push(scp018::Event::Bounce {
                            position: point,
                            damage: cfg.damage_at(speed),
                        });
                    }
                    if let Some(from) = previous
                        && elapsed > 0.0
                        && length(sub(position, from)) > f32::EPSILON
                    {
                        state.events.push(scp018::Event::Flyby {
                            from,
                            to: position,
                            velocity,
                            damage: cfg.damage_at(state.last_velocity),
                            ignore_ff: now
                                > state.activated_at.unwrap_or(now) + cfg.friendly_fire_time,
                        });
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
            let (motion, relative) = if p.motion_sync.is_some() {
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
                if p.motion_sync.is_some()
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
            if let Some(sync) = p.motion_sync.as_mut() {
                if let Some(object) = world.get_mut(p.net_id) {
                    object.position = motion.position;
                    object.rotation = motion.rotation;
                }
                if let Some(delivery) = sync.observe(motion, now) {
                    let mut snapshot = NetworkWriter::new();
                    write_relative_motion(
                        &mut snapshot,
                        sync.next_sequence(),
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
                        snapshot.as_bytes(),
                        delivery.snapshot_only,
                        now,
                    );
                }
            } else if custom_physics {
                // The overridden RPC carries `Scp018Physics.BounceData`, not the rigidbody
                // snapshot the base `ItemPickupBase` RPC expects.
                if let Some(object) = world.get_mut(p.net_id) {
                    object.position = p.position;
                    object.rotation = p.rotation;
                }
            } else if now >= p.next_sync {
                p.next_sync = now + PHYSICS_SYNC_INTERVAL;
                if let Some(bytes) = p.snapshot(waypoints) {
                    if let Some(object) = world.get_mut(p.net_id) {
                        object.position = p.position;
                        object.rotation = p.rotation;
                    }
                    publish_motion(
                        world,
                        server,
                        p.net_id,
                        config.component,
                        &bytes,
                        false,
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

    pub(crate) fn snapshot(&mut self, waypoints: &Waypoints) -> Option<Vec<u8>> {
        let mut w = NetworkWriter::new();
        if !write_motion(
            &mut w,
            self.sequence,
            self.motion(),
            self.resting,
            waypoints,
        ) {
            return None;
        }
        self.sequence = self.sequence.wrapping_add(1);
        Some(w.into_bytes())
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
        while !self.resting && self.simulated + PHYSICS_STEP <= end + f64::EPSILON {
            self.simulated += PHYSICS_STEP;
            let dt = PHYSICS_STEP as f32 * simulation_scale;
            let from = self.position;
            self.velocity = scale(
                add(self.velocity, scale(GRAVITY, dt)),
                (1.0 - p.linear_damping * dt).max(0.0),
            );
            let travel = scale(self.velocity, dt);
            let distance = length(travel);
            // `Collision.relativeVelocity` before the integrator's own response.
            let incoming = self.velocity;
            let hit = physics.and_then(|world| {
                world.sphere_cast(self.position, p.radius.max(0.05), travel, distance, mask)
            });
            if let Some(hit) = hit {
                let contact = add(from, scale(travel, hit.distance / distance));
                self.emit_scp018_flyby(config, from, contact, dt);
                self.position = add(contact, scale(hit.normal, CONTACT_MARGIN));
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
                match (&config.blast, &mut self.scp018, &mut self.scp2176) {
                    (Blast::Scp018(cfg), Some(st), _) => {
                        if scp018::on_bounce(
                            cfg,
                            st,
                            incoming,
                            &mut self.position,
                            &mut self.velocity,
                            &mut self.end,
                            &mut self.resting,
                            &hit,
                            config.fuse,
                            self.simulated,
                        ) {
                            return true;
                        }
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
                self.emit_scp018_flyby(config, from, self.position, dt);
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

    /// `Scp018Projectile.Update`'s flyby capsule, once per physics step.
    fn emit_scp018_flyby(&mut self, config: &Config, from: Vec3, to: Vec3, dt: f32) {
        if dt <= 0.0 {
            return;
        }
        let (Blast::Scp018(cfg), Some(state)) = (&config.blast, &mut self.scp018) else {
            return;
        };
        let Some(activated_at) = state.activated_at else {
            return;
        };
        let delta = sub(to, from);
        if length(delta) <= f32::EPSILON {
            return;
        }
        state.events.push(scp018::Event::Flyby {
            from,
            to,
            velocity: scale(delta, 1.0 / dt),
            damage: cfg.damage_at(state.last_velocity),
            ignore_ff: self.simulated > activated_at + cfg.friendly_fire_time,
        });
    }
}
