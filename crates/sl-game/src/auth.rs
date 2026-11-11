//! Server side of `PlayerAuthenticationManager` and the parts of `EncryptedChannelManager` it
//! drives: once a player's connection is ready the server sends a challenge and its ECDH key
//! (`RpcRequestAuthentication`), checks the `AuthenticationResponse` (`sl_auth::authenticate`),
//! then syncs the user id and nickname. Failures and timeouts disconnect the player the way
//! `ServerConsole.Disconnect` does: a `TargetSetDisconnectError`, then the transport disconnect
//! 150 fixed frames later.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use mirror_proto::{NetworkReader, NetworkWriter, RemoteCall, function_hash, message_id, pack};
use serde_json::json;
use sha2::{Digest, Sha512};
use sl_auth::auth::{AuthContext, AuthError, AuthResponse, authenticate, random_string};
use sl_auth::channel::{Channel, EncryptedChannel, decode_outside, encode_outside};
use sl_crypto::{EcdhKeys, PublicKey};
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer, server::RELIABLE};

use crate::nickname::{Nickname, update_nickname};
use crate::players::Players;

pub const AUTHENTICATION_RESPONSE: &str = "CentralAuth.AuthenticationResponse";
pub const ENCRYPTED_MESSAGE: &str = "EncryptedChannelManager+EncryptedMessageOutside";
const RPC_REQUEST_AUTHENTICATION: &str = "System.Void CentralAuth.PlayerAuthenticationManager::RpcRequestAuthentication(System.String,System.String)";
const TARGET_SET_DISCONNECT_ERROR: &str = "System.Void CharacterClassManager::TargetSetDisconnectError(Mirror.NetworkConnection,System.String)";
const AUTH_MANAGER: &str = "CentralAuth.PlayerAuthenticationManager";
const CLASS_MANAGER: &str = "CharacterClassManager";
const NICKNAME: &str = "NicknameSync";

/// `Time.fixedDeltaTime`.
pub const FIXED_DELTA_TIME: f32 = 0.02;
/// `_DisconnectAfterTimeout`: fixed frames between the disconnect reason and the disconnect.
const DISCONNECT_DELAY_FRAMES: u32 = 150;

#[derive(Clone, Debug)]
pub struct AuthSettings {
    /// `ServerStatic` online mode; offline mode skips authentication.
    pub online_mode: bool,
    /// `authentication_timeout`, seconds.
    pub timeout: u32,
    pub server_version: (u8, u8, u8),
    pub test_server: bool,
    /// `CustomNetworkManager.IsVerified`: always false for this server.
    pub verified: bool,
    pub use_global_bans: bool,
    pub enforce_same_ip: bool,
    pub skip_enforcement_for_local: bool,
    /// `same_account_joining`.
    pub allow_same_account: bool,
}

impl Default for AuthSettings {
    fn default() -> Self {
        Self {
            online_mode: true,
            timeout: 45,
            server_version: (14, 2, 9),
            test_server: false,
            verified: false,
            use_global_bans: true,
            enforce_same_ip: true,
            skip_enforcement_for_local: true,
            allow_same_account: false,
        }
    }
}

/// What the transport knows about a connection.
#[derive(Clone, Debug, Default)]
pub struct ConnectionInfo {
    /// `connectionToClient.address`.
    pub address: String,
    /// The user id this endpoint preauthenticated with (`CustomLiteNetLib4MirrorTransport.UserIds`).
    pub preauth_user_id: Option<String>,
    /// The user id is in `UserIdFastReload`.
    pub fast_reload: bool,
}

#[derive(Default)]
struct PlayerAuth {
    info: ConnectionInfo,
    requested: bool,
    challenge: Option<String>,
    /// `_timeoutTimer`; negative once stopped.
    timer: f32,
    ecdh: Option<EcdhKeys>,
    channel: EncryptedChannel,
    /// `_privUserId`.
    user_id: Option<String>,
    disconnect_in: Option<u32>,
}

