//! Jailbird (`JailbirdItem`, `JailbirdHitreg`, `JailbirdDeteriorationTracker`, `JailbirdPickup`
//! `Wear` SyncVar, `IMovementInputModifier` charge lock, and `Broken` explosion).
//!
//! Wave 2 owner: Slice 9b (`author-jailbird`).

use std::collections::HashMap;

use mirror_proto::ReadError;

use crate::firearms::{AddReason, DropAction, Effect};
use crate::geometry::Vec3;
use crate::motor::MobilityModifiers;

/// `JailbirdWearState` (verified from `schema.json`).
pub mod wear {
    pub const HEALTHY: i32 = 0;
    pub const LOW_WEAR: i32 = 1;
    pub const MEDIUM_WEAR: i32 = 2;
    pub const HIGH_WEAR: i32 = 3;
    pub const ALMOST_BROKEN: i32 = 4;
    pub const BROKEN: i32 = 5;
}

#[derive(Clone, Debug, Default)]
pub struct JailbirdTemplate {
    pub raw: serde_json::Value,
}

impl JailbirdTemplate {
    pub fn parse(item: &serde_json::Value) -> Option<Self> {
        Some(Self { raw: item.clone() })
    }
}

#[derive(Clone, Debug, Default)]
pub struct Instance {
    pub total_damage_dealt: f32,
    pub total_charges: i32,
    pub wear_state: i32,
    pub equipped: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Jailbirds {
    pub template: Option<JailbirdTemplate>,
    pub instances: HashMap<u16, Instance>,
}

impl Jailbirds {
    pub fn new(template: Option<JailbirdTemplate>) -> Self {
        Self {
            template,
            instances: HashMap::new(),
        }
    }

    pub fn get(&self, serial: u16) -> Option<&Instance> {
        self.instances.get(&serial)
    }

    pub fn allow_holster(&self, _serial: u16) -> bool {
        true
    }

    pub fn on_before_drop(&self, serial: u16) -> DropAction {
        if self
            .instances
            .get(&serial)
            .is_some_and(|i| i.wear_state >= wear::BROKEN)
        {
            DropAction::Destroy
        } else {
            DropAction::SpawnPickup
        }
    }

    pub fn pickup_wear(&self, serial: u16) -> i32 {
        self.instances
            .get(&serial)
            .map_or(wear::HEALTHY, |i| i.wear_state)
    }

    pub fn mobility_modifiers(&self, _serial: u16, _camera_forward: Vec3) -> MobilityModifiers {
        MobilityModifiers::default()
    }

    pub fn new_player_sync(&self) -> Vec<(u16, i32, Vec<u8>)> {
        Vec::new()
    }

    pub fn on_added(&mut self, serial: u16, _reason: AddReason) -> Vec<Effect> {
        self.instances.entry(serial).or_default();
        Vec::new()
    }

    pub fn destroy_serial(&mut self, serial: u16) {
        self.instances.remove(&serial);
    }

    pub fn on_equipped(&mut self, serial: u16, _now: f64) -> Vec<Effect> {
        let inst = self.instances.entry(serial).or_default();
        inst.equipped = true;
        Vec::new()
    }

    pub fn on_holstered(&mut self, serial: u16) -> Vec<Effect> {
        if let Some(inst) = self.instances.get_mut(&serial) {
            inst.equipped = false;
        }
        Vec::new()
    }

    pub fn on_command(
        &mut self,
        _serial: u16,
        _payload: &[u8],
        _now: f64,
    ) -> Result<Vec<Effect>, ReadError> {
        Ok(Vec::new())
    }
}
