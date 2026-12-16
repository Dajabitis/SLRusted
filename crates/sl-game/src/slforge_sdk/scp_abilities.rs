//! Typed SCP ability observations from the live owner session.

use sl_net::ConnectionId;
use std::sync::Arc;

use super::{Callback, Error, EventBus, Game, Player, Registration, Result};
use crate::players::Players;
use crate::scp096::{ability_state, rage_state};
use crate::session::Session;

/// Current gameplay phase of a live SCP-096 life, not a network byte.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Scp096RagePhase {
    Docile,
    Distressed,
    Enraged,
    Calming,
}

impl Scp096RagePhase {
    fn from_game(value: u8) -> Option<Self> {
        match value {
            rage_state::DOCILE => Some(Self::Docile),
            rage_state::DISTRESSED => Some(Self::Distressed),
            rage_state::ENRAGED => Some(Self::Enraged),
            rage_state::CALMING => Some(Self::Calming),
            _ => None,
        }
    }
}

/// A change to the committed rage phase of the same living SCP-096.
///
/// This is a queued observation, not an interception or a raw ability input.
/// The subject's life or phase may have changed again before delivery.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Scp096RagePhaseChanged {
    player: Player,
    previous: Scp096RagePhase,
    current: Scp096RagePhase,
}

impl Scp096RagePhaseChanged {
    /// The SCP-096 owner, scoped to the life which changed phase.
    pub fn player(self) -> Player {
        self.player
    }

    /// The phase before the command or tick.
    pub fn previous(self) -> Scp096RagePhase {
        self.previous
    }

    /// The finally committed phase, not a live query.
    pub fn current(self) -> Scp096RagePhase {
        self.current
    }
}

impl Session {
    /// Observation produced only after a normal action or tick commits.
    pub(crate) fn notify_scp096_rage_phase_changed(
        &self,
        conn: ConnectionId,
        previous: u8,
        incarnation: u64,
        players: &Players,
        events: &mut EventBus,
    ) {
        if !events.has_handlers::<Scp096RagePhaseChanged>()
            || incarnation == 0
            || self.plugin_player_incarnation(conn) != incarnation
        {
            return;
        }
        let (Some((current, _)), Some(player)) = (self.scp096_phase_bytes(conn), players.get(conn))
        else {
            return;
        };
        let (Some(previous), Some(current)) = (
            Scp096RagePhase::from_game(previous),
            Scp096RagePhase::from_game(current),
        ) else {
            return;
        };
        if previous == current {
            return;
        }
        events.dispatch(&mut Scp096RagePhaseChanged {
            player: Player {
                conn,
                net: player.net_id,
                id: player.player_id,
                incarnation,
            },
            previous,
            current,
        });
    }
}

impl Registration<'_> {
    /// Observe committed rage changes on the plugin's owner queue. If a
    /// command or tick advances through multiple internal phases, only its
    /// previous and final committed phases are reported. Role replacement
    /// is not a transition; queued observations keep the old life handle.
    pub fn on_scp096_rage_phase_changed(
        &mut self,
        handler: impl Fn(&mut Game<'_>, Scp096RagePhaseChanged) -> Result + Send + Sync + 'static,
    ) -> Result {
        let handler = Arc::new(handler);
        self.after(move |event: &Scp096RagePhaseChanged| {
            let handler = Arc::clone(&handler);
            let copied = *event;
            Some(Callback::Command(Box::new(move |game| {
                handler(game, copied)
            })))
        })
    }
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
        let rage = Scp096RagePhase::from_game(rage).ok_or(Error::Unavailable)?;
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
