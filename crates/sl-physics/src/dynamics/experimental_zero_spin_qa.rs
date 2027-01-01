//! Local QA only: measure an initially translating cuboid without authored spin.
//! The classifier is set once at successful ordinary spawn, never from a later
//! solver angular velocity. A collision may create spin without changing the
//! class; external impulses, watches, relocation, shape changes and sleep end
//! eligibility permanently. No item IDs, mass or aspect-ratio thresholds.
use super::{Dynamics, Motion, experimental_moving_gravity};
use rapier3d::prelude as r;

fn still_eligible(sim: &Dynamics, handle: r::RigidBodyHandle) -> bool {
    let Some(body) = sim.world.bodies.get(handle) else {
        return false;
    };
    sim.contact_settings.is_some()
        && sim.world.integration_parameters.max_ccd_substeps == 1
        && body.is_enabled()
        && body.is_dynamic()
        && !body.is_sleeping()
        && body.is_ccd_enabled()
        && body.gravity_scale() != 0.0
        && body.linear_damping() == 0.0
        && body.locked_axes().is_empty()
        && body.user_force() == r::Vector::ZERO
        && body.user_torque() == r::Vector::ZERO
        && !sim.watched.contains(&(body.user_data as u32))
        && !sim.transported.contains(&handle)
        && !sim.inside_chamber_waypoint(handle)
        && body.colliders().len() == 1
        && body
            .colliders()
            .first()
            .and_then(|&h| sim.world.colliders.get(h))
            .is_some_and(|c| c.is_enabled() && !c.is_sensor() && c.shape().as_cuboid().is_some())
}

pub(super) fn enroll(sim: &mut Dynamics, handle: r::RigidBodyHandle, motion: Motion) {
    if motion.velocity != [0.0; 3]
        && motion.velocity.into_iter().all(f32::is_finite)
        && motion.angular_velocity == [0.0; 3]
        && still_eligible(sim, handle)
    {
        sim.experimental_zero_spin_eligible.insert(handle);
    }
}

pub(super) fn cancel(sim: &mut Dynamics, handle: r::RigidBodyHandle) {
    if sim.experimental_zero_spin_eligible.remove(&handle) {
        experimental_moving_gravity::stop(sim, handle);
        if let Some(body) = sim.world.bodies.get_mut(handle) {
            if body.soft_ccd_prediction() != 0.0 {
                body.set_soft_ccd_prediction(0.0);
            }
        }
    }
}

pub(super) fn prune(sim: &mut Dynamics) {
    let mut invalid: Vec<_> = sim
        .experimental_zero_spin_eligible
        .iter()
        .copied()
        .filter(|&handle| !still_eligible(sim, handle))
        .collect();
    invalid.sort_unstable_by_key(|&h| sim.world.bodies.get(h).map_or(0, |b| b.user_data));
    for handle in invalid {
        cancel(sim, handle);
    }
}