/// An authenticated player, for logs and the game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Joined {
    pub conn: ConnectionId,
    pub user_id: String,
    pub nickname: String,
}

pub struct Authentication {
    pub settings: AuthSettings,
    /// The Central Server's token key; without it every token fails verification.
    pub token_key: Option<PublicKey>,
    players: HashMap<ConnectionId, PlayerAuth>,
    response_id: u16,
    encrypted_id: u16,
}

impl Authentication {
    pub fn new(settings: AuthSettings, token_key: Option<PublicKey>) -> Self {
        Self {
            settings,
            token_key,
            players: HashMap::new(),
            response_id: message_id(AUTHENTICATION_RESPONSE),
            encrypted_id: message_id(ENCRYPTED_MESSAGE),
        }
    }

    /// The message ids this module handles; register them with the Mirror server.
    pub fn message_ids(&self) -> [u16; 2] {
        [self.response_id, self.encrypted_id]
    }

    /// A remote player was added for `conn`.
    pub fn on_player_added(&mut self, conn: ConnectionId, info: ConnectionInfo) {
        self.players.insert(
            conn,
            PlayerAuth {
                info,
                ..Default::default()
            },
        );
    }

    pub fn on_disconnected(&mut self, conn: ConnectionId) {
        self.players.remove(&conn);
    }

    /// The next scene has fresh authentication components; the server's token key persists.
    pub fn clear_scene(&mut self) {
        self.players.clear();
    }

    pub fn user_id(&self, conn: ConnectionId) -> Option<&str> {
        self.players.get(&conn).and_then(|p| p.user_id.as_deref())
    }

    /// `PlayerAuthenticationManager.FixedUpdate` for every player, and pending disconnects.
    pub fn fixed_update(
        &mut self,
        players: &Players,
        world: &World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let conns: Vec<ConnectionId> = self.players.keys().copied().collect();
        for conn in conns {
            let p = self.players.get_mut(&conn).unwrap();
            if let Some(frames) = &mut p.disconnect_in {
                *frames = frames.saturating_sub(1);
                if *frames == 0 {
                    p.disconnect_in = None;
                    server.disconnect(conn);
                }
            }
            if p.user_id.is_some() || !self.settings.online_mode || p.timer < 0.0 {
                continue;
            }
            if !p.requested && server.is_ready(conn) {
                self.request(players, world, server, conn, now);
            }
            let p = self.players.get_mut(&conn).unwrap();
            p.timer += FIXED_DELTA_TIME;
            if p.timer > self.settings.timeout as f32 {
                p.timer = -1.0;
                self.reject(
                    players,
                    world,
                    server,
                    conn,
                    "authentication timeout exceeded.",
                    now,
                );
            }
        }
    }

    /// `RequestAuthentication`: a fresh challenge and ECDH key pair (`PrepareExchange`).
    fn request(
        &mut self,
        players: &Players,
        world: &World,
        server: &mut MirrorServer,
        conn: ConnectionId,
        now: f64,
    ) {
        let p = self.players.get_mut(&conn).unwrap();
        p.requested = true;
        let keys = p.ecdh.get_or_insert_with(EcdhKeys::generate);
        let pem = keys.public_key_pem();
        let challenge = random_string(24);
        p.challenge = Some(challenge.clone());
        let mut w = NetworkWriter::new();
        w.write_string(Some(&challenge)).write_string(Some(&pem));
        target_rpc(
            players,
            world,
            server,
            conn,
            AUTH_MANAGER,
            RPC_REQUEST_AUTHENTICATION,
            w.into_bytes(),
            now,
        );
    }

