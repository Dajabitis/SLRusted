//! SCP-018 superball projectile config and bounce state (`Scp018Projectile`).
//!
//! Before the first hard enough bounce the ball is a standard pickup with the extracted
//! `bounciness` and friction. On a collision whose incoming speed squared reaches
//! `_activationVelocitySqr` the original replaces the pickup physics with `Scp018Physics`: the
//! ball keeps bouncing with `_onBounceVelocityAddition` up to `_maximumVelocity`, damages players
//! it flies through, breaks windows and doors it bounces against and detonates `_fuseTime`
//! seconds after the activation.

use mirror_proto::{NetworkWriter, RemoteCall, function_hash};
use sl_mapgen::curve::AnimationCurve;
use sl_mapgen::data::AnimationCurveData;
use sl_net::server::RELIABLE;
use sl_net::{MirrorServer, world::World};
use sl_physics::{Hit, PhysicsWorld};

use crate::geometry::{Vec3, add, dot, length, scale, sub};
use crate::waypoints::{RelativePosition, Waypoints};

use super::{GRAVITY, RawProjectile};

/// `Scp018Projectile.RpcPlayBounce` and its override of `SendPhysicsModuleRpc`. The 16-bit
/// values are the hashes recorded for these signatures in the 14.2.9 schema.
pub const RPC_BOUNCE: &str = "System.Void InventorySystem.Items.ThrowableProjectiles.Scp018Projectile::RpcPlayBounce(System.Single)";
pub const RPC_PHYSICS: &str = "System.Void InventorySystem.Items.ThrowableProjectiles.Scp018Projectile::SendPhysicsModuleRpc(System.ArraySegment`1<System.Byte>)";

