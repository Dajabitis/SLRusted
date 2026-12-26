//! Firearm attachments (`Attachment`, `AttachmentParam`, `ValidateAttachmentsCode`,
//! `AttachmentsValue`, `FirearmUtils.TotalWeightKg` / `TotalLengthInches`, `ImpactEffectsModule`,
//! `FlashlightAttachment`, `ReflexSightAttachment`, and `ForceAttachmentsCommand` formatting).
//!
//! Wave 2 owner: Slice 1 (`author-attachments`).

use mirror_proto::{NetworkReader, ReadError};

use super::types::{
    Effect, ImpactSettings, OwnerContext, RawFirearm, field, float, impact_settings,
};

/// `InventorySystem.Items.Firearms.Attachments.AttachmentSlot` from the schema.
pub mod slot {
    pub const AMMUNITION: i64 = 4;
    pub const STOCK: i64 = 5;
    pub const STABILITY: i64 = 6;
}

/// `InventorySystem.Items.Firearms.Attachments.AttachmentParam` (verified from `schema.json`).
pub mod param {
    pub const ADS_ZOOM_MULTIPLIER: usize = 0;
    pub const ADS_MOUSE_SENSITIVITY_MULTIPLIER: usize = 1;
    pub const DAMAGE_MULTIPLIER: usize = 2;
    pub const PENETRATION_MULTIPLIER: usize = 3;
    pub const FIRE_RATE_MULTIPLIER: usize = 4;
    pub const OVERALL_RECOIL_MULTIPLIER: usize = 5;
    pub const ADS_RECOIL_MULTIPLIER: usize = 6;
    pub const BULLET_INACCURACY_MULTIPLIER: usize = 7;
    pub const HIP_INACCURACY_MULTIPLIER: usize = 8;
    pub const ADS_INACCURACY_MULTIPLIER: usize = 9;
    pub const DRAW_SPEED_MULTIPLIER: usize = 10;
    pub const GUNSHOT_LOUDNESS_MULTIPLIER: usize = 11;
    pub const MAGAZINE_CAPACITY_MODIFIER: usize = 12;
    pub const DRAW_TIME_MODIFIER: usize = 13;
    pub const RELOAD_TIME_MODIFIER: usize = 14;
    pub const SHOT_CLIP_ID_OVERRIDE: usize = 15;
    pub const ADS_SPEED_MULTIPLIER: usize = 16;
    pub const SPREAD_MULTIPLIER: usize = 17;
    pub const SPREAD_PREDICTABILITY: usize = 18;
    pub const AMMO_CONSUMPTION_MULTIPLIER: usize = 19;
    pub const RELOAD_SPEED_MULTIPLIER: usize = 20;
    pub const PREVENT_RELOAD: usize = 21;
    pub const RUNNING_INACCURACY_MULTIPLIER: usize = 22;
    pub const DOUBLE_ACTION_SPEED_MULTIPLIER: usize = 23;

    /// `AttachmentParameterDefinition` mixing: additive parameters (`0.0` base); `ShotClipIdOverride`
    /// (`15`) overrides (`0.0` base); all others are multiplicative deltas around `1.0`.
    pub fn additive(p: usize) -> bool {
        matches!(
            p,
            MAGAZINE_CAPACITY_MODIFIER | DRAW_TIME_MODIFIER | RELOAD_TIME_MODIFIER | PREVENT_RELOAD
        )
    }

