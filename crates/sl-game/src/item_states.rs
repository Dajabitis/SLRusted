use mirror_proto::{NetworkWriter, message_id, pack};

pub const RADIO_COMMAND: &str = "InventorySystem.Items.Radio.ClientRadioCommandMessage";
pub const RADIO_STATUS: &str = "InventorySystem.Items.Radio.RadioStatusMessage";
pub const LIGHT_MESSAGE: &str =
    "InventorySystem.Items.ToggleableLights.FlashlightNetworkHandler+FlashlightMessage";

#[derive(Clone, Copy, Debug)]
pub struct RadioState {
    pub enabled: bool,
    pub range: u8,
    pub battery: f32,
}

impl Default for RadioState {
    fn default() -> Self {
        Self {
            enabled: true,
            range: 1,
            battery: 1.0,
        }
    }
}

impl RadioState {
    pub fn percent(&self) -> u8 {
        (self.battery.clamp(0.0, 1.0) * 100.0).round_ties_even() as u8
    }
    pub fn command(&mut self, command: u8, ranges: usize) {
        match command {
            0 if self.battery > 0.0 => self.enabled = true,
            1 => self.enabled = false,
            2 if ranges > 0 => self.range = (self.range + 1) % ranges as u8,
            _ => {}
        }
    }
    pub fn message(&self, net_id: u32) -> Vec<u8> {
        let mut w = NetworkWriter::new();
        w.write_i8(if self.enabled { self.range as i8 } else { -1 })
            .write_u8(self.percent())
            .write_u32(net_id);
        pack(message_id(RADIO_STATUS), w.as_bytes())
    }
}

pub fn light_message(serial: u16, enabled: bool) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    w.write_u16(serial).write_bool(enabled);
    pack(message_id(LIGHT_MESSAGE), w.as_bytes())
}
