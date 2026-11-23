//! `CommandSender`: who runs a Remote Admin command.

use sl_console::query::{ClientFlags, QueryClientId};
use sl_net::ConnectionId;

/// `ServerConsoleSender.SenderId` and `Nickname`.
pub const CONSOLE_NAME: &str = "SERVER CONSOLE";

/// `QueryCommandSender`: an authenticated query client. Replies go to the query server
/// (`Ctx::query`), which the binary wires to the running `QueryServer`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuerySender {
    pub client: QueryClientId,
    /// `QueryUser.SenderID`: `Query (<endpoint>)` or `<username> (<endpoint>)`.
    pub sender_id: String,
    pub permissions: u64,
    pub kick_power: u8,
    pub flags: ClientFlags,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sender {
    /// `ServerConsoleSender`: the server console (stdin, LocalAdmin).
    Console,
    /// `PlayerCommandSender`: a player's Remote Admin panel.
    Player(ConnectionId),
    /// `QueryCommandSender`: a query client's remote console.
    Query(QuerySender),
}

impl Sender {
    /// `CommandSender.FullPermissions`.
    pub fn full_permissions(&self) -> bool {
        match self {
            Sender::Console => true,
            Sender::Player(_) => false,
            // QueryCommandSender: every permission bit and full kick power.
            Sender::Query(q) => q.permissions == u64::MAX && q.kick_power == u8::MAX,
        }
    }

    pub fn conn(&self) -> Option<ConnectionId> {
        match self {
            Sender::Player(conn) => Some(*conn),
            _ => None,
        }
    }
}
