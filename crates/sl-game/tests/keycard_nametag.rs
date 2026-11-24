//! `NametagDetail` payloads written by `KeycardDetailSynchronizer` (skipped without extracted
//! data): a map keycard gets a fake `KeycardWordsCollection` name, not the prefab default.

use std::path::Path;

use mirror_proto::{NetworkReader, message_id, unpack};
use sl_game::inventory::{Inventories, ItemData, item};
use sl_game::keycards;

/// The `NametagDetail` string of a `DetailsSyncMsg` (the first detail that writes text).
fn nametag_of(message: &[u8]) -> String {
    let (id, body) = unpack(message).unwrap();
    assert_eq!(id, message_id(keycards::DETAILS));
    let mut r = NetworkReader::new(body);
    r.read_u16().unwrap(); // serial
    let len = r.read_i32().unwrap() as usize;
    let payload = r.read_bytes(len).unwrap();
    let mut payload = NetworkReader::new(payload);
    // `KeycardJanitor` order: PredefinedPerms (nothing), PredefinedTint, PredefinedWear,
    // Nametag, TranslatedLabel. Only NametagDetail writes to the payload.
    payload.read_string().unwrap().unwrap_or_default()
}

#[test]
fn a_map_keycard_gets_a_fake_name_from_the_word_list() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/world/items.json");
    if !path.exists() {
        eprintln!("skipped: extracted data missing");
        return;
    }
    let items = ItemData::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let tag = items
        .keycard_nametags
        .get(&item::KEYCARD_JANITOR)
        .expect("KeycardJanitor has a NametagDetail")
        .clone();
    assert!(!tag.people.is_empty(), "the People collection is extracted");
    assert!(!tag.customizable);

    let mut inventories = Inventories::new(items);
    inventories.distribute_pickup(7, item::KEYCARD_JANITOR);
    let messages = inventories.take_item_messages();
    assert_eq!(messages.len(), 1);
    let name = nametag_of(&messages[0]);
    assert_ne!(name, "Name Not Set");
    assert!(
        tag.people.contains(&name),
        "{name} is one of the People words"
    );

    // A resend keeps the card's name (the client stores it by serial).
    let snapshot = inventories
        .item_snapshots()
        .into_iter()
        .find(|m| unpack(m).map(|(id, _)| id) == Ok(message_id(keycards::DETAILS)))
        .expect("the card state is snapshotted");
    assert_eq!(nametag_of(&snapshot), name);
}

#[test]
fn the_scp914_word_list_is_extracted() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/world/items.json");
    if !path.exists() {
        eprintln!("skipped: extracted data missing");
        return;
    }
    let items = ItemData::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let tag = &items.keycard_nametags[&item::KEYCARD_JANITOR];
    assert!(
        !tag.scp914.is_empty(),
        "the SCP-914 collection is extracted"
    );
    assert!(
        tag.scp914.iter().all(|w| w.len() >= 3),
        "the 914 words are the prefab's strings"
    );
}

#[test]
fn the_role_prefix_overrides_are_extracted() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/world/items.json");
    if !path.exists() {
        eprintln!("skipped: extracted data missing");
        return;
    }
    let items = ItemData::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    // `KeycardJanitor`: no `_fallbackPrefix`, no overrides.
    let janitor = &items.keycard_nametags[&item::KEYCARD_JANITOR];
    assert!(janitor.fallback_prefix.is_empty());
    assert!(janitor.role_prefixes.is_empty());
    // `KeycardOperative`: "Pvt." with "Spec." for `NtfSpecialist` and "Sgt." for `NtfSergeant`.
    let operative = &items.keycard_nametags[&item::KEYCARD_MTF_OPERATIVE];
    assert_eq!(operative.fallback_prefix, vec!["Pvt.".to_owned()]);
    let override_for = |role: i8| {
        operative
            .role_prefixes
            .iter()
            .find(|(roles, _)| roles.contains(&i32::from(role)))
            .map(|(_, words)| words.clone())
    };
    assert_eq!(
        override_for(sl_game::roles::role::NTF_SPECIALIST),
        Some(vec!["Spec.".to_owned()])
    );
    assert_eq!(
        override_for(sl_game::roles::role::NTF_SERGEANT),
        Some(vec!["Sgt.".to_owned()])
    );
    assert_eq!(override_for(sl_game::roles::role::SCIENTIST), None);
    // Custom cards write the client-set nametag, not the owner's name.
    assert!(items.keycard_nametags[&item::KEYCARD_CUSTOM_TASK_FORCE].customizable);
    assert!(!operative.customizable);
}
