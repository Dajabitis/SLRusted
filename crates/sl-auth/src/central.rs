//! The Central Server API, as used by an unverified server: only the public key that signs
//! player tokens is needed (`ServerConsole.RefreshPublicKey`). The server is not registered on
//! the server list; players join it by address.
//!
//! The key response contains a PEM and its signature. Verify it against an independently
//! provisioned master public key before using it for admission.
//!
//! HTTP responses and cached PEM are verified as stored. For native disk caches, retry a
//! reconstructed CRLF PEM on signature mismatch, as in `CentralServerKeyCache.ReadCache`.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

use serde::Deserialize;
use sha2::{Digest, Sha256};
use sl_crypto::PublicKey;

/// How often the game refreshes the key (`Thread.Sleep(360000)`).
pub const REFRESH_INTERVAL: Duration = Duration::from_secs(360);
pub const DIRECTORY_REFRESH_INTERVAL: Duration = Duration::from_secs(120);
pub const DIRECTORY_RETRY_DELAY: Duration = Duration::from_secs(10);
const MAX_SERVER_LIST_BYTES: usize = 16 * 1024;
/// Bound the on-disk response before parsing or allocating it.
const MAX_TOKEN_KEY_CACHE_BYTES: u64 = 64 * 1024;
const MAX_MASTER_KEY_BYTES: u64 = 16 * 1024;
const MAX_SIGNATURE_BYTES: u64 = 4 * 1024;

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
    #[error("could not read Central Server cache file {path}: {source}")]
    CacheRead { path: PathBuf, source: io::Error },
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
        .try_proxy_from_env(false)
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

/// Address reported by the selected Central Server. The response is a single IP literal.
pub fn fetch_reported_ip(config: &CentralConfig) -> Result<std::net::IpAddr, CentralError> {
    let url = format!("{}ip.php", config.standard_url());
    let body = http_get(&url, 128).map_err(|error| match error {
        CentralError::Http(_) => CentralError::Http("IP lookup failed".to_owned()),
        _ => CentralError::Response("invalid IP lookup body".to_owned()),
    })?;
    parse_reported_ip(&body)
}

fn parse_reported_ip(body: &str) -> Result<std::net::IpAddr, CentralError> {
    let body = body.trim();
    body.strip_suffix('.')
        .unwrap_or(body)
        .parse()
        .map_err(|_| CentralError::Response("invalid IP address".to_owned()))
}

#[cfg(test)]
#[test]
fn central_ip_reply_must_be_one_address() {
    assert_eq!(
        parse_reported_ip("192.0.2.1.\r\n").unwrap().to_string(),
        "192.0.2.1"
    );
    assert_eq!(
        parse_reported_ip("2001:db8::1").unwrap().to_string(),
        "2001:db8::1"
    );
    assert!(parse_reported_ip("192.0.2.1 192.0.2.2").is_err());
    assert!(parse_reported_ip("unavailable").is_err());
}

#[cfg(test)]
#[test]
fn central_ip_lookup_uses_the_local_mock_without_credentials() {
    use std::{
        io::{BufRead, BufReader},
        net::TcpListener,
    };
    let socket = TcpListener::bind("127.0.0.1:0").unwrap();
    let std::net::SocketAddr::V4(address) = socket.local_addr().unwrap() else {
        unreachable!()
    };
    let worker = std::thread::spawn(move || {
        let (mut stream, _) = socket.accept().unwrap();
        let mut reader = BufReader::new(&mut stream);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert_eq!(line.trim_end(), "GET /ip.php HTTP/1.1");
        loop {
            line.clear();
            assert!(reader.read_line(&mut line).unwrap() > 0);
            if line == "\r\n" {
                break;
            }
            assert!(!line.to_ascii_lowercase().starts_with("authorization:"));
        }
        stream
            .write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\nConnection: close\r\n\r\n192.0.2.1",
            )
            .unwrap();
    });
    let config = CentralConfig {
        loopback: Some(address),
        ..CentralConfig::default()
    };
    assert_eq!(fetch_reported_ip(&config).unwrap().to_string(), "192.0.2.1");
    worker.join().unwrap();
}

/// `RefreshServerList`: the central servers to use, from `api`.
pub fn fetch_server_list(config: &CentralConfig) -> Result<Vec<String>, CentralError> {
    fetch_selected_server_list(&CentralConfig {
        server: "api".into(),
        ..config.clone()
    })
}

