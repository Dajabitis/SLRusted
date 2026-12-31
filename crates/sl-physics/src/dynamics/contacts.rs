use std::{cmp::Ordering, collections::HashMap, sync::Mutex};

use rapier3d::prelude as r;

use crate::math::Vec3;

/// Exact collision-world placement of the other collider (never inferred by distance).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MapContact {
    pub group: u32,
    pub owner: u32,
    pub layer: u8,
    /// None for static placement, or the dynamic body's id.
    pub body: Option<u32>,
    /// Static instance index, or local placement index on body.
    pub instance: usize,
    /// Exported KeycardButton/CheckpointKeycardButton ColliderId on this GameObject.
    pub keycard_reader: Option<u8>,
}

impl MapContact {
    pub(super) fn from_instance(
        instance: &crate::Instance,
        body: Option<u32>,
        index: usize,
    ) -> Self {
        Self {
            group: instance.group,
            owner: instance.owner,
            layer: instance.layer,
            body,
            instance: index,
            keycard_reader: instance.keycard_reader,
        }
    }
}

/// A solid Rapier collider pair that started touching, from an item's perspective.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemContact {
    pub net_id: u32,
    pub other_item: Option<u32>,
    pub other_map: Option<MapContact>,
    pub mass: f32,
    pub position: Vec3,
    /// Points from the other collider toward this item.
    pub normal: Vec3,
    /// Item velocity minus the other body's velocity at the contact before solving.
    pub relative_velocity: Vec3,
    /// Difference of rigid-body linear velocities (Unity Collision.relativeVelocity).
    pub linear_relative_velocity: Vec3,
    /// Scaled time from this fixed step to the end of the dynamics update.
    pub seconds_before_update: f64,
}

impl ItemContact {
    pub(super) fn compare(&self, other: &Self) -> Ordering {
        self.net_id
            .cmp(&other.net_id)
            .then_with(|| self.other_item.cmp(&other.other_item))
            .then_with(|| {
                self.position
                    .iter()
                    .zip(other.position)
                    .map(|(left, right)| left.total_cmp(&right))
                    .find(|ordering| ordering.is_ne())
                    .unwrap_or(Ordering::Equal)
            })
            .then_with(|| self.other_map.cmp(&other.other_map))
    }
}

pub(super) struct ContactStarts<'a> {
    items: &'a HashMap<u32, r::RigidBodyHandle>,
    map_contacts: &'a HashMap<r::ColliderHandle, MapContact>,
    seconds_before_update: f64,
    output: Mutex<&'a mut Vec<ItemContact>>,
}

impl<'a> ContactStarts<'a> {
    pub(super) fn new(
        items: &'a HashMap<u32, r::RigidBodyHandle>,
        map_contacts: &'a HashMap<r::ColliderHandle, MapContact>,
        seconds_before_update: f64,
        output: &'a mut Vec<ItemContact>,
    ) -> Self {
        Self {
            items,
            map_contacts,
            seconds_before_update,
            output: Mutex::new(output),
        }
    }
}

impl r::EventHandler for ContactStarts<'_> {
    fn handle_collision_event(
        &self,
        bodies: &r::RigidBodySet,
        _colliders: &r::ColliderSet,
        event: r::CollisionEvent,
        pair: Option<&r::ContactPair>,
    ) {
        let (r::CollisionEvent::Started(..), Some(pair)) = (event, pair) else {
            return;
        };
        let Some((manifold, contact)) = pair
            .manifolds()
            .iter()
            .flat_map(|m| {
                m.data
                    .solver_contacts
                    .iter()
                    .map(move |contact| (&m.data, contact))
            })
            .min_by(|(_, a), (_, b)| a.dist.total_cmp(&b.dist))
        else {
            return;
        };
        let handles = [manifold.rigid_body1, manifold.rigid_body2];
        let sides = handles.map(|handle| handle.and_then(|h| bodies.get(h)));
        let ids = std::array::from_fn::<_, 2, _>(|side| {
            let body = sides[side]?;
            let id = body.user_data as u32;
            (self.items.get(&id).copied() == handles[side]).then_some(id)
        });
        let (first, second) = manifold.solver_contact_world_points(contact, bodies);
        let position = (first + second) * 0.5;
        let velocity = |side: usize, point| {
            sides[side].map_or(r::Vector::ZERO, |body| body.velocity_at_point(point))
        };
        let relative = velocity(0, first) - velocity(1, second);
        let linear = |side: usize| sides[side].map_or(r::Vector::ZERO, |body| body.linvel());
        let linear_relative = linear(0) - linear(1);
        let collider_handles = [pair.collider1, pair.collider2];
        for (side, normal, relative_velocity) in [
            (0, -manifold.normal, relative),
            (1, manifold.normal, -relative),
        ] {
            if let (Some(net_id), Some(body)) = (ids[side], sides[side]) {
                self.output
                    .lock()
                    .expect("physics contact event buffer")
                    .push(ItemContact {
                        net_id,
                        other_item: ids[1 - side],
                        other_map: self.map_contacts.get(&collider_handles[1 - side]).copied(),
                        mass: body.mass(),
                        position: position.to_array(),
                        normal: normal.to_array(),
                        relative_velocity: relative_velocity.to_array(),
                        linear_relative_velocity: (if side == 0 {
                            linear_relative
                        } else {
                            -linear_relative
                        })
                        .to_array(),
                        seconds_before_update: self.seconds_before_update,
                    });
            }
        }
    }

    fn handle_contact_force_event(
        &self,
        _: f32,
        _: &r::RigidBodySet,
        _: &r::ColliderSet,
        _: &r::ContactPair,
        _: f32,
    ) {
    }

    fn handle_soft_body_tear_event(&self, _: &r::SoftBodySet, _: &r::SoftBodyTearEvent) {}
}

