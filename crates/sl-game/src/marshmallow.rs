//! Marshmallow Man (`MarshmallowItem`, `ScpAttackAbilityBase.DetectDestructibles`,
//! `MarshmallowDamageHandler`).
//!
//! The client sends an attack as a non-empty `AutosyncMessage` carrying its claimed camera pose
//! and an optional backtracked target; an empty message is the cackle. The server checks the
//! 0.7 s tolerant cooldown, runs the small sphere at `camera + forward * 0.5`, and damages the
//! first valid destructible with 90 damage. An evil marshmallow's cackle is a public RPC with
//! the non-tolerant cooldown and applies `TraumatizedByEvil` to nearby players.

use std::collections::HashMap;

use mirror_proto::{NetworkReader, NetworkWriter, ReadError};

use crate::firearms::AddReason;
use crate::firearms::types::float;
use crate::fpc::read_player_id;
use crate::melee::{TolerantCooldown, read_finite_quaternion};
use crate::waypoints::RelativePosition;

/// `MarshmallowItem.RpcType` for the RPCs the server sends (the command has no header).
pub mod msg {
    pub const ATTACK_START: u8 = 0;
    pub const HIT: u8 = 1;
    pub const HOLSTER: u8 = 2;
    pub const EVIL: u8 = 3;
    pub const CACKLE: u8 = 4;
}

/// `TolerantAbilityCooldown`'s default tolerance.
const ATTACK_TOLERANCE: f64 = 0.2;
/// `MarshmallowItem.ServerProcessCackle`: `_cackleCooldown.Trigger(7.0)`.
pub const CACKLE_COOLDOWN: f64 = 7.0;
/// `MarshmallowItem.ServerProcessCackle`: `EnableEffect<TraumatizedByEvil>(5f)`.
pub const CACKLE_EFFECT_DURATION: f32 = 5.0;
/// `MarshmallowItem.ServerProcessCackle`: players further than `5f` are skipped.
pub const CACKLE_RADIUS: f32 = 5.0;

/// `MarshmallowItem` fields from the prefab (`data/world/items.json`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MarshmallowTemplate {
    pub detection_radius: f32,
    pub detection_offset: f32,
    pub attack_cooldown: f32,
    pub attack_damage: f32,
}

impl MarshmallowTemplate {
    pub fn parse(item: &serde_json::Value) -> Option<Self> {
        let f = &item["fields"];
        Some(Self {
            detection_radius: float(&f["_detectionRadius"])?,
            detection_offset: float(&f["_detectionOffset"])?,
            attack_cooldown: float(&f["_attackCooldown"])?,
            attack_damage: float(&f["_attackDamage"])?,
        })
    }
}

/// The non-empty `ServerProcessCmd` payload: owner position, claimed camera rotation and
/// optionally one `(ReferenceHub, RelativePosition)` pair for the victim the client backtracked.
#[derive(Clone, Debug, PartialEq)]
pub struct Attack {
    pub owner_position: RelativePosition,
    pub claimed_rotation: [f32; 4],
    pub sync_target: Option<(i32, RelativePosition)>,
}

impl Attack {
    pub fn read(r: &mut NetworkReader) -> Result<Self, ReadError> {
        let owner_position = RelativePosition::read(r)?;
        let claimed_rotation = read_finite_quaternion(r)?;
        let sync_target = if r.remaining() == 0 {
            None
        } else {
            let id = read_player_id(r)?;
            let position = RelativePosition::read(r)?;
            if r.remaining() != 0 {
                return Err(ReadError::InvalidData("trailing marshmallow attack"));
            }
            Some((id, position))
        };
        Ok(Self {
            owner_position,
            claimed_rotation,
            sync_target,
        })
    }
}

/// `InventorySystem.Items.BlockedInteraction` values from `data/schema/schema.json`.
pub mod interaction {
    pub const OPEN_INVENTORY: u8 = 2;
    pub const BE_DISARMED: u8 = 4;
    pub const GRAB_ITEMS: u8 = 8;
}

/// `MarshmallowItem.BlockedInteractions`: the flags a held marshmallow adds to
/// `InteractionCoordinator`. `CanBeCleared` is false, so the block lasts until it is removed.
pub(crate) const BLOCKED_INTERACTIONS: u8 =
    interaction::OPEN_INVENTORY | interaction::BE_DISARMED | interaction::GRAB_ITEMS;

/// `MarshmallowItem.HolsterAnimTime`: the client's turn-back animation, not a server delay. The
/// server sends the holster RPC when the effect reaches 255 and removes the item when it ends.
pub const HOLSTER_ANIM_TIME: f32 = 1.1;

