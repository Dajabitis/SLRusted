//! Jailbird (`JailbirdItem`, `JailbirdHitreg` via `MeleeAutoSync`, `JailbirdDeteriorationTracker`,
//! `JailbirdPickup` `Wear` SyncVar, `IMovementInputOverride` charge lock, and `Broken` explosion).
//!
//! The melee swing is the shared `MeleeAutoSync.ServerAttack` sphere (camera + forward *
//! `_hitregOffset`, radius `_hitregRadius`, `MaxDotProduct` 0.05, line-of-sight masks); a
//! charge winds up for `_chargeDuration` after a `_chargeReadyTime` hold and deals
//! `_chargeDamage` with `Flashed` + `Concussed`. Wear is the max of the damage and charge
//! curves; a broken charge hit explodes (`ExplosionType.Jailbird`) and the item removes
//! itself after `_brokenRemoveTime`.

use std::collections::HashMap;

use mirror_proto::{NetworkReader, NetworkWriter, ReadError};
use sl_mapgen::curve::AnimationCurve;
use sl_mapgen::data::AnimationCurveData;

use crate::firearms::types::{field, float};
use crate::firearms::{AddReason, DropAction, Effect, To};
use crate::geometry::Vec3;
use crate::melee::{MeleeAttackPacket, TolerantCooldown};
use crate::motor::MobilityModifiers;

/// `JailbirdWearState` (verified from `schema.json`).
pub mod wear {
    pub const HEALTHY: i32 = 0;
    pub const LOW_WEAR: i32 = 1;
    pub const MEDIUM_WEAR: i32 = 2;
    pub const HIGH_WEAR: i32 = 3;
    pub const ALMOST_BROKEN: i32 = 4;
    pub const BROKEN: i32 = 5;
}

/// `JailbirdMessageType`.
pub mod msg {
    pub const UPDATE_STATE: u8 = 0;
    pub const BROKEN: u8 = 1;
    pub const HOLSTERED: u8 = 2;
    pub const ATTACK_TRIGGERED: u8 = 3;
    pub const ATTACK_PERFORMED: u8 = 4;
    pub const CHARGE_LOAD_TRIGGERED: u8 = 5;
    pub const CHARGE_FAILED: u8 = 6;
    pub const CHARGE_STARTED: u8 = 7;
    pub const INSPECT: u8 = 8;
}

/// `JailbirdItem.ServerChargeTolerance`.
const CHARGE_TOLERANCE: f64 = 0.4;
/// `TolerantAbilityCooldown`'s default tolerance.
const ATTACK_TOLERANCE: f64 = 0.2;
/// `JailbirdItem.Weight`.
pub const WEIGHT_KG: f32 = 1.7;

#[derive(Clone, Debug)]
pub struct JailbirdTemplate {
    pub melee_damage: f32,
    pub melee_delay: f32,
    pub melee_cooldown: f32,
    pub charge_duration: f32,
    pub charge_ready_time: f32,
    pub charge_speed_multiplier: f32,
    pub charge_speed_limiter: f32,
    pub charge_autoengage_time: f32,
    pub charge_detection_delay: f32,
    pub broken_remove_time: f32,
    pub hitreg_offset: f32,
    pub hitreg_radius: f32,
    pub charge_damage: f32,
    pub concussion_duration: f32,
    pub flashed_duration: f32,
    /// `_deterioration._damageToWearState` / `_chargesToWearState`.
    damage_curve: AnimationCurveData,
    charges_curve: AnimationCurveData,
    /// `JailbirdDeteriorationTracker.Scp914CoarseDamage` / `Scp914CoarseCharges`: the first
    /// keyframe whose value floors to `AlmostBroken`.
    pub coarse_damage: f32,
    pub coarse_charges: i32,
}

