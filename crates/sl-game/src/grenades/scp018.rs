//! SCP-018 superball projectile config and bounce state (`Scp018Projectile`).
//!
//! Before the first hard enough bounce the ball is a standard pickup with the extracted
//! `bounciness` and friction. On a collision whose incoming speed squared reaches
//! `_activationVelocitySqr` the original replaces the pickup physics with `Scp018Physics`: the
//! ball keeps bouncing with `_onBounceVelocityAddition` up to `_maximumVelocity`, damages players
//! it flies through, breaks windows and doors it bounces against and detonates `_fuseTime`
//! seconds after the activation.

use std::collections::VecDeque;

use mirror_proto::{NetworkWriter, RemoteCall, function_hash};
use rand::Rng;
use sl_mapgen::curve::AnimationCurve;
use sl_mapgen::data::AnimationCurveData;
use sl_net::server::RELIABLE;
use sl_net::{MirrorServer, world::World};
use sl_physics::{Filter, PhysicsWorld};

use crate::geometry::{Vec3, add, dot, length, scale, sub};
use crate::waypoints::{RelativePosition, Waypoints};

use super::{GRAVITY, RawProjectile};

/// `Scp018Projectile.RpcPlayBounce` and its override of `SendPhysicsModuleRpc`. The 16-bit
/// values are the hashes recorded for these signatures in the 14.2.9 schema.
pub const RPC_BOUNCE: &str = "System.Void InventorySystem.Items.ThrowableProjectiles.Scp018Projectile::RpcPlayBounce(System.Single)";
pub const RPC_PHYSICS: &str = "System.Void InventorySystem.Items.ThrowableProjectiles.Scp018Projectile::SendPhysicsModuleRpc(System.ArraySegment`1<System.Byte>)";

/// `Scp018Physics.PrecalcTime` and `PrecomputeNextBounce`'s `0.1f` step.
const PRECALC_TIME: f64 = 0.2_f32 as f64;
const PREDICTION_STEP: f32 = 0.1;
/// `Scp018Physics.TrySphereCast` casts `maxDis + 0.04f` and offsets the point back by it.
const CAST_MARGIN: f32 = 0.04;

#[derive(Clone, Debug)]
pub(crate) struct Config {
    /// `_friendlyFireTime`: seconds after the activation during which the friendly fire detector
    /// still applies to the flyby damage.
    pub(crate) friendly_fire_time: f64,
    pub(crate) max_velocity: f32,
    pub(crate) on_bounce_velocity_addition: f32,
    pub(crate) activation_velocity_sqr: f32,
    radius: f32,
    pub(crate) door_damage_multiplier: f32,
    pub(crate) scp_damage_multiplier: f32,
    pub(crate) bounce_hitreg_radius: f32,
    pub(crate) flyby_hitreg_radius: f32,
    damage_over_velocity: AnimationCurveData,
}

impl Config {
    pub(crate) fn resolve(raw: &RawProjectile) -> Option<Self> {
        let field = |name: &str| {
            let value = raw.fields.get(name)?.as_f64()? as f32;
            value.is_finite().then_some(value)
        };
        let damage_over_velocity = raw.curves.get("_damageOverVelocity")?.clone();
        AnimationCurve::new(&damage_over_velocity).ok()?;
        let radius = field("_radius").filter(|radius| *radius > 0.0)?;
        Some(Self {
            friendly_fire_time: f64::from(field("_friendlyFireTime")?),
            max_velocity: field("_maximumVelocity")?,
            on_bounce_velocity_addition: field("_onBounceVelocityAddition")?,
            activation_velocity_sqr: field("_activationVelocitySqr")?,
            radius,
            door_damage_multiplier: field("_doorDamageMultiplier")?,
            scp_damage_multiplier: field("_scpDamageMultiplier")?,
            bounce_hitreg_radius: field("_bounceHitregRadius")?,
            flyby_hitreg_radius: field("_flybyHitregRadius")?,
            damage_over_velocity,
        })
    }

    /// `Scp018Projectile.CurrentDamage` (`_damageOverVelocity.Evaluate(_lastVelocity)`).
    pub(crate) fn damage_at(&self, velocity: f32) -> f32 {
        AnimationCurve::new(&self.damage_over_velocity)
            .map_or(0.0, |curve| curve.evaluate(velocity))
    }
}

/// `Scp018Projectile.RpcPlayBounce`: `WriteFloat(velSqr)`.
pub(crate) fn bounce_rpc(net_id: u32, component_index: u8, vel_sqr: f32) -> RemoteCall {
    let mut writer = NetworkWriter::new();
    writer.write_f32(vel_sqr);
    RemoteCall {
        net_id,
        component_index,
        function_hash: function_hash(RPC_BOUNCE),
        payload: writer.into_bytes(),
    }
}

/// `Scp018Projectile.SendPhysicsModuleRpc`: `WriteArraySegmentAndSize` around one
/// `Scp018Physics.BounceData` (`double Time`, `RelativePosition RelPos`, `float VerticalSpeed`).
pub(crate) fn physics_rpc(
    net_id: u32,
    component_index: u8,
    time: f64,
    relative: RelativePosition,
    vertical_speed: f32,
) -> RemoteCall {
    let mut data = NetworkWriter::new();
    data.write_f64(time);
    relative.write(&mut data);
    data.write_f32(vertical_speed);
    let mut writer = NetworkWriter::new();
    writer.write_bytes_and_size(Some(data.as_bytes()));
    RemoteCall {
        net_id,
        component_index,
        function_hash: function_hash(RPC_PHYSICS),
        payload: writer.into_bytes(),
    }
}