/// `AbilityCooldown` (not tolerant): `NetworkTime.time >= NextUse`, with the two doubles of
/// `WriteCooldown` sent in the cackle RPC.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AbilityCooldown {
    next_use: f64,
    initial_time: f64,
}

impl AbilityCooldown {
    pub fn is_ready(self, now: f64) -> bool {
        now >= self.next_use
    }

    /// `AbilityCooldown.Trigger`: `InitialTime = NetworkTime.time`, `NextUse = time + cooldown`.
    pub fn trigger(&mut self, now: f64, cooldown: f64) {
        self.initial_time = now;
        self.next_use = now + cooldown;
    }

    pub fn values(self) -> (f64, f64) {
        (self.next_use, self.initial_time)
    }

    /// `AbilityCooldown.WriteCooldown`: `NextUse`, then `InitialTime`.
    pub fn write(self, w: &mut NetworkWriter) {
        w.write_f64(self.next_use).write_f64(self.initial_time);
    }
}

/// `ServerSendPublicRpc` payload of `MarshmallowItem.RpcType.Holster`.
pub(crate) fn holster_rpc_payload() -> Vec<u8> {
    vec![msg::HOLSTER]
}

/// `ServerSendPublicRpc` payload of `MarshmallowItem.RpcType.Cackle`.
pub(crate) fn cackle_rpc_payload(next_use: f64, initial_time: f64) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    w.write_u8(msg::CACKLE);
    AbilityCooldown {
        next_use,
        initial_time,
    }
    .write(&mut w);
    w.into_bytes()
}

/// `MarshmallowItem.EvilAHPOnKill`, added directly to the 450/450 process after an evil kill.
pub const EVIL_AHP_ON_KILL: f32 = 100.0;

/// `MarshmallowItem.AlwaysUpdate`: health healed per second while an evil marshmallow is held.
pub const EVIL_HEAL_PER_SECOND: f32 = 3.0;

/// The per-serial state of a held marshmallow.
#[derive(Clone, Debug, Default)]
pub struct Instance {
    /// `MarshmallowItem.EvilMode`, set by `ReleaseEvil` when SCP-021-J is consumed.
    pub evil: bool,
    /// `MarshmallowItem._cooldown`.
    cooldown: TolerantCooldown,
    /// `MarshmallowItem._cackleCooldown`.
    cackle_cooldown: AbilityCooldown,
    /// The swing the session must resolve on its next update.
    pub pending_attack: Option<Attack>,
}

impl Instance {
    /// The cackle's `WriteCooldown` values, in wire order.
    pub(crate) fn cackle_cooldown(&self) -> (f64, f64) {
        self.cackle_cooldown.values()
    }
}

/// `InventoryItemLoader.AvailableItems`' marshmallow states.
#[derive(Clone, Debug, Default)]
pub struct Marshmallows {
    pub template: Option<MarshmallowTemplate>,
    pub instances: HashMap<u16, Instance>,
    /// Serials with a swing waiting for hitreg, in arrival order.
    attacks: Vec<u16>,
    /// Serials whose cackle the session must broadcast on its next update.
    cackles: Vec<u16>,
    /// Serials whose holster RPC the session must broadcast on its next update.
    holsters: Vec<u16>,
}

impl Marshmallows {
    pub fn new(template: Option<MarshmallowTemplate>) -> Self {
        Self {
            template,
            instances: HashMap::new(),
            attacks: Vec::new(),
            cackles: Vec::new(),
            holsters: Vec::new(),
        }
    }

    pub fn get(&self, serial: u16) -> Option<&Instance> {
        self.instances.get(&serial)
    }

    pub fn get_mut(&mut self, serial: u16) -> Option<&mut Instance> {
        self.instances.get_mut(&serial)
    }

    /// `MarshmallowItem.AllowHolster`: the item cannot be switched away from. The separate
    /// `ServerRequestHolster` animation path is not part of this rule.
    pub fn allow_holster(&self, serial: u16) -> bool {
        !self.instances.contains_key(&serial)
    }

    pub(crate) fn on_added(&mut self, serial: u16, _reason: AddReason) {
        self.instances.entry(serial).or_default();
    }

    pub(crate) fn destroy_serial(&mut self, serial: u16) {
        self.instances.remove(&serial);
        self.attacks.retain(|s| *s != serial);
        self.cackles.retain(|s| *s != serial);
        self.holsters.retain(|s| *s != serial);
    }

    /// `MarshmallowItem.ReleaseEvil`: mark the instance so its swings hit every team.
    pub fn mark_evil(&mut self, serial: u16) {
        if let Some(instance) = self.instances.get_mut(&serial) {
            instance.evil = true;
        }
    }

