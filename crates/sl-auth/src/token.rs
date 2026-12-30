//! `SignedToken`: a base64 JSON token and a base64 ECDSA signature over that base64 string,
//! issued by the Central Server (`TryGetToken`).

use base64::Engine;
use chrono::{DateTime, Duration, FixedOffset, Utc};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use sl_crypto::PublicKey;

/// `TryGetToken` only accepts this version.
pub const TOKEN_VERSION: i32 = 2;

#[derive(Clone, PartialEq, Eq, Deserialize)]
pub struct SignedToken {
    pub token: String,
    pub signature: String,
}

impl std::fmt::Debug for SignedToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SignedToken").finish_non_exhaustive()
    }
}

/// Fields every token has (`Token`).
pub trait Token {
    fn user_id(&self) -> &str;
    fn usage(&self) -> &str;
    fn issuance_time(&self) -> DateTime<FixedOffset>;
    fn expiration_time(&self) -> DateTime<FixedOffset>;
    fn test_signature(&self) -> bool;
    fn token_version(&self) -> i32;
}

/// `AuthenticationToken` (JSON field names as in the game).
#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct AuthenticationToken {
    pub request_ip: String,
    pub asn: i32,
    pub global_ban: String,
    pub vac_session: Option<String>,
    pub do_not_track: bool,
    pub skip_ip_check: bool,
    pub bypass_bans: bool,
    pub bypass_geo_restrictions: bool,
    pub bypass_whitelists: bool,
    pub global_badge: bool,
    pub private_beta_ownership: bool,
    pub sync_hashed: bool,
    /// Base64 of the hex SHA-256 of the client's public key (see `AuthResponse::public_key_hash`).
    pub public_key: String,
    pub challenge: String,
    pub player_id: i32,
    pub game_version: Option<String>,
    pub user_id: String,
    /// Base64 (UTF-8) nickname.
    pub nickname: String,
    pub issuance_time: DateTime<FixedOffset>,
    pub expiration_time: DateTime<FixedOffset>,
    pub usage: String,
    pub issued_by: String,
    pub serial: String,
    pub test_signature: bool,
    pub token_version: i32,
}

impl std::fmt::Debug for AuthenticationToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthenticationToken")
            .field("token_version", &self.token_version)
            .finish_non_exhaustive()
    }
}

impl Default for AuthenticationToken {
    fn default() -> Self {
        let epoch = DateTime::<Utc>::UNIX_EPOCH.fixed_offset();
        Self {
            request_ip: String::new(),
            asn: 0,
            global_ban: String::new(),
            vac_session: None,
            do_not_track: false,
            skip_ip_check: false,
            bypass_bans: false,
            bypass_geo_restrictions: false,
            bypass_whitelists: false,
            global_badge: false,
            private_beta_ownership: false,
            sync_hashed: false,
            public_key: String::new(),
            challenge: String::new(),
            player_id: 0,
            game_version: None,
            user_id: String::new(),
            nickname: String::new(),
            issuance_time: epoch,
            expiration_time: epoch,
            usage: String::new(),
            issued_by: String::new(),
            serial: String::new(),
            test_signature: false,
            token_version: 0,
        }
    }
}

impl Token for AuthenticationToken {
    fn user_id(&self) -> &str {
        &self.user_id
    }
    fn usage(&self) -> &str {
        &self.usage
    }
    fn issuance_time(&self) -> DateTime<FixedOffset> {
        self.issuance_time
    }
    fn expiration_time(&self) -> DateTime<FixedOffset> {
        self.expiration_time
    }
    fn test_signature(&self) -> bool {
        self.test_signature
    }
    fn token_version(&self) -> i32 {
        self.token_version
    }
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum TokenError {
    /// The texts match the game's (they are shown to the player).
    #[error("invalid signature of token used for {0}")]
    Signature(String),
    #[error("malformed token used for {0}")]
    Malformed(String),
    #[error("invalid token version. Expected: 2, got: {0}")]
    Version(i32),
    #[error("invalid token usage. Expected: {expected}, got: {got}")]
    Usage { expected: String, got: String },
    #[error("expired token used for {0}")]
    Expired(String),
    #[error("non-issued token used for {0}")]
    NotYetIssued(String),
    #[error("test-only token used for {0}")]
    TestOnly(String),
}

impl SignedToken {
    /// `TryGetToken`: signature, version, usage, validity window, test flag.
    pub fn verify<T: Token + DeserializeOwned>(
        &self,
        usage: &str,
        key: &PublicKey,
        now: DateTime<Utc>,
        test_server: bool,
    ) -> Result<T, TokenError> {
        if !key.verify_base64(&self.token, &self.signature) {
            return Err(TokenError::Signature(usage.into()));
        }
        let json = base64::engine::general_purpose::STANDARD
            .decode(&self.token)
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
            .ok_or_else(|| TokenError::Malformed(usage.into()))?;
        let token: T =
            serde_json::from_str(&json).map_err(|_| TokenError::Malformed(usage.into()))?;
        if token.token_version() != TOKEN_VERSION {
            return Err(TokenError::Version(token.token_version()));
        }
        if token.usage() != usage {
            return Err(TokenError::Usage {
                expected: usage.into(),
                got: token.usage().into(),
            });
        }
        if token.expiration_time() < now {
            return Err(TokenError::Expired(usage.into()));
        }
        if token.issuance_time() > now + Duration::minutes(20) {
            return Err(TokenError::NotYetIssued(usage.into()));
        }
        if token.test_signature() && !test_server {
            return Err(TokenError::TestOnly(usage.into()));
        }
        Ok(token)
    }
}

/// `StringUtils.Base64Decode`.
pub fn base64_utf8(s: &str) -> Option<String> {
    base64::engine::general_purpose::STANDARD
        .decode(s)
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
}
