//! sl-bot: a protocol-level test client for SLRusted and its scenario runner.
//!
//! Offline mode only: the bot joins a local server started with `--offline`, the supported
//! local-testing mechanism. It does not implement production authentication and never talks to
//! the Central Server. See docs/sl-bot-scenarios.md.

pub mod bot;
pub mod decode;
pub mod metrics;
pub mod scenario;
pub mod server;

pub use bot::{Bot, BotObject, BotWorld, NetEvent};
pub use scenario::{Report, Scenario};
pub use server::{ServerOptions, TestServer};
