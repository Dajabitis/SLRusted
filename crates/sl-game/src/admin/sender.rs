//! `CommandSender`: who runs a Remote Admin command.

use sl_net::ConnectionId;

/// `ServerConsoleSender.SenderId` and `Nickname`.
pub const CONSOLE_NAME: &str = "SERVER CONSOLE";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sender {
    /// `ServerConsoleSender`: the server console (stdin, LocalAdmin).
    Console,
    /// `PlayerCommandSender`: a player's Remote Admin panel.
    Player(ConnectionId),
}

impl Sender {
    /// `CommandSender.FullPermissions`.
    pub fn full_permissions(&self) -> bool {
        matches!(self, Sender::Console)
    }

    pub fn conn(&self) -> Option<ConnectionId> {
        match self {
            Sender::Console => None,
            Sender::Player(conn) => Some(*conn),
        }
    }
}
