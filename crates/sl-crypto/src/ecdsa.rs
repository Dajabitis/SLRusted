//! `Cryptography.ECDSA`: BouncyCastle's `SHA-256withECDSA` (DER signatures), keys in PEM.
//! The Central Server signs tokens with P-384 (`GenerateKeys(384)`); its master key, which signs
//! the token key, is P-521. P-256 keys are accepted too.

use p256::pkcs8::DecodePublicKey;
use sha2::{Digest, Sha256};

#[derive(Debug, thiserror::Error)]
pub enum KeyError {
    #[error("not a P-256, P-384 or P-521 public key in PEM form")]
    Unsupported,
}

/// An EC public key (`PublicKeyFromString`).
#[derive(Clone)]
pub enum PublicKey {
    P256(p256::ecdsa::VerifyingKey),
    P384(p384::ecdsa::VerifyingKey),
    P521(Box<p521::ecdsa::VerifyingKey>),
}

impl std::fmt::Debug for PublicKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let curve = match self {
            Self::P256(_) => "P-256",
            Self::P384(_) => "P-384",
            Self::P521(_) => "P-521",
        };
        write!(f, "PublicKey({curve})")
    }
}

impl PublicKey {
    /// Parses a PEM `PUBLIC KEY` (SubjectPublicKeyInfo).
    pub fn from_pem(pem: &str) -> Result<Self, KeyError> {
        if let Ok(k) = p384::ecdsa::VerifyingKey::from_public_key_pem(pem) {
            return Ok(Self::P384(k));
        }
        if let Ok(k) = p256::ecdsa::VerifyingKey::from_public_key_pem(pem) {
            return Ok(Self::P256(k));
        }
        if let Ok(k) = p521::PublicKey::from_public_key_pem(pem) {
            let point = p521::EncodedPoint::from(k);
            if let Ok(v) = p521::ecdsa::VerifyingKey::from_encoded_point(&point) {
                return Ok(Self::P521(Box::new(v)));
            }
        }
        Err(KeyError::Unsupported)
    }

    /// `ECDSA.VerifyBytes`: `signature` (DER) over the UTF-8 bytes of `data`, SHA-256.
    pub fn verify(&self, data: &str, signature: &[u8]) -> bool {
        self.verify_bytes(data.as_bytes(), signature)
    }

    /// `ECDSA.Verify`: the signature given as base64.
    pub fn verify_base64(&self, data: &str, signature: &str) -> bool {
        use base64::Engine;
        base64::engine::general_purpose::STANDARD
            .decode(signature.trim())
            .is_ok_and(|sig| self.verify(data, &sig))
    }

    pub fn verify_bytes(&self, data: &[u8], signature: &[u8]) -> bool {
        use p256::ecdsa::signature::hazmat::PrehashVerifier;
        let digest = Sha256::digest(data);
        match self {
            Self::P256(k) => p256::ecdsa::Signature::from_der(signature)
                .is_ok_and(|s| k.verify_prehash(&digest, &s).is_ok()),
            Self::P384(k) => p384::ecdsa::Signature::from_der(signature)
                .is_ok_and(|s| k.verify_prehash(&digest, &s).is_ok()),
            Self::P521(k) => {
                // BouncyCastle uses a hash shorter than the curve order as the integer itself.
                // RustCrypto refuses prehashes under half the field size (33 bytes here), so
                // left-pad with zeros to the full 66 bytes: the same integer.
                let mut padded = [0u8; 66];
                padded[66 - digest.len()..].copy_from_slice(&digest);
                p521::ecdsa::Signature::from_der(signature)
                    .is_ok_and(|s| k.verify_prehash(&padded, &s).is_ok())
            }
        }
    }
}

/// A P-384 signing key, for tests and local tooling (the real tokens are signed centrally).
pub struct SigningKey(p384::ecdsa::SigningKey);

impl SigningKey {
    pub fn generate() -> Self {
        Self(p384::ecdsa::SigningKey::random(&mut rand::rngs::OsRng))
    }

    /// The public key as a PEM `PUBLIC KEY` (what `PublicKeyFromString` reads).
    pub fn public_key_pem(&self) -> String {
        use p384::pkcs8::EncodePublicKey;
        self.0
            .verifying_key()
            .to_public_key_pem(p384::pkcs8::LineEnding::LF)
            .expect("encodable")
    }

    pub fn public_key(&self) -> PublicKey {
        PublicKey::P384(*self.0.verifying_key())
    }

    /// `ECDSA.SignBytes` on the UTF-8 bytes of `data`; DER signature.
    pub fn sign(&self, data: &str) -> Vec<u8> {
        use p384::ecdsa::signature::hazmat::PrehashSigner;
        let digest = Sha256::digest(data.as_bytes());
        let sig: p384::ecdsa::Signature = self
            .0
            .sign_prehash(&digest)
            .expect("SHA-256 is a valid prehash");
        sig.to_der().as_bytes().to_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_and_verify() {
        let key = SigningKey::generate();
        let sig = key.sign("user@steam;0;PL;1700000000");
        assert!(key.public_key().verify("user@steam;0;PL;1700000000", &sig));
        assert!(!key.public_key().verify("user@steam;0;PL;1700000001", &sig));
        assert!(
            !key.public_key()
                .verify("user@steam;0;PL;1700000000", &sig[1..])
        );
    }
}