impl JailbirdTemplate {
    pub fn parse(item: &serde_json::Value) -> Option<Self> {
        let f = &item["fields"];
        let det = &item["deterioration"];
        let damage_curve: AnimationCurveData =
            serde_json::from_value(det["damage_to_wear_state"].clone()).ok()?;
        let charges_curve: AnimationCurveData =
            serde_json::from_value(det["charges_to_wear_state"].clone()).ok()?;
        // `Setup`: the damage curve's first keyframe whose value floors to AlmostBroken.
        let coarse_damage = damage_curve
            .keys
            .iter()
            .find(|k| (k.value as i32).clamp(0, 5) == wear::ALMOST_BROKEN)
            .map(|k| k.time)?;
        // The charges curve is linear (0 -> 5.1 over 5 charges), so AlmostBroken has no
        // keyframe of its own: find the first whole charge count that evaluates to it.
        let charges_eval = AnimationCurve::new(&charges_curve).ok()?;
        let coarse_charges = (0..=64).find(|&n| {
            (charges_eval.evaluate(n as f32) as i32).clamp(0, 5) == wear::ALMOST_BROKEN
        })?;
        Some(Self {
            melee_damage: float(field(f, "MeleeDamage"))?,
            melee_delay: float(field(f, "_meleeDelay"))?,
            melee_cooldown: float(field(f, "_meleeCooldown"))?,
            charge_duration: float(field(f, "_chargeDuration"))?,
            charge_ready_time: float(field(f, "_chargeReadyTime"))?,
            charge_speed_multiplier: float(field(f, "_chargeMovementSpeedMultiplier"))?,
            charge_speed_limiter: float(field(f, "_chargeMovementSpeedLimiter"))?,
            charge_autoengage_time: float(field(f, "_chargeAutoengageTime"))?,
            charge_detection_delay: float(field(f, "_chargeDetectionDelay"))?,
            broken_remove_time: float(field(f, "_brokenRemoveTime"))?,
            hitreg_offset: float(field(f, "_hitregOffset"))?,
            hitreg_radius: float(field(f, "_hitregRadius"))?,
            charge_damage: float(field(f, "_chargeDamage"))?,
            concussion_duration: float(field(f, "_concussionDuration"))?,
            flashed_duration: float(field(f, "_flashedDuration"))?,
            damage_curve,
            charges_curve,
            coarse_damage,
            coarse_charges,
        })
    }

    /// `JailbirdDeteriorationTracker.FloatToState`: clamp the curve value's floor to 0..=5.
    fn state_for(&self, curve: &AnimationCurveData, t: f32) -> i32 {
        let value = AnimationCurve::new(curve).map_or(0.0, |c| c.evaluate(t));
        (value as i32).clamp(wear::HEALTHY, wear::BROKEN)
    }

    /// `RecheckUsage`: the worse of the damage and charge wear states.
    pub fn wear_for(&self, total_damage: f32, charges: i32) -> i32 {
        self.state_for(&self.damage_curve, total_damage)
            .max(self.state_for(&self.charges_curve, charges as f32))
    }
}

#[derive(Clone, Debug)]
pub struct Instance {
    pub total_damage_dealt: f32,
    pub total_charges: i32,
    pub wear_state: i32,
    pub equipped: bool,
    /// `_attackTriggered` (the server accepted an AttackTriggered, waiting for the swing).
    attack_triggered: bool,
    /// `_serverAttackCooldown` (`TolerantAbilityCooldown`, 0.2 s tolerance).
    attack_cooldown: TolerantCooldown,
    /// `_chargeLoadStopwatch`: when the hold started, `None` when not running.
    charge_load_started: Option<f64>,
    /// `_charging` and `_chargeResetTime`.
    pub charging: bool,
    charge_reset_time: f64,
    /// `_brokenRemoveTime` counts down once broken while equipped.
    broken_remaining: f32,
    /// The last swing's claimed attack, applied by the session's hitreg.
    pub pending_attack: Option<MeleeAttackPacket>,
    /// Whether the pending attack is a charge swing (200 damage + effects).
    pub pending_charge: bool,
}

impl Default for Instance {
    fn default() -> Self {
        Self {
            total_damage_dealt: 0.0,
            total_charges: 0,
            wear_state: wear::HEALTHY,
            equipped: false,
            attack_triggered: false,
            attack_cooldown: TolerantCooldown::default(),
            charge_load_started: None,
            charging: false,
            charge_reset_time: 0.0,
            broken_remaining: 0.0,
            pending_attack: None,
            pending_charge: false,
        }
    }
}

/// What the session must do after a Jailbird tick.
#[derive(Clone, Debug)]
pub enum JailbirdEvent {
    /// `JailbirdServerAttack`: run the melee hitreg for the claimed swing.
    Attack { serial: u16, charge: bool },
    /// `ExplosionUtils.ServerExplode(owner, ExplosionType.Jailbird)`.
    Explode { serial: u16 },
    /// `ServerRemoveItem` after the broken remove time.
    Remove { serial: u16 },
}

