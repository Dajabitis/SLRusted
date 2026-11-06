//! Port of `PlayerAuthenticationManager.ProcessAuthenticationResponse` and `CheckBans`: after a
//! player connects, the server sends a random challenge and its ECDH key (`RpcRequestAuthentication`);
//! the client answers with an `AuthenticationResponse` carrying a Central Server token issued
//! for that challenge, its own public key and a signed ECDH key.
//!
//! The badge token (global badges, staff permissions) is not handled yet.

use base64::Engine;
use chrono::{DateTime, Utc};
use rand::Rng;
use sha2::{Digest, Sha256};
use sl_crypto::{EcdhKeys, PublicKey};

use crate::token::{AuthenticationToken, SignedToken, TokenError, base64_utf8};

/// `RandomGenerator.GetStringSecure`'s alphabet.
const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

/// `RandomGenerator.GetStringSecure(length)`.
pub fn random_string(length: usize) -> String {
    let mut rng = rand::rngs::OsRng;
    (0..length)
        .map(|_| ALPHABET[rng.gen_range(0..ALPHABET.len())] as char)
        .collect()
}

/// `AuthenticationResponse`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthResponse {
    pub signed_auth_token: Option<SignedToken>,
    pub signed_badge_token: Option<SignedToken>,
    /// The client's ECDSA public key (PEM), as sent.
    pub public_key_pem: String,
    /// The client's ECDH public key (PEM) and its signature by `public_key_pem`.
    pub ecdh_public_key: Option<String>,
    pub ecdh_public_key_signature: Option<Vec<u8>>,
    pub do_not_track: bool,
    pub hide_badge: bool,
}

impl AuthResponse {
    /// `PublicKeyHash`: base64 of the upper-case hex SHA-256 of the PEM text.
    pub fn public_key_hash(&self) -> String {
        let hex: String = Sha256::digest(self.public_key_pem.as_bytes())
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect();
        base64::engine::general_purpose::STANDARD.encode(hex)
    }
}

/// Server state and settings the check needs.
pub struct AuthContext<'a> {
    /// The challenge sent with `RpcRequestAuthentication`.
    pub challenge: &'a str,
    pub player_id: i32,
    pub server_version: (u8, u8, u8),
    /// The user id this endpoint preauthenticated with (`UserIds`).
    pub preauth_user_id: Option<&'a str>,
    /// The user id is in `UserIdFastReload` (reconnecting after a fast round restart).
    pub fast_reload: bool,
    pub token_key: &'a PublicKey,
    pub now: DateTime<Utc>,
    pub test_server: bool,
    pub verified: bool,
    pub use_global_bans: bool,
    /// The connection's ip address, as Mirror reports it.
    pub client_address: &'a str,
    /// `enforce_same_ip` / `no_enforcement_for_local_ip_addresses`.
    pub enforce_same_ip: bool,
    pub skip_enforcement_for_local: bool,
    /// The server's ECDH keys (`PrepareExchange`).
    pub ecdh: Option<&'a EcdhKeys>,
    /// `BanHandler.QueryBan(userId, null).Key != null`.
    pub is_user_banned: &'a dyn Fn(&str) -> bool,
}

/// A successful authentication.
#[derive(Debug)]
pub struct Authenticated {
    pub token: AuthenticationToken,
    /// The user id with its salt removed.
    pub user_id: String,
    pub nickname: String,
    pub do_not_track: bool,
    /// The encrypted channel key, when the client took part in the ECDH exchange.
    pub encryption_key: Option<[u8; 32]>,
    /// `GlobalBan` of "M1" / "M2": globally muted (voice / intercom).
    pub global_mute: Option<String>,
}

/// Why authentication failed; the text is what the game sends to the client.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AuthError {
    #[error("authentication token not provided.")]
    NoToken,
    #[error("null ECDH public key or public key signature.")]
    NoEcdh,
    #[error("{0}")]
    Token(#[from] TokenError),
    #[error("invalid authentication challenge.")]
    Challenge,
    #[error("public key hash mismatch.")]
    PublicKeyHash,
    #[error("PlayerID Mismatch.\nYour ID: {ours}\nAuth ID: {theirs}")]
    PlayerId { ours: i32, theirs: i32 },
    #[error(
        "Version mismatch\nAuthentication token is only valid until version: {token}\nGame server version: {server}"
    )]
    Version { token: String, server: String },
    #[error(
        "UserID mismatch between authentication and preauthentication token. Check the game console for more details."
    )]
    PreauthMismatch,
    #[error("invalid ECDH exchange public key signature.")]
    EcdhSignature,
    #[error("You are banned from this server.")]
    Banned,
    #[error("{0}")]
    GloballyBanned(String),
    #[error(
        "Authentication token has been issued to a different IP address. You can find details in the game console."
    )]
    IpMismatch,
}