/// Something the simulation saw on an activated ball: a player the ball swept through, or a
/// bounce (the original `Scp018Physics.RegisterBounce`).
#[derive(Clone, Copy, Debug)]
pub(crate) enum Event {
    /// The ball bounced; windows and doors at `position` take `damage`.
    Bounce { position: Vec3, damage: f32 },
    /// `Scp018Projectile.Update`'s `OverlapCapsule` between two positions.
    Flyby {
        from: Vec3,
        to: Vec3,
        /// `RecreatedVelocity`, the ragdoll impulse source.
        velocity: Vec3,
        damage: f32,
        /// `IgnoreFriendlyFire` at the time of the sweep.
        ignore_ff: bool,
    },
}

/// The pose the custom physics module starts from (`Scp018Physics` constructor).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Activation {
    pub(crate) position: Vec3,
    pub(crate) velocity: Vec3,
}

/// The PhysX speculative contact keeps the positive separation bias in the position
/// iterations. A rebounding contact within `PxSceneDesc::ccdMaxSeparation` skips that bias.
/// The velocity iterations resolve restitution without the bias. For a sphere and a fixed face
/// the position correction is the normal separation itself, independent of tangential flight.
pub(crate) fn speculative_position(
    from: Vec3,
    outgoing: Vec3,
    point: Vec3,
    normal: Vec3,
    radius: f32,
    dt: f32,
    rebounds: bool,
) -> Vec3 {
    const CCD_MAX_SEPARATION: f32 = 0.04;
    // PhysX 4.1 DyContactPrep: positional bias uses 0.8 / dt.
    const POSITION_BIAS_FACTOR: f32 = 0.8;
    let integrated = add(from, scale(outgoing, dt));
    let separation = (dot(sub(from, point), normal) - radius).max(0.0);
    let bias = if rebounds && separation <= CCD_MAX_SEPARATION {
        0.0
    } else {
        separation * POSITION_BIAS_FACTOR
    };
    sub(integrated, scale(normal, bias))
}

#[cfg(test)]
#[test]
fn speculative_contact_keeps_separation_bias_only_in_position() {
    let outgoing = [-9.0, 3.0, 0.0];
    let normal = [-1.0, 0.0, 0.0];
    let radius = 0.05;
    let dt = 0.02;
    let near = speculative_position(
        [0.0; 3],
        outgoing,
        [0.07, 0.0, 0.0],
        normal,
        radius,
        dt,
        true,
    );
    let ahead = speculative_position(
        [0.0; 3],
        outgoing,
        [0.15, 0.0, 0.0],
        normal,
        radius,
        dt,
        true,
    );
    let stop = speculative_position(
        [0.0; 3],
        [0.0, 3.0, 0.0],
        [0.07, 0.0, 0.0],
        normal,
        radius,
        dt,
        false,
    );
    assert!(length(sub(near, [-0.18, 0.06, 0.0])) < 1e-6);
    assert!(length(sub(ahead, [-0.10, 0.06, 0.0])) < 1e-6);
    assert!(length(sub(stop, [0.016, 0.06, 0.0])) < 1e-6);
}

#[derive(Clone, Copy, Debug)]
struct BounceData {
    time: f64,
    relative: RelativePosition,
    vertical_speed: f32,
}

/// `Scp018Physics`: both the server and the client reconstruct the ball's pose from the same
/// queue of predicted bounce points. The constructor precomputes the first `_nextBounce`; the
/// server keeps filling the buffer via `ServerUpdatePrediction` and sends every new point as a
/// `SendPhysicsModuleRpc`.
#[derive(Clone, Debug)]
pub(crate) struct Prediction {
    last_time: f64,
    last_velocity: Vec3,
    last_position: RelativePosition,
    last_safe_origin: Option<Vec3>,
    out_of_bounds: bool,
    /// `_prevBounce`: the point the ball left; started from the rigidbody state at `SetupModule`.
    prev: BounceData,
    /// `_nextBounce`: the point the ball is moving towards.
    next: BounceData,
    /// `_buffer`: future points received from `ServerUpdatePrediction`.
    buffer: VecDeque<BounceData>,
    /// Diagnostic count of `BounceData` RPCs emitted by `ServerUpdatePrediction`.
    points_sent: u32,
    /// Diagnostic count of queue advances that called `RegisterBounce`.
    bounces_registered: u32,
}

