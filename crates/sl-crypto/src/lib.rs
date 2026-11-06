//! Cryptography compatible with the BouncyCastle-based primitives used by SCP:SL.

pub mod ecdsa;
pub mod hash;

pub use ecdsa::{KeyError, PublicKey, SigningKey};