    /// Handles a game message for this module; false if the id is not one of its own.
    #[allow(clippy::too_many_arguments)]
    pub fn on_message(
        &mut self,
        players: &mut Players,
        world: &mut World,
        server: &mut MirrorServer,
        conn: ConnectionId,
        id: u16,
        payload: &[u8],
        now: f64,
        utc: DateTime<Utc>,
        is_user_banned: &dyn Fn(&str) -> bool,
    ) -> Option<Joined> {
        if id == self.encrypted_id {
            // Encrypted messages from the client (game console commands, Remote Admin) are
            // unpacked here; their handlers come later.
            if let (Some(p), Some((level, data))) =
                (self.players.get_mut(&conn), decode_outside(payload))
            {
                let _ = p.channel.unpack(level, &data);
            }
            return None;
        }
        if id != self.response_id {
            return None;
        }
        // A response that does not deserialize disconnects the client in Mirror.
        let Ok(response) = AuthResponse::decode(&mut NetworkReader::new(payload)) else {
            server.disconnect(conn);
            return None;
        };
        self.on_response(
            players,
            world,
            server,
            conn,
            response,
            now,
            utc,
            is_user_banned,
        )
    }

    /// `ProcessAuthenticationResponse` + `FinalizeAuthentication`.
    #[allow(clippy::too_many_arguments)]
    fn on_response(
        &mut self,
        players: &mut Players,
        world: &mut World,
        server: &mut MirrorServer,
        conn: ConnectionId,
        response: AuthResponse,
        now: f64,
        utc: DateTime<Utc>,
        is_user_banned: &dyn Fn(&str) -> bool,
    ) -> Option<Joined> {
        if !self.settings.online_mode {
            return None;
        }
        let handle = players.get(conn)?;
        let p = self.players.get_mut(&conn)?;
        if !p.requested {
            self.console(
                server,
                conn,
                "Authentication token was not requested by the server.",
                "yellow",
                now,
            );
            return None;
        }
        let Some(challenge) = p.challenge.clone() else {
            self.console(
                server,
                conn,
                "Authentication token has already been sent.",
                "yellow",
                now,
            );
            return None;
        };
        let Some(token_key) = &self.token_key else {
            self.reject(
                players,
                world,
                server,
                conn,
                "server exception during authentication!",
                now,
            );
            return None;
        };
        let ctx = AuthContext {
            challenge: &challenge,
            player_id: handle.player_id,
            server_version: self.settings.server_version,
            preauth_user_id: p.info.preauth_user_id.as_deref(),
            fast_reload: p.info.fast_reload,
            token_key,
            now: utc,
            test_server: self.settings.test_server,
            verified: self.settings.verified,
            use_global_bans: self.settings.use_global_bans,
            client_address: &p.info.address,
            enforce_same_ip: self.settings.enforce_same_ip,
            skip_enforcement_for_local: self.settings.skip_enforcement_for_local,
            ecdh: p.ecdh.as_ref(),
            is_user_banned,
        };
        let result = authenticate(&response, &ctx);
        // The challenge is used up once it matched.
        if !matches!(
            result,
            Err(AuthError::NoToken
                | AuthError::NoEcdh
                | AuthError::Token(_)
                | AuthError::Challenge)
        ) {
            p.challenge = None;
        }
        let auth = match result {
            Ok(auth) => auth,
            Err(e) => {
                match &e {
                    // Kicks with their own message rather than an authentication failure.
                    AuthError::Banned | AuthError::GloballyBanned(_) | AuthError::IpMismatch => {
                        let text = e.to_string();
                        self.console(server, conn, &text, "red", now);
                        self.kick(players, world, server, conn, &text, now);
                    }
                    _ => self.reject(players, world, server, conn, &e.to_string(), now),
                }
                return None;
            }
        };
        let p = self.players.get_mut(&conn).unwrap();
        if let Some(key) = auth.encryption_key {
            p.channel.set_key(key);
        }
        // UserId setter → RefreshSyncedId: Steam ids are synced as is unless the player asked
        // for privacy; everything else as the SHA-512 of the id.
        let raw_id = auth.token.user_id.clone();
        p.user_id = Some(raw_id.clone());
        let synced = if raw_id.ends_with("@steam") && !auth.do_not_track && !auth.token.sync_hashed
        {
            raw_id.clone()
        } else {
            Sha512::digest(raw_id.as_bytes())
                .iter()
                .map(|b| format!("{b:02X}"))
                .collect()
        };
        let nickname = update_nickname(Some(&auth.nickname));
        let object = world.get_mut(handle.net_id)?;
        let factory = &players.factory;
        // The setters only fail on a malformed template, which PlayerFactory::new rules out.
        let _ = factory.set(object, AUTH_MANAGER, "SyncedUserId", json!(synced));
        let _ = factory.set(object, NICKNAME, "_myNickSync", json!(nickname.synced()));
        if nickname == Nickname::Empty {
            self.kick(
                players,
                world,
                server,
                conn,
                "You may not have an empty name.",
                now,
            );
            return None;
        }
        let nick = nickname.synced();
        self.console(
            server,
            conn,
            &format!("Hi {nick}! You have been authenticated on this server."),
            "green",
            now,
        );
        if !self.settings.allow_same_account {
            let others: Vec<ConnectionId> = self
                .players
                .iter()
                .filter(|(c, other)| {
                    **c != conn && other.user_id.as_deref() == Some(auth.token.user_id.as_str())
                })
                .map(|(c, _)| *c)
                .collect();
            for other in others {
                self.kick(
                    players,
                    world,
                    server,
                    other,
                    "Only one player instance of the same player is allowed.",
                    now,
                );
            }
        }
        Some(Joined {
            conn,
            user_id: auth.user_id,
            nickname: nick,
        })
    }