impl Prediction {
    /// `Scp018Physics` constructor: seed both endpoints from `PickupStandardPhysics.Rb` and
    /// precompute the first bounce. That first point is used locally and is not sent, exactly as
    /// in the game: the client computes its own copy when the custom RPC installs the module.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        cfg: &Config,
        activation: Activation,
        time: f64,
        waypoints: &Waypoints,
        physics: &PhysicsWorld,
        mask: u32,
    ) -> Self {
        let relative = waypoints.relative(activation.position);
        let prev = BounceData {
            time,
            relative,
            vertical_speed: activation.velocity[1],
        };
        let mut prediction = Self {
            last_time: time,
            last_velocity: activation.velocity,
            last_position: relative,
            last_safe_origin: None,
            out_of_bounds: false,
            prev,
            next: BounceData {
                time,
                relative,
                vertical_speed: activation.velocity[1],
            },
            buffer: VecDeque::new(),
            points_sent: 0,
            bounces_registered: 0,
        };
        prediction.next = prediction.precompute_next(cfg, physics, mask, waypoints);
        prediction
    }

    /// `Scp018Physics.Position`: advance the buffered points, then interpolate ballistically
    /// between the two surrounding bounces. On a dequeued point the original calls
    /// `RegisterBounce(distance / duration, prevPoint)`; return that so the caller can apply the
    /// bounce damage and sound exactly once.
    pub(crate) fn position(
        &mut self,
        waypoints: &Waypoints,
        now: f64,
    ) -> (Vec3, Option<(f32, Vec3)>) {
        let mut crossed = false;
        while now > self.next.time {
            let Some(data) = self.buffer.pop_front() else {
                return (waypoints.world(&self.next.relative), None);
            };
            self.prev = self.next;
            self.next = data;
            crossed = true;
        }
        if crossed {
            // `Scp018Physics.Position` calls `RegisterBounce` once per frame in which the
            // queue advanced, even when several points were crossed.
            self.bounces_registered += 1;
        }
        let from = waypoints.world(&self.prev.relative);
        let to = waypoints.world(&self.next.relative);
        let duration = (self.next.time - self.prev.time) as f32;
        let bounce = crossed.then(|| {
            let velocity = if duration > f32::EPSILON {
                length(sub(to, from)) / duration
            } else {
                0.0
            };
            (velocity, from)
        });
        (
            interpolate_segment(
                from,
                to,
                self.prev.vertical_speed,
                duration,
                (now - self.prev.time) as f32,
            ),
            bounce,
        )
    }

    /// `Scp018Physics.ServerUpdatePrediction`: keep the client's queue at least `PrecalcTime`
    /// ahead of network time, buffering each point before sending it.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn advance(
        &mut self,
        cfg: &Config,
        physics: &PhysicsWorld,
        mask: u32,
        waypoints: &Waypoints,
        world: &mut World,
        server: &mut MirrorServer,
        net_id: u32,
        component_index: u8,
        now: f64,
    ) {
        while !self.out_of_bounds && self.last_time - PRECALC_TIME < now {
            let data = self.precompute_next(cfg, physics, mask, waypoints);
            self.buffer.push_back(data);
            world.send_rpc(
                server,
                physics_rpc(
                    net_id,
                    component_index,
                    data.time,
                    data.relative,
                    data.vertical_speed,
                ),
                true,
                RELIABLE,
                now,
            );
            self.points_sent += 1;
        }
    }

    /// `Scp018Physics.PrecomputeNextBounce`, with the same sphere cast, gravity step and
    /// `_onBounceVelocityAddition` cap as the original. Free-flight steps only advance the
    /// simulation state: the original returns a `BounceData` (and therefore sends an RPC, and
    /// the client calls `RegisterBounce`) **only** after `TrySphereCast` finds a surface or the
    /// position leaves the waypoint range.
    fn precompute_next(
        &mut self,
        cfg: &Config,
        physics: &PhysicsWorld,
        mask: u32,
        waypoints: &Waypoints,
    ) -> BounceData {
        loop {
            let speed = length(self.last_velocity);
            let max_dis = speed * PREDICTION_STEP;
            // Vector3.Normalize divides by the magnitude above Vector3.kEpsilon.
            const VECTOR_NORMALIZE_EPSILON: f32 = 1e-5;
            let direction = if speed > VECTOR_NORMALIZE_EPSILON {
                self.last_velocity.map(|component| component / speed)
            } else {
                [0.0; 3]
            };
            let (origin, direction) = self.cast_start(
                physics,
                mask,
                cfg.radius,
                waypoints.world(&self.last_position),
                direction,
            );
            let hit = (max_dis > f32::EPSILON).then(|| {
                physics.sphere_cast(
                    origin,
                    cfg.radius,
                    direction,
                    max_dis + CAST_MARGIN,
                    Filter::solid(mask),
                )
            });
            if let Some(hit) = hit.flatten() {
                #[cfg(test)]
                let incoming_velocity = self.last_velocity;
                let point = sub(
                    add(hit.point, scale(hit.normal, cfg.radius)),
                    scale(direction, CAST_MARGIN),
                );
                self.last_time += f64::from(hit.distance / speed.max(f32::EPSILON));
                self.last_velocity = bounce_velocity(cfg, self.last_velocity, hit.normal);
                self.last_position = waypoints.relative(point);
                self.last_safe_origin = Some(origin);
                #[cfg(test)]
                if std::env::var_os("SLRUSTED_TRACE_NATIVE_018").is_some() {
                    let outgoing_speed = length(self.last_velocity);
                    eprintln!(
                        "contact rust time={:.9} position={point:?} waypoint={} origin={origin:?} direction={direction:?} incoming={incoming_velocity:?} outgoing={:?} normal={:?} radius={} distance={} speed_ratio={:.6} energy_per_unit_mass={:.6}->{:.6} layer={} group={} collider={:?}",
                        self.last_time,
                        self.last_position.waypoint,
                        self.last_velocity,
                        hit.normal,
                        cfg.radius,
                        hit.distance,
                        outgoing_speed / speed,
                        0.5 * speed * speed,
                        0.5 * outgoing_speed * outgoing_speed,
                        hit.layer,
                        hit.group,
                        physics
                            .instance(hit.instance)
                            .map(|instance| &instance.path),
                    );
                }
                // The native hit branch queues the contact first. OutOfRange ends prediction
                // only on a subsequent free-flight step; the fuse still owns the projectile.
                return BounceData {
                    time: self.last_time,
                    relative: self.last_position,
                    vertical_speed: self.last_velocity[1],
                };
            }
            self.last_time += f64::from(PREDICTION_STEP);
            self.last_velocity = add(self.last_velocity, scale(GRAVITY, PREDICTION_STEP));
            self.last_position = waypoints.relative(add(origin, scale(direction, max_dis)));
            if self.last_position.out_of_range {
                self.out_of_bounds = true;
                return BounceData {
                    time: self.last_time,
                    relative: self.last_position,
                    vertical_speed: self.last_velocity[1],
                };
            }
        }
    }

    /// `Scp018Physics.TrySphereCast`: a waypoint transition or rounded bounce may leave the
    /// next cast inside geometry. Use the previous origin and sample a direction only then.
    fn cast_start(
        &self,
        physics: &PhysicsWorld,
        mask: u32,
        radius: f32,
        origin: Vec3,
        direction: Vec3,
    ) -> (Vec3, Vec3) {
        let Some(safe) = self.last_safe_origin else {
            return (origin, direction);
        };
        if !physics.check_sphere(origin, radius, Filter::solid(mask)) {
            return (origin, direction);
        }
        let mut rng = rand::thread_rng();
        loop {
            let sampled = std::array::from_fn(|_| rng.gen_range(-1.0..1.0));
            let squared = dot(sampled, sampled);
            if squared > f32::EPSILON && squared <= 1.0 {
                return (safe, sampled);
            }
        }
    }
}