    pub fn overrides(p: usize) -> bool {
        p == SHOT_CLIP_ID_OVERRIDE
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Attachment {
    /// `UniqueComponentId`, what `AttachmentLink`s refer to.
    pub id: i64,
    /// `AttachmentName` enum value.
    pub name_id: i32,
    pub slot: i64,
    pub weight: f32,
    pub length: f32,
    /// (`AttachmentParam`, value), without UI-only ones.
    pub params: Vec<(usize, f32)>,
}

/// `ImpactEffectsModule`: its sync id, base settings and attachment overrides (attachment id).
#[derive(Clone, Debug, PartialEq)]
pub struct ImpactEffects {
    pub sync_id: u8,
    pub base: ImpactSettings,
    pub overrides: Vec<(i64, ImpactSettings)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AttachmentTable {
    pub base_weight: f32,
    pub base_length: f32,
    pub attachments: Vec<Attachment>,
    pub blacklisted_names: Vec<i32>,
    pub impacts: Option<ImpactEffects>,
    pub flashlight_sync_id: Option<u8>,
    pub reflex_sight_sync_id: Option<u8>,
    pub night_vision_scope_sync_id: Option<u8>,
    /// For each entry of `attachments`, its `AllSubcomponents` index (`SyncId`); the vector
    /// position is the attachment's code bit (`Attachment.Index`).
    pub attachment_sync_ids: Vec<u8>,
}

impl AttachmentTable {
    pub(crate) fn parse(raw: &RawFirearm, item_fields: &serde_json::Value) -> Self {
        let base_weight = float(field(item_fields, "BaseWeight")).unwrap_or(0.0);
        let base_length = float(field(item_fields, "BaseLength")).unwrap_or(0.0);
        let blacklisted_names = item_fields["BlacklistedAttachments"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_i64().map(|n| n as i32))
                    .collect()
            })
            .unwrap_or_default();
        let attachment_sync_ids: Vec<u8> = raw
            .subcomponents
            .iter()
            .enumerate()
            .filter(|(_, s)| s.fields.get("_slot").is_some())
            .map(|(i, _)| i as u8)
            .collect();
        let attachments = raw
            .subcomponents
            .iter()
            .filter(|s| s.fields.get("_slot").is_some())
            .map(|s| Attachment {
                id: field(&s.fields, "UniqueComponentId").as_i64().unwrap_or(0),
                name_id: s.fields["_name"].as_i64().unwrap_or(0) as i32,
                slot: s.fields["_slot"].as_i64().unwrap_or(0),
                weight: float(&s.fields["_weight"]).unwrap_or(0.0),
                length: float(&s.fields["_length"]).unwrap_or(0.0),
                params: s.fields["_params"]
                    .as_array()
                    .map(|ps| {
                        ps.iter()
                            .filter(|p| p["UIOnly"].as_i64().unwrap_or(0) == 0)
                            .filter_map(|p| {
                                Some((p["Parameter"].as_u64()? as usize, float(&p["Value"])?))
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            })
            .collect();
        let impacts = raw.subcomponent_index(".ImpactEffectsModule").map(|i| {
            let f = &raw.subcomponents[i].fields;
            ImpactEffects {
                sync_id: i as u8,
                base: impact_settings(field(f, "BaseSettings")),
                overrides: field(f, "AttachmentOverrides")
                    .as_array()
                    .map(|os| {
                        os.iter()
                            .map(|o| {
                                (
                                    field(o, "Attachment")["Id"].as_i64().unwrap_or(0),
                                    impact_settings(field(o, "Settings")),
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            }
        });
        let flashlight_sync_id = raw
            .subcomponent_index(".FlashlightAttachment")
            .map(|i| i as u8);
        let reflex_sight_sync_id = raw
            .subcomponent_index(".ReflexSightAttachment")
            .map(|i| i as u8);
        let night_vision_scope_sync_id = raw
            .subcomponent_index(".NightVisionScopeAttachment")
            .map(|i| i as u8);
        Self {
            base_weight,
            base_length,
            attachments,
            blacklisted_names,
            impacts,
            flashlight_sync_id,
            reflex_sight_sync_id,
            night_vision_scope_sync_id,
            attachment_sync_ids,
        }
    }

    /// `ValidateAttachmentsCode`: one attachment per slot, the first non-blacklisted of a slot by
    /// default.
    pub fn validate_code(&self, code: u32) -> u32 {
        let mut result = 0u32;
        let mut seen: Vec<i64> = Vec::new();
        for (i, a) in self.attachments.iter().enumerate().take(32) {
            if self.blacklisted_names.contains(&a.name_id) {
                continue;
            }
            if code & (1 << i) != 0 && !seen.contains(&a.slot) {
                seen.push(a.slot);
                result |= 1 << i;
            }
        }
        for (i, a) in self.attachments.iter().enumerate().take(32) {
            if self.blacklisted_names.contains(&a.name_id) {
                continue;
            }
            if !seen.contains(&a.slot) {
                seen.push(a.slot);
                result |= 1 << i;
            }
        }
        result
    }

    /// Whether `sync_id`'s attachment bit is part of `code` (`Attachment.IsEnabled`).
    pub fn is_enabled(&self, code: u32, sync_id: u8) -> bool {
        self.code_bit(sync_id).is_some_and(|bit| code & bit != 0)
    }

    /// `FirearmPickup.OnDistributed`: a map-distributed firearm with no code set yet
    /// receives a random code (`AttachmentsUtils.GetRandomAttachmentsCode`).
    pub fn map_pickup_code(&self, rng: &mut impl rand::Rng) -> u32 {
        self.random_code(rng)
    }

    /// `AttachmentsUtils.GetRandomAttachmentsCode`: choose one attachment per slot.
    pub(crate) fn random_code(&self, rng: &mut impl rand::Rng) -> u32 {
        let mut code = 0;
        let attachments = &self.attachments[..self.attachments.len().min(32)];
        let mut start = 0;
        for slot in attachments.chunk_by(|a, b| a.slot == b.slot) {
            code |= 1 << (start + rng.gen_range(0..slot.len()));
            start += slot.len();
        }
        self.validate_code(code)
    }

    /// `AttachmentsValue` mixed over enabled attachments plus `Scp1853` weapon stat modifiers.
    pub fn value(&self, code: u32, p: usize, scp1853_intensity: u8) -> f32 {
        let mut v = if param::additive(p) || param::overrides(p) {
            0.0
        } else {
            1.0
        };
        for (i, a) in self.attachments.iter().enumerate().take(32) {
            if code & (1 << i) == 0 {
                continue;
            }
            for &(q, value) in &a.params {
                if q == p {
                    if param::overrides(p) {
                        v = value;
                    } else if param::additive(p) {
                        v += value;
                    } else {
                        v += value - 1.0;
                    }
                }
            }
        }
        crate::scp1853::apply_weapon_param(scp1853_intensity, p, v)
    }

    pub(crate) fn value_for_owner(&self, code: u32, param: usize, ctx: &OwnerContext) -> f32 {
        let delta = match param {
            param::DRAW_SPEED_MULTIPLIER => ctx.cold_weapon.draw,
            param::RELOAD_SPEED_MULTIPLIER => ctx.cold_weapon.reload,
            param::ADS_SPEED_MULTIPLIER => ctx.cold_weapon.ads,
            param::HIP_INACCURACY_MULTIPLIER => ctx.cold_weapon.hip_inaccuracy,
            param::ADS_INACCURACY_MULTIPLIER => ctx.cold_weapon.ads_inaccuracy,
            _ => 0.0,
        };
        // `AttachmentsUtils.MixValue`: Percent adds the delta from one.
        let mut value = self.value(code, param, ctx.scp1853_intensity) + delta;
        // `Scp559Effect.TryGetWeaponParam`: C# constants mixed into the same Percent parameter.
        if ctx.scp559_active {
            let scp559 = match param {
                param::RELOAD_SPEED_MULTIPLIER => Some(0.8),
                param::DRAW_SPEED_MULTIPLIER => Some(0.7),
                param::OVERALL_RECOIL_MULTIPLIER => Some(1.1),
                _ => None,
            };
            if let Some(scp559) = scp559 {
                value += scp559 - 1.0;
            }
        }
        // `AttachmentParameterDefinition.Definitions` clamps after mixing all effects.
        match param {
            param::HIP_INACCURACY_MULTIPLIER => value.max(0.2),
            param::ADS_INACCURACY_MULTIPLIER => value.max(0.1),
            _ => value,
        }
    }

    /// `FirearmParameterLimitDefinition.GetFirearmRamapValues`: the lightest and heaviest
    /// total weight, one attachment per slot (the base weight when a slot has none).
    pub fn weight_range(&self) -> (f32, f32) {
        self.attachment_range(self.base_weight, |attachment| attachment.weight)
    }

    pub(crate) fn length_range(&self) -> (f32, f32) {
        self.attachment_range(self.base_length, |attachment| attachment.length)
    }

    fn attachment_range(&self, base: f32, value: impl Fn(&Attachment) -> f32) -> (f32, f32) {
        let mut lightest = base;
        let mut heaviest = base;
        let mut slots: Vec<i64> = Vec::new();
        for a in &self.attachments {
            if !slots.contains(&a.slot) {
                slots.push(a.slot);
            }
        }
        for slot in slots {
            let mut min = f32::MAX;
            let mut max = f32::MIN;
            for a in self.attachments.iter().filter(|a| a.slot == slot) {
                min = min.min(value(a));
                max = max.max(value(a));
            }
            if min != f32::MAX {
                lightest += min;
                heaviest += max;
            }
        }
        (lightest, heaviest)
    }

    /// `FirearmUtils.TotalWeightKg`: `BaseWeight` + enabled attachment weights.
    pub fn total_weight_kg(&self, code: u32) -> f32 {
        let mut total = self.base_weight;
        for (i, a) in self.attachments.iter().enumerate().take(32) {
            if code & (1 << i) != 0 {
                total += a.weight;
            }
        }
        total
    }

    /// `FirearmUtils.TotalLengthInches`: `BaseLength` + enabled attachment lengths.
    pub fn total_length_in(&self, code: u32) -> f32 {
        let mut total = self.base_length;
        for (i, a) in self.attachments.iter().enumerate().take(32) {
            if code & (1 << i) != 0 {
                total += a.length;
            }
        }
        total
    }

    /// `ImpactEffectsModule`: its sync id and the settings for an attachment code (the first
    /// override whose attachment is enabled, else the base settings).
    pub fn impact_effects(&self, code: u32) -> Option<(u8, Option<u8>, ImpactSettings)> {
        let fx = self.impacts.as_ref()?;
        let enabled = |id: i64| {
            self.attachments
                .iter()
                .take(32)
                .position(|a| a.id == id)
                .is_some_and(|i| code & (1 << i) != 0)
        };
        Some(match fx.overrides.iter().position(|(id, _)| enabled(*id)) {
            Some(i) => (fx.sync_id, Some(i as u8), fx.overrides[i].1),
            None => (fx.sync_id, None, fx.base),
        })
    }
}

/// Per-instance attachment subcomponent state (`FlashlightAttachment`, `ReflexSightAttachment`).
#[derive(Clone, Debug)]
pub struct State {
    /// `FlashlightAttachment.GetEnabled(serial)`: `!DisabledSerials.Contains(serial)`. The light
    /// is on by default; a toggle flips it, a drop resets it.
    pub flashlight_enabled: bool,
    /// `FlashlightAttachment.nextAllowedTime`: the 0.5 s toggle cooldown.
    flashlight_cooldown: f64,
    pub reflex_texture: u8,
}

impl Default for State {
    fn default() -> Self {
        Self {
            flashlight_enabled: true,
            flashlight_cooldown: 0.0,
            reflex_texture: 0,
        }
    }
}

/// `FlashlightAttachment.RpcType`.
mod flashlight_rpc {
    pub const ENABLED: u8 = 0;
    pub const DISABLED: u8 = 1;
}

impl AttachmentTable {
    /// The code bit of an attachment occupying `sync_id` (its ordinal among attachments, which
    /// is `Attachment.Index`), or `None` when the subcomponent is not an attachment.
    fn code_bit(&self, sync_id: u8) -> Option<u32> {
        let index = self
            .attachment_sync_ids
            .iter()
            .position(|id| *id == sync_id)?;
        (index < 32).then_some(1 << index)
    }

    /// `NightVisionScopeAttachment.IsEnabled` for a code: the scope subcomponent
    /// is in the attachment code.
    pub fn night_vision_scope_enabled(&self, code: u32) -> bool {
        let Some(id) = self.night_vision_scope_sync_id else {
            return false;
        };
        self.code_bit(id).is_some_and(|bit| code & bit != 0)
    }
}

impl State {
    fn flashlight_bit(&self, table: &AttachmentTable, code: u32) -> bool {
        table
            .code_bit(table.flashlight_sync_id.unwrap_or(u8::MAX))
            .is_some_and(|bit| code & bit != 0)
    }

    /// `FlashlightAttachment.ServerSendStatus`: one byte after the sync id.
    fn flashlight_rpc(table: &AttachmentTable, enabled: bool, out: &mut Vec<Effect>) {
        let Some(sync_id) = table.flashlight_sync_id else {
            return;
        };
        let state = if enabled {
            flashlight_rpc::ENABLED
        } else {
            flashlight_rpc::DISABLED
        };
        out.push(Effect::Rpc {
            to: super::types::To::All,
            payload: vec![sync_id, state],
        });
    }

    pub fn on_added(
        &mut self,
        _table: &AttachmentTable,
        _serial: u16,
        _code: u32,
        _out: &mut Vec<Effect>,
    ) {
    }

    pub fn on_equipped(
        &mut self,
        _table: &AttachmentTable,
        _serial: u16,
        _code: u32,
        _out: &mut Vec<Effect>,
    ) {
    }

    pub fn on_holstered(&mut self, _table: &AttachmentTable, _serial: u16, _out: &mut Vec<Effect>) {
    }

    /// `FlashlightAttachment.IsEnabled` setter: losing the attachment while the light is off
    /// resets the serial to enabled.
    pub fn on_code_changed(
        &mut self,
        table: &AttachmentTable,
        _serial: u16,
        old_code: u32,
        new_code: u32,
        out: &mut Vec<Effect>,
    ) {
        let was = self.flashlight_bit(table, old_code);
        let now = self.flashlight_bit(table, new_code);
        if was && !now && !self.flashlight_enabled {
            self.flashlight_enabled = true;
            Self::flashlight_rpc(table, true, out);
        }
    }

    /// `FlashlightAttachment.ServerProcessCmd`: the toggle command (no data after the sync id).
    #[allow(clippy::too_many_arguments)]
    pub fn on_command(
        &mut self,
        table: &AttachmentTable,
        _serial: u16,
        code: u32,
        sync_id: u8,
        _r: &mut NetworkReader,
        now: f64,
        item_usage_blocked: bool,
        decide: impl FnOnce(bool) -> Option<bool>,
        out: &mut Vec<Effect>,
    ) -> Result<bool, ReadError> {
        if table.flashlight_sync_id == Some(sync_id) {
            if self.flashlight_bit(table, code)
                && !item_usage_blocked
                && now >= self.flashlight_cooldown
                && let Some(enabled) = decide(!self.flashlight_enabled)
            {
                self.flashlight_enabled = enabled;
                self.flashlight_cooldown = now + 0.5;
                Self::flashlight_rpc(table, self.flashlight_enabled, out);
            }
            return Ok(true);
        }
        if table.reflex_sight_sync_id == Some(sync_id) {
            // Implemented in Wave 2 Slice 1 (`author-attachments`).
            return Ok(true);
        }
        Ok(false)
    }

    /// `FlashlightAttachment.ServerSendStatus` by a plugin.
    pub(super) fn set_flashlight(
        &mut self,
        table: &AttachmentTable,
        enabled: bool,
        out: &mut Vec<Effect>,
    ) -> bool {
        if table.flashlight_sync_id.is_none() {
            return false;
        }
        self.flashlight_enabled = enabled;
        Self::flashlight_rpc(table, enabled, out);
        true
    }

    /// `FlashlightAttachment.OnRemoved`: dropping the firearm breaks the light back on.
    pub fn on_removed(&mut self, table: &AttachmentTable, _serial: u16, out: &mut Vec<Effect>) {
        if table.flashlight_sync_id.is_some() {
            self.flashlight_enabled = true;
            Self::flashlight_rpc(table, true, out);
        }
    }

    /// `FlashlightAttachment.ServerOnPlayerConnected`: a late joiner learns the disabled serials.
    pub fn new_player_sync(
        &self,
        table: &AttachmentTable,
        serial: u16,
        item_type: i32,
        out: &mut Vec<(u16, i32, Vec<u8>)>,
    ) {
        if self.flashlight_enabled {
            return;
        }
        if let Some(sync_id) = table.flashlight_sync_id {
            out.push((serial, item_type, vec![sync_id, flashlight_rpc::DISABLED]));
        }
    }

    /// `ILightEmittingItem.IsEmittingLight`.
    pub fn is_emitting_light(&self, table: &AttachmentTable, code: u32) -> bool {
        self.flashlight_bit(table, code) && self.flashlight_enabled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `Scp559Effect.TryGetWeaponParam`: the three C# constants are mixed as Percent parameters
    /// with `AttachmentsUtils.MixValue(base, value) = base + value - 1`.
    #[test]
    fn scp559_weapon_parameters_override_the_base_values() {
        let table = AttachmentTable::default();
        let mut ctx = OwnerContext::default();
        for (param, expected) in [
            (param::RELOAD_SPEED_MULTIPLIER, 0.8),
            (param::DRAW_SPEED_MULTIPLIER, 0.7),
            (param::OVERALL_RECOIL_MULTIPLIER, 1.1),
        ] {
            assert!((table.value_for_owner(0, param, &ctx) - 1.0).abs() < 1e-6);
            ctx.scp559_active = true;
            assert!((table.value_for_owner(0, param, &ctx) - expected).abs() < 1e-6);
            ctx.scp559_active = false;
        }
        ctx.scp559_active = true;
        assert!((table.value_for_owner(0, param::FIRE_RATE_MULTIPLIER, &ctx) - 1.0).abs() < 1e-6);
    }
}