    /// `RejectAuthentication`.
    fn reject(
        &mut self,
        players: &Players,
        world: &World,
        server: &mut MirrorServer,
        conn: ConnectionId,
        reason: &str,
        now: f64,
    ) {
        self.console(
            server,
            conn,
            &format!("Authentication failure: {reason}"),
            "red",
            now,
        );
        self.kick(
            players,
            world,
            server,
            conn,
            &format!("Authentication failure: {reason}"),
            now,
        );
    }

    /// `ServerConsole.Disconnect` → `CharacterClassManager.DisconnectClient`.
    fn kick(
        &mut self,
        players: &Players,
        world: &World,
        server: &mut MirrorServer,
        conn: ConnectionId,
        message: &str,
        now: f64,
    ) {
        let mut w = NetworkWriter::new();
        w.write_string(Some(message));
        target_rpc(
            players,
            world,
            server,
            conn,
            CLASS_MANAGER,
            TARGET_SET_DISCONNECT_ERROR,
            w.into_bytes(),
            now,
        );
        if let Some(p) = self.players.get_mut(&conn) {
            p.disconnect_in.get_or_insert(DISCONNECT_DELAY_FRAMES);
        }
    }

    /// `GameConsoleTransmission.SendToClient`: `color#text` on the game console channel,
    /// encrypted once a key exists.
    pub fn console(
        &mut self,
        server: &mut MirrorServer,
        conn: ConnectionId,
        text: &str,
        color: &str,
        now: f64,
    ) {
        let Some(p) = self.players.get_mut(&conn) else {
            return;
        };
        let Ok((level, data)) = p
            .channel
            .pack(Channel::GameConsole, format!("{color}#{text}").as_bytes())
        else {
            return;
        };
        server.send_packed(
            conn,
            &pack(self.encrypted_id, &encode_outside(level, &data)),
            RELIABLE,
            now,
        );
    }
}

/// A TargetRpc on a component of `conn`'s player.
#[allow(clippy::too_many_arguments)]
fn target_rpc(
    players: &Players,
    world: &World,
    server: &mut MirrorServer,
    conn: ConnectionId,
    script: &str,
    signature: &str,
    payload: Vec<u8>,
    now: f64,
) {
    let (Some(handle), Some(component)) =
        (players.get(conn), players.factory.component_index(script))
    else {
        return;
    };
    let call = RemoteCall {
        net_id: handle.net_id,
        component_index: component,
        function_hash: function_hash(signature),
        payload,
    };
    world.send_target_rpc(server, call, Some(conn), RELIABLE, now);
}