fn interpolate_segment(
    from: Vec3,
    to: Vec3,
    vertical_speed: f32,
    duration: f32,
    elapsed: f32,
) -> Vec3 {
    if duration <= f32::EPSILON {
        return to;
    }
    let freefall = |t: f32| vertical_speed * t + GRAVITY[1] * 0.5 * t * t;
    let delta_y = to[1] - from[1] - freefall(duration);
    let progress = elapsed / duration;
    let horizontal = progress.clamp(0.0, 1.0);
    [
        from[0] + (to[0] - from[0]) * horizontal,
        from[1] + freefall(elapsed) + delta_y * progress,
        from[2] + (to[2] - from[2]) * horizontal,
    ]
}

/// Counters for QA: physical collisions seen by `ProcessCollision`, the sound RPCs they
/// produce, and the predicted queue advances that make the client call `RegisterBounce`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Diagnostics {
    pub(crate) physical_collisions: u32,
    pub(crate) bounce_sound_events: u32,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ProjectileState {
    pub(crate) diagnostics: Diagnostics,
    pub(crate) activated_at: Option<f64>,
    /// `Scp018Projectile._lastVelocity`: only `RegisterBounce` writes it, so flyby damage is
    /// zero until the first predicted bounce.
    pub(crate) last_velocity: f32,
    pub(crate) activation: Option<Activation>,
    pub(crate) prediction: Option<Prediction>,
    flight_sample: Option<FlightSample>,
    /// Squared collision speeds for `RpcPlayBounce`, before the custom physics stream.
    pub(crate) bounce_sounds: Vec<f32>,
    pub(crate) events: Vec<Event>,
}

#[derive(Clone, Copy, Debug)]
struct FlightSample {
    world: Vec3,
    relative: RelativePosition,
    time: f64,
}

impl ProjectileState {
    /// `Scp018Projectile.Update` computes the impulse velocity from world-space positions but
    /// resolves the previous capsule endpoint from its waypoint at the time of the sweep.
    pub(crate) fn update_flyby(
        &mut self,
        cfg: &Config,
        position: Vec3,
        waypoints: &Waypoints,
        now: f64,
        simulation_scale: f32,
    ) -> Option<Vec3> {
        let previous = self.flight_sample.replace(FlightSample {
            world: position,
            relative: waypoints.relative(position),
            time: now,
        })?;
        let dt = (now - previous.time) as f32 * simulation_scale;
        if dt <= 0.0 {
            return None;
        }
        let velocity = scale(sub(position, previous.world), 1.0 / dt);
        self.events.push(Event::Flyby {
            from: waypoints.world(&previous.relative),
            to: position,
            velocity,
            damage: cfg.damage_at(self.last_velocity),
            ignore_ff: now > self.activated_at.unwrap_or(now) + cfg.friendly_fire_time,
        });
        Some(velocity)
    }
}

/// `Scp018Physics.BounceTrajectory`: reflect the velocity and add
/// `_onBounceVelocityAddition` up to `_maximumVelocity`.
fn bounce_velocity(cfg: &Config, incoming: Vec3, normal: Vec3) -> Vec3 {
    let reflected = sub(incoming, scale(normal, 2.0 * dot(incoming, normal)));
    let speed = length(reflected);
    if speed <= f32::EPSILON {
        return [0.0; 3];
    }
    // Measure the reflected vector before applying the boost, as in BounceTrajectory.
    // Normalization and scaling are separate floating-point operations in Unity.
    let target = (speed + cfg.on_bounce_velocity_addition).min(cfg.max_velocity);
    reflected.map(|component| (component / speed) * target)
}

