//! Breakable facility windows (`BreakableWindow` / `BreakableWindowStatus` SyncVar + physics
//! collider group toggling).
//!
//! Wave 2 owner: Slice 8 (`author-destructibles`).

use std::collections::HashMap;

use sl_net::world::World;
use sl_physics::PhysicsWorld;
use sl_proto::{ObjectTemplate, Schema};

use crate::geometry::Vec3;

#[derive(Clone, Debug)]
pub struct WindowInstance {
    pub net_id: u32,
    pub component: usize,
    pub template: ObjectTemplate,
    pub position: Vec3,
    pub rotation: [f32; 4],
    pub max_health: f32,
    pub health: f32,
    pub broken: bool,
    /// PreventSCPs (`_preventScps` / damage filter).
    pub prevent_scps: bool,
}

#[derive(Clone, Debug, Default)]
pub struct BreakableWindows {
    pub windows: HashMap<u32, WindowInstance>,
}

impl BreakableWindows {
    pub fn add_from_template(
        &mut self,
        net_id: u32,
        template: &ObjectTemplate,
        position: Vec3,
        rotation: [f32; 4],
    ) -> bool {
        let Some(component) = template.behaviour_index("BreakableWindow") else {
            return false;
        };
        let b = &template.behaviours[component];
        let health = b
            .settings
            .get("health")
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(30.0) as f32;
        let prevent_scps = b
            .settings
            .get("_preventScps")
            .and_then(serde_json::Value::as_i64)
            .unwrap_or(0)
            != 0;
        self.windows.insert(
            net_id,
            WindowInstance {
                net_id,
                component,
                template: template.clone(),
                position,
                rotation,
                max_health: health,
                health,
                broken: false,
                prevent_scps,
            },
        );
        true
    }

    pub fn handles(&self, net_id: u32) -> bool {
        self.windows.contains_key(&net_id)
    }

    pub fn is_broken(&self, net_id: u32) -> bool {
        self.windows.get(&net_id).is_some_and(|w| w.broken)
    }

    pub fn sync_physics(&self, physics: &mut PhysicsWorld) {
        for (&net_id, w) in &self.windows {
            physics.set_group_enabled(net_id, !w.broken);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn apply_damage(
        &mut self,
        _net_id: u32,
        _damage: f32,
        _attacker_is_scp: bool,
        _schema: &Schema,
        _world: &mut World,
        _physics: Option<&mut PhysicsWorld>,
    ) -> bool {
        // Full BreakableWindow.Damage + SyncStatus + collider group disabling implemented in
        // Wave 2 Slice 8 (`author-destructibles`).
        false
    }
}