/// `Scp018Physics.PrecalcTime` and `PrecomputeNextBounce`'s `0.1f` step.
const PRECALC_TIME: f64 = 0.2;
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
        Some(Self {
            friendly_fire_time: f64::from(field("_friendlyFireTime")?),
            max_velocity: field("_maximumVelocity")?,
            on_bounce_velocity_addition: field("_onBounceVelocityAddition")?,
            activation_velocity_sqr: field("_activationVelocitySqr")?,
            door_damage_multiplier: field("_doorDamageMultiplier")?,
            scp_damage_multiplier: field("_scpDamageMultiplier")?,
            bounce_hitreg_radius: field("_bounceHitregRadius")?,
            flyby_hitreg_radius: field("_flybyHitregRadius")?,
            damage_over_velocity,
        })
    }

    /// `TimeGrenade.TargetTime` stays zero until `ServerActivate`, so the ball does not detonate
    /// before its first hard bounce.
    pub(crate) fn initial_end(&self, _now: f64, _fuse: f64) -> f64 {
        f64::INFINITY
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
    /// A pre-activation `ProcessCollision` collision, rendered as `MakeCollisionSound` on clients.
    BounceSound { vel_sqr: f32 },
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
#[derive(Clone, Copy, Debug)]
pub(crate) struct Activation {
    pub(crate) position: Vec3,
    pub(crate) velocity: Vec3,
}

#[derive(Clone, Copy, Debug)]
struct BounceData {
    time: f64,
    relative: RelativePosition,
    vertical_speed: f32,
}

/// `Scp018Physics.ServerUpdatePrediction`: the server predicts bounces ahead of time and sends
/// each one as a `SendPhysicsModuleRpc`. The client reconstructs the ball from these points.
#[derive(Clone, Debug)]
pub(crate) struct Prediction {
    last_time: f64,
    last_velocity: Vec3,
    last_position: RelativePosition,
    out_of_bounds: bool,
}

impl Prediction {
    /// `Scp018Physics` constructor: seed the trajectory and compute the first `_nextBounce`
    /// without sending it (the first RPC is sent on the following update).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        cfg: &Config,
        radius: f32,
        activation: Activation,
        time: f64,
        waypoints: &Waypoints,
        physics: &PhysicsWorld,
        mask: u32,
    ) -> Self {
        let mut prediction = Self {
            last_time: time,
            last_velocity: activation.velocity,
            last_position: waypoints.relative(activation.position),
            out_of_bounds: false,
        };
        let _ = prediction.precompute_next(cfg, radius, physics, mask, waypoints);
        prediction
    }

    /// `Scp018Physics.PrecomputeNextBounce`, with the same sphere cast, gravity step and
    /// `_onBounceVelocityAddition` cap as the original.
    fn precompute_next(
        &mut self,
        cfg: &Config,
        radius: f32,
        physics: &PhysicsWorld,
        mask: u32,
        waypoints: &Waypoints,
    ) -> Option<BounceData> {
        let speed = length(self.last_velocity);
        let max_dis = speed * PREDICTION_STEP;
        let direction = if speed > f32::EPSILON {
            scale(self.last_velocity, 1.0 / speed)
        } else {
            [0.0; 3]
        };
        let origin = waypoints.world(&self.last_position);
        let hit = (max_dis > f32::EPSILON).then(|| {
            physics.sphere_cast(
                origin,
                radius.max(0.05),
                direction,
                max_dis + CAST_MARGIN,
                mask,
            )
        });
        match hit.flatten() {
            Some(hit) => {
                let point = sub(
                    add(hit.point, scale(hit.normal, radius)),
                    scale(direction, CAST_MARGIN),
                );
                self.last_time += f64::from(hit.distance / speed.max(f32::EPSILON));
                self.last_velocity = bounce_velocity(cfg, self.last_velocity, hit.normal);
                self.last_position = waypoints.relative(point);
            }
            None => {
                self.last_time += f64::from(PREDICTION_STEP);
                self.last_velocity = add(self.last_velocity, scale(GRAVITY, PREDICTION_STEP));
                self.last_position = waypoints.relative(add(origin, scale(direction, max_dis)));
            }
        }
        if self.last_position.out_of_range {
            self.out_of_bounds = true;
        }
        Some(BounceData {
            time: self.last_time,
            relative: self.last_position,
            vertical_speed: self.last_velocity[1],
        })
    }

    /// `Scp018Physics.ServerUpdatePrediction`: keep the client's queue at least
    /// `PrecalcTime` ahead of network time.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn advance(
        &mut self,
        cfg: &Config,
        radius: f32,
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
            let Some(data) = self.precompute_next(cfg, radius, physics, mask, waypoints) else {
                return;
            };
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
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ProjectileState {
    pub(crate) activated_at: Option<f64>,
    /// `Scp018Physics._lastVelocity`: updated by `RegisterBounce`.
    pub(crate) last_velocity: f32,
    pub(crate) activation: Option<Activation>,
    pub(crate) prediction: Option<Prediction>,
    pub(crate) events: Vec<Event>,
}

/// `Scp018Physics.BounceTrajectory`: reflect the velocity and add
/// `_onBounceVelocityAddition` up to `_maximumVelocity`.
fn bounce_velocity(cfg: &Config, incoming: Vec3, normal: Vec3) -> Vec3 {
    let reflected = sub(incoming, scale(normal, 2.0 * dot(incoming, normal)));
    let speed = length(reflected);
    if speed <= f32::EPSILON {
        return [0.0; 3];
    }
    let target = (length(incoming) + cfg.on_bounce_velocity_addition).min(cfg.max_velocity);
    scale(reflected, target / speed)
}

/// `Scp018Projectile.ProcessCollision` + `Scp018Physics.BounceTrajectory`. `incoming` is the
/// velocity just before the generic integrator damped it; `fuse` is `TimeGrenade._fuseTime`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn on_bounce(
    cfg: &Config,
    state: &mut ProjectileState,
    incoming: Vec3,
    _position: &mut Vec3,
    velocity: &mut Vec3,
    end: &mut f64,
    resting: &mut bool,
    hit: &Hit,
    fuse: f64,
    sim_time: f64,
) -> bool {
    let speed_sqr = dot(incoming, incoming);
    let speed = length(incoming);
    let was_activated = state.activated_at.is_some();
    if !was_activated {
        // `ProcessCollision` sends the sound before it tests the activation threshold.
        state.events.push(Event::BounceSound { vel_sqr: speed_sqr });
    }
    if !was_activated && speed_sqr >= cfg.activation_velocity_sqr {
        state.activated_at = Some(sim_time);
        // `SetupModule`: `_lastVelocity = pickupStandardPhysics.Rb.linearVelocity`, then
        // `ServerActivate` starts the fuse.
        state.last_velocity = speed;
        state.activation = Some(Activation {
            position: *_position,
            velocity: incoming,
        });
        *end = sim_time + fuse;
    } else if was_activated {
        // `RegisterBounce`: the just finished segment's speed becomes the damage velocity.
        state.last_velocity = speed;
        state.events.push(Event::Bounce {
            position: *_position,
            damage: cfg.damage_at(speed),
        });
    }
    if state.activated_at.is_none() {
        // A standard pickup: keep the integrator's own bounce.
        return false;
    }
    *velocity = bounce_velocity(cfg, incoming, hit.normal);
    // `Scp018Physics` drives the rigidbody itself, so the ball never falls asleep.
    *resting = false;
    false
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use mirror_proto::{NetworkReader, NetworkWriter, function_hash};
    use serde_json::json;
    use sl_mapgen::data::{AnimationCurveData, KeyframeData};
    use sl_physics::Hit;

    use super::*;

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
        }
    }

    fn hit(normal: Vec3) -> Hit {
        Hit {
            distance: 0.0,
            point: [0.0; 3],
            normal,
            layer: 0,
            group: 0,
            owner: 0,
            instance: 0,
        }
    }

    fn bounce(
        cfg: &Config,
        state: &mut ProjectileState,
        incoming: Vec3,
        time: f64,
    ) -> (Vec3, f64, bool) {
        let mut position = [0.0; 3];
        let mut velocity = [9.0, 9.0, 9.0];
        let mut end = f64::INFINITY;
        let mut resting = false;
        let exploded = on_bounce(
            cfg,
            state,
            incoming,
            &mut position,
            &mut velocity,
            &mut end,
            &mut resting,
            &hit([0.0, 1.0, 0.0]),
            80.0,
            time,
        );
        (velocity, end, exploded || resting)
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
        assert_eq!(cfg.initial_end(5.0, 80.0), f64::INFINITY);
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
        let (velocity, end, _) = bounce(&cfg, &mut state, [0.0, -3.0, 0.0], 1.0);
        assert_eq!(state.activated_at, None);
        assert_eq!(velocity, [9.0, 9.0, 9.0]);
        assert_eq!(end, f64::INFINITY);
        assert!(
            matches!(state.events.as_slice(), [Event::BounceSound { vel_sqr }] if *vel_sqr == 9.0)
        );
    }

    #[test]
    fn a_hard_bounce_activates_the_ball_and_starts_the_fuse() {
        let cfg = Config::resolve(&raw()).unwrap();
        let mut state = ProjectileState::default();
        let (velocity, end, _) = bounce(&cfg, &mut state, [0.0, -5.0, 0.0], 2.0);
        assert_eq!(state.activated_at, Some(2.0));
        assert_eq!(end, 82.0);
        assert_eq!(state.last_velocity, 5.0);
        assert!((velocity[1] - 5.15).abs() < 1e-4, "{velocity:?}");
        assert!(
            matches!(state.events.as_slice(), [Event::BounceSound { vel_sqr }] if *vel_sqr == 25.0),
            "the activation bounce plays a sound but deals no damage: {:?}",
            state.events
        );
    }

    #[test]
    fn later_bounces_damage_and_cap_the_velocity() {
        let cfg = Config::resolve(&raw()).unwrap();
        let mut state = ProjectileState::default();
        bounce(&cfg, &mut state, [0.0, -5.0, 0.0], 2.0);
        let (velocity, _end, _) = bounce(&cfg, &mut state, [0.0, -70.0, 0.0], 3.0);
        assert_eq!(state.last_velocity, 70.0);
        assert!((length(velocity) - 60.0).abs() < 1e-3, "{velocity:?}");
        match state.events.as_slice() {
            [
                Event::BounceSound { vel_sqr },
                Event::Bounce { position, damage },
            ] => {
                assert_eq!(*vel_sqr, 25.0);
                assert_eq!(*position, [0.0; 3]);
                assert!((*damage - 60.0).abs() < 1e-2, "{damage}");
            }
            other => panic!("expected a sound and one bounce event: {other:?}"),
        }
    }
}
