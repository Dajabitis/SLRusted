use rapier3d::prelude as r;

#[derive(Clone, Copy)]
pub(super) struct Contacts {
    pub gravity: r::Vector,
    pub dt: f32,
    pub bounce_threshold: Option<f32>,
    pub legacy_patch_friction: bool,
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
            && velocity.clone().all(|v| -v.dot(normal) < min_speed)
        {
            *contact.restitution = 0.0;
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