/// `Scp018Projectile.ProcessCollision`. The activation sound uses the pre-impact
/// `collision.relativeVelocity`, but `Scp018Physics`' constructor seeds its prediction from
/// `PickupStandardPhysics.Rb.linearVelocity` — the velocity *after* Unity resolved the contact.
/// The original does not apply `BounceTrajectory` at activation; that happens at the first
/// predicted bounce. Later `RegisterBounce` damage comes from the predicted queue, not here.
pub(super) fn on_bounce(
    cfg: &Config,
    state: &mut ProjectileState,
    incoming: Vec3,
    activation: Activation,
    end: &mut f64,
    fuse: f64,
    sim_time: f64,
) {
    state.diagnostics.physical_collisions += 1;
    if state.activated_at.is_some() {
        // `Scp018Projectile.ProcessCollision` returns immediately once `Scp018Physics` owns the
        // ball; the predicted queue, not a collision callback, drives the remaining sounds.
        return;
    }
    // `ProcessCollision` sends the sound before it tests the activation threshold.
    state.diagnostics.bounce_sound_events += 1;
    let impact_speed_squared = dot(incoming, incoming);
    state.bounce_sounds.push(impact_speed_squared);
    if impact_speed_squared < cfg.activation_velocity_sqr {
        return;
    }
    state.activated_at = Some(sim_time);
    // `SetupModule` + `ServerActivate`: the post-collision rigidbody velocity seeds the module.
    // The projectile's own `_lastVelocity` stays zero until the first `RegisterBounce`.
    state.activation = Some(activation);
    *end = sim_time + fuse;
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use mirror_proto::{NetworkReader, NetworkWriter, function_hash};
    use serde_json::json;
    use sl_mapgen::data::{AnimationCurveData, KeyframeData};

    use super::*;

    #[test]
    fn bounce_boost_uses_the_magnitude_after_reflection() {
        let cfg = Config::resolve(&raw()).unwrap();
        let incoming = [3.0, -4.0, 0.0];
        let normal = [0.0, 0.99999, 0.0];
        let reflected = sub(incoming, scale(normal, 2.0 * dot(incoming, normal)));
        let expected = length(reflected) + cfg.on_bounce_velocity_addition;
        assert!((length(bounce_velocity(&cfg, incoming, normal)) - expected).abs() < 1e-6);
    }

    fn curve() -> AnimationCurveData {
        AnimationCurveData {
            keys: vec![
                KeyframeData {
                    time: 0.0,
                    value: 0.0,
                    in_slope: f32::INFINITY,
                    out_slope: f32::INFINITY,
                    weighted_mode: 0,
                    in_weight: 0.0,
                    out_weight: 0.0,
                },
                KeyframeData {
                    time: 60.0,
                    value: 60.0,
                    in_slope: 1.0,
                    out_slope: 1.0,
                    weighted_mode: 0,
                    in_weight: 0.0,
                    out_weight: 0.0,
                },
            ],
            pre_infinity: 2,
            post_infinity: 2,
        }
    }

    fn raw() -> RawProjectile {
        RawProjectile {
            asset_id: 1,
            fields: json!({
                "_friendlyFireTime": 10.0,
                "_maximumVelocity": 60.0,
                "_onBounceVelocityAddition": 0.15,
                "_activationVelocitySqr": 16.0,
                "_radius": 0.0467,
                "_doorDamageMultiplier": 1.2,
                "_scpDamageMultiplier": 10.0,
                "_bounceHitregRadius": 0.2,
                "_flybyHitregRadius": 0.12,
            }),
            curves: HashMap::from([("_damageOverVelocity".to_string(), curve())]),
            radius: 0.0467,
            bounciness: 0.98,
            dynamic_friction: 0.3,
            linear_damping: 0.0,
            angular_damping: 0.0,
            layer: None,
            root_layer: None,
        }
    }

    fn bounce(cfg: &Config, state: &mut ProjectileState, incoming: Vec3, time: f64) -> f64 {
        let mut end = f64::INFINITY;
        on_bounce(
            cfg,
            state,
            incoming,
            Activation {
                position: [0.0; 3],
                velocity: [9.0, 9.0, 9.0],
            },
            &mut end,
            80.0,
            time,
        );
        end
    }

    #[test]
    fn client_rpc_hashes_and_payloads_match_the_14_2_9_schema() {
        assert_eq!(function_hash(RPC_BOUNCE), 57336);
        assert_eq!(function_hash(RPC_PHYSICS), 25953);

        let bounce = bounce_rpc(7, 3, 25.0);
        assert_eq!((bounce.net_id, bounce.component_index), (7, 3));
        assert_eq!(bounce.function_hash, 57336);
        assert_eq!(bounce.payload, 25.0f32.to_le_bytes());

        let relative = crate::waypoints::RelativePosition {
            waypoint: 42,
            x: 128,
            y: -64,
            z: 512,
            out_of_range: false,
        };
        let call = physics_rpc(7, 3, 123.5, relative, -9.81);
        assert_eq!((call.net_id, call.component_index), (7, 3));
        assert_eq!(call.function_hash, 25953);
        let mut expected_inner = NetworkWriter::new();
        expected_inner.write_f64(123.5);
        relative.write(&mut expected_inner);
        expected_inner.write_f32(-9.81);
        let mut expected = NetworkWriter::new();
        expected.write_bytes_and_size(Some(expected_inner.as_bytes()));
        assert_eq!(call.payload, expected.into_bytes());
        assert_eq!(
            NetworkReader::new(&call.payload).read_u32().unwrap(),
            20,
            "19 BounceData bytes plus Mirror's size prefix"
        );
    }

    #[test]
    fn resolve_reads_the_extracted_scp018_settings() {
        let cfg = Config::resolve(&raw()).unwrap();
        assert_eq!(cfg.friendly_fire_time, 10.0);
        assert_eq!(cfg.activation_velocity_sqr, 16.0);
        assert_eq!(cfg.damage_at(0.0), 0.0);
        assert!(cfg.damage_at(60.0) > 59.0);
        assert!(
            Config::resolve(&RawProjectile {
                curves: HashMap::new(),
                ..raw()
            })
            .is_none()
        );
    }

    #[test]
    fn a_slow_pickup_bounce_keeps_the_standard_physics() {
        let cfg = Config::resolve(&raw()).unwrap();
        let mut state = ProjectileState::default();
        let end = bounce(&cfg, &mut state, [0.0, -3.0, 0.0], 1.0);
        assert_eq!(state.activated_at, None);
        assert_eq!(end, f64::INFINITY);
        assert_eq!(state.bounce_sounds, [9.0]);
        assert_eq!(
            state.diagnostics,
            Diagnostics {
                physical_collisions: 1,
                bounce_sound_events: 1,
            }
        );
    }

    #[test]
    fn a_hard_bounce_activates_the_ball_and_starts_the_fuse() {
        let cfg = Config::resolve(&raw()).unwrap();
        let mut state = ProjectileState::default();
        // The caller passes the post-collision rigidbody velocity ([9, 9, 9] here) after the
        // standard solver has resolved the contact. `Scp018Physics` seeds from exactly that.
        let end = bounce(&cfg, &mut state, [0.0, -5.0, 0.0], 2.0);
        assert_eq!(state.activated_at, Some(2.0));
        assert_eq!(end, 82.0);
        assert_eq!(
            state.activation,
            Some(Activation {
                position: [0.0; 3],
                velocity: [9.0, 9.0, 9.0],
            })
        );
        // `_lastVelocity` belongs to `Scp018Projectile` and is only written by `RegisterBounce`.
        assert_eq!(state.last_velocity, 0.0);
        assert_eq!(state.bounce_sounds, [25.0]);
        assert!(state.events.is_empty());
        assert_eq!(
            state.diagnostics,
            Diagnostics {
                physical_collisions: 1,
                bounce_sound_events: 1,
            }
        );
    }

    #[test]
    fn collisions_after_activation_are_counted_without_a_sound_rpc() {
        let cfg = Config::resolve(&raw()).unwrap();
        let mut state = ProjectileState::default();
        bounce(&cfg, &mut state, [0.0, -5.0, 0.0], 2.0);
        bounce(&cfg, &mut state, [0.0, -5.0, 0.0], 2.1);
        assert_eq!(
            state.diagnostics,
            Diagnostics {
                physical_collisions: 2,
                bounce_sound_events: 1,
            },
            "`Scp018Physics` owns the ball after activation, so a contact cannot emit a second RPC"
        );
        assert_eq!(state.bounce_sounds.len(), 1);
    }

    fn bounce_data(waypoints: &Waypoints, time: f64, position: Vec3, vertical: f32) -> BounceData {
        BounceData {
            time,
            relative: waypoints.relative(position),
            vertical_speed: vertical,
        }
    }

    fn queue() -> (Waypoints, Prediction) {
        let waypoints = Waypoints::from_net_ids(vec![(100, [0.0; 3])]);
        let prev = bounce_data(&waypoints, 0.0, [0.0; 3], 0.0);
        let next = bounce_data(&waypoints, 1.0, [10.0, 0.0, 0.0], 0.0);
        let later = bounce_data(&waypoints, 2.0, [20.0, 0.0, 0.0], 0.0);
        let last = bounce_data(&waypoints, 3.0, [30.0, 0.0, 0.0], 0.0);
        let prediction = Prediction {
            last_time: 3.0,
            last_velocity: [10.0; 3],
            last_position: waypoints.relative([30.0; 3]),
            last_safe_origin: None,
            out_of_bounds: false,
            prev,
            next,
            buffer: VecDeque::from([later, last]),
            points_sent: 0,
            bounces_registered: 0,
        };
        (waypoints, prediction)
    }

    #[test]
    fn the_first_predicted_point_is_local_and_later_points_register_one_bounce() {
        let (waypoints, mut prediction) = queue();

        // Before the first crossing there is no `RegisterBounce` and no damage.
        let (position, bounce) = prediction.position(&waypoints, 0.5);
        assert_eq!(position[0], 5.0);
        // `GetFreefallHeight` applies between the two predicted endpoints.
        assert!(
            position[1] > 0.0,
            "the ballistic arc is above the straight line"
        );
        assert!(bounce.is_none());

        // Crossing `_nextBounce.Time` dequeues one point and registers exactly one bounce at
        // the point that was left behind.
        let (position, bounce) = prediction.position(&waypoints, 1.5);
        assert_eq!(position[0], 15.0);
        assert!(position[1] > 0.0);
        let Some((speed, point)) = bounce else {
            panic!("crossing a buffered point must call RegisterBounce");
        };
        assert!((speed - 10.0).abs() < 1e-4, "{speed}");
        assert_eq!(point, [10.0, 0.0, 0.0]);

        // The same frame sampled again must not repeat the event.
        assert!(prediction.position(&waypoints, 1.5).1.is_none());
    }

    #[test]
    fn repeated_bounces_advance_the_queue_one_point_at_a_time() {
        let (waypoints, mut prediction) = queue();
        let (_, first) = prediction.position(&waypoints, 1.5);
        assert!(first.is_some(), "the first queued point fired");
        let (_, second) = prediction.position(&waypoints, 2.5);
        assert!(second.is_some(), "the second queued point fired");
        assert!(prediction.position(&waypoints, 2.5).1.is_none());
        // Once the buffer is empty the ball stays at the last known point; it never invents
        // extra bounces or rewinds the queue.
        assert_eq!(prediction.position(&waypoints, 3.5).0[0], 30.0);
    }

    #[test]
    fn a_missing_server_frame_does_not_duplicate_or_rewind_predicted_positions() {
        let (waypoints, mut prediction) = queue();
        let mut sampled = prediction.clone();
        // A dropped update means the caller samples the same queue later. Interpolation is a
        // pure function of network time, so a gap cannot stack extra impulses.
        let (late, bounce) = sampled.position(&waypoints, 0.5);
        assert!(bounce.is_none());
        assert_eq!(sampled.position(&waypoints, 0.5).0, late);
        assert_eq!(prediction.position(&waypoints, 0.5).0, late);
    }

    #[test]
    fn free_flight_steps_are_not_sent_as_predicted_bounces() {
        let cfg = Config::resolve(&raw()).unwrap();
        let waypoints = Waypoints::from_net_ids(vec![(100, [0.0; 3])]);
        let layers = sl_physics::Layers {
            names: vec!["Default".into()],
            collision_matrix: vec![1],
        };
        // The floor is far below the horizontal throw: several 0.1 s gravity steps are needed
        // before the sphere cast finds it.
        let floor = sl_physics::math::Affine([
            [100.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, -5.0],
            [0.0, 0.0, 100.0, 0.0],
        ]);
        let physics = sl_physics::PhysicsWorld::new(
            layers,
            vec![],
            vec![(sl_physics::Shape::Box, floor, 0, false, 0, 0)],
        );
        let activation = Activation {
            position: [0.0, 0.0, 0.0],
            velocity: [0.0, 0.0, 10.0],
        };
        let now = 10.0;
        let mut prediction = Prediction::new(&cfg, activation, now, &waypoints, &physics, u32::MAX);
        assert!(
            prediction.next.time > now + 0.5,
            "the constructor must precompute a real hit, not the next gravity step: {}",
            prediction.next.time
        );
        assert_eq!(prediction.points_sent, 0);
        assert_eq!(prediction.bounces_registered, 0);

        let mut world = World::new();
        let mut server = MirrorServer::new(sl_net::ServerConfig::default());
        prediction.advance(
            &cfg,
            &physics,
            u32::MAX,
            &waypoints,
            &mut world,
            &mut server,
            7,
            3,
            now,
        );
        assert_eq!(
            prediction.points_sent, 0,
            "free-flight steps must not become BounceData RPCs and client sounds"
        );
        // Fill the queue with the next real bounce, then cross the constructor's local point.
        let first_time = prediction.next.time;
        prediction.advance(
            &cfg,
            &physics,
            u32::MAX,
            &waypoints,
            &mut world,
            &mut server,
            7,
            3,
            first_time - 0.1,
        );
        assert_eq!(prediction.points_sent, 1, "one real bounce, one RPC");
        let (_, bounce) = prediction.position(&waypoints, first_time + 0.01);
        assert!(bounce.is_some(), "the real hit still registers one bounce");
        assert_eq!(prediction.bounces_registered, 1);
    }

    #[test]
    fn flyby_sweep_tracks_the_cabin_but_impulse_uses_world_motion() {
        let cfg = Config::resolve(&raw()).unwrap();
        let mut state = ProjectileState::default();
        let mut waypoints = Waypoints::from_net_ids(vec![(100, [0.0; 3])]);
        let rotation = [0.0, 0.0, 0.0, 1.0];
        let cabin = waypoints.claim_id().unwrap();
        waypoints.set_movable(cabin, [0.0; 3], rotation, [0.0; 3], [8.0; 3]);
        assert_eq!(
            state.update_flyby(&cfg, [0.0, 1.0, 0.0], &waypoints, 1.0, 1.0),
            None
        );
        assert!(state.events.is_empty());

        waypoints.set_movable(cabin, [0.0, 2.0, 0.0], rotation, [0.0; 3], [8.0; 3]);
        assert_eq!(
            state.update_flyby(&cfg, [1.0, 3.0, 0.0], &waypoints, 1.5, 0.5),
            Some([4.0, 8.0, 0.0])
        );
        let [Event::Flyby { from, to, .. }] = state.events.as_slice() else {
            panic!("expected one capsule sweep after the first sample");
        };
        assert_eq!(*from, [0.0, 3.0, 0.0]);
        assert_eq!(*to, [1.0, 3.0, 0.0]);
    }

    #[test]
    fn prediction_uses_the_current_pose_of_a_moving_collider() {
        let cfg = Config::resolve(&raw()).unwrap();
        let waypoints = Waypoints::from_net_ids(vec![(100, [0.0; 3])]);
        let layers = sl_physics::Layers {
            names: vec!["Default".into()],
            collision_matrix: vec![1],
        };
        let floor = sl_physics::math::Affine([
            [100.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, -5.0],
            [0.0, 0.0, 100.0, 0.0],
        ]);
        let panel = sl_physics::math::Affine([
            [2.0, 0.0, 0.0, 0.0],
            [0.0, 2.0, 0.0, 0.0],
            [0.0, 0.0, 0.2, 0.0],
        ]);
        let mut physics = sl_physics::PhysicsWorld::new(
            layers,
            vec![],
            vec![(sl_physics::Shape::Box, floor, 0, false, 0, 0)],
        );
        physics.add_body(1, vec![(sl_physics::Shape::Box, panel, 0, false, 2, 3)]);
        let activation = Activation {
            position: [0.0, 2.0, 0.0],
            velocity: [0.0, 0.0, 10.0],
        };
        assert!(physics.set_body_pose(1, [0.0, 2.0, 2.0], [0.0, 0.0, 0.0, 1.0]));
        let closed = Prediction::new(&cfg, activation, 0.0, &waypoints, &physics, 1);
        assert!(
            closed.next.time < 0.3,
            "closed panel should be hit: {}",
            closed.next.time
        );

        assert!(physics.set_body_pose(1, [10.0, 2.0, 2.0], [0.0, 0.0, 0.0, 1.0]));
        let open = Prediction::new(&cfg, activation, 0.0, &waypoints, &physics, 1);
        assert!(
            open.next.time > 0.5,
            "moved panel must not cause a hit: {}",
            open.next.time
        );
    }

    #[test]
    fn the_first_bounce_uses_one_reflection_and_the_sphere_cast_geometry() {
        let cfg = Config::resolve(&raw()).unwrap();
        let waypoints = Waypoints::from_net_ids(vec![(100, [0.0; 3])]);
        let layers = sl_physics::Layers {
            names: vec!["Default".into()],
            collision_matrix: vec![1],
        };
        let floor = sl_physics::math::Affine([
            [100.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, -0.5],
            [0.0, 0.0, 100.0, 0.0],
        ]);
        let mut trigger = floor;
        trigger.0[1][3] += 0.1;
        let physics = sl_physics::PhysicsWorld::new(
            layers,
            vec![],
            vec![
                (sl_physics::Shape::Box, floor, 0, false, 0, 0),
                (sl_physics::Shape::Box, trigger, 0, true, 0, 0),
            ],
        );
        let activation = Activation {
            position: [0.0, 0.2, 0.0],
            velocity: [0.0, -5.0, 0.0],
        };
        let mut prediction =
            Prediction::new(&cfg, activation, 10.0, &waypoints, &physics, u32::MAX);
        let start = waypoints.world(&prediction.prev.relative);
        let expected = 10.0 + f64::from((start[1] - cfg.radius) / 5.0);
        assert!(
            (prediction.next.time - expected).abs() < 1e-5,
            "the physical floor and authored radius determine the first bounce"
        );
        let (origin, direction) =
            prediction.cast_start(&physics, 1, cfg.radius, [0.0, -0.02, 0.0], [0.0, -1.0, 0.0]);
        assert_eq!(Some(origin), prediction.last_safe_origin);
        assert!(dot(direction, direction) <= 1.0);
        assert!(
            prediction.next.time > 10.0,
            "the constructor precomputes the first bounce"
        );
        // `BounceTrajectory` ran exactly once: +0.15 m/s, capped at 60. Running it twice would
        // give 5.30, which is the desync this test guards against.
        let once = bounce_velocity(&cfg, activation.velocity, [0.0, 1.0, 0.0])[1];
        let twice = once + cfg.on_bounce_velocity_addition;
        assert!((once - 5.15).abs() < 1e-3, "{once}");
        assert!((twice - 5.30).abs() < 1e-3, "{twice}");
        assert!((prediction.next.vertical_speed - once).abs() < 1e-3);

        // Every later point comes from `ServerUpdatePrediction`, not from the constructor.
        let before = prediction.next.time;
        prediction.advance(
            &cfg,
            &physics,
            u32::MAX,
            &waypoints,
            &mut World::new(),
            &mut MirrorServer::new(sl_net::ServerConfig::default()),
            7,
            3,
            10.0,
        );
        assert!(
            prediction.next.time >= before,
            "buffering must not move the current endpoint"
        );
    }

    #[test]
    fn out_of_range_contact_is_queued_before_leaving_the_prediction_range() {
        let cfg = Config::resolve(&raw()).unwrap();
        let waypoints = Waypoints::from_net_ids(vec![(100, [0.0; 3])]);
        let empty_position = Waypoints::default().relative([129.0, 0.0, 0.0]);
        assert_eq!(empty_position.waypoint, 0);
        assert!(!empty_position.out_of_range);
        let floor = sl_physics::math::Affine([
            [300.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, -0.5],
            [0.0, 0.0, 100.0, 0.0],
        ]);
        let physics = sl_physics::PhysicsWorld::new(
            sl_physics::Layers {
                names: vec!["Default".into()],
                collision_matrix: vec![1],
            },
            vec![],
            vec![(sl_physics::Shape::Box, floor, 0, false, 0, 0)],
        );
        let mut prediction = Prediction::new(
            &cfg,
            Activation {
                position: [127.9, 0.2, 0.0],
                velocity: [10.0, -5.0, 0.0],
            },
            10.0,
            &waypoints,
            &physics,
            1,
        );
        let contact = prediction.next;
        assert!(contact.relative.out_of_range && contact.vertical_speed > 0.0);
        assert!(!prediction.out_of_bounds);
        prediction.advance(
            &cfg,
            &physics,
            1,
            &waypoints,
            &mut World::new(),
            &mut MirrorServer::new(sl_net::ServerConfig::default()),
            7,
            3,
            10.0,
        );
        assert!(prediction.out_of_bounds);
        assert_eq!(prediction.buffer.len(), 1);
        assert!(prediction.buffer[0].time > contact.time);
    }
}

#[cfg(test)]
#[path = "../../tests/scp_throwables/native_scp018.rs"]
mod native_replay;
