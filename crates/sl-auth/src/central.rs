//! The Central Server API, as used by an unverified server: only the public key that signs
//! player tokens is needed (`ServerConsole.RefreshPublicKey`). The server is not registered on
//! the server list; players join it by address.
//!
//! The key response contains a PEM and its signature. Verify it against an independently
//! provisioned master public key before using it for admission.
//!
//! Like the game, the server first picks a central server from `https://api.<domain>/servers.php`.
//! This matters: the signature covers the PEM with CRLF line endings, which the listed servers
//! return, while `api` itself returns LF and does not verify as is (not even with the game's code).

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use serde::Deserialize;
use sha2::{Digest, Sha256};
use sl_crypto::PublicKey;

/// How often the game refreshes the key (`Thread.Sleep(360000)`).
pub const REFRESH_INTERVAL: Duration = Duration::from_secs(360);
const MAX_SERVER_LIST_BYTES: usize = 16 * 1024;
/// Bound the on-disk response before parsing or allocating it.
const MAX_TOKEN_KEY_CACHE_BYTES: u64 = 64 * 1024;
const MAX_MASTER_KEY_BYTES: u64 = 16 * 1024;
// The signed PB2 response has no timestamp. This local limit bounds outage tolerance
// and is measured from the last successful fetch, including across restarts.
const MAX_KEY_AGE: Duration = Duration::from_secs(30 * 60);

#[derive(Clone, Debug)]
pub struct CentralConfig {
    /// `CentralServer.CurrentDomain`.
    pub domain: String,
    /// `CentralServer.SelectedServer`; `api` is the fallback the game also uses.
    pub server: String,
    pub major_version: u8,
    #[cfg(test)]
    loopback: Option<std::net::SocketAddrV4>,
}

impl Default for CentralConfig {
    fn default() -> Self {
        Self {
            domain: "scpslgame.com".into(),
            server: "api".into(),
            major_version: 15,
            #[cfg(test)]
            loopback: None,
        }
    }
}

impl CentralConfig {
    /// `CentralServer.StandardUrl`.
    pub fn standard_url(&self) -> String {
        #[cfg(test)]
        if let Some(address) = self.loopback {
            return format!("http://{address}/");
        }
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
    #[error("invalid Central Server master public key PEM")]
    MasterKey,
    #[error("could not read Central Server master public key {path}: {source}")]
    MasterKeyFile { path: PathBuf, source: io::Error },
    #[error("could not read cached Central Server token key: {0}")]
    CacheRead(io::Error),
    #[error("cached Central Server token key is expired or has a future modification time")]
    CacheExpired,
}

/// `CentralServer.CentralServerRegex`: server names are alphanumeric.
fn valid_server_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 63 && name.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

/// Parses `servers.php` (`;`-separated names).
pub fn parse_server_list(body: &str) -> Vec<String> {
    if body.len() > MAX_SERVER_LIST_BYTES {
        return Vec::new();
    }
    let mut list = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for name in body
        .split(';')
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        // A malformed directory is not partially trusted. The reserved fallback
        // is selected by the caller, not supplied by an untrusted directory.
        if !valid_server_name(name) || name.eq_ignore_ascii_case("api") {
            return Vec::new();
        }
        if seen.insert(name.to_ascii_lowercase()) {
            list.push(name.to_owned());
        }
    }
    list
}

fn read_bounded(reader: impl Read, limit: u64) -> io::Result<String> {
    let mut body = String::new();
    reader.take(limit + 1).read_to_string(&mut body)?;
    if body.len() as u64 > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "response exceeds size limit",
        ));
    }
    Ok(body)
}

fn http_get(url: &str, limit: u64) -> Result<String, CentralError> {
    let response = ureq::AgentBuilder::new()
        .redirects(0)
        .build()
        .get(url)
        .set("User-Agent", "SCPSL") // as DotnetHttp
        .timeout(Duration::from_secs(15))
        .call()
        .map_err(|e| CentralError::Http(e.to_string()))?;
    if response.status() != 200 {
        return Err(CentralError::Http(format!("HTTP {}", response.status())));
    }
    read_bounded(response.into_reader(), limit).map_err(|e| CentralError::Response(e.to_string()))
}

