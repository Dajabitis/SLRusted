//! LocalAdmin TCP console protocol and the Query server.
//!
//! - [`args`]: the official command line (`ServerStatic.ProcessServerArgs`);
//! - [`tcp_console`]: the link to LocalAdmin (`ServerOutput.TcpConsole`);
//! - [`console`]: logging and console input for the whole server (`ServerConsole`);
//! - [`query`]: the encrypted remote console (`Query.QueryServer`).

pub mod args;
pub mod color;
pub mod console;
pub mod query;
pub mod tcp_console;

pub use args::{ArgsError, OutputKind, ServerArgs};
pub use color::ConsoleColor;
pub use console::{Console, ConsoleOutput, Level, LocalAdminLoss, Logger, SERVER, is_server};
pub use query::{QueryClientId, QueryCommand, QueryEvent, QueryServer, QuerySettings};
pub use tcp_console::{OutputCode, TcpConsole};
