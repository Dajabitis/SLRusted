//! What the game loop can be busy with.

/// What a report shows of a tick. The time of plugins is not part of the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    Game,
    Messages,
    Network,
    Plugins,
    NewRound,
    Other,
}

impl Part {
    pub(super) const ALL: [Self; 6] = [
        Self::Game,
        Self::Messages,
        Self::Network,
        Self::Plugins,
        Self::NewRound,
        Self::Other,
    ];

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Game => "Game",
            Self::Messages => "Messages from players",
            Self::Network => "Network",
            Self::Plugins => "Plugins",
            Self::NewRound => "New round",
            Self::Other => "Other",
        }
    }

    /// The pieces that it was measured in.
    pub(super) fn pieces(self, times: &Pieces) -> Vec<(Piece, u64)> {
        Piece::ALL
            .into_iter()
            .zip(*times)
            .filter(|(piece, _)| piece.part() == self)
            .collect()
    }

    pub(super) fn time(self, times: &Pieces) -> u64 {
        self.pieces(times).iter().map(|(_, ns)| ns).sum()
    }
}

/// What the game loop measures: a [`Part`] or a piece of one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    Game,
    Messages,
    Receiving,
    Sending,
    Plugins,
    /// Making the facility of the next round.
    NewRound,
    Other,
}

impl Piece {
    pub const ALL: [Self; 7] = [
        Self::Game,
        Self::Messages,
        Self::Receiving,
        Self::Sending,
        Self::Plugins,
        Self::NewRound,
        Self::Other,
    ];

    pub(super) fn part(self) -> Part {
        match self {
            Self::Game => Part::Game,
            Self::Messages => Part::Messages,
            Self::Receiving | Self::Sending => Part::Network,
            Self::Plugins => Part::Plugins,
            Self::NewRound => Part::NewRound,
            Self::Other => Part::Other,
        }
    }

    /// Its name and description, unless it is all there is of its part.
    pub(super) fn named(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Receiving => Some((
                "Receiving",
                "Reading what came from the players, and new connections.",
            )),
            Self::Sending => Some((
                "Sending",
                "Making and sending what the players get, such as where everyone is.",
            )),
            _ => None,
        }
    }
}

/// Nanoseconds of each [`Piece`].
pub type Pieces = [u64; Piece::ALL.len()];
