//! SCP-1853 performance enhancer (`CustomPlayerEffects.Scp1853`, `DangerStackBase` trackers,
//! `IWeaponModifierPlayerEffect`, `ISearchTimeModifier`, `IUsableItemModifierEffect`,
//! `IHeavyItemPenaltyImmunity`, `Poisoned` conflict with `Scp207`, and `DangerCommand`).
//!
//! Wave 2 owner: Slice 9d (`author-scp1853`).

use std::collections::HashMap;

use sl_net::ConnectionId;

/// Per-player `Scp1853` danger stack state.
#[derive(Clone, Debug, Default)]
pub struct PlayerDanger {
    pub current_danger: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Scp1853s {
    pub players: HashMap<ConnectionId, PlayerDanger>,
}

impl Scp1853s {
    pub fn reset(&mut self, conn: ConnectionId) {
        self.players.remove(&conn);
    }
}

/// Applies `Scp1853` `IWeaponModifierPlayerEffect` parameter bonuses to an attachment-mixed
/// `AttachmentParam` value `base`. When `intensity == 0`, returns `base` unchanged.
pub fn apply_weapon_param(intensity: u8, _param: usize, base: f32) -> f32 {
    if intensity == 0 {
        return base;
    }
    // Implemented in Wave 2 Slice 9d (`author-scp1853`).
    base
}

/// `ISearchTimeModifier`: scales pickup search duration (`1.0` when inactive).
pub fn search_time_multiplier(intensity: u8) -> f32 {
    if intensity == 0 {
        return 1.0;
    }
    // Implemented in Wave 2 Slice 9d (`author-scp1853`).
    1.0
}

/// `IUsableItemModifierEffect`: speed multiplier for medical items & throwables (`> 1.0` faster).
pub fn usable_speed_multiplier(intensity: u8, _item_type: i32) -> f32 {
    if intensity == 0 {
        return 1.0;
    }
    // Implemented in Wave 2 Slice 9d (`author-scp1853`).
    1.0
}

/// `IHeavyItemPenaltyImmunity`: whether heavy-weapon stamina/walk penalties are bypassed.
pub fn heavy_item_immune(intensity: u8) -> bool {
    intensity > 0
}