/// `RefreshServerList`: the central servers to use, from `api`.
pub fn fetch_server_list(config: &CentralConfig) -> Result<Vec<String>, CentralError> {
    let discovery = CentralConfig {
        server: "api".into(),
        ..config.clone()
    };
    let list = parse_server_list(&http_get(
        &format!("{}servers.php", discovery.standard_url()),
        MAX_SERVER_LIST_BYTES as u64,
    )?);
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
    let response: PublicKeyResponse = serde_json::from_str(body).map_err(|error| {
        CentralError::Response(format!(
            "invalid token-key JSON at line {}, column {}",
            error.line(),
            error.column()
        ))
    })?;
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

pub struct ActiveTokenKey {
    pub token: TokenKey,
    pub valid_until: Instant,
}

/// Trust and cache for one server process. Only authenticated responses can refresh the lease.
pub struct TokenKeyStore {
    master: PublicKey,
    cache: PathBuf,
}

impl TokenKeyStore {
    pub fn open(master_path: &Path, data: &Path) -> Result<Self, CentralError> {
        let pem = File::open(master_path)
            .and_then(|file| read_bounded(file, MAX_MASTER_KEY_BYTES))
            .map_err(|source| CentralError::MasterKeyFile {
                path: master_path.to_owned(),
                source,
            })?;
        Ok(Self {
            master: PublicKey::from_pem(&pem).map_err(|_| CentralError::MasterKey)?,
            cache: data.join("cache"),
        })
    }

    fn token_path(&self) -> PathBuf {
        self.cache.join("central_token_key.json")
    }

    pub fn load(&self) -> Result<ActiveTokenKey, CentralError> {
        let file = File::open(self.token_path()).map_err(CentralError::CacheRead)?;
        let modified = file
            .metadata()
            .and_then(|m| m.modified())
            .map_err(CentralError::CacheRead)?;
        let body =
            read_bounded(file, MAX_TOKEN_KEY_CACHE_BYTES).map_err(CentralError::CacheRead)?;
        let token = parse_public_key_response(&body, &self.master)?;
        let checked_at = Instant::now();
        let remaining = SystemTime::now()
            .duration_since(modified)
            .ok()
            .and_then(|age| MAX_KEY_AGE.checked_sub(age))
            .filter(|remaining| !remaining.is_zero())
            .ok_or(CentralError::CacheExpired)?;
        Ok(ActiveTokenKey {
            token,
            valid_until: checked_at + remaining,
        })
    }

    pub fn refresh(
        &self,
        config: &mut CentralConfig,
    ) -> Result<(ActiveTokenKey, io::Result<()>), CentralError> {
        let list = cached_server_list(
            fetch_server_list(config),
            &self.cache.join("CentralServers"),
        );
        config.server = select_server(list);
        let token = fetch_verified_token_key(config, &self.master)?;
        let valid_until = Instant::now() + MAX_KEY_AGE;
        let saved = replace_cache(&self.token_path(), &token.response);
        Ok((ActiveTokenKey { token, valid_until }, saved))
    }
}

fn replace_cache(path: &Path, body: &str) -> io::Result<()> {
    fs::create_dir_all(path.parent().expect("cache path has a parent"))?;
    let temporary = path.with_extension(format!("{:016x}.tmp", rand::random::<u64>()));
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temporary)?;
    let written = file
        .write_all(body.as_bytes())
        .and_then(|()| file.sync_all());
    drop(file);
    let saved = written.and_then(|()| fs::rename(&temporary, path));
    if saved.is_err() {
        let _ = fs::remove_file(temporary);
    }
    saved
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
    fetch_verified_token_key(config, &master)
}

fn fetch_verified_token_key(
    config: &CentralConfig,
    master: &PublicKey,
) -> Result<TokenKey, CentralError> {
    parse_public_key_response(
        &http_get(&config.public_key_url(), MAX_TOKEN_KEY_CACHE_BYTES)?,
        master,
    )
}

