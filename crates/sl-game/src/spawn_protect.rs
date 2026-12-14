//! `CustomPlayerEffects.SpawnProtected`: the damage immunity a player gets on a role change
//! while `spawn_protect_enabled` is set (`SpawnProtected.TryGiveProtection`, called from
//! `PlayerRoleManager`'s role setter).
//!
//! The original keeps the values in static fields filled by `RefreshConfigs`. Here the live
//! copy is `SessionConfig::spawn_protect`; the enabled effect itself
//! (`Effect::SpawnProtected`) is cancelled in `Session::deal_damage`.

use crate::roles::team;

/// `SpawnProtected`'s static configuration.
#[derive(Clone, Debug, PartialEq)]
pub struct SpawnProtection {
    /// `spawn_protect_enabled`: `SpawnProtected.IsProtectionEnabled`.
    pub enabled: bool,
    /// `spawn_protect_can_shoot`: `CanShoot`; a protected player who shoots loses the
    /// protection for that hit (`AttackerDamageHandler.DisableSpawnProtect`).
    pub can_shoot: bool,
    /// `spawn_protect_prevent_all`: `PreventAllDamage`; non-player damage is cancelled too.
    pub prevent_all: bool,
    /// `spawn_protect_time`: `SpawnDuration` in seconds (C# `GetFloat`, default 12).
    pub duration: f32,
    /// `spawn_protect_team`: `ProtectedTeams`; empty means the two default factions.
    pub teams: Vec<i32>,
}

/// `RefreshConfigs`' fallback `ProtectedTeams`: the two primary factions.
const DEFAULT_TEAMS: [i32; 2] = [
    team::FOUNDATION_FORCES as i32,
    team::CHAOS_INSURGENCY as i32,
];

impl Default for SpawnProtection {
    /// `SpawnProtected.RefreshConfigs` getter defaults.
    fn default() -> Self {
        Self {
            enabled: true,
            can_shoot: false,
            prevent_all: true,
            duration: 12.0,
            teams: Vec::new(),
        }
    }
}

impl SpawnProtection {
    /// `RefreshConfigs`: the configured teams, or the two primary factions when the list is
    /// empty.
    pub fn protected_teams(&self) -> &[i32] {
        if self.teams.is_empty() {
            &DEFAULT_TEAMS
        } else {
            &self.teams
        }
    }

    /// `SpawnProtected.TryGiveProtection`'s `ProtectedTeams.Contains(currentRole.Team)`
    /// check (the `IHealthbarRole` requirement is the role having a team at all).
    pub fn protects(&self, team: i32) -> bool {
        self.enabled && self.protected_teams().contains(&team)
    }
}
