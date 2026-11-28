//! The Central Server API, as used by an unverified server: only the public key that signs
//! player tokens is needed (`ServerConsole.RefreshPublicKey`). The server is not registered on
//! the server list; players join it by address.
//!
//! The key comes from `https://<server>.<domain>/v5/publickey.php?major=<major>` as
//! `{"key": "<PEM>", "signature": "<base64>"}`; the signature is checked against the master key
//! embedded in the game (extracted locally by `tools/schema-extract`).
//!
//! Like the game, the server first picks a central server from `https://api.<domain>/servers.php`.
//! This matters: the signature covers the PEM with CRLF line endings, which the listed servers
//! return, while `api` itself returns LF and does not verify as is (not even with the game's code).

use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest, Sha256};
use sl_crypto::PublicKey;

/// How often the game refreshes the key (`Thread.Sleep(360000)`).
pub const REFRESH_INTERVAL: Duration = Duration::from_secs(360);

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
            major_version: 14,
        }
    }
}

impl CentralConfig {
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

/// `CentralServer.CentralServerRegex`: server names are alphanumeric.
fn valid_server_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Parses `servers.php` (`;`-separated names).
pub fn parse_server_list(body: &str) -> Vec<String> {
    body.split(';')
        .map(str::trim)
        .filter(|s| valid_server_name(s))
        .map(str::to_owned)
        .collect()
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

/// `RefreshServerList`: the central servers to use, from `api`.
pub fn fetch_server_list(config: &CentralConfig) -> Result<Vec<String>, CentralError> {
    let list = parse_server_list(&http_get(&format!(
        "https://api.{}/servers.php",
        config.domain
    ))?);
    if list.is_empty() {
        return Err(CentralError::Response("empty server list".into()));
    }
    Ok(list)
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

/// Picks a central server like the game (random entry of `servers.php`, `api` if the list is
/// unavailable) and downloads the token key from it.
pub fn select_and_fetch_token_key(
    config: &mut CentralConfig,
    master_pem: &str,
) -> Result<TokenKey, CentralError> {
    use rand::seq::SliceRandom;
    config.server = fetch_server_list(config)
        .ok()
        .and_then(|list| list.choose(&mut rand::thread_rng()).cloned())
        .unwrap_or_else(|| "api".into());
    fetch_token_key(config, master_pem)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_crypto::SigningKey;

    #[test]
    fn server_list() {
        assert_eq!(
            parse_server_list("SBG1;GRA2;bad name;"),
            vec!["SBG1", "GRA2"]
        );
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
    fn urls() {
        let c = CentralConfig::default();
        assert_eq!(
            c.public_key_url(),
            "https://api.scpslgame.com/v5/publickey.php?major=14"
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
