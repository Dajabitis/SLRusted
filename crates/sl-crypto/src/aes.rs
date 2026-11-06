//! `Cryptography.AES`: AES-256-GCM with a 32-byte nonce and a 128-bit tag, laid out as
//! `nonce || ciphertext || tag`.

use aes_gcm::AesGcm;
use aes_gcm::aead::consts::U32;
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::aes::Aes256;
use rand::RngCore;

/// `AES.NonceSizeBytes`.
pub const NONCE_SIZE: usize = 32;

type Cipher = AesGcm<Aes256, U32>;

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum AesError {
    #[error("ciphertext shorter than the nonce")]
    TooShort,
    #[error("authentication failed")]
    Authentication,
}

/// `AES.AesGcmEncrypt` with a random nonce.
pub fn encrypt(plaintext: &[u8], key: &[u8; 32]) -> Vec<u8> {
    let mut nonce = [0u8; NONCE_SIZE];
    rand::rngs::OsRng.fill_bytes(&mut nonce);
    encrypt_with_nonce(plaintext, key, &nonce)
}

pub fn encrypt_with_nonce(plaintext: &[u8], key: &[u8; 32], nonce: &[u8; NONCE_SIZE]) -> Vec<u8> {
    let cipher = Cipher::new_from_slice(key).expect("32-byte key");
    let sealed = cipher
        .encrypt(nonce.into(), plaintext)
        .expect("in-memory encryption");
    let mut out = Vec::with_capacity(NONCE_SIZE + sealed.len());
    out.extend_from_slice(nonce);
    out.extend_from_slice(&sealed);
    out
}

/// `AES.AesGcmDecrypt`.
pub fn decrypt(data: &[u8], key: &[u8; 32]) -> Result<Vec<u8>, AesError> {
    if data.len() < NONCE_SIZE {
        return Err(AesError::TooShort);
    }
    let cipher = Cipher::new_from_slice(key).expect("32-byte key");
    let nonce: [u8; NONCE_SIZE] = data[..NONCE_SIZE].try_into().expect("checked length");
    cipher
        .decrypt((&nonce).into(), &data[NONCE_SIZE..])
        .map_err(|_| AesError::Authentication)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_tamper() {
        let key = [7u8; 32];
        let sealed = encrypt(b"remote admin", &key);
        assert_eq!(sealed.len(), NONCE_SIZE + 12 + 16);
        assert_eq!(decrypt(&sealed, &key).unwrap(), b"remote admin");
        let mut bad = sealed.clone();
        bad[NONCE_SIZE] ^= 1;
        assert_eq!(decrypt(&bad, &key), Err(AesError::Authentication));
    }
}