#[derive(Clone, Debug, Default)]
pub struct Jailbirds {
    pub template: Option<JailbirdTemplate>,
    pub instances: HashMap<u16, Instance>,
}

impl Jailbirds {
    pub fn new(template: Option<JailbirdTemplate>) -> Self {
        Self {
            template,
            instances: HashMap::new(),
        }
    }

    pub fn get(&self, serial: u16) -> Option<&Instance> {
        self.instances.get(&serial)
    }

    pub fn get_mut(&mut self, serial: u16) -> Option<&mut Instance> {
        self.instances.get_mut(&serial)
    }

    /// `JailbirdItem.AllowHolster`: not charging and not holding a charge load.
    pub fn allow_holster(&self, serial: u16) -> bool {
        self.instances
            .get(&serial)
            .is_none_or(|i| !i.charging && i.charge_load_started.is_none())
    }

    pub fn on_before_drop(&self, serial: u16) -> DropAction {
        if self
            .instances
            .get(&serial)
            .is_some_and(|i| i.wear_state >= wear::BROKEN)
        {
            DropAction::Destroy
        } else {
            DropAction::SpawnPickup
        }
    }

    pub fn pickup_wear(&self, serial: u16) -> i32 {
        self.instances
            .get(&serial)
            .map_or(wear::HEALTHY, |i| i.wear_state)
    }

    /// `IMovementSpeedModifier` while charging: the 100x multiplier and 17 m/s limiter.
    pub fn mobility_modifiers(&self, serial: u16, _camera_forward: Vec3) -> MobilityModifiers {
        let Some(tmpl) = &self.template else {
            return MobilityModifiers::default();
        };
        if self
            .instances
            .get(&serial)
            .is_some_and(|i| i.equipped && i.charging)
        {
            return MobilityModifiers {
                movement_speed_multiplier: tmpl.charge_speed_multiplier,
                movement_speed_limit: tmpl.charge_speed_limiter,
                ..MobilityModifiers::default()
            };
        }
        MobilityModifiers::default()
    }

    /// Whether the owner's movement input is overridden by the charge (`IMovementInputOverride`).
    pub fn movement_override(&self, serial: u16) -> bool {
        self.instances
            .get(&serial)
            .is_some_and(|i| i.equipped && i.charging)
    }

    fn rpc(serial: u16, header: u8, extra: impl FnOnce(&mut NetworkWriter)) -> Effect {
        let mut w = NetworkWriter::new();
        w.write_u8(header);
        extra(&mut w);
        Effect::SerialRpc {
            serial,
            item_type: crate::inventory::item::JAILBIRD,
            to: To::All,
            payload: w.into_bytes(),
        }
    }

    /// `JailbirdDeteriorationTracker.RecheckUsage`: UpdateState, then Broken when broken.
    fn recheck_usage(&mut self, serial: u16, out: &mut Vec<Effect>) {
        let Some(tmpl) = &self.template else {
            return;
        };
        let Some(inst) = self.instances.get_mut(&serial) else {
            return;
        };
        let wear = tmpl.wear_for(inst.total_damage_dealt, inst.total_charges);
        inst.wear_state = wear;
        out.push(Self::rpc(serial, msg::UPDATE_STATE, |w| {
            w.write_u8(wear as u8);
        }));
        if wear == wear::BROKEN {
            out.push(Self::rpc(serial, msg::BROKEN, |_| {}));
        }
    }

    /// `ServerOnPlayerConnected`: every serial's wear state.
    pub fn new_player_sync(&self) -> Vec<(u16, i32, Vec<u8>)> {
        let mut out = Vec::new();
        let mut serials: Vec<u16> = self.instances.keys().copied().collect();
        serials.sort_unstable();
        for serial in serials {
            let inst = &self.instances[&serial];
            let mut w = NetworkWriter::new();
            w.write_u8(msg::UPDATE_STATE)
                .write_u8(inst.wear_state as u8);
            out.push((serial, crate::inventory::item::JAILBIRD, w.into_bytes()));
        }
        out
    }

    pub fn on_added(&mut self, serial: u16, _reason: AddReason) -> Vec<Effect> {
        self.instances.entry(serial).or_default();
        let mut out = Vec::new();
        self.recheck_usage(serial, &mut out);
        out
    }

