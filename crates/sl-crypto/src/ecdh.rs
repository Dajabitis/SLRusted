//! `Cryptography.ECDH`: P-384 key agreement for the encrypted channel.
//!
//! The derived key is `SHA-256(BigInteger.ToByteArray(x))`, where `x` is the shared point's
//! x coordinate and `ToByteArray` is BouncyCastle's minimal signed big-endian encoding: leading
//! zero bytes dropped, then a `0x00` prepended when the top bit is set.

use p384::pkcs8::{DecodePublicKey, EncodePublicKey, LineEnding};
use sha2::{Digest, Sha256};

use crate::ecdsa::KeyError;

/// An ephemeral ECDH key pair (`ECDH.GenerateKeys`).
pub struct EcdhKeys(p384::SecretKey);

impl EcdhKeys {
    pub fn generate() -> Self {
        Self(p384::SecretKey::random(&mut rand::rngs::OsRng))
    }

    /// The public key in PEM, as `ECDSA.KeyToString` writes it.
    pub fn public_key_pem(&self) -> String {
        self.0
            .public_key()
            .to_public_key_pem(LineEnding::CRLF)
            .expect("encodable")
    }

    /// `ECDH.DeriveKey`: the 32-byte AES key shared with the holder of `remote_pem`.
    pub fn derive_key(&self, remote_pem: &str) -> Result<[u8; 32], KeyError> {
        let remote =
            p384::PublicKey::from_public_key_pem(remote_pem).map_err(|_| KeyError::Unsupported)?;
        let shared = p384::ecdh::diffie_hellman(self.0.to_nonzero_scalar(), remote.as_affine());
        Ok(Sha256::digest(bigint_to_byte_array(shared.raw_secret_bytes())).into())
    }
}

/// `BigInteger.ToByteArray()` of an unsigned big-endian magnitude.
pub fn bigint_to_byte_array(magnitude: &[u8]) -> Vec<u8> {
    let start = magnitude
        .iter()
        .position(|&b| b != 0)
        .unwrap_or(magnitude.len());
    let trimmed = &magnitude[start..];
    if trimmed.is_empty() {
        return vec![0];
    }
    let mut out = Vec::with_capacity(trimmed.len() + 1);
    if trimmed[0] & 0x80 != 0 {
        out.push(0);
    }
    out.extend_from_slice(trimmed);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_sides_derive_the_same_key() {
        let (a, b) = (EcdhKeys::generate(), EcdhKeys::generate());
        assert_eq!(
            a.derive_key(&b.public_key_pem()).unwrap(),
            b.derive_key(&a.public_key_pem()).unwrap()
        );
    }

    #[test]
    fn signed_minimal_encoding() {
        assert_eq!(bigint_to_byte_array(&[0, 0, 0x12, 0x34]), vec![0x12, 0x34]);
        assert_eq!(bigint_to_byte_array(&[0, 0x80, 1]), vec![0, 0x80, 1]);
        assert_eq!(bigint_to_byte_array(&[0, 0]), vec![0]);
    }
}
