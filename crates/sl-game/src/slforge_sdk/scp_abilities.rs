//! Typed, read-only SCP ability state from the live owner session.

use super::{Error, Game, Player, Result};
use crate::scp096::{ability_state, rage_state};

/// Current gameplay phase of a live SCP-096 life, not a network byte.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Scp096RagePhase {
    Docile,
    Distressed,
    Enraged,
    Calming,
}

/// Current SCP-096 action, independent of the rage phase.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Scp096AbilityPhase {
    Idle,
    TryingNotToCry,
    Attacking,
    Charging,
    PryingGate,
}

/// An owned snapshot as observed inside an owner-thread callback.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Scp096State {
    pub rage: Scp096RagePhase,
    pub ability: Scp096AbilityPhase,
}

/// Owned SCP-106 resource and sinkhole-cooldown snapshot.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Scp106Vigor {
    /// Current vigor fraction in `0.0..=1.0`, before network quantization.
    pub fraction: f32,
    /// Seconds left on the submerge cooldown, or zero when it has elapsed.
    /// Other game rules may still prevent starting a vigor ability.
    pub submerge_cooldown_seconds: f64,
}

/// Owned SCP-079 auxiliary-power snapshot (in game power units).
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Scp079AuxPower {
    /// Current power before rounding for replication.
    pub current: f32,
    /// Current tier's power capacity.
    pub capacity: f32,
}

impl Player {
    /// Read auxiliary power and capacity from a live SCP-079 life. This does
    /// not expose camera or room information or change any game state.
    /// An old life returns [Error::Stale]; another live role or absent runtime
    /// returns [Error::Unavailable].
    pub fn scp079_aux_power(self, game: &Game<'_>) -> Result<Scp079AuxPower> {
        self.check(game)?;
        let (current, capacity) = game
            .session
            .scp079_aux_power(self.conn)
            .ok_or(Error::Unavailable)?;
        Ok(Scp079AuxPower { current, capacity })
    }

    /// Read SCP-096's current rage and ability phases. This neither starts an
    /// action nor exposes targets, visibility or positions. Other live roles
    /// and missing role runtimes return [Error::Unavailable]. An old player
    /// life returns [Error::Stale], even if that player has become SCP-096 again.
    pub fn scp096_state(self, game: &Game<'_>) -> Result<Scp096State> {
        self.check(game)?;
        let (rage, ability) = game
            .session
            .scp096_phase_bytes(self.conn)
            .ok_or(Error::Unavailable)?;
        let rage = match rage {
            rage_state::DOCILE => Scp096RagePhase::Docile,
            rage_state::DISTRESSED => Scp096RagePhase::Distressed,
            rage_state::ENRAGED => Scp096RagePhase::Enraged,
            rage_state::CALMING => Scp096RagePhase::Calming,
            _ => return Err(Error::Unavailable),
        };
        let ability = match ability {
            ability_state::NONE => Scp096AbilityPhase::Idle,
            ability_state::TRYING_NOT_TO_CRY => Scp096AbilityPhase::TryingNotToCry,
            ability_state::ATTACKING => Scp096AbilityPhase::Attacking,
            ability_state::CHARGING => Scp096AbilityPhase::Charging,
            ability_state::PRYING_GATE => Scp096AbilityPhase::PryingGate,
            _ => return Err(Error::Unavailable),
        };
        Ok(Scp096State { rage, ability })
    }

    /// Read vigor and submerge cooldown from a live SCP-106 life. The
    /// cooldown uses the same server clock as the sinkhole's own checks.
    /// This does not expose positions, targets or visibility or start an
    /// action. An old life returns [Error::Stale]; another live role or
    /// absent runtime returns [Error::Unavailable].
    pub fn scp106_vigor(self, game: &Game<'_>) -> Result<Scp106Vigor> {
        self.check(game)?;
        let (fraction, submerge_cooldown_seconds) = game
            .session
            .scp106_vigor(self.conn, game.now)
            .ok_or(Error::Unavailable)?;
        Ok(Scp106Vigor {
            fraction,
            submerge_cooldown_seconds,
        })
    }
}