    pub fn destroy_serial(&mut self, serial: u16) {
        self.instances.remove(&serial);
    }

    pub fn on_equipped(&mut self, serial: u16, _now: f64) -> Vec<Effect> {
        let Some(tmpl) = &self.template else {
            return Vec::new();
        };
        let inst = self.instances.entry(serial).or_default();
        inst.equipped = true;
        inst.broken_remaining = tmpl.broken_remove_time;
        Vec::new()
    }

    /// `OnHolstered`: reset the charge state, send Holstered, remove a broken item.
    pub fn on_holstered(&mut self, serial: u16) -> Vec<Effect> {
        let mut out = Vec::new();
        let mut remove = false;
        if let Some(inst) = self.instances.get_mut(&serial) {
            inst.equipped = false;
            inst.charge_load_started = None;
            inst.charging = false;
            inst.attack_triggered = false;
            out.push(Self::rpc(serial, msg::HOLSTERED, |_| {}));
            remove = inst.wear_state == wear::BROKEN;
        }
        if remove {
            out.push(Effect::DestroyItem);
        }
        out
    }

    /// `ServerProcessCmd`: the JailbirdMessageType byte and its payload.
    pub fn on_command(
        &mut self,
        serial: u16,
        payload: &[u8],
        now: f64,
    ) -> Result<Vec<Effect>, ReadError> {
        let mut out = Vec::new();
        let Some(tmpl) = self.template.clone() else {
            return Ok(out);
        };
        let mut r = NetworkReader::new(payload);
        let header = r.read_u8()?;
        let Some(inst) = self.instances.get_mut(&serial) else {
            return Ok(out);
        };
        if inst.wear_state == wear::BROKEN || !inst.equipped {
            return Ok(out);
        }
        match header {
            msg::ATTACK_TRIGGERED => {
                if inst.charge_load_started.is_some()
                    || !inst.attack_cooldown.is_ready(now, ATTACK_TOLERANCE)
                {
                    return Ok(out);
                }
                inst.attack_triggered = true;
                inst.attack_cooldown
                    .trigger_tolerant(now, f64::from(tmpl.melee_cooldown));
                out.push(Self::rpc(serial, msg::ATTACK_TRIGGERED, |_| {}));
            }
            msg::ATTACK_PERFORMED => {
                let packet = MeleeAttackPacket::read(&mut r)?;
                if r.remaining() != 0 {
                    return Err(ReadError::InvalidData("trailing jailbird attack"));
                }
                if inst.charging {
                    // A charge swing lands without a prior AttackTriggered.
                    inst.pending_attack = Some(packet);
                    inst.pending_charge = true;
                } else if inst.attack_triggered {
                    inst.attack_triggered = false;
                    inst.pending_attack = Some(packet);
                    inst.pending_charge = false;
                }
            }
            msg::INSPECT => {
                if r.remaining() != 0 {
                    return Err(ReadError::InvalidData("trailing jailbird inspect"));
                }
                out.push(Self::rpc(serial, msg::INSPECT, |_| {}));
            }
            msg::CHARGE_FAILED => {
                inst.charge_load_started = None;
                out.push(Self::rpc(serial, msg::CHARGE_FAILED, |_| {}));
            }
            msg::CHARGE_LOAD_TRIGGERED => {
                if inst.charging || inst.charge_load_started.is_some() {
                    return Ok(out);
                }
                inst.charge_load_started = Some(now);
                out.push(Self::rpc(serial, msg::CHARGE_LOAD_TRIGGERED, |_| {}));
            }
            msg::CHARGE_STARTED => {
                let Some(started) = inst.charge_load_started else {
                    out.push(Self::rpc(serial, msg::CHARGE_FAILED, |_| {}));
                    return Ok(out);
                };
                let held = now - started;
                // `ServerChargeTolerance`: held - 0.4 <= autoengage and held + 0.4 >= duration.
                if held - CHARGE_TOLERANCE > f64::from(tmpl.charge_autoengage_time)
                    || held + CHARGE_TOLERANCE < f64::from(tmpl.charge_duration)
                {
                    inst.charge_load_started = None;
                    out.push(Self::rpc(serial, msg::CHARGE_FAILED, |_| {}));
                    return Ok(out);
                }
                if inst.charging {
                    return Ok(out);
                }
                inst.charge_load_started = None;
                inst.charging = true;
                inst.charge_reset_time = now + f64::from(tmpl.charge_duration);
                inst.total_charges += 1;
                let reset = inst.charge_reset_time;
                out.push(Self::rpc(serial, msg::CHARGE_STARTED, |w| {
                    w.write_f64(reset);
                }));
            }
            _ => return Ok(out),
        }
        Ok(out)
    }

