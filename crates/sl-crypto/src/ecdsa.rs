//! `Cryptography.ECDSA`: BouncyCastle's `SHA-256withECDSA` (DER signatures), keys in PEM.
//! The Central Server signs with P-384 (`GenerateKeys(384)`); P-256 keys are accepted too.

use p256::pkcs8::DecodePublicKey;
use sha2::{Digest, Sha256};

#[derive(Debug, thiserror::Error)]
pub enum KeyError {
    #[error("not a P-256 or P-384 public key in PEM form")]
    Unsupported,
}

/// An EC public key (`PublicKeyFromString`).
#[derive(Clone, Debug)]
pub enum PublicKey {
    P256(p256::ecdsa::VerifyingKey),
    P384(p384::ecdsa::VerifyingKey),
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
        Err(KeyError::Unsupported)
    }

    /// `ECDSA.VerifyBytes`: `signature` (DER) over the UTF-8 bytes of `data`, SHA-256.
    pub fn verify(&self, data: &str, signature: &[u8]) -> bool {
        self.verify_bytes(data.as_bytes(), signature)
    }

    pub fn verify_bytes(&self, data: &[u8], signature: &[u8]) -> bool {
        use p256::ecdsa::signature::hazmat::PrehashVerifier;
        let digest = Sha256::digest(data);
        match self {
            Self::P256(k) => p256::ecdsa::Signature::from_der(signature)
                .is_ok_and(|s| k.verify_prehash(&digest, &s).is_ok()),
            Self::P384(k) => p384::ecdsa::Signature::from_der(signature)
                .is_ok_and(|s| k.verify_prehash(&digest, &s).is_ok()),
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
