//! `ReflexSightAttachment` (skipped without extracted data): the reticle command, the
//! workstation gate, the stored preference and the spectator sync.

use std::path::Path;

use sl_game::firearms::{
    AddReason, AmmoBank, Effect, FirearmTemplates, Firearms, OwnerContext, To,
};
use sl_game::inventory::item;

struct EmptyReserve;

impl AmmoBank for EmptyReserve {
    fn ammo(&self, _: i32) -> u16 {
        0
    }
    fn add_ammo(&mut self, _: i32, _: i32) {}
}

fn rpcs(effects: &[Effect]) -> Vec<(bool, Vec<u8>)> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::Rpc { to, payload } => Some((matches!(to, To::Spectators), payload.clone())),
            _ => None,
        })
        .collect()
}

fn command(sync_id: u8, change: bool, value: u16) -> Vec<u8> {
    vec![sync_id, u8::from(change), value as u8, (value >> 8) as u8]
}

#[test]
fn reticle_changes_need_a_workstation_and_reach_spectators() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/world/items.json");
    if !path.exists() {
        eprintln!("skipped: extracted items.json missing");
        return;
    }
    let templates = FirearmTemplates::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let item_type = item::GUN_COM18;
    let template = templates.get(item_type).expect("GunCOM18 is extracted");
    let table = &template.attachment_table;
    let sync_id = table
        .reflex_sight_sync_id
        .expect("the COM-18 has a reflex sight");

    let serial = 11u16;
    let mut firearms = Firearms::new(templates.clone());
    let mut bank = EmptyReserve;
    let mut out = Vec::new();
    firearms.on_added(serial, item_type, AddReason::AdminCommand, 0, &mut bank);
    let code = firearms
        .codes()
        .into_iter()
        .find_map(|(s, code)| (s == serial).then_some(code))
        .unwrap();
    // Mount the reflex sight if the default preset picked another attachment of its slot.
    let bit_index = table
        .attachment_sync_ids
        .iter()
        .position(|id| *id == sync_id)
        .unwrap();
    let slot = table.attachments[bit_index].slot;
    let mut slot_bits = 0u32;
    for (i, attachment) in table.attachments.iter().enumerate().take(32) {
        if attachment.slot == slot {
            slot_bits |= 1 << i;
        }
    }
    firearms.apply_attachment_code_with_bank(
        serial,
        (code & !slot_bits) | (1 << bit_index),
        &mut bank,
        &mut out,
    );
    firearms.on_equipped(serial, 1.0);
    let code = firearms
        .codes()
        .into_iter()
        .find_map(|(s, code)| (s == serial).then_some(code))
        .unwrap();
    assert!(table.is_enabled(code, sync_id));

    // `ModifyValues` without a workstation is dropped.
    let far = OwnerContext::default();
    let effects = firearms
        .on_command_with_context(
            serial,
            &command(sync_id, true, 0x0421),
            &mut bank,
            &far,
            2.0,
        )
        .unwrap();
    assert!(rpcs(&effects).is_empty());
    assert!(firearms.reflex_value(serial).is_none());

    // With a workstation the value is stored and sent to the owner and its spectators.
    let near = OwnerContext {
        near_workstation: true,
        ..Default::default()
    };
    let effects = firearms
        .on_command_with_context(
            serial,
            &command(sync_id, true, 0x0421),
            &mut bank,
            &near,
            2.0,
        )
        .unwrap();
    assert_eq!(rpcs(&effects), vec![(false, vec![sync_id, 0x21, 0x04])]);
    assert_eq!(firearms.reflex_value(serial), Some(0x0421));

    // The stored preference is accepted once, and only for a personal weapon.
    let effects = firearms
        .on_command_with_context(
            serial,
            &command(sync_id, false, 0x0421),
            &mut bank,
            &far,
            3.0,
        )
        .unwrap();
    assert!(rpcs(&effects).is_empty(), "already stored");

    let map_serial = 12u16;
    firearms.on_added(map_serial, item_type, AddReason::MapPickup, 0, &mut bank);
    let effects = firearms
        .on_command_with_context(
            map_serial,
            &command(sync_id, false, 0x0012),
            &mut bank,
            &far,
            4.0,
        )
        .unwrap();
    assert!(
        rpcs(&effects).is_empty(),
        "a map pickup is not a personal weapon"
    );

    // Walking around with a personal, not yet synced weapon sends the preference to spectators.
    let serial = 13u16;
    firearms.on_added(serial, item_type, AddReason::StartingItem, 0, &mut bank);
    let effects = firearms
        .on_command_with_context(
            serial,
            &command(sync_id, false, 0x0012),
            &mut bank,
            &far,
            5.0,
        )
        .unwrap();
    assert_eq!(rpcs(&effects), vec![(true, vec![sync_id, 0x12, 0x00])]);
    assert_eq!(firearms.reflex_value(serial), Some(0x0012));
}
