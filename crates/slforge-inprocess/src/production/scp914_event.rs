use super::Host;
use sl_plugin_api::{Scp914ItemOutcome, Scp914ItemOutput, Scp914ItemSetting, Scp914ItemSource};

const WORLD: u8 = 0;
const INVENTORY: u8 = 1;
const RESERVE_AMMO: u8 = 2;
const HAS_POSITION: u8 = 1;
const HAS_AMMO_ROUNDS: u8 = 2;

// Defensive V1 bound per converted source. Never truncate a committed outcome.
const MAX_OUTPUTS: usize = 4096;

#[repr(C)]
#[derive(Default)]
struct Row {
    kind: u8,
    flags: u8,
    serial: u16,
    item_type: i32,
    net_id: u32,
    position: [f32; 3],
    rounds: u16,
    reserved: u16,
}

impl Row {
    fn encode(output: &Scp914ItemOutput) -> Option<Self> {
        #[allow(unreachable_patterns)]
        match *output {
            Scp914ItemOutput::WorldPickup {
                item_type,
                serial,
                net_id,
                position,
                ammo_rounds,
                ..
            } => {
                let mut flags = 0;
                if position.is_some() {
                    flags |= HAS_POSITION;
                }
                if ammo_rounds.is_some() {
                    flags |= HAS_AMMO_ROUNDS;
                }
                Some(Self {
                    kind: WORLD,
                    flags,
                    serial,
                    item_type,
                    net_id,
                    position: position.unwrap_or_default(),
                    rounds: ammo_rounds.unwrap_or_default(),
                    ..Default::default()
                })
            }
            Scp914ItemOutput::InventoryItem {
                item_type, serial, ..
            } => Some(Self {
                kind: INVENTORY,
                serial,
                item_type,
                ..Default::default()
            }),
            Scp914ItemOutput::ReserveAmmo {
                item_type, rounds, ..
            } => Some(Self {
                kind: RESERVE_AMMO,
                item_type,
                rounds,
                ..Default::default()
            }),
            _ => None,
        }
    }
}

#[repr(C)]
pub(super) struct Payload {
    scene: u64,
    outputs: *const Row,
    count: u32,
    row_size: u32,
    source_item_type: i32,
    source_net_id: u32,
    source_serial: u16,
    source_kind: u8,
    source_was_held: u8,
    setting: u8,
    reserved: [u8; 3],
}

pub(super) type Callback = unsafe extern "system" fn(*const Payload) -> i32;

impl Host {
    pub(super) fn scp914_item_outcome(&self, event: &Scp914ItemOutcome) -> Result<(), String> {
        let Some(callback) = &self.scp914_outcome_v1 else {
            return Ok(());
        };
        #[allow(unreachable_patterns)]
        let setting = match event.setting() {
            Scp914ItemSetting::Rough => 0,
            Scp914ItemSetting::Coarse => 1,
            Scp914ItemSetting::OneToOne => 2,
            Scp914ItemSetting::Fine => 3,
            Scp914ItemSetting::VeryFine => 4,
            _ => return Ok(()),
        };
        #[allow(unreachable_patterns)]
        let (source_kind, source_item_type, source_serial, source_net_id, source_was_held) =
            match event.source() {
                Scp914ItemSource::WorldPickup {
                    item_type,
                    serial,
                    net_id,
                    ..
                } => (WORLD, item_type, serial, net_id, 0),
                Scp914ItemSource::InventoryItem {
                    item_type,
                    serial,
                    was_held,
                    ..
                } => (INVENTORY, item_type, serial, 0, u8::from(was_held)),
                _ => return Ok(()),
            };
        let outputs = event.outputs();
        if outputs.len() > MAX_OUTPUTS {
            return Err("SCP-914 outcome exceeds managed V1 row limit".into());
        }
        let Some(rows) = outputs.iter().map(Row::encode).collect::<Option<Vec<_>>>() else {
            return Ok(()); // A future variant cannot be represented losslessly in V1.
        };
        let value = Payload {
            scene: event.scene(),
            outputs: if rows.is_empty() {
                std::ptr::null()
            } else {
                rows.as_ptr()
            },
            count: rows.len() as u32,
            row_size: size_of::<Row>() as u32,
            source_item_type,
            source_net_id,
            source_serial,
            source_kind,
            source_was_held,
            setting,
            reserved: [0; 3],
        };
        let _guard = self.enter_callback()?;
        // SAFETY: V1 borrows these rows only until the callback returns; managed copies them
        // synchronously before dispatching any user callback.
        let status = unsafe { (callback)(&value) };
        if status != 0 {
            return Err(format!("managed SCP-914 outcome event failed: {status}"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{align_of, offset_of};

    #[test]
    #[cfg(target_pointer_width = "64")]
    fn scp914_outcome_v1_layout_matches_managed() {
        assert_eq!(size_of::<Payload>(), 40);
        assert_eq!(align_of::<Payload>(), 8);
        assert_eq!(offset_of!(Payload, scene), 0);
        assert_eq!(offset_of!(Payload, outputs), 8);
        assert_eq!(offset_of!(Payload, count), 16);
        assert_eq!(offset_of!(Payload, row_size), 20);
        assert_eq!(offset_of!(Payload, source_item_type), 24);
        assert_eq!(offset_of!(Payload, source_net_id), 28);
        assert_eq!(offset_of!(Payload, source_serial), 32);
        assert_eq!(offset_of!(Payload, source_kind), 34);
        assert_eq!(offset_of!(Payload, source_was_held), 35);
        assert_eq!(offset_of!(Payload, setting), 36);
        assert_eq!(offset_of!(Payload, reserved), 37);
        assert_eq!(size_of::<Row>(), 28);
        assert_eq!(align_of::<Row>(), 4);
        assert_eq!(offset_of!(Row, kind), 0);
        assert_eq!(offset_of!(Row, flags), 1);
        assert_eq!(offset_of!(Row, serial), 2);
        assert_eq!(offset_of!(Row, item_type), 4);
        assert_eq!(offset_of!(Row, net_id), 8);
        assert_eq!(offset_of!(Row, position), 12);
        assert_eq!(offset_of!(Row, rounds), 24);
        assert_eq!(offset_of!(Row, reserved), 26);
    }
}
