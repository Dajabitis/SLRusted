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

impl Player {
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
}
