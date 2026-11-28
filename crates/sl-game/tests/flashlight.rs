//! `FlashlightAttachment` (skipped without extracted data): the toggle command, the 0.5 s
//! cooldown, the drop reset and the late-join sync of disabled serials.

use std::path::Path;

use sl_game::firearms::{AddReason, AmmoBank, Effect, FirearmTemplates, Firearms};
use sl_game::inventory::item;

struct EmptyReserve;

impl AmmoBank for EmptyReserve {
    fn ammo(&self, _: i32) -> u16 {
        0
    }
    fn add_ammo(&mut self, _: i32, _: i32) {}
}

fn flashlight_rpcs(effects: &[Effect]) -> Vec<Vec<u8>> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::Rpc { payload, .. } if payload.len() == 2 => Some(payload.clone()),
            _ => None,
        })
        .collect()
}

fn current_code(firearms: &Firearms, serial: u16) -> u32 {
    firearms
        .codes()
        .into_iter()
        .find_map(|(s, code)| (s == serial).then_some(code))
        .unwrap()
}

#[test]
fn flashlight_toggles_with_a_cooldown_and_resets_on_drop() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/world/items.json");
    if !path.exists() {
        eprintln!("skipped: extracted items.json missing");
        return;
    }
    let templates = FirearmTemplates::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let item_type = item::GUN_COM15;
    let template = templates.get(item_type).expect("GunCom15 is extracted");
    let table = &template.attachment_table;
    let sync_id = table
        .flashlight_sync_id
        .expect("GunCom15 has a FlashlightAttachment");
    let bit_index = table
        .attachment_sync_ids
        .iter()
        .position(|id| *id == sync_id)
        .expect("the flashlight is an attachment with a code bit");
    let bit = 1u32 << bit_index;

    let mut firearms = Firearms::new(templates.clone());
    let serial = 7u16;
    let mut bank = EmptyReserve;
    let added = firearms.on_added(serial, item_type, AddReason::AdminCommand, 0, &mut bank);
    let default_code = added
        .iter()
        .find_map(|e| match e {
            Effect::AttachmentCode(code) => Some(*code),
            _ => None,
        })
        .expect("on_added sends the attachment code");
    // The default preset need not mount the flashlight (it shares its slot with another
    // attachment); `validate_code` keeps the first attachment of each slot.
    let flashlight_slot = table.attachments[bit_index].slot;
    let mut slot_bits = 0u32;
    for (i, attachment) in table.attachments.iter().enumerate().take(32) {
        if attachment.slot == flashlight_slot {
            slot_bits |= 1 << i;
        }
    }
    let mut out = Vec::new();
    firearms.apply_attachment_code_with_bank(
        serial,
        (default_code & !slot_bits) | bit,
        &mut bank,
        &mut out,
    );
    let code = current_code(&firearms, serial);
    assert!(code & bit != 0, "the flashlight bit is part of the code");
    firearms.on_equipped(serial, 10.0);
    assert!(
        firearms
            .get(serial)
            .unwrap()
            .attachments
            .is_emitting_light(table, code)
    );

    // The toggle command is the sync id alone; the RPC answers with the new state.
    let effects = firearms
        .on_command(serial, &[sync_id], &mut bank, 10.0)
        .unwrap();
    assert_eq!(flashlight_rpcs(&effects), vec![vec![sync_id, 1]]);
    assert!(!firearms.get(serial).unwrap().attachments.flashlight_enabled);
    assert!(
        !firearms
            .get(serial)
            .unwrap()
            .attachments
            .is_emitting_light(table, code)
    );

    // `nextAllowedTime`: a second press within 0.5 s is ignored.
    let effects = firearms
        .on_command(serial, &[sync_id], &mut bank, 10.4)
        .unwrap();
    assert!(flashlight_rpcs(&effects).is_empty());
    assert!(!firearms.get(serial).unwrap().attachments.flashlight_enabled);

    // A late joiner learns the disabled serial.
    let mut sync = Vec::new();
    firearms
        .get(serial)
        .unwrap()
        .attachments
        .new_player_sync(table, serial, item_type, &mut sync);
    assert_eq!(sync, vec![(serial, item_type, vec![sync_id, 1])]);

    // Dropping the firearm breaks the light back on (`OnRemoved`).
    let effects = firearms.on_pickup_removed(serial);
    assert_eq!(flashlight_rpcs(&effects), vec![vec![sync_id, 0]]);
    assert!(firearms.get(serial).unwrap().attachments.flashlight_enabled);
    let mut sync = Vec::new();
    firearms
        .get(serial)
        .unwrap()
        .attachments
        .new_player_sync(table, serial, item_type, &mut sync);
    assert!(sync.is_empty());

    // After the cooldown the light can be switched off again.
    let effects = firearms
        .on_command(serial, &[sync_id], &mut bank, 10.5)
        .unwrap();
    assert_eq!(flashlight_rpcs(&effects), vec![vec![sync_id, 1]]);

    // Removing the flashlight attachment while the light is off resets the serial.
    let mut out = Vec::new();
    let removed =
        firearms.apply_attachment_code_with_bank(serial, code & !bit, &mut bank, &mut out);
    assert!(removed.is_some());
    assert!(firearms.get(serial).unwrap().attachments.flashlight_enabled);
    assert!(
        flashlight_rpcs(&out).contains(&vec![sync_id, 0]),
        "the attachment setter sends the enabled state"
    );
}

#[test]
fn flashlight_command_is_ignored_without_the_mounted_attachment() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/world/items.json");
    if !path.exists() {
        eprintln!("skipped: extracted items.json missing");
        return;
    }
    let templates = FirearmTemplates::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let item_type = item::GUN_COM15;
    let template = templates.get(item_type).expect("GunCom15 is extracted");
    let table = &template.attachment_table;
    let sync_id = table
        .flashlight_sync_id
        .expect("GunCom15 has a FlashlightAttachment");
    let index = table
        .attachment_sync_ids
        .iter()
        .position(|id| *id == sync_id)
        .expect("the flashlight is an attachment with a code bit");
    let bit = 1u32 << index;

    let mut firearms = Firearms::new(templates.clone());
    let serial = 7u16;
    let mut bank = EmptyReserve;
    firearms.on_added(serial, item_type, AddReason::AdminCommand, 0, &mut bank);
    // A valid preset without the flashlight: the emulator must not offer the key and the
    // firearm handler must ignore a command that nevertheless arrives.
    let code = template.validate_code(0) & !bit;
    let mut out = Vec::new();
    firearms.apply_attachment_code_with_bank(serial, code, &mut bank, &mut out);
    let effects = firearms
        .on_command(serial, &[sync_id], &mut bank, 1.0)
        .unwrap();
    assert!(
        flashlight_rpcs(&effects).is_empty(),
        "an unmounted flashlight cannot toggle: {effects:?}"
    );
    assert!(firearms.get(serial).unwrap().attachments.flashlight_enabled);
}