fn fetch_selected_server_list(config: &CentralConfig) -> Result<Vec<String>, CentralError> {
    let list = parse_server_list(&http_get(
        &format!("{}servers.php", config.standard_url()),
        MAX_SERVER_LIST_BYTES as u64,
    )?);
    if list.is_empty() {
        return Err(CentralError::Response("empty server list".into()));
    }
    Ok(list)
}

/// The key that signs player tokens, verified against the master key.
#[derive(Clone)]
pub struct TokenKey {
    pub key: PublicKey,
    pub pem: String,
    /// `Sha.HashToString(Sha.Sha256(ECDSA.KeyToString(key)))`, what the game logs to identify the key.
    pub sha256: String,
    signature: String,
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
    verify_key(&response.key, &response.signature, master)
}

fn verify_key(pem: &str, signature: &str, master: &PublicKey) -> Result<TokenKey, CentralError> {
    if !master.verify_base64(pem, signature) {
        return Err(CentralError::BadSignature);
    }
    let key = PublicKey::from_pem(pem).map_err(|e| CentralError::Response(e.to_string()))?;
    let sha256 = Sha256::digest(key_to_string(pem).as_bytes())
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect();
    Ok(TokenKey {
        key,
        pem: pem.to_owned(),
        sha256,
        signature: signature.to_owned(),
    })
}

/// The native Dedicated Server token key cache, rooted in the operator's AppData.
pub struct TokenKeyStore {
    master: PublicKey,
    cache: PathBuf,
}

impl TokenKeyStore {
    pub fn open(master_path: &Path, app_data: &Path) -> Result<Self, CentralError> {
        let pem = File::open(master_path)
            .and_then(|file| read_bounded(file, MAX_MASTER_KEY_BYTES))
            .map_err(|source| CentralError::MasterKeyFile {
                path: master_path.to_owned(),
                source,
            })?;
        Ok(Self {
            master: PublicKey::from_pem(&pem).map_err(|_| CentralError::MasterKey)?,
            cache: app_data.join("internal"),
        })
    }

    fn read_cache_file(&self, name: &str, limit: u64) -> Result<String, CentralError> {
        let path = self.cache.join(name);
        File::open(&path)
            .and_then(|file| read_bounded(file, limit))
            .map_err(|source| CentralError::CacheRead { path, source })
    }

    pub fn load(&self) -> Result<TokenKey, CentralError> {
        let body = self.read_cache_file("KeyCache", MAX_TOKEN_KEY_CACHE_BYTES)?;
        let signature = self.read_cache_file("KeySignatureCache", MAX_SIGNATURE_BYTES)?;
        let signature = signature
            .trim_start_matches('\u{feff}')
            .lines()
            .next()
            .filter(|line| !line.trim().is_empty())
            .ok_or_else(|| CentralError::Response("empty cached token-key signature".into()))?;
        match verify_key(&body, signature, &self.master) {
            Err(CentralError::BadSignature) => {
                // Vanilla can persist PEM as lines. Reconstruct the text its
                // reader verifies without changing the bytes used in the first check.
                let native = body
                    .trim_start_matches('\u{feff}')
                    .lines()
                    .collect::<Vec<_>>()
                    .join("\r\n");
                let native = native.trim();
                if native == body {
                    return Err(CentralError::BadSignature);
                }
                verify_key(native, signature, &self.master)
            }
            verified => verified,
        }
    }

    /// Ask the selected node, cached nodes, and finally api for a current directory.
    pub fn refresh_directory(
        &self,
        config: &mut CentralConfig,
    ) -> Result<io::Result<()>, CentralError> {
        let path = self.cache.join("CentralServers");
        let mut candidates = load_server_list(&path);
        if !config.server.eq_ignore_ascii_case("api") && valid_server_name(&config.server) {
            candidates.insert(0, config.server.clone());
        }
        candidates.push("api".into());
        let mut tried = std::collections::HashSet::new();
        let mut last_error = None;
        for server in candidates {
            let normalized = server.to_ascii_lowercase();
            if tried.contains(&normalized) {
                continue;
            }
            let candidate = CentralConfig {
                server: server.clone(),
                ..config.clone()
            };
            match fetch_selected_server_list(&candidate) {
                Ok(list) => {
                    if tried.contains(&config.server.to_ascii_lowercase())
                        || !list
                            .iter()
                            .any(|name| name.eq_ignore_ascii_case(&config.server))
                    {
                        config.server = select_server(
                            list.iter()
                                .filter(|name| !tried.contains(&name.to_ascii_lowercase()))
                                .cloned()
                                .collect(),
                        );
                    }
                    return Ok(replace_cache(&path, &list.join("\n")));
                }
                Err(error) => {
                    tried.insert(normalized);
                    last_error = Some(error);
                }
            }
        }
        config.server = "api".into();
        Err(last_error.expect("the api fallback is always attempted"))
    }

