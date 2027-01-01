//! EXPERIMENT ONLY, not a production parity claim.
//! Keep explicit hard CCD as a backstop, add Rapier's speculative contacts only
//! for ordinary single-cuboid moving pickups whose one-step translation exceeds
//! the normal prediction horizon. No global constants or tuning.
use super::Dynamics;
use rapier3d::prelude as r;

pub(super) fn prepare(sim: &mut Dynamics) {
    let params = sim.world.integration_parameters;
    let dt = params.dt;
    let normal_prediction = params.prediction_distance();
    let gravity = sim.world.gravity.length();
    let mut changes = Vec::new();
    for &handle in &sim.pickup_angular_caps {
        let Some(body) = sim.world.bodies.get(handle) else {
            continue;
        };
        let id = body.user_data as u32;
        let one_solid_cuboid = body.colliders().len() == 1
            && body
                .colliders()
                .first()
                .and_then(|&h| sim.world.colliders.get(h))
                .is_some_and(|c| {
                    c.is_enabled() && !c.is_sensor() && c.shape().as_cuboid().is_some()
                });
        #[cfg(feature = "experimental-ordinary-zero-spin-qa")]
        let qa_eligible = sim.experimental_zero_spin_eligible.contains(&handle);
        #[cfg(not(feature = "experimental-ordinary-zero-spin-qa"))]
        let qa_eligible = true;
        let requested = if qa_eligible
            && dt.is_finite()
            && dt > 0.0
            && params.max_ccd_substeps <= 1
            && body.is_enabled()
            && body.is_dynamic()
            && !body.is_sleeping()
            && body.is_ccd_enabled()
            && one_solid_cuboid
            && !sim.watched.contains(&id)
            && body.locked_axes().is_empty()
            && body.linear_damping() == 0.0
            && body.user_force() == r::Vector::ZERO
            && body.user_torque() == r::Vector::ZERO
        {
            // Upper bound for translation at the current speed with a whole
            // step of gravity. Rapier caps the *linear* predictive sweep by
            // this distance; angular speculative semantics still differ from Unity.
            let distance =
                (body.linvel().length() + gravity * body.gravity_scale().abs() * dt) * dt;
            if distance.is_finite() && distance > normal_prediction {
                distance
            } else {
                0.0
            }
        } else {
            0.0
        };
        if body.soft_ccd_prediction() != requested {
            changes.push((id, handle, requested));
        }
    }
    changes.sort_unstable_by_key(|(id, _, _)| *id);
    for (_, handle, prediction) in changes {
        sim.world.bodies[handle].set_soft_ccd_prediction(prediction);
        // Never disable hard CCD or modify velocity, sleep, contact or material settings.
    }
}
