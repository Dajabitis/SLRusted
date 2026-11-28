//! Human `IHumeShieldProvider` items (`Scp127HumeModule`, `Scp1509Item`) and `HumeShieldStat`
//! (`sync_id = 4`) synchronization.
//!
//! Unlike `IHumeShieldedRole` SCPs (`DynamicHumeShieldController`), human hume-shield providers
//! grant shield only while equipped (`HsMax = max(0, base_max - ahp.value())`), pause regeneration
//! after taking damage (`ShieldOnDamagePause`), hold the remaining shield for `UnequipDecayDelay`
//! after holstering, and then decay at `ShieldDecayRate` until empty.

use std::collections::HashMap;

use sl_net::ConnectionId;

use crate::damage::Health;
use crate::stats::{StatValues, SyncMode};

/// `HumeShieldStat` index in `PlayerStats.DefinedModules`.
pub const SYNC_ID_HUME_SHIELD: u8 = 4;

/// `ZombieShieldController.MaxShield`.
pub(crate) const ZOMBIE_MAX_SHIELD: f32 = 100.0;

/// Active equipped `IHumeShieldProvider` parameters for a human player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HumeProvider {
    /// Raw shield ceiling before subtracting `AhpStat.CurValue` (`EquippedHS` / `MaxShield`).
    pub max_shield: f32,
    /// `ShieldRegenRate` (HS/s while equipped and out of damage pause).
    pub regen_rate: f32,
    /// `ShieldDecayRate` (HS/s after `unequip_decay_delay` expires).
    pub decay_rate: f32,
    /// `ShieldOnDamagePause` (seconds after any `PlayerStats.DealDamage`).
    pub on_damage_pause: f32,
    /// `UnequipDecayDelay` (seconds after holstering before decay begins).
    pub unequip_decay_delay: f32,
}

#[derive(Clone, Copy, Debug)]
struct HumeSession {
    last_damage: Option<f64>,
    unequip_until: Option<f64>,
    decay_rate: f32,
    unequip_decay_delay: f32,
    equipped: bool,
}

/// Tracks active human `HumeShieldSession`s and `HumeShieldStat._syncMax`.
#[derive(Default)]
pub struct HumanHumeShield {
    sessions: HashMap<ConnectionId, HumeSession>,
    last_sent_max: HashMap<ConnectionId, u32>,
}

impl HumanHumeShield {
    /// `ClassChanged` on a human role resets any active provider session.
    pub fn reset(&mut self, conn: ConnectionId) {
        self.sessions.remove(&conn);
        self.last_sent_max.insert(conn, 0.0f32.to_bits());
    }

    pub fn forget(&mut self, conn: ConnectionId) {
        self.sessions.remove(&conn);
        self.last_sent_max.remove(&conn);
    }

    /// Whether `conn` has an active hume-shield session or a non-zero synced `HsMax`.
    pub fn is_active(&self, conn: ConnectionId) -> bool {
        self.sessions.contains_key(&conn)
            || self
                .last_sent_max
                .get(&conn)
                .is_some_and(|&b| f32::from_bits(b) > 0.0)
    }

    /// Current positive `HsMax` if a provider is active (used for late/new spectator snapshots).
    pub fn synced_max(&self, conn: ConnectionId) -> Option<f32> {
        let max = f32::from_bits(*self.last_sent_max.get(&conn)?);
        (max > 0.0).then_some(max)
    }

    /// `PlayerStats.OnAnyPlayerDamaged`: restarts `LastDamageElapsed` on an active session.
    pub fn on_damaged(&mut self, conn: ConnectionId, now: f64) {
        if let Some(session) = self.sessions.get_mut(&conn) {
            session.last_damage = Some(now);
        }
    }