    pub fn refresh(
        &self,
        config: &CentralConfig,
    ) -> Result<(TokenKey, io::Result<()>), CentralError> {
        let token = fetch_verified_token_key(config, &self.master)?;
        let saved = if self
            .load()
            .is_ok_and(|cached| cached.sha256 == token.sha256)
        {
            Ok(())
        } else {
            // A reader verifies the two files together. An interrupted update with
            // mismatched files fails signature verification on the next launch.
            replace_cache(&self.cache.join("KeyCache"), &token.pem).and_then(|()| {
                replace_cache(&self.cache.join("KeySignatureCache"), &token.signature)
            })
        };
        Ok((token, saved))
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

fn load_server_list(cache: &Path) -> Vec<String> {
    let mut buffer = String::new();
    if std::fs::File::open(cache).is_ok_and(|file| {
        file.take(MAX_SERVER_LIST_BYTES as u64 + 1)
            .read_to_string(&mut buffer)
            .is_ok()
    }) && buffer.len() <= MAX_SERVER_LIST_BYTES
    {
        let lines: Vec<_> = buffer.trim_start_matches('\u{feff}').lines().collect();
        if lines.iter().all(|name| valid_server_name(name)) {
            parse_server_list(&lines.join(";"))
        } else {
            Vec::new()
        }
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
        let pem = key_to_string(&token_key.public_key_pem()).trim().to_owned();
        let signature = STANDARD.encode(master.sign(&pem));
        serde_json::json!({"key": pem, "signature": signature}).to_string()
    }

    #[test]
    fn cached_key_verifies_the_original_signed_pem_bytes() {
        let master = SigningKey::generate();
        let token = SigningKey::generate();
        let lf = token.public_key_pem();
        let crlf = key_to_string(&lf);
        let dir =
            std::env::temp_dir().join(format!("slrusted-original-cache-{}", rand::random::<u64>()));
        let master_file = dir.join("master.pem");
        fs::create_dir_all(dir.join("internal")).unwrap();
        fs::write(&master_file, master.public_key_pem()).unwrap();

        for pem in [lf.trim_end(), lf.as_str(), crlf.trim_end(), crlf.as_str()] {
            let signature = STANDARD.encode(master.sign(pem));
            fs::write(dir.join("internal/KeyCache"), pem).unwrap();
            fs::write(dir.join("internal/KeySignatureCache"), signature).unwrap();

            let reopened = TokenKeyStore::open(&master_file, &dir).unwrap();
            let cached = reopened.load().unwrap();
            assert_eq!(cached.pem, pem);
            assert!(
                cached
                    .key
                    .verify("test admission", &token.sign("test admission"))
            );
        }
        fs::remove_dir_all(dir).unwrap();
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
        let (body_tx, body_rx) = mpsc::channel::<(&str, String)>();
        let server = std::thread::spawn(move || {
            for (route, response) in body_rx {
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
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
                    response.len()
                )
                .unwrap();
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
        let path = dir.join("internal/KeyCache");
        let signature_path = dir.join("internal/KeySignatureCache");
        assert!(
            matches!(store.load(), Err(CentralError::CacheRead { source, .. }) if source.kind() == io::ErrorKind::NotFound)
        );

        body_tx
            .send(("/servers.php", "LOCAL1;LOCAL2".to_owned()))
            .unwrap();
        store.refresh_directory(&mut config).unwrap().unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("internal/CentralServers")).unwrap(),
            "LOCAL1\nLOCAL2"
        );
        let selected = config.server.clone();
        body_tx
            .send(("/servers.php", "LOCAL2;LOCAL1".to_owned()))
            .unwrap();
        store.refresh_directory(&mut config).unwrap().unwrap();
        assert_eq!(config.server, selected);
        let route = "/v5/publickey.php?major=15";
        body_tx.send((route, first_response.clone())).unwrap();
        let (active, saved) = store.refresh(&config).unwrap();
        saved.unwrap();
        assert_eq!(active.pem, key_to_string(&first.public_key_pem()).trim());
        let reopened = TokenKeyStore::open(&master_file, &dir).unwrap();
        // A Windows or Unix copy of the native cache is read as trimmed CRLF text.
        fs::write(&path, format!("{}\n", active.pem.replace("\r\n", "\n"))).unwrap();
        assert_eq!(reopened.load().unwrap().sha256, active.sha256);
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - Duration::from_secs(60 * 60))
            .unwrap();
        assert!(reopened.load().is_ok());
        let cache_age = fs::metadata(&path).unwrap().modified().unwrap();
        body_tx.send((route, first_response.clone())).unwrap();
        reopened.refresh(&config).unwrap().1.unwrap();
        assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), cache_age);