/// `RemoveSalt`: user ids may carry a `$salt` suffix.
pub fn remove_salt(user_id: &str) -> &str {
    user_id.split_once('$').map_or(user_id, |(id, _)| id)
}

/// Compares dotted versions like `System.Version` (missing parts count as lower).
fn version_parts(v: &str) -> Option<Vec<u32>> {
    v.split('.').map(|p| p.trim().parse().ok()).collect()
}

/// `ProcessAuthenticationResponse` (+ `CheckBans`).
pub fn authenticate(
    response: &AuthResponse,
    ctx: &AuthContext,
) -> Result<Authenticated, AuthError> {
    let signed = response
        .signed_auth_token
        .as_ref()
        .ok_or(AuthError::NoToken)?;
    let (ecdh_key, ecdh_sig) = match (
        &response.ecdh_public_key,
        &response.ecdh_public_key_signature,
    ) {
        (Some(k), Some(s)) => (k, s),
        _ => return Err(AuthError::NoEcdh),
    };
    let token: AuthenticationToken =
        signed.verify("Authentication", ctx.token_key, ctx.now, ctx.test_server)?;
    let unsalted = remove_salt(&token.user_id).to_owned();
    if token.challenge != ctx.challenge {
        return Err(AuthError::Challenge);
    }
    if token.public_key != response.public_key_hash() {
        return Err(AuthError::PublicKeyHash);
    }
    if token.player_id != ctx.player_id {
        return Err(AuthError::PlayerId {
            ours: ctx.player_id,
            theirs: token.player_id,
        });
    }
    if let Some(valid_until) = &token.game_version {
        let (a, b, c) = ctx.server_version;
        let server = format!("{a}.{b}.{c}");
        let newer = match (version_parts(&server), version_parts(valid_until)) {
            (Some(s), Some(t)) => s > t,
            _ => true, // System.Version.Parse would throw: the game rejects the player
        };
        if newer {
            return Err(AuthError::Version {
                token: valid_until.clone(),
                server,
            });
        }
    }
    if ctx.preauth_user_id != Some(unsalted.as_str()) && !ctx.fast_reload {
        return Err(AuthError::PreauthMismatch);
    }
    let client_key =
        PublicKey::from_pem(&response.public_key_pem).map_err(|_| AuthError::EcdhSignature)?;
    if !client_key.verify(ecdh_key, ecdh_sig) {
        return Err(AuthError::EcdhSignature);
    }
    let global_mute = check_bans(&token, &unsalted, ctx)?;
    let encryption_key = ctx.ecdh.and_then(|keys| keys.derive_key(ecdh_key).ok());
    Ok(Authenticated {
        nickname: base64_utf8(&token.nickname).unwrap_or_default(),
        do_not_track: response.do_not_track || token.do_not_track,
        user_id: unsalted,
        encryption_key,
        global_mute,
        token,
    })
}

fn check_bans(
    token: &AuthenticationToken,
    unsalted: &str,
    ctx: &AuthContext,
) -> Result<Option<String>, AuthError> {
    if (!token.bypass_bans || !ctx.verified) && (ctx.is_user_banned)(unsalted) {
        return Err(AuthError::Banned);
    }
    let mut mute = None;
    if ctx.verified || ctx.use_global_bans {
        match token.global_ban.as_str() {
            "NO" => {}
            "M1" | "M2" => mute = Some(token.global_ban.clone()),
            other => return Err(AuthError::GloballyBanned(other.to_owned())),
        }
    }
    if !token.skip_ip_check && token.request_ip != "N/A" && ctx.enforce_same_ip {
        let address = ctx.client_address;
        let same_family = (address.contains('.') && token.request_ip.contains('.'))
            || (address.contains(':') && token.request_ip.contains(':'));
        if same_family {
            let local = ctx.skip_enforcement_for_local && is_local(address);
            if !local && address != token.request_ip {
                return Err(AuthError::IpMismatch);
            }
        }
    }
    Ok(if token.bypass_bans { None } else { mute })
}

/// The game's "local address" test: 127.0.0.1, 10.*, 192.168.*, 172.16-31.*.
fn is_local(address: &str) -> bool {
    if address == "127.0.0.1" || address.starts_with("10.") || address.starts_with("192.168.") {
        return true;
    }
    let parts: Vec<&str> = address.split('.').collect();
    address.starts_with("172.")
        && parts.len() == 4
        && parts[1].parse::<u8>().is_ok_and(|b| (16..=31).contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn salt_and_local_addresses() {
        assert_eq!(remove_salt("1@steam$abc"), "1@steam");
        assert_eq!(remove_salt("1@steam"), "1@steam");
        assert!(
            is_local("172.20.0.5")
                && is_local("10.1.2.3")
                && !is_local("172.32.0.1")
                && !is_local("8.8.8.8")
        );
        assert_eq!(random_string(24).len(), 24);
    }
}