/// Picks a central server like the game (random entry of `servers.php`, `api` if the list is
/// unavailable) and downloads the token key from it.
pub fn select_and_fetch_token_key(
    config: &mut CentralConfig,
    master_pem: &str,
) -> Result<TokenKey, CentralError> {
    let master = PublicKey::from_pem(master_pem).map_err(|_| CentralError::MasterKey)?;
    config.server = select_server(fetch_server_list(config).ok().unwrap_or_default());
    fetch_verified_token_key(config, &master)
}

fn select_server(list: Vec<String>) -> String {
    use rand::seq::IteratorRandom;
    list.into_iter()
        .choose(&mut rand::thread_rng())
        .unwrap_or_else(|| "api".into())
}

fn cached_server_list(fresh: Result<Vec<String>, CentralError>, cache: &Path) -> Vec<String> {
    if let Ok(list) = fresh
        && list.join(";").len() <= MAX_SERVER_LIST_BYTES
    {
        let _ = replace_cache(cache, &list.join(";"));
        return list;
    }
    let mut buffer = String::new();
    if std::fs::File::open(cache).is_ok_and(|file| {
        file.take(MAX_SERVER_LIST_BYTES as u64 + 1)
            .read_to_string(&mut buffer)
            .is_ok()
    }) && buffer.len() <= MAX_SERVER_LIST_BYTES
    {
        parse_server_list(&buffer)
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{Engine, engine::general_purpose::STANDARD};
    use sl_crypto::SigningKey;

    fn signed_key(master: &SigningKey, token_key: &SigningKey) -> String {
        let pem = token_key.public_key_pem();
        let signature = STANDARD.encode(master.sign(&pem));
        serde_json::json!({"key": pem, "signature": signature}).to_string()
    }

    #[test]
    fn loopback_token_key_lifecycle() {
        use std::{net::TcpListener, sync::mpsc};

        let master = SigningKey::generate();
        let first = SigningKey::generate();
        let rotated = SigningKey::generate();
        let first_response = signed_key(&master, &first);
        let rotated_response = signed_key(&master, &rotated);
        let wrong_master = SigningKey::generate();
        let forged_response = signed_key(&wrong_master, &first);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let std::net::SocketAddr::V4(address) = listener.local_addr().unwrap() else {
            unreachable!();
        };
        let (body_tx, body_rx) = mpsc::channel::<String>();
        let server = std::thread::spawn(move || {
            for body in body_rx {
                for (route, response) in [
                    ("/servers.php", "LOCAL1"),
                    ("/v5/publickey.php?major=15", body.as_str()),
                ] {
                    let (mut stream, _) = listener.accept().unwrap();
                    stream
                        .set_read_timeout(Some(Duration::from_secs(3)))
                        .unwrap();
                    use std::io::{BufRead, BufReader};
                    let mut lines = BufReader::new(&stream).lines();
                    assert_eq!(
                        lines.next().unwrap().unwrap(),
                        format!("GET {route} HTTP/1.1")
                    );
                    for line in lines {
                        if line.unwrap().is_empty() {
                            break;
                        }
                    }
                    write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}", response.len()).unwrap();
                }
            }
        });

        let dir =
            std::env::temp_dir().join(format!("slrusted-key-cache-{}", rand::random::<u64>()));
        std::fs::create_dir(&dir).unwrap();
        let master_file = dir.join("master.pem");
        assert!(matches!(
            TokenKeyStore::open(&master_file, &dir),
            Err(CentralError::MasterKeyFile { .. })
        ));
        fs::write(&master_file, "invalid pem").unwrap();
        assert!(matches!(
            TokenKeyStore::open(&master_file, &dir),
            Err(CentralError::MasterKey)
        ));
        fs::write(&master_file, master.public_key_pem()).unwrap();
        let store = TokenKeyStore::open(&master_file, &dir).unwrap();
        let mut config = CentralConfig {
            loopback: Some(address),
            ..CentralConfig::default()
        };
        let path = store.token_path();
        assert!(
            matches!(store.load(), Err(CentralError::CacheRead(e)) if e.kind() == io::ErrorKind::NotFound)
        );

        body_tx.send(first_response.clone()).unwrap();
        let (active, saved) = store.refresh(&mut config).unwrap();
        saved.unwrap();
        assert_eq!(active.token.pem, first.public_key_pem());
        assert_eq!(config.server, "LOCAL1");
        let reopened = TokenKeyStore::open(&master_file, &dir).unwrap();
        let cached = reopened.load().unwrap();
        assert_eq!(cached.token.sha256, active.token.sha256);
        assert!(cached.valid_until > Instant::now());

        fs::write(&path, b"{corrupt").unwrap();
        assert!(matches!(reopened.load(), Err(CentralError::Response(_))));
        body_tx.send(first_response.clone()).unwrap();
        reopened.refresh(&mut config).unwrap().1.unwrap();
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(SystemTime::now() - MAX_KEY_AGE - Duration::from_secs(1))
            .unwrap();
        assert!(matches!(reopened.load(), Err(CentralError::CacheExpired)));

        body_tx.send(rotated_response.clone()).unwrap();
        let (updated, saved) = reopened.refresh(&mut config).unwrap();
        saved.unwrap();
        assert_ne!(updated.token.sha256, active.token.sha256);
        assert_eq!(reopened.load().unwrap().token.pem, rotated.public_key_pem());
        let player_signature = STANDARD.encode(rotated.sign("test admission"));
        assert!(
            updated
                .token
                .key
                .verify_base64("test admission", &player_signature)
        );
        assert!(
            !active
                .token
                .key
                .verify_base64("test admission", &player_signature)
        );

        let cache_age = fs::metadata(&path).unwrap().modified().unwrap();
        body_tx.send(forged_response.clone()).unwrap();
        assert!(matches!(
            reopened.refresh(&mut config),
            Err(CentralError::BadSignature)
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), rotated_response);
        assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), cache_age);

        body_tx
            .send(" ".repeat(MAX_TOKEN_KEY_CACHE_BYTES as usize + 1))
            .unwrap();
        assert!(matches!(
            reopened.refresh(&mut config),
            Err(CentralError::Response(_))
        ));
        assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), cache_age);
        fs::write(&path, &forged_response).unwrap();
        assert!(matches!(reopened.load(), Err(CentralError::BadSignature)));
        fs::write(&path, vec![b' '; MAX_TOKEN_KEY_CACHE_BYTES as usize + 1]).unwrap();
        assert!(matches!(reopened.load(), Err(CentralError::CacheRead(_))));
        fs::write(&path, first_response).unwrap();
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(SystemTime::now() + Duration::from_secs(60))
            .unwrap();
        assert!(matches!(reopened.load(), Err(CentralError::CacheExpired)));
        drop(body_tx);
        server.join().unwrap();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn discovery_uses_only_valid_cached_names_after_a_failed_refresh() {
        let dir =
            std::env::temp_dir().join(format!("slrusted-discovery-{}", rand::random::<u64>()));
        let cache = dir.join("CentralServers");
        let unavailable = || Err(CentralError::Http("test discovery unavailable".into()));
        assert_eq!(
            select_server(cached_server_list(unavailable(), &cache)),
            "api"
        );
        let fresh = vec!["LOCAL1".to_owned()];
        assert_eq!(cached_server_list(Ok(fresh.clone()), &cache), fresh);
        assert_eq!(cached_server_list(unavailable(), &cache), fresh);
        let updated = vec!["LOCAL2".to_owned()];
        assert_eq!(cached_server_list(Ok(updated.clone()), &cache), updated);
        assert_eq!(cached_server_list(unavailable(), &cache), updated);
        std::fs::write(&cache, format!("in.valid;VALID;{}", "a".repeat(64))).unwrap();
        assert_eq!(
            select_server(cached_server_list(unavailable(), &cache)),
            "api"
        );
        std::fs::write(&cache, "a".repeat(MAX_SERVER_LIST_BYTES + 1)).unwrap();
        assert!(cached_server_list(unavailable(), &cache).is_empty());
        std::fs::remove_file(cache).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn server_list() {
        assert_eq!(
            parse_server_list("NODE1; node1 ; NODE2;;"),
            vec!["NODE1", "NODE2"]
        );
        assert!(parse_server_list("NODE1;bad name;").is_empty());
        assert!(parse_server_list("NODE1;API;").is_empty());
        assert!(parse_server_list(" ; ; ").is_empty());
        assert!(parse_server_list(&"a".repeat(MAX_SERVER_LIST_BYTES + 1)).is_empty());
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
