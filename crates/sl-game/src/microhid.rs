//! Micro-HID (`MicroHIDItem`, `EnergyManagerModule`, `CycleControllerModule`, `WindupControllerModule`,
//! `PrimaryFireModeModule`, `ChargeFireModeModule`, `BrokenFireModeModule`, `BrokenSyncModule`,
//! `InputSyncModule`, `DrawAndInspectorModule`).
//!
//! Wave 2 owner: Slice 9a (`author-microhid`).

use std::collections::HashMap;

use mirror_proto::ReadError;

use crate::firearms::{AddReason, Effect};
use crate::motor::MobilityModifiers;

#[derive(Clone, Debug, Default)]
pub struct MicroHidTemplate {
    pub raw: serde_json::Value,
}

impl MicroHidTemplate {
    pub fn parse(item: &serde_json::Value) -> Option<Self> {
        Some(Self { raw: item.clone() })
    }
}

#[derive(Clone, Debug)]
pub struct Instance {
    pub energy: f32,
    pub broken: bool,
    pub equipped: bool,
}

impl Default for Instance {
    fn default() -> Self {
        Self {
            energy: 1.0,
            broken: false,
            equipped: false,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct MicroHids {
    pub template: Option<MicroHidTemplate>,
    pub instances: HashMap<u16, Instance>,
}

impl MicroHids {
    pub fn new(template: Option<MicroHidTemplate>) -> Self {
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

    pub fn mobility_modifiers(&self, _serial: u16, _scp1853_immune: bool) -> MobilityModifiers {
        MobilityModifiers::default()
    }

    pub fn new_player_sync(&self) -> Vec<(u16, i32, Vec<u8>)> {
        Vec::new()
    }

    pub fn on_added(&mut self, serial: u16, _reason: AddReason) -> Vec<Effect> {
        self.instances.entry(serial).or_default();
        Vec::new()
    }

    /// World pickups and inventory items share the same `serial`: removing from inventory on drop
    /// keeps the instance state (`energy`, `broken`); `destroy_serial` deletes it permanently.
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

    pub fn set_scp914_state(
        &mut self,
        serial: u16,
        broken: Option<bool>,
        energy: Option<f32>,
    ) -> Vec<Effect> {
        let inst = self.instances.entry(serial).or_default();
        if let Some(b) = broken {
            inst.broken = b;
        }
        if let Some(e) = energy {
            inst.energy = e.clamp(0.0, 1.0);
        }
        Vec::new()
    }
}