    /// Ticks `Scp127HumeModule.ServerUpdateSessions` / `Scp1509Item` + `HumeShieldStat.Update`
    /// for one human player. Returns a `MaxValue` `StatValues` (`max = true`) whenever `_syncMax`
    /// changed so `Session` can send it to the owner and their spectators.
    pub fn update(
        &mut self,
        conn: ConnectionId,
        stats: &mut Health,
        equipped: Option<HumeProvider>,
        dt: f32,
        now: f64,
    ) -> Option<StatValues> {
        let hs_max = match equipped {
            Some(provider) => {
                let entry = self.sessions.entry(conn).or_insert(HumeSession {
                    last_damage: None,
                    unequip_until: None,
                    decay_rate: provider.decay_rate,
                    unequip_decay_delay: provider.unequip_decay_delay,
                    equipped: true,
                });
                entry.equipped = true;
                entry.unequip_until = None;
                entry.decay_rate = provider.decay_rate;
                entry.unequip_decay_delay = provider.unequip_decay_delay;

                let hs_max = (provider.max_shield - stats.ahp.value()).max(0.0);
                if stats.hume_shield <= hs_max {
                    let paused = entry
                        .last_damage
                        .is_some_and(|t| now - t <= f64::from(provider.on_damage_pause));
                    if !paused && provider.regen_rate > 0.0 && stats.hume_shield < hs_max {
                        stats.hume_shield =
                            (stats.hume_shield + provider.regen_rate * dt).min(hs_max);
                    }
                } else {
                    stats.hume_shield = hs_max;
                }
                hs_max
            }
            None => {
                if let Some(entry) = self.sessions.get_mut(&conn) {
                    if entry.equipped {
                        entry.equipped = false;
                        entry
                            .unequip_until
                            .get_or_insert(now + f64::from(entry.unequip_decay_delay.max(0.0)));
                    }
                    let unequip_until = *entry.unequip_until.get_or_insert(now);
                    if now >= unequip_until {
                        stats.hume_shield = (stats.hume_shield - entry.decay_rate * dt).max(0.0);
                        if stats.hume_shield <= 0.0 {
                            self.sessions.remove(&conn);
                        }
                    }
                }
                0.0
            }
        };

        let bits = hs_max.to_bits();
        let prev = self
            .last_sent_max
            .insert(conn, bits)
            .unwrap_or(0.0f32.to_bits());
        (prev != bits).then(|| StatValues {
            sync_id: SYNC_ID_HUME_SHIELD,
            mode: SyncMode::PrivateAndSpectators,
            current: (stats.hume_shield.ceil().clamp(0.0, 65535.0) as u16)
                .to_le_bytes()
                .to_vec(),
            max: hs_max.to_le_bytes().to_vec(),
        })
    }

    /// Marks the active session's `LastUnequipElapsed = delay` when a provider item is holstered.
    pub fn on_holstered(&mut self, conn: ConnectionId, delay: f32, decay_rate: f32, now: f64) {
        if let Some(entry) = self.sessions.get_mut(&conn) {
            entry.equipped = false;
            entry.decay_rate = decay_rate;
            entry.unequip_until = Some(now + f64::from(delay.max(0.0)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_regenerates_clamps_to_ahp_and_decays_after_holster_delay() {
        let mut hume = HumanHumeShield::default();
        let mut stats = Health {
            health: 100.0,
            max_health: 100.0,
            ..Default::default()
        };
        hume.reset(1);
        let provider = HumeProvider {
            max_shield: 50.0,
            regen_rate: 10.0,
            decay_rate: 5.0,
            on_damage_pause: 3.0,
            unequip_decay_delay: 1.0,
        };
        let max_msg = hume.update(1, &mut stats, Some(provider), 1.0, 1.0);
        assert!(max_msg.is_some());
        assert!((stats.hume_shield - 10.0).abs() < 1e-4);

        // Taking damage pauses regeneration for 3.0s.
        hume.on_damaged(1, 2.0);
        assert!(
            hume.update(1, &mut stats, Some(provider), 1.0, 4.0)
                .is_none()
        );
        assert!((stats.hume_shield - 10.0).abs() < 1e-4);
        hume.update(1, &mut stats, Some(provider), 2.0, 5.5);
        assert!((stats.hume_shield - 30.0).abs() < 1e-4);

        // Adding 30 AHP lowers HsMax from 50 to 20 and clamps current HS to 20.
        stats.ahp.add(30.0);
        let clamp_msg = hume.update(1, &mut stats, Some(provider), 0.1, 6.0);
        assert!(clamp_msg.is_some());
        assert!((stats.hume_shield - 20.0).abs() < 1e-4);

        // Holstering holds for 1.0s, then decays at 5.0/s.
        hume.on_holstered(1, provider.unequip_decay_delay, provider.decay_rate, 6.0);
        let zero_max = hume.update(1, &mut stats, None, 0.5, 6.5);
        assert!(zero_max.is_some());
        assert!((stats.hume_shield - 20.0).abs() < 1e-4);
        hume.update(1, &mut stats, None, 2.0, 7.5);
        assert!((stats.hume_shield - 10.0).abs() < 1e-4);
    }
}