    /// `EquipUpdate`: the broken remove countdown and the charge timeout. Returns the
    /// events the session must apply (a claimed swing, or the charge-timeout swing with
    /// no client claim).
    pub fn update(&mut self, serial: u16, dt: f32, now: f64) -> (Vec<Effect>, Vec<JailbirdEvent>) {
        let out = Vec::new();
        let mut events = Vec::new();
        let Some(inst) = self.instances.get_mut(&serial) else {
            return (out, events);
        };
        if !inst.equipped {
            return (out, events);
        }
        if inst.wear_state == wear::BROKEN {
            inst.broken_remaining -= dt;
            if inst.broken_remaining < 0.0 {
                events.push(JailbirdEvent::Remove { serial });
            }
            return (out, events);
        }
        if inst.charging && now - inst.charge_reset_time > CHARGE_TOLERANCE {
            // `UpdateCharging`: the charge ran out; swing with no client claim.
            inst.pending_attack = None;
            inst.pending_charge = true;
            events.push(JailbirdEvent::Attack {
                serial,
                charge: true,
            });
        } else if inst.pending_attack.is_some() {
            events.push(JailbirdEvent::Attack {
                serial,
                charge: inst.pending_charge,
            });
        }
        (out, events)
    }

    /// `JailbirdServerAttack` after the session's hitreg: record melee damage, recheck wear,
    /// end the charge, and explode when a broken charge hit a player. `charge` is whether
    /// the swing was a charge (the session passes the event's flag).
    pub fn finish_attack(
        &mut self,
        serial: u16,
        charge: bool,
        melee_damage_dealt: f32,
        hit_player: bool,
        out: &mut Vec<Effect>,
    ) -> Vec<JailbirdEvent> {
        let mut events = Vec::new();
        let was_charging = {
            let Some(inst) = self.instances.get_mut(&serial) else {
                return events;
            };
            if !charge {
                inst.total_damage_dealt += melee_damage_dealt;
            }
            inst.pending_attack = None;
            inst.pending_charge = false;
            inst.charging
        };
        out.push(Self::rpc(serial, msg::ATTACK_PERFORMED, |w| {
            // PB2 JailbirdServerAttack sends anyDamaged followed by _playAudio.
            // Use the same accepted player-hit gate as the session's current hitmarker,
            // without altering damage, wear, explosion or attack validation.
            w.write_bool(hit_player).write_bool(hit_player);
        }));
        self.recheck_usage(serial, out);
        if was_charging && let Some(inst) = self.instances.get_mut(&serial) {
            inst.charging = false;
            if inst.wear_state == wear::BROKEN && hit_player {
                events.push(JailbirdEvent::Explode { serial });
            }
        }
        events
    }

    /// `ServerOnUpgraded`: Coarse sets the AlmostBroken usage, anything else resets it.
    pub fn on_scp914_upgraded(&mut self, serial: u16, coarse: bool) -> Vec<Effect> {
        let mut out = Vec::new();
        let Some(tmpl) = &self.template else {
            return out;
        };
        let Some(inst) = self.instances.get_mut(&serial) else {
            return out;
        };
        if coarse {
            inst.total_charges = tmpl.coarse_charges;
            inst.total_damage_dealt = tmpl.coarse_damage;
        } else {
            inst.total_charges = 0;
            inst.total_damage_dealt = 0.0;
        }
        self.recheck_usage(serial, &mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attack_performed_rpc_contains_pb2_hit_and_audio_flags() {
        let mut jailbirds = Jailbirds::new(None);
        let serial = 177;
        jailbirds.on_added(serial, AddReason::AdminCommand);
        for hit in [true, false] {
            let mut out = Vec::new();
            jailbirds.finish_attack(serial, false, 0.0, hit, &mut out);
            let expected = vec![msg::ATTACK_PERFORMED, u8::from(hit), u8::from(hit)];
            assert!(out.iter().any(|e| matches!(e, Effect::SerialRpc { serial: s, payload, .. } if *s == serial && *payload == expected)));
        }
    }
}
