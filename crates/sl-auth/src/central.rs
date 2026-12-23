//! The Central Server API, as used by an unverified server: only the public key that signs
//! player tokens is needed (`ServerConsole.RefreshPublicKey`). The server is not registered on
//! the server list; players join it by address.
//!
//! The key comes from `https://<server>.<domain>/v5/publickey.php?major=<major>` as
//! `{"key": "<PEM>", "signature": "<base64>"}`; the signature is checked against the master key
//! embedded in the game (extracted locally by `tools/schema-extract`).
//!
//! A dedicated server of 15.0 uses the fallback `api` and never reads the server directory
//! (`CentralServer.Init` -> `CentralServerSelector.SelectInitial(isDedicated)`), so
//! `CentralConfig::dedicated` is the only choice. The signature covers the PEM with CRLF line
//! endings; a copy with LF endings is accepted too.

use std::{io::Read, path::Path, time::Duration};

use serde::Deserialize;
use sha2::{Digest, Sha256};
use sl_crypto::PublicKey;

/// How often the game refreshes the key (`Thread.Sleep(360000)`).
pub const REFRESH_INTERVAL: Duration = Duration::from_secs(360);
/// The first retry after a failed download; every further failure doubles it.
const FIRST_RETRY: Duration = Duration::from_secs(30);
/// Bound the on-disk response before parsing or allocating it.
const MAX_TOKEN_KEY_CACHE_BYTES: u64 = 64 * 1024;

#[derive(Clone, Debug)]
pub struct CentralConfig {
    /// `CentralServer.CurrentDomain`.
    pub domain: String,
    /// `CentralServer.SelectedServer`; `api` is the fallback the game also uses.
    pub server: String,
    pub major_version: u8,
}

impl Default for CentralConfig {
    fn default() -> Self {
        Self {
            domain: "scpslgame.com".into(),
            server: "api".into(),
            major_version: 15,
        }
    }
}

impl CentralConfig {
    /// The server a 15.0 dedicated server talks to: the fallback `api`, no discovery.
    pub fn dedicated() -> Self {
        Self::default()
    }

    /// `CentralServer.StandardUrl`.
    pub fn standard_url(&self) -> String {
        format!("https://{}.{}/", self.server, self.domain)
    }

    pub fn public_key_url(&self) -> String {
        format!(
            "{}v5/publickey.php?major={}",
            self.standard_url(),
            self.major_version
        )
    }
}

#[derive(Debug, thiserror::Error)]
pub enum CentralError {
    #[error("request to the Central Server failed: {0}")]
    Http(String),
    #[error("unexpected response from the Central Server: {0}")]
    Response(String),
    #[error("the token key is not signed by the Central Server master key")]
    BadSignature,
    #[error("the master key is missing or invalid (run tools/schema-extract)")]
    MasterKey,
}

/// How long to wait for the next download after this many failures in a row. The game waits a
/// full interval after a failure too; a server without a key cannot let anyone in, so this
/// one tries again sooner.
pub fn refresh_delay(failures: u32) -> Duration {
    match failures {
        0 => REFRESH_INTERVAL,
        // Capped long before the doubling could overflow.
        _ => (FIRST_RETRY * 2u32.pow((failures - 1).min(8))).min(REFRESH_INTERVAL),
    }
}

fn http_get(url: &str) -> Result<String, CentralError> {
    ureq::get(url)
        .set("User-Agent", "SCPSL") // as DotnetHttp
        .timeout(Duration::from_secs(15))
        .call()
        .map_err(|e| CentralError::Http(e.to_string()))?
        .into_string()
        .map_err(|e| CentralError::Http(e.to_string()))
}

/// The key that signs player tokens, verified against the master key.
#[derive(Clone, Debug)]
pub struct TokenKey {
    pub key: PublicKey,
    pub pem: String,
    /// `Sha.HashToString(Sha.Sha256(ECDSA.KeyToString(key)))`, what the game logs to identify the key.
    pub sha256: String,
    /// The `publickey.php` response it was read from: what a cache stores, since it carries the
    /// master key's signature and can be verified again when loaded.
    pub response: String,
}

#[derive(Deserialize)]
struct PublicKeyResponse {
    key: String,
    signature: String,
}

/// Checks a `publickey.php` response body against the master key.
pub fn parse_public_key_response(body: &str, master: &PublicKey) -> Result<TokenKey, CentralError> {
    let response: PublicKeyResponse =
        serde_json::from_str(body).map_err(|e| CentralError::Response(e.to_string()))?;
    // The signed text has CRLF line endings; accept an LF copy of it too (see the module docs).
    let crlf = response.key.replace("\r\n", "\n").replace('\n', "\r\n");
    let pem = [response.key.clone(), crlf]
        .into_iter()
        .find(|text| master.verify_base64(text, &response.signature))
        .ok_or(CentralError::BadSignature)?;
    let key = PublicKey::from_pem(&pem).map_err(|e| CentralError::Response(e.to_string()))?;
    let sha256 = Sha256::digest(key_to_string(&pem).as_bytes())
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect();
    Ok(TokenKey {
        key,
        pem,
        sha256,
        response: body.to_owned(),
    })
}