    /// `MarshmallowItem.AlwaysUpdate`: an evil instance heals its owner by `3 * deltaTime`.
    pub fn heal_rate(&self, serial: u16) -> Option<f32> {
        self.instances
            .get(&serial)
            .filter(|instance| instance.evil)
            .map(|_| EVIL_HEAL_PER_SECOND)
    }

    pub fn take_attacks(&mut self) -> Vec<u16> {
        std::mem::take(&mut self.attacks)
    }

    pub(crate) fn take_cackles(&mut self) -> Vec<u16> {
        std::mem::take(&mut self.cackles)
    }

    /// `MarshmallowItem.ServerRequestHolster`: queue the public holster RPC for next update.
    pub fn request_holster(&mut self, serial: u16) {
        if self.instances.contains_key(&serial) && !self.holsters.contains(&serial) {
            self.holsters.push(serial);
        }
    }

    /// The holster requests queued since the last update.
    pub(crate) fn take_holsters(&mut self) -> Vec<u16> {
        std::mem::take(&mut self.holsters)
    }

    /// `MarshmallowItem.ServerProcessCmd`: an empty message is the cackle; a non-empty one is a
    /// swing. The tolerant cooldown is checked only for remote clients.
    pub fn on_command(&mut self, serial: u16, payload: &[u8], now: f64) -> Result<(), ReadError> {
        if payload.is_empty() {
            let Some(instance) = self.instances.get_mut(&serial) else {
                return Ok(());
            };
            if !instance.evil || !instance.cackle_cooldown.is_ready(now) {
                return Ok(());
            }
            instance.cackle_cooldown.trigger(now, CACKLE_COOLDOWN);
            self.cackles.push(serial);
            return Ok(());
        }
        let template = self
            .template
            .ok_or(ReadError::InvalidData("no marshmallow template"))?;
        let attack = Attack::read(&mut NetworkReader::new(payload))?;
        let Some(instance) = self.instances.get_mut(&serial) else {
            return Ok(());
        };
        if !instance.cooldown.is_ready(now, ATTACK_TOLERANCE) {
            return Ok(());
        }
        instance
            .cooldown
            .trigger_tolerant(now, f64::from(template.attack_cooldown));
        instance.pending_attack = Some(attack);
        self.attacks.push(serial);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fpc::write_player_id;
    use mirror_proto::NetworkWriter;

    #[test]
    fn attack_reads_an_optional_backtracked_target_and_rejects_junk() {
        let mut w = NetworkWriter::new();
        RelativePosition::NONE.write(&mut w);
        for v in [0.0f32, 0.0, 0.0, 1.0] {
            w.write_f32(v);
        }
        write_player_id(&mut w, 7);
        RelativePosition::NONE.write(&mut w);
        let parsed = Attack::read(&mut NetworkReader::new(w.as_bytes())).unwrap();
        assert_eq!(parsed.sync_target, Some((7, RelativePosition::NONE)));

        w.write_u8(0xff);
        assert!(Attack::read(&mut NetworkReader::new(w.as_bytes())).is_err());
    }

    #[test]
    fn cackle_needs_evil_mode_and_the_native_seven_second_cooldown() {
        let mut marshmallows = Marshmallows::new(None);
        marshmallows.on_added(7, AddReason::AdminCommand);
        assert!(marshmallows.on_command(7, &[], 1.0).is_ok());
        assert!(marshmallows.take_cackles().is_empty());

        marshmallows.mark_evil(7);
        marshmallows.on_command(7, &[], 1.0).unwrap();
        assert_eq!(marshmallows.take_cackles(), vec![7]);
        assert_eq!(marshmallows.get(7).unwrap().cackle_cooldown(), (8.0, 1.0));

        marshmallows.on_command(7, &[], 1.2).unwrap();
        assert!(marshmallows.take_cackles().is_empty());
        marshmallows.on_command(7, &[], 8.0).unwrap();
        assert_eq!(marshmallows.take_cackles(), vec![7]);
    }

    #[test]
    fn prefab_fields_are_parsed() {
        let raw = serde_json::json!({
            "fields": {
                "_detectionRadius": 0.9100000262260437,
                "_detectionOffset": 0.5,
                "_attackCooldown": 0.699999988079071,
                "_attackDamage": 90.0
            }
        });
        assert_eq!(
            MarshmallowTemplate::parse(&raw),
            Some(MarshmallowTemplate {
                detection_radius: 0.91,
                detection_offset: 0.5,
                attack_cooldown: 0.7,
                attack_damage: 90.0,
            })
        );
    }
}