#[derive(Clone, Copy)]
pub(super) struct Contacts {
    pub gravity: r::Vector,
    pub dt: f32,
    pub bounce_threshold: Option<f32>,
    pub legacy_patch_friction: bool,
    /// A complete gravity increment, only supplied for a real, unsplit step.
    pub restitution_gravity_step: Option<r::Vector>,
}

impl Contacts {
    fn simple_gravity_closing_speed(
        &self,
        first: Option<&r::RigidBody>,
        second: Option<&r::RigidBody>,
        normal: r::Vector,
        approach: f32,
    ) -> Option<f32> {
        let gravity_step = self.restitution_gravity_step?;
        let translating = |body: &r::RigidBody| {
            body.is_dynamic()
                && body.colliders().len() == 1
                && !body.is_sleeping()
                && body.locked_axes().is_empty()
                && body.linear_damping() == 0.0
                && body.angvel() == r::Vector::ZERO
                && body.user_force() == r::Vector::ZERO
                && body.user_torque() == r::Vector::ZERO
        };
        let fixed = |body: Option<&r::RigidBody>| body.is_none_or(|body| body.is_fixed());
        // Only a single-collider translating, gravity-driven ball against a
        // fixed surface: this is the measured native contact class. Compound,
        // two-body, moving/rotating, constrained, damped, and forced impacts
        // retain the existing solver model.
        let relative_delta = match (first, second) {
            (Some(body), other) if translating(body) && fixed(other) => {
                -gravity_step * body.gravity_scale()
            }
            (other, Some(body)) if fixed(other) && translating(body) => {
                gravity_step * body.gravity_scale()
            }
            _ => return None,
        };
        let corrected = approach - relative_delta.dot(normal);
        (approach > 0.0 && corrected.is_finite()).then_some(corrected)
    }
}

