//! Mirror wire format: NetworkWriter/Reader, batching, stable hashes, core messages.

pub mod hash;

pub use hash::{function_hash, message_id, stable_hash};
