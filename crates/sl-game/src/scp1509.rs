//! SCP-1509 "Blade of Rebirth" (`Scp1509Item`, `MeleeAutoSync`, `IHumeShieldProvider`,
//! `Scp1509DamageHandler`, spectator resurrection, and `Scp1509Resurrected` status effect).
//!
//! Wave 2 owner: Slice 9c (`author-scp1509`).

use std::collections::HashMap;

use mirror_proto::ReadError;

use crate::firearms::{AddReason, Effect};
use crate::hume_shield::HumeProvider;

#[derive(Clone, Debug, Default)]
pub struct Scp1509Template {
    pub raw: serde_json::Value,
}

impl Scp1509Template {
    pub fn parse(item: &serde_json::Value) -> Option<Self> {
        Some(Self { raw: item.clone() })
    }
}

#[derive(Clone, Debug, Default)]
pub struct Instance {
    pub next_resurrect_time: f64,
    pub equipped: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Scp1509s {
    pub template: Option<Scp1509Template>,
    pub instances: HashMap<u16, Instance>,
}

impl Scp1509s {
    pub fn new(template: Option<Scp1509Template>) -> Self {
        Self {
            template,
            instances: HashMap::new(),
        }
    }

    pub fn get(&self, serial: u16) -> Option<&Instance> {
        self.instances.get(&serial)
    }

    pub fn hume_provider(&self, _serial: u16) -> Option<HumeProvider> {
        None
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