// PhysX PxSceneDesc::frictionOffsetThreshold defaults to 0.04 * length scale.
// Local Unity flat/tilted ordinary-cuboid sweep verifies meter-scale boundary:
// 0.0399 m gets friction; the first representable gap above 0.04 does not.
// Rapier exposes a coefficient per manifold, not per point; leave mixed
// manifolds untouched instead of dropping their valid friction constraints.
#[cfg(feature = "experimental-ordinary-box-friction-offset")]
fn all_beyond_native_friction_offset(mut gaps: impl Iterator<Item = f32>) -> bool {
    const FRICTION_OFFSET: f32 = 0.04;
    gaps.next().is_some_and(|gap| gap > FRICTION_OFFSET) && gaps.all(|gap| gap > FRICTION_OFFSET)
}
impl r::PhysicsHooks for Contacts {
    fn modify_solver_contacts(&self, context: &mut r::ContactModificationContext<'_>) {
        let first = &context.colliders[context.collider1];
        let second = &context.colliders[context.collider2];
        let first_body = context
            .rigid_body1
            .and_then(|body| context.bodies.get(body));
        let second_body = context
            .rigid_body2
            .and_then(|body| context.bodies.get(body));
        let Some(contact) = context.rigid_mut() else {
            return;
        };
        // PhysX's legacy patch solver can apply the accumulated normal force to two friction
        // anchors. The official box-on-box fixture reproduces that behavior. Single-point
        // contacts and other shape combinations keep Rapier's native coefficient.
        let anchors = if self.legacy_patch_friction
            && first.shape().as_cuboid().is_some()
            && second.shape().as_cuboid().is_some()
            && contact.solver_contacts.len() >= 2
        {
            2.0
        } else {
            1.0
        };
        let normal = *contact.normal;
        let delta_velocity = |a, b| {
            second_body.map_or(r::Vector::ZERO, |body| body.velocity_at_point(b))
                - first_body.map_or(r::Vector::ZERO, |body| body.velocity_at_point(a))
        };

        let velocity = contact
            .solver_contacts
            .iter()
            .map(|point| delta_velocity(point.anchor1, point.anchor2));
        if *contact.restitution > 0.0
            && let Some(min_speed) = self.bounce_threshold
        {
            // PhysX samples the normal speed after the whole step's gravity
            // increment, whereas Rapier seeds its restitution target using
            // the prepare-time velocity. The native sphere-floor matrix
            // confirms both the threshold and rebound magnitude. One point in
            // a manifold does not mean only one contact on a compound body.
            // Measure and adapt only primitive balls with one attached solid
            // collider; even a merged compound can have several manifolds.
            let dynamic_ball = |body: Option<&r::RigidBody>, collider: &r::Collider| {
                body.is_some_and(|body| body.is_dynamic())
                    && !collider.is_sensor()
                    && collider.shape().as_ball().is_some()
            };
            let simple = (*contact.restitution < 1.0
                && contact.solver_contacts.len() == 1
                && (dynamic_ball(first_body, first) || dynamic_ball(second_body, second)))
            .then(|| velocity.clone().next().unwrap())
            .and_then(|v| {
                let approach = -v.dot(normal);
                self.simple_gravity_closing_speed(first_body, second_body, normal, approach)
                    .map(|corrected| (approach, corrected))
            });
            if let Some((approach, corrected)) = simple {
                if corrected < min_speed {
                    *contact.restitution = 0.0;
                } else {
                    let coefficient = *contact.restitution * (corrected / approach);
                    // A coefficient >= 1 changes Rapier's persistent-contact
                    // behavior; never manufacture one from a sub-unit material.
                    // The corrected threshold may permit the bounce, while its
                    // authored coefficient stays unchanged (bounded partial parity).
                    if coefficient.is_finite() && (0.0..1.0).contains(&coefficient) {
                        *contact.restitution = coefficient;
                    }
                }
            } else if velocity.clone().all(|v| -v.dot(normal) < min_speed) {
                *contact.restitution = 0.0;
            }
        }
        #[cfg(feature = "experimental-ordinary-box-friction-offset")]
        {
            // Only the measured local ordinary moving pickup class: the parent
            // experiment is the sole path setting the soft CCD prediction.
            // Fixed cuboid support and unskinned geometry keep solver gap equal
            // to actual separation. Hard CCD remains enabled.
            let moving = |body: Option<&r::RigidBody>| {
                body.is_some_and(|b| {
                    b.is_dynamic()
                        && b.is_ccd_enabled()
                        && b.colliders().len() == 1
                        && b.soft_ccd_prediction() > 0.0
                })
            };
            let fixed = |body: Option<&r::RigidBody>| body.is_none_or(|b| b.is_fixed());
            if first.shape().as_cuboid().is_some()
                && second.shape().as_cuboid().is_some()
                && !first.is_sensor()
                && !second.is_sensor()
                && first.contact_skin() == 0.0
                && second.contact_skin() == 0.0
                && ((moving(first_body) && fixed(second_body))
                    || (moving(second_body) && fixed(first_body)))
                && all_beyond_native_friction_offset(contact.solver_contacts.iter().map(|p| p.dist))
            {
                *contact.friction = 0.0;
                return;
            }
        }
        let static1 = f32::from_bits(first.user_data as u32);
        let static2 = f32::from_bits(second.user_data as u32);
        *contact.friction *= anchors;
        if static1 == first.friction() && static2 == second.friction() {
            return;
        }
        // Rapier has one coefficient per manifold. Use grip once the tangential motion can be
        // stopped within one step of the kinetic-friction budget on a gravity-supported surface.
        // This approximates the transition to the PhysX static friction regime.
        let stop_speed = *contact.friction * self.gravity.dot(normal).abs() * self.dt;
        if velocity
            .map(|v| (v - normal * v.dot(normal)).length_squared())
            .all(|speed| speed <= stop_speed * stop_speed)
        {
            *contact.friction = anchors
                * r::CoefficientCombineRule::combine(
                    static1,
                    static2,
                    first.friction_combine_rule(),
                    second.friction_combine_rule(),
                );
        }
    }
}

#[cfg(all(test, feature = "experimental-ordinary-box-friction-offset"))]
mod friction_offset_tests {
    use super::all_beyond_native_friction_offset as suppress;
    #[test]
    fn native_friction_offset_requires_all_solver_points_beyond_threshold() {
        assert!(suppress([0.0401, 0.079].into_iter()));
        assert!(!suppress([0.04, 0.079].into_iter()));
        assert!(!suppress([0.0399, 0.079].into_iter()));
        assert!(!suppress([-0.001, 0.079].into_iter()));
        assert!(!suppress(std::iter::empty()));
        assert!(!suppress([f32::NAN].into_iter()));
    }
}
