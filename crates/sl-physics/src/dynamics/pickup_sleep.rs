//! Match the authored pickup quiet-energy threshold without bypassing Rapier island sleep.

use rapier3d::prelude as r;

use super::Dynamics;

pub(super) type Override = (r::RigidBodyHandle, f32);

fn ordinary_pickup(sim: &Dynamics, handle: r::RigidBodyHandle, body: &r::RigidBody) -> bool {
    // spawn_item registers normal pickup rigid bodies here, including ones
    // with an initial throw velocity. The separate active projectile spawn
    // and special watched pickups keep their existing motion lifecycle.
    sim.pickup_angular_caps.contains(&handle) && !sim.watched.contains(&(body.user_data as u32))
}

fn below_threshold(body: &r::RigidBody, threshold: f32) -> bool {
    let mass = body.mass();
    body.is_enabled()
        && body.is_dynamic()
        && !body.is_sleeping()
        && mass > 0.0
        && body.kinetic_energy() / mass < threshold
}

pub(super) fn prepare(sim: &mut Dynamics, overrides: &mut Vec<Override>) {
    let Some(settings) = sim.contact_settings else {
        return;
    };
    let required = r::RigidBodyActivation::default_time_until_sleep();
    for (&handle, &quiet_seconds) in &sim.sleep_energy_times {
        if quiet_seconds < required
            || sim.transported.contains(&handle)
            || sim.inside_chamber_waypoint(handle)
            || !sim.world.bodies.get(handle).is_some_and(|body| {
                ordinary_pickup(sim, handle, body)
                    && below_threshold(body, settings.sleep_energy_threshold)
            })
        {
            continue;
        }
        let activation = sim.world.bodies[handle].activation_mut();
        // Submit only this body's eligibility vote for the next island decision.
        // Calling RigidBody::sleep here would mark an individual body asleep while its
        // island is still active; the solver may then integrate it without support
        // constraints when a neighbor contacts it. Rapier must commit the whole island.
        // A zero wait is scoped to this step: the authored quiet-energy interval already elapsed.
        overrides.push((
            handle,
            std::mem::replace(&mut activation.time_until_sleep, 0.0),
        ));
    }
}

pub(super) fn finish(sim: &mut Dynamics, overrides: &mut Vec<Override>) {
    for (handle, original) in overrides.drain(..) {
        let activation = sim.world.bodies[handle].activation_mut();
        activation.time_until_sleep = original;
        if activation.sleeping {
            // The engine recorded a completed timer using the scoped setting.
            activation.time_since_can_sleep = original;
        }
    }

    let Some(settings) = sim.contact_settings else {
        return;
    };
    let threshold = settings.sleep_energy_threshold;
    if !threshold.is_finite() || threshold <= 0.0 {
        return;
    }
    let required = r::RigidBodyActivation::default_time_until_sleep();
    for &handle in &sim.pickup_angular_caps {
        if sim.world.bodies.get(handle).is_some_and(|body| {
            ordinary_pickup(sim, handle, body) && below_threshold(body, threshold)
        }) {
            let time = sim.sleep_energy_times.entry(handle).or_insert(0.0);
            *time = (*time + sim.fixed_step as f32).min(required);
        } else {
            sim.sleep_energy_times.remove(&handle);
        }
    }
}
