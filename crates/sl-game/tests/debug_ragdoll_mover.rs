//! `RagdollMover.ServerDropItem` returns null: the debug item is consumed without a pickup.

use sl_game::firearms::DropAction;
use sl_game::inventory::{Inventories, ItemData, item};

#[test]
fn debug_ragdoll_mover_is_destroyed_instead_of_spawning_a_pickup() {
    let inventories = Inventories::new(ItemData::parse(r#"{"items":[]}"#).unwrap());
    assert_eq!(
        inventories.on_before_drop(1, item::DEBUG_RAGDOLL_MOVER),
        DropAction::Destroy
    );
}

#[test]
fn neighbouring_special_items_still_spawn_pickups_on_drop() {
    let inventories = Inventories::new(ItemData::parse(r#"{"items":[]}"#).unwrap());
    for item_type in [item::SCP1507_TAPE, item::SURFACE_ACCESS_PASS, item::SCP1509] {
        assert_eq!(
            inventories.on_before_drop(1, item_type),
            DropAction::SpawnPickup,
            "item {item_type} must keep its world pickup"
        );
    }
}