        fs::write(&path, b"{corrupt").unwrap();
        assert!(matches!(reopened.load(), Err(CentralError::BadSignature)));
        body_tx.send((route, first_response)).unwrap();
        reopened.refresh(&config).unwrap().1.unwrap();
        assert_eq!(reopened.load().unwrap().sha256, active.sha256);

        body_tx.send((route, rotated_response)).unwrap();
        let (updated, saved) = reopened.refresh(&config).unwrap();
        saved.unwrap();
        assert_ne!(updated.sha256, active.sha256);
        assert_eq!(
            reopened.load().unwrap().pem,
            key_to_string(&rotated.public_key_pem()).trim()
        );
        let player_signature = STANDARD.encode(rotated.sign("test admission"));
        assert!(
            updated
                .key
                .verify_base64("test admission", &player_signature)
        );
        assert!(
            !active
                .key
                .verify_base64("test admission", &player_signature)
        );

        let cache_age = fs::metadata(&path).unwrap().modified().unwrap();
        body_tx.send((route, forged_response)).unwrap();
        assert!(matches!(
            reopened.refresh(&config),
            Err(CentralError::BadSignature)
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), updated.pem);
        assert_eq!(
            fs::read_to_string(&signature_path).unwrap(),
            updated.signature
        );
        assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), cache_age);

        body_tx
            .send((route, " ".repeat(MAX_TOKEN_KEY_CACHE_BYTES as usize + 1)))
            .unwrap();
        assert!(matches!(
            reopened.refresh(&config),
            Err(CentralError::Response(_))
        ));
        assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), cache_age);
        fs::write(&signature_path, &active.signature).unwrap();
        assert!(matches!(reopened.load(), Err(CentralError::BadSignature)));
        fs::write(&path, vec![b' '; MAX_TOKEN_KEY_CACHE_BYTES as usize + 1]).unwrap();
        assert!(matches!(
            reopened.load(),
            Err(CentralError::CacheRead { .. })
        ));
        drop(body_tx);
        server.join().unwrap();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn discovery_uses_only_valid_cached_names_after_a_failed_refresh() {
        let dir =
            std::env::temp_dir().join(format!("slrusted-discovery-{}", rand::random::<u64>()));
        let cache = dir.join("CentralServers");
        assert_eq!(select_server(load_server_list(&cache)), "api");
        replace_cache(&cache, "LOCAL1\r\nLOCAL2\r\n").unwrap();
        assert_eq!(load_server_list(&cache), ["LOCAL1", "LOCAL2"]);
        std::fs::write(&cache, format!("in.valid\nVALID\n{}", "a".repeat(64))).unwrap();
        assert!(load_server_list(&cache).is_empty());
        std::fs::write(&cache, "a".repeat(MAX_SERVER_LIST_BYTES + 1)).unwrap();
        assert!(load_server_list(&cache).is_empty());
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
    fn http_signature_must_cover_the_exact_response_pem() {
        use base64::Engine;
        let master = SigningKey::generate();
        let crlf = SigningKey::generate()
            .public_key_pem()
            .replace('\n', "\r\n");
        let sig = base64::engine::general_purpose::STANDARD.encode(master.sign(&crlf));
        let lf = crlf.replace("\r\n", "\n");
        let body = serde_json::json!({ "key": lf, "signature": sig }).to_string();
        assert!(matches!(
            parse_public_key_response(&body, &master.public_key()),
            Err(CentralError::BadSignature)
        ));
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