/// Loads a cached response only after bounding its size and rechecking its master signature.
pub fn load_cached_token_key(path: &Path, master_pem: &str) -> Option<TokenKey> {
    let mut body = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_TOKEN_KEY_CACHE_BYTES + 1)
        .read_to_string(&mut body)
        .ok()?;
    if body.len() as u64 > MAX_TOKEN_KEY_CACHE_BYTES {
        return None;
    }
    let master = PublicKey::from_pem(master_pem).ok()?;
    parse_public_key_response(&body, &master).ok()
}

/// `ECDSA.KeyToString`: the key re-encoded the way BouncyCastle's `PemWriter` writes it
/// (base64 in 64-character lines, CRLF line endings, trailing CRLF).
pub fn key_to_string(pem: &str) -> String {
    let body: String = pem
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("-----"))
        .collect();
    let mut out = String::from("-----BEGIN PUBLIC KEY-----\r\n");
    for chunk in body.as_bytes().chunks(64) {
        out.push_str(std::str::from_utf8(chunk).expect("base64 is ascii"));
        out.push_str("\r\n");
    }
    out.push_str("-----END PUBLIC KEY-----\r\n");
    out
}

/// Downloads and verifies the token key from `config.server` (blocking).
pub fn fetch_token_key(config: &CentralConfig, master_pem: &str) -> Result<TokenKey, CentralError> {
    let master = PublicKey::from_pem(master_pem).map_err(|_| CentralError::MasterKey)?;
    parse_public_key_response(&http_get(&config.public_key_url())?, &master)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_crypto::SigningKey;

    #[test]
    fn cached_key_is_bounded_and_always_reverified() {
        use base64::Engine;
        let master = SigningKey::generate();
        let other = SigningKey::generate();
        let token_key = SigningKey::generate();
        let pem = token_key.public_key_pem();
        let signature = base64::engine::general_purpose::STANDARD.encode(master.sign(&pem));
        let body = serde_json::json!({"key": pem, "signature": signature}).to_string();
        let dir =
            std::env::temp_dir().join(format!("slrusted-key-cache-{}", rand::random::<u64>()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("key.json");
        assert!(load_cached_token_key(&path, &master.public_key_pem()).is_none());
        std::fs::write(&path, &body).unwrap();
        assert!(load_cached_token_key(&path, &master.public_key_pem()).is_some());
        assert!(load_cached_token_key(&path, &other.public_key_pem()).is_none());
        std::fs::write(&path, b"{corrupt").unwrap();
        assert!(load_cached_token_key(&path, &master.public_key_pem()).is_none());
        std::fs::write(&path, vec![b' '; MAX_TOKEN_KEY_CACHE_BYTES as usize + 1]).unwrap();
        assert!(load_cached_token_key(&path, &master.public_key_pem()).is_none());
        std::fs::write(&path, &body).unwrap();
        assert!(load_cached_token_key(&path, &master.public_key_pem()).is_some());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn failed_downloads_are_retried_after_30_seconds_then_ever_later() {
        let seconds: Vec<u64> = (0..7).map(|n| refresh_delay(n).as_secs()).collect();
        assert_eq!(seconds, [360, 30, 60, 120, 240, 360, 360]);
        assert_eq!(refresh_delay(u32::MAX), REFRESH_INTERVAL);
    }

    #[test]
    fn lf_copies_of_the_signed_crlf_key_are_accepted() {
        use base64::Engine;
        let master = SigningKey::generate();
        let crlf = SigningKey::generate()
            .public_key_pem()
            .replace('\n', "\r\n");
        let sig = base64::engine::general_purpose::STANDARD.encode(master.sign(&crlf));
        let lf = crlf.replace("\r\n", "\n");
        let body = serde_json::json!({ "key": lf, "signature": sig }).to_string();
        assert_eq!(
            parse_public_key_response(&body, &master.public_key())
                .unwrap()
                .pem,
            crlf
        );
    }

    #[test]
    fn dedicated_server_uses_the_api_fallback_without_discovery() {
        let config = CentralConfig::dedicated();
        assert_eq!(config.server, "api");
        assert_eq!(
            config.public_key_url(),
            "https://api.scpslgame.com/v5/publickey.php?major=15"
        );
    }

    #[test]
    fn urls() {
        let c = CentralConfig::default();
        assert_eq!(
            c.public_key_url(),
            "https://api.scpslgame.com/v5/publickey.php?major=15"
        );
    }

    #[test]
    fn response_must_be_signed_by_the_master_key() {
        use base64::Engine;
        let master = SigningKey::generate();
        let token_key = SigningKey::generate();
        let pem = token_key.public_key_pem();
        let sig = base64::engine::general_purpose::STANDARD.encode(master.sign(&pem));
        let body = serde_json::json!({ "key": pem, "signature": sig }).to_string();
        let parsed = parse_public_key_response(&body, &master.public_key()).unwrap();
        assert_eq!(parsed.pem, pem);
        assert_eq!(parsed.sha256.len(), 64);
        let other = SigningKey::generate();
        assert!(matches!(
            parse_public_key_response(&body, &other.public_key()),
            Err(CentralError::BadSignature)
        ));
    }
}
