//! EXPERIMENT ONLY: enroll ordinary moving pickups in the existing one-shot,
//! collision-bounded free-flight gravity displacement correction. Hard CCD can
//! clamp a step before a manifold is published, so additionally require the
//! observed rigid-body COM and velocity to match unobstructed Rapier substeps.
use super::Dynamics;
use rapier3d::prelude as r;

pub(super) struct Snapshot {
    handle: r::RigidBodyHandle,
    com: r::Vector,
    velocity: r::Vector,
    expected_com: r::Vector,
    expected_velocity: r::Vector,
}

fn eligible(body: &r::RigidBody) -> bool {
    body.is_enabled()
        && body.is_dynamic()
        && !body.is_sleeping()
        && body.is_ccd_enabled()
        && body.gravity_scale() != 0.0
        && body.linear_damping() == 0.0
        && body.locked_axes().is_empty()
        && body.user_force() == r::Vector::ZERO
        && body.user_torque() == r::Vector::ZERO
}

pub(super) fn enroll(sim: &mut Dynamics, handle: r::RigidBodyHandle) {
    #[cfg(feature = "experimental-ordinary-zero-spin-qa")]
    if !sim.experimental_zero_spin_eligible.contains(&handle) {
        return;
    }
    if sim.contact_settings.is_some() && eligible(&sim.world.bodies[handle]) {
        if sim.experimental_raw_falls.insert(handle) {
            sim.inventory_falls.push(handle);
        }
    }
}

pub(super) fn stop(sim: &mut Dynamics, handle: r::RigidBodyHandle) {
    if sim.experimental_raw_falls.remove(&handle) {
        sim.inventory_falls.retain(|&candidate| candidate != handle);
    }
}

pub(super) fn prepare(sim: &mut Dynamics) -> Vec<Snapshot> {
    let params = sim.world.integration_parameters;
    let dt = params.dt;
    let n = params.num_solver_iterations as f32;
    let mut rejected = Vec::new();
    let mut snapshots = Vec::new();
    for &handle in &sim.inventory_falls {
        if !sim.experimental_raw_falls.contains(&handle) {
            continue;
        }
        let Some(body) = sim.world.bodies.get(handle) else {
            rejected.push(handle);
            continue;
        };
        if !eligible(body)
            || sim.transported.contains(&handle)
            || !dt.is_finite()
            || dt <= 0.0
            || params.max_ccd_substeps > 1
            || n <= 1.0
        {
            rejected.push(handle);
            continue;
        }
        let com = *body.position() * body.local_center_of_mass();
        let velocity = body.linvel();
        let gravity = sim.world.gravity * body.gravity_scale();
        let expected_com = com + velocity * dt + gravity * (dt * dt * (n + 1.0) / (2.0 * n));
        let expected_velocity = velocity + gravity * dt;
        snapshots.push(Snapshot {
            handle,
            com,
            velocity,
            expected_com,
            expected_velocity,
        });
    }
    for handle in rejected {
        stop(sim, handle);
    }
    snapshots
}

// Only f32 roundoff tolerance, not a physical displacement/velocity allowance.
// A nearby obstacle is still rejected by free_fall::finish's full extra sweep.
fn close(actual: r::Vector, expected: r::Vector, before: r::Vector) -> bool {
    actual
        .to_array()
        .into_iter()
        .zip(expected.to_array())
        .zip(before.to_array())
        .all(|((a, e), b)| {
            a.is_finite()
                && e.is_finite()
                && b.is_finite()
                && (a - e).abs() <= 8.0 * f32::EPSILON * (1.0 + a.abs().max(e.abs()).max(b.abs()))
        })
}

pub(super) fn prune_after(sim: &mut Dynamics, snapshots: Vec<Snapshot>) {
    for s in snapshots {
        let same_free_step = sim.world.bodies.get(s.handle).is_some_and(|body| {
            eligible(body)
                && close(
                    *body.position() * body.local_center_of_mass(),
                    s.expected_com,
                    s.com,
                )
                && close(body.linvel(), s.expected_velocity, s.velocity)
        });
        if !same_free_step {
            stop(sim, s.handle);
        }
    }
}

pub(super) fn retain_pending(sim: &mut Dynamics) {
    // Existing free_fall::finish removes active, blocked or transported falls.
    // Never re-enroll this body's first-flight correction after contact.
    sim.experimental_raw_falls
        .retain(|h| sim.inventory_falls.contains(h));
}
