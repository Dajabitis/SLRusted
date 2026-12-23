//! `Query.QueryServer`: remote console access over TCP, encrypted with the query password.
//!
//! Wire format (all integers big endian):
//! - every packet is `[length: u16][length bytes]`;
//! - right after accepting, the server sends its handshake in the clear
//!   (`QueryHandshake.Serialize`, 36 bytes): `[max packet size: u16][unix time: i64]`
//!   `[auth challenge: 24 bytes][timeout threshold ms: u16]`;
//! - everything the client sends is `AES.AesGcmEncrypt` output (`nonce(32) || ciphertext ||
//!   tag(16)`) under the key `SHA-256(UTF-8 password)`;
//! - the first client packet decrypts to its handshake (`QueryHandshake.Deserialize`):
//!   `[max packet size: u16][unix time: i64][challenge echoed: 24][flags: u8]`
//!   `[permissions: u64, kick power: u8 if RestrictPermissions][UTF-8 username to the end if
//!   SpecifyLogUsername]`. Authentication is knowing the password and echoing the challenge;
//! - after that both sides send `QueryMessage`s, encrypted the same way:
//!   `[sequence: u32][unix time: i64][content type: u8][payload]`. Sequence numbers start at 1
//!   and must increase by exactly one;
//! - before authentication the server's text replies (errors, "Query server is full.") are raw
//!   UTF-8 with no length prefix: `QueryUser.SendRaw` builds a prefixed copy and then writes
//!   the unprefixed buffer. Clients rely on that, so it is kept.
//!
//! Commands run on the game loop: [`QueryServer::poll`] returns them and the server answers with
//! [`QueryServer::print`] / [`QueryServer::ra_reply`], which `QueryCommandSender` maps to
//! message content types.

use std::collections::{HashMap, HashSet};
use std::io::{self, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rand::RngCore;
use sha2::{Digest, Sha256};

use crate::color::ConsoleColor;
use crate::console::{ConsoleOutput, Logger};

/// `QueryHandshake.ChallengeLength`.
pub const CHALLENGE_LENGTH: usize = 24;
/// `QueryHandshake.SizeToClient`.
pub const HANDSHAKE_SIZE_TO_CLIENT: usize = 36;
/// `QueryHandshake.CommonSize` plus the flags byte: the smallest client handshake.
const HANDSHAKE_MIN_SIZE_TO_SERVER: usize = 35;
/// `QueryMessage.HeaderSize`.
pub const MESSAGE_HEADER_SIZE: usize = 13;
/// `QueryServer` constructor: the smallest `query_rx_buffer_size` it starts with.
const MIN_RX_BUFFER_SIZE: u16 = 3072;
/// `QueryServer` constructor: the shortest password it starts with.
const MIN_PASSWORD_LENGTH: usize = 8;
/// `QueryServer.ReloadConfig`: the smallest `query_timeout_time`.
const MIN_TIMEOUT_MS: u16 = 500;
/// `QueryServer.HandleUsers` sleeps this long between passes.
const LOOP_SLEEP: Duration = Duration::from_millis(15);
/// `QueryUser`: `_s.WriteTimeout = 150`.
const WRITE_TIMEOUT: Duration = Duration::from_millis(150);
/// The most commands and log lines kept queued for the game loop. A stalled loop must not
/// grow the queue without bound; over the limit the client is told and disconnected.
const MAX_PENDING_EVENTS: usize = 1024;
/// Feed output must not accumulate indefinitely behind a slow query client.
const MAX_PENDING_FEEDS: usize = 1024;
/// Keep console input and socket reads responsive during a log burst.
const MAX_FEEDS_PER_PASS: usize = 64;
/// `RemoteAdminResponse.HeaderSize`.
const RA_RESPONSE_HEADER_SIZE: usize = 5;

/// `PlayerPermissions` members the query server checks (values from `schema.json`).
pub mod permissions {
    /// `PlayerPermissions.ServerConsoleCommands`.
    pub const SERVER_CONSOLE_COMMANDS: u64 = 0x10000;
    /// `PlayerPermissions.ServerLogLiveFeed`.
    pub const SERVER_LOG_LIVE_FEED: u64 = 0x2000_0000;
}

/// `QueryHandshake.ClientFlags`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ClientFlags(pub u8);

impl ClientFlags {
    pub const NONE: ClientFlags = ClientFlags(0);
    pub const SUPPRESS_RA_RESPONSES: ClientFlags = ClientFlags(1);
    pub const SUBSCRIBE_SERVER_CONSOLE: ClientFlags = ClientFlags(2);
    pub const SUBSCRIBE_SERVER_LOGS: ClientFlags = ClientFlags(4);
    pub const REMOTE_ADMIN_METADATA: ClientFlags = ClientFlags(8);
    pub const RESTRICT_PERMISSIONS: ClientFlags = ClientFlags(0x10);
    pub const SPECIFY_LOG_USERNAME: ClientFlags = ClientFlags(0x20);

    /// `QueryClientFlagUtils.HasFlagFast`.
    pub fn contains(self, flag: ClientFlags) -> bool {
        self.0 & flag.0 == flag.0
    }
}

impl std::ops::BitOr for ClientFlags {
    type Output = ClientFlags;
    fn bitor(self, rhs: ClientFlags) -> ClientFlags {
        ClientFlags(self.0 | rhs.0)
    }
}

/// `QueryMessage.ClientReceivedContentType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ClientContentType {
    ConsoleString = 0,
    CommandException = 1,
    QueryMessage = 2,
    RemoteAdminSerializedResponse = 3,
    RemoteAdminPlaintextResponse = 4,
    RemoteAdminUnsuccessfulPlaintextResponse = 5,
}

/// `QueryMessage.ServerReceivedContentType.Command`.
pub const SERVER_CONTENT_COMMAND: u8 = 0;

/// The query settings from the gameplay config (`config_gameplay.txt`). Each field names its key
/// and default; the clamps of `QueryServer.ReloadConfig` are applied by [`QueryServer::start`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuerySettings {
    /// `enable_query` (false).
    pub enabled: bool,
    /// `query_port_shift` (0): the query port is the game port plus this.
    pub port_shift: i32,
    /// `query_administrator_password` (""): at least 8 characters, or the server does not start.
    pub administrator_password: String,
    /// `query_bind_ip1` ("0.0.0.0"). Empty disables the first listener.
    pub bind_ip1: String,
    /// `query_bind_ip2` ("::"). Empty disables the second listener.
    pub bind_ip2: String,
    /// `query_socket_ip1_dualmode` (false): an IPv6 listener 1 also accepts IPv4.
    pub ip1_dual_mode: bool,
    /// `query_socket_ip2_dualmode` (false).
    pub ip2_dual_mode: bool,
    /// `query_socket_ip1_linger` (false): `LingerOption(true, 0)` on listener 1.
    pub ip1_linger: bool,
    /// `query_socket_ip2_linger` (false).
    pub ip2_linger: bool,
    /// `query_rx_buffer_size` (4096): the largest packet accepted, and the max packet size
    /// announced in the handshake. Below 3072 the server does not start.
    pub rx_buffer_size: u16,
    /// `query_permissions` (`u64::MAX`): ANDed with what each client asks for.
    pub permissions: u64,
    /// `query_kick_power` (255): the lower of this and the client's value is used.
    pub kick_power: u8,
    /// `query_timeout_time` (10000 ms, at least 500): a client silent this long is dropped.
    pub timeout_ms: u16,
    /// `query_maximum_time_difference` (120 s, at least 0): allowed clock skew of timestamps.
    pub maximum_time_difference: i32,
    /// `query_clients_limit` (10, at least 1).
    pub clients_limit: i32,
    /// Extended permissions mode (`query_permissions_extended`, false): when false
    /// (Strict Vanilla, the default) a live client's granted mask stays fixed at its
    /// handshake value exactly like the original — `ReloadConfig` only moves the
    /// global statics for future handshakes. When true, a reload recomputes live
    /// clients' masks (`global & requested`) so narrowed permissions revoke queued
    /// commands and feed subscriptions without a reconnect. Disconnected clients are
    /// rejected in both modes.
    pub extended_permissions: bool,
    /// Bound delegated Query commands by the issuer and target. Latched at startup.
    pub hardened_delegation: bool,
}

impl Default for QuerySettings {
    fn default() -> Self {
        Self {
            enabled: false,
            port_shift: 0,
            administrator_password: String::new(),
            bind_ip1: "0.0.0.0".into(),
            bind_ip2: "::".into(),
            ip1_dual_mode: false,
            ip2_dual_mode: false,
            ip1_linger: false,
            ip2_linger: false,
            rx_buffer_size: 4096,
            permissions: u64::MAX,
            kick_power: u8::MAX,
            timeout_ms: 10000,
            maximum_time_difference: 120,
            clients_limit: 10,
            extended_permissions: false,
            hardened_delegation: false,
        }
    }
}

/// `QueryHandshake`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handshake {
    pub max_packet_size: u16,
    pub timestamp: i64,
    pub auth_challenge: [u8; CHALLENGE_LENGTH],
    pub server_timeout_threshold: u16,
    pub flags: ClientFlags,
    pub permissions: u64,
    pub kick_power: u8,
    pub username: Option<String>,
}

impl Handshake {
    /// `QueryHandshake.Serialize(toServer: false)`: the server's 36-byte handshake. The flags and
    /// the rest are not sent in this direction.
    pub fn serialize_to_client(&self) -> [u8; HANDSHAKE_SIZE_TO_CLIENT] {
        let mut out = [0u8; HANDSHAKE_SIZE_TO_CLIENT];
        out[0..2].copy_from_slice(&self.max_packet_size.to_be_bytes());
        out[2..10].copy_from_slice(&self.timestamp.to_be_bytes());
        out[10..34].copy_from_slice(&self.auth_challenge);
        out[34..36].copy_from_slice(&self.server_timeout_threshold.to_be_bytes());
        out
    }

    /// The client's handshake as `QueryHandshake.Deserialize` reads it.
    pub fn serialize_to_server(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(HANDSHAKE_MIN_SIZE_TO_SERVER + 9);
        out.extend_from_slice(&self.max_packet_size.to_be_bytes());
        out.extend_from_slice(&self.timestamp.to_be_bytes());
        out.extend_from_slice(&self.auth_challenge);
        out.push(self.flags.0);
        if self.flags.contains(ClientFlags::RESTRICT_PERMISSIONS) {
            out.extend_from_slice(&self.permissions.to_be_bytes());
            out.push(self.kick_power);
        }
        if self.flags.contains(ClientFlags::SPECIFY_LOG_USERNAME)
            && let Some(name) = &self.username
        {
            out.extend_from_slice(name.as_bytes());
        }
        out
    }

    /// `QueryHandshake.Deserialize(toServer: false)` plus the constructor's checks. `None` where
    /// the C# throws (too short, or a missing username with `SpecifyLogUsername`).
    pub fn deserialize_from_client(data: &[u8]) -> Option<Self> {
        if data.len() < HANDSHAKE_MIN_SIZE_TO_SERVER {
            return None;
        }
        let max_packet_size = u16::from_be_bytes(data[0..2].try_into().ok()?);
        let timestamp = i64::from_be_bytes(data[2..10].try_into().ok()?);
        let auth_challenge: [u8; CHALLENGE_LENGTH] = data[10..34].try_into().ok()?;
        let flags = ClientFlags(data[34]);
        let mut at = HANDSHAKE_MIN_SIZE_TO_SERVER;
        let (mut permissions, mut kick_power) = (u64::MAX, u8::MAX);
        if flags.contains(ClientFlags::RESTRICT_PERMISSIONS) {
            permissions = u64::from_be_bytes(data.get(at..at + 8)?.try_into().ok()?);
            kick_power = *data.get(at + 8)?;
            at += 9;
        }
        let mut username = None;
        if flags.contains(ClientFlags::SPECIFY_LOG_USERNAME) {
            let name = String::from_utf8_lossy(data.get(at..)?).into_owned();
            if name.trim().is_empty() {
                return None;
            }
            username = Some(name);
        }
        Some(Self {
            max_packet_size,
            timestamp,
            auth_challenge,
            server_timeout_threshold: 0,
            flags,
            permissions,
            kick_power,
            username,
        })
    }
}

/// `QueryMessage`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryMessage {
    pub sequential_number: u32,
    pub timestamp: i64,
    pub content_type: u8,
    pub payload: Vec<u8>,
}

impl QueryMessage {
    /// `QueryMessage.Serialize`.
    pub fn serialize(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(MESSAGE_HEADER_SIZE + self.payload.len());
        out.extend_from_slice(&self.sequential_number.to_be_bytes());
        out.extend_from_slice(&self.timestamp.to_be_bytes());
        out.push(self.content_type);
        out.extend_from_slice(&self.payload);
        out
    }

    /// `QueryMessage.Deserialize`; `None` when shorter than the header (the C# throws).
    pub fn deserialize(data: &[u8]) -> Option<Self> {
        if data.len() < MESSAGE_HEADER_SIZE {
            return None;
        }
        Some(Self {
            sequential_number: u32::from_be_bytes(data[0..4].try_into().ok()?),
            timestamp: i64::from_be_bytes(data[4..12].try_into().ok()?),
            content_type: data[12],
            payload: data[MESSAGE_HEADER_SIZE..].to_vec(),
        })
    }

    /// `QueryMessage.Validate`: the next sequence number and a timestamp within tolerance.
    pub fn validate(&self, last_rx_sequential_number: u32, now: i64, tolerance: i32) -> bool {
        self.sequential_number == last_rx_sequential_number.wrapping_add(1)
            && timestamp_valid(self.timestamp, now, tolerance)
    }
}

/// `QueryHandshake.Validate` / the timestamp half of `QueryMessage.Validate`.
fn timestamp_valid(timestamp: i64, now: i64, tolerance: i32) -> bool {
    (i128::from(now) - i128::from(timestamp)).abs() <= i128::from(tolerance)
}

/// `RemoteAdminResponse.Serialize`: `[flags: u8][content length: i32 BE][content][override]`.
pub fn serialize_ra_response(
    content: &str,
    success: bool,
    log_in_console: bool,
    override_display: &str,
) -> Vec<u8> {
    // RemoteAdminResponseFlags: Successful = 1, LogInConsole = 2.
    let flags = u8::from(success) | (u8::from(log_in_console) << 1);
    let mut out =
        Vec::with_capacity(RA_RESPONSE_HEADER_SIZE + content.len() + override_display.len());
    out.push(flags);
    out.extend_from_slice(&(content.len() as i32).to_be_bytes());
    out.extend_from_slice(content.as_bytes());
    out.extend_from_slice(override_display.as_bytes());
    out
}

/// `AES.AesGcmEncrypt` framed as a query packet.
pub fn encrypt_packet(plain: &[u8], key: &[u8; 32]) -> Vec<u8> {
    let sealed = sl_crypto::aes::encrypt(plain, key);
    let mut out = Vec::with_capacity(2 + sealed.len());
    out.extend_from_slice(&(sealed.len() as u16).to_be_bytes());
    out.extend_from_slice(&sealed);
    out
}

/// `Sha.Sha256(password)`: the AES key.
pub fn password_key(password: &str) -> [u8; 32] {
    Sha256::digest(password.as_bytes()).into()
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Identifies one query connection for replies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct QueryClientId(pub u64);

/// `ServerConsole.ConsoleOutputs` and `ServerLogs.LiveLogOutput` entries owned by query clients.
/// The handshake flags, the `subscribe`/`unsubscribe` commands and disconnects all use this one
/// map, like the original dictionaries keyed by `QueryCommandSender.SenderId`.
#[derive(Debug, Default)]
pub struct FeedSubscriptions {
    console: HashMap<QueryClientId, Instant>,
    log: HashMap<QueryClientId, Instant>,
}

impl FeedSubscriptions {
    /// `TryAdd`: true only when the client was not subscribed yet.
    pub fn add(&mut self, client: QueryClientId, log: bool) -> bool {
        let map = if log {
            &mut self.log
        } else {
            &mut self.console
        };
        if map.contains_key(&client) {
            return false;
        }
        map.insert(client, Instant::now());
        true
    }

    /// `TryRemove`: true when the client was subscribed.
    pub fn remove(&mut self, client: QueryClientId, log: bool) -> bool {
        let map = if log {
            &mut self.log
        } else {
            &mut self.console
        };
        map.remove(&client).is_some()
    }

    /// Start of the subscription, used to skip feed lines queued before it.
    pub fn since(&self, client: QueryClientId, log: bool) -> Option<Instant> {
        let map = if log { &self.log } else { &self.console };
        map.get(&client).copied()
    }

    /// Removes the client from both feeds (`DisconnectInternal`, `unsubscribe all`).
    pub fn remove_all(&mut self, client: QueryClientId) -> bool {
        let console = self.console.remove(&client).is_some();
        let log = self.log.remove(&client).is_some();
        console || log
    }
}

/// An authenticated client's command, to run as that client (`QueryCommandSender`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryCommand {
    pub client: QueryClientId,
    /// The command line (`QueryMessage.ToString`).
    pub command: String,
    /// `QueryCommandSender.SenderId` / `Nickname`: `Query (<endpoint>)` or
    /// `<username> (<endpoint>)`.
    pub sender_id: String,
    /// `QueryCommandSender.Permissions` as granted when the worker accepted the command.
    /// The game loop must revalidate it against the client's current rights before
    /// executing (a config reload or a disconnect may have happened since).
    pub permissions: u64,
    /// `QueryCommandSender.KickPower` (see [`QueryCommand::permissions`]).
    pub kick_power: u8,
    /// Worker config generation when the command was accepted. Every `ReloadConfig`
    /// increments it; a mismatch means the snapshot above may be stale.
    pub generation: u64,
    pub flags: ClientFlags,
}

impl QueryCommand {
    /// `QueryCommandSender.FullPermissions`.
    pub fn full_permissions(&self) -> bool {
        self.permissions == u64::MAX && self.kick_power == u8::MAX
    }
}

/// Rights snapshot shared between the worker (publisher) and the game loop
/// (revalidator). The generation is bumped synchronously by
/// [`QueryServer::reload_config`] on the game loop; the worker only publishes rights
/// whose generation matches, so a worker pass that started before a reload can never
/// resurrect the cleared pre-reload mask.
#[derive(Debug, Default)]
struct RightsSnapshot {
    generation: u64,
    rights: HashMap<QueryClientId, (u64, u8)>,
    /// Clients disconnected by the game loop (`QueryServer::disconnect`): removed from
    /// the snapshot synchronously and tombstoned here so a worker pass that began
    /// before the disconnect cannot republish them. Entries are dropped by the worker
    /// once the user is gone from its list.
    revoked: HashSet<QueryClientId>,
}

/// What the query thread hands to the game loop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryEvent {
    /// Run this with `ServerConsole.EnterCommand(command, sender)` and answer through
    /// [`QueryServer::print`] / [`QueryServer::ra_reply`].
    Command(QueryCommand),
    /// `ServerLogs.AddLog(Modules.Networking, text, ServerLogType.Query)`.
    ServerLog(String),
}

enum Control {
    Send {
        client: QueryClientId,
        content_type: ClientContentType,
        payload: Vec<u8>,
    },
    RaReply {
        client: QueryClientId,
        text: String,
        success: bool,
        log_to_console: bool,
        override_display: String,
    },
    DisconnectAll {
        /// Snapshot generation bumped by `disconnect_all` (see `Reload`).
        generation: u64,
    },
    DisconnectOne(QueryClientId),
    /// The game loop drained this many events (the bounded queue's accounting).
    Drained(usize),
    /// `QueryServer.ReloadConfig`: the static settings the loop reads.
    Reload {
        /// Snapshot generation assigned by `reload_config` for this reload. Carried in
        /// the message (not adopted from shared state) so two rapid reloads cannot
        /// publish the earlier mask under the later generation.
        generation: u64,
        /// Extended mode: recompute live clients' masks (see `QuerySettings`).
        extended: bool,
        permissions: u64,
        kick_power: u8,
        timeout: u16,
        maximum_time_difference: i32,
        clients_limit: usize,
    },
    Stop,
}

#[derive(Clone, Copy)]
enum FeedKind {
    Console,
    LiveLog,
}

struct FeedMessage {
    kind: FeedKind,
    text: String,
    created: Instant,
}

impl FeedMessage {
    fn new(kind: FeedKind, text: &str) -> Self {
        Self {
            kind,
            text: text.to_owned(),
            created: Instant::now(),
        }
    }
}

fn enqueue_feed(
    sender: &mpsc::SyncSender<FeedMessage>,
    dropped: &AtomicUsize,
    message: FeedMessage,
) {
    if let Err(mpsc::TrySendError::Full(_)) = sender.try_send(message) {
        dropped.fetch_add(1, Ordering::Relaxed);
    }
}

/// A running query server.
pub struct QueryServer {
    hardened_delegation: bool,
    control: mpsc::Sender<Control>,
    feed: mpsc::SyncSender<FeedMessage>,
    dropped_feeds: Arc<AtomicUsize>,
    events: mpsc::Receiver<QueryEvent>,
    /// Snapshot of current granted rights per client, maintained by the worker thread
    /// (see `Worker::publish_clients`). The game loop consults it before executing a
    /// command so deferred commands never run with revoked or disconnected rights.
    rights: Arc<Mutex<RightsSnapshot>>,
    clients: Arc<Mutex<Vec<String>>>,
    /// Shared with the gameplay side: `subscribe`/`unsubscribe` run on the game loop.
    subscriptions: Arc<Mutex<FeedSubscriptions>>,
    port: u16,
    local_addrs: Vec<SocketAddr>,
    thread: Option<JoinHandle<()>>,
    logger: Logger,
}

/// Validated startup values, before any listener or worker exists.
struct QueryStartupPlan {
    port: u16,
    endpoints: Vec<(SocketAddr, bool, bool)>,
    hardened_delegation: bool,
}

/// The production initializer and no-socket tests share the same decisions.
fn with_query_startup<T>(
    game_port: u16,
    settings: &QuerySettings,
    logger: Logger,
    initialize: impl FnOnce(QueryStartupPlan, Logger) -> Option<T>,
) -> Option<T> {
    if !settings.enabled {
        logger.detail("Query port disabled in config!", ConsoleColor::Gray);
        return None;
    }
    let red = ConsoleColor::Red;
    let not_started = |logger: &Logger| {
        logger.log(
            "Can't start query server - both listeners are null. Check if query bind addresses are correct.",
            red,
        );
        None
    };
    let port = i64::from(game_port) + i64::from(settings.port_shift);
    if port <= 0 {
        logger.log(
            &format!("Query port is set to {port}, but it can't be 0 or negative."),
            red,
        );
        return not_started(&logger);
    }
    let Ok(port) = u16::try_from(port) else {
        logger.log(
            &format!("Query server error: port {port} is out of range"),
            red,
        );
        return None;
    };
    if settings.administrator_password.encode_utf16().count() < MIN_PASSWORD_LENGTH {
        logger.log("Query password can't be shorter than 8 characters.", red);
        return not_started(&logger);
    }
    if settings.rx_buffer_size < MIN_RX_BUFFER_SIZE {
        logger.log("Query RX buffer can't be smaller than 3072.", red);
        return not_started(&logger);
    }

    let mut endpoints = Vec::new();
    for (n, ip, dual_mode, linger) in [
        (
            1,
            &settings.bind_ip1,
            settings.ip1_dual_mode,
            settings.ip1_linger,
        ),
        (
            2,
            &settings.bind_ip2,
            settings.ip2_dual_mode,
            settings.ip2_linger,
        ),
    ] {
        if ip.trim().is_empty() {
            continue;
        }
        match ip.trim().parse::<IpAddr>() {
            Ok(address) => {
                let endpoint = SocketAddr::new(address, port);
                logger.log(
                    &format!("Query bind endpoint {n} set to {endpoint}"),
                    ConsoleColor::Gray,
                );
                endpoints.push((endpoint, dual_mode, linger));
            }
            Err(_) => logger.log(&format!("Invalid IP address {n} for query server."), red),
        }
    }
    if endpoints.is_empty() {
        return not_started(&logger);
    }

    initialize(
        QueryStartupPlan {
            port,
            endpoints,
            hardened_delegation: settings.hardened_delegation,
        },
        logger,
    )
}

impl QueryServer {
    /// `CustomNetworkManager._CreateLobby` + `new QueryServer(...)` + `StartServer`: starts on
    /// `game_port + query_port_shift`. Problems are logged the way the game logs them and give
    /// `None`.
    pub fn start(game_port: u16, settings: &QuerySettings, logger: Logger) -> Option<Self> {
        with_query_startup(game_port, settings, logger, |plan, logger| {
            Self::start_planned(settings, plan, logger)
        })
    }

    fn start_planned(
        settings: &QuerySettings,
        plan: QueryStartupPlan,
        logger: Logger,
    ) -> Option<Self> {
        let QueryStartupPlan {
            port,
            endpoints,
            hardened_delegation,
        } = plan;

        logger.log(
            &format!("Starting query server on port {port} TCP..."),
            ConsoleColor::Gray,
        );
        let mut listeners = Vec::new();
        for (endpoint, dual_mode, linger) in endpoints {
            match bind_listener(endpoint, dual_mode, linger) {
                Ok(listener) => listeners.push(listener),
                Err(e) => {
                    logger.log(&format!("Query server error: {e}"), ConsoleColor::Gray);
                    return None;
                }
            }
        }
        let local_addrs = listeners
            .iter()
            .filter_map(|l| l.local_addr().ok())
            .collect();

        let (control_tx, control_rx) = mpsc::channel();
        let (feed_tx, feed_rx) = mpsc::sync_channel(MAX_PENDING_FEEDS);
        let dropped_feeds = Arc::new(AtomicUsize::new(0));
        let (event_tx, event_rx) = mpsc::channel();
        let clients = Arc::new(Mutex::new(Vec::new()));
        let rights = Arc::new(Mutex::new(RightsSnapshot::default()));
        let subscriptions = Arc::new(Mutex::new(FeedSubscriptions::default()));
        let mut worker = Worker {
            listeners,
            users: Vec::new(),
            next_id: 0,
            key: password_key(&settings.administrator_password),
            buffer_length: settings.rx_buffer_size,
            timeout: settings.timeout_ms.max(MIN_TIMEOUT_MS),
            maximum_time_difference: settings.maximum_time_difference.max(0),
            clients_limit: usize::try_from(settings.clients_limit.max(1)).unwrap_or(1),
            permissions: settings.permissions,
            kick_power: settings.kick_power,
            logger: logger.clone(),
            events: event_tx,
            pending_events: 0,
            generation: 0,
            rights: rights.clone(),
            clients: clients.clone(),
            subscriptions: subscriptions.clone(),
            dropped_feeds: dropped_feeds.clone(),
        };
        let thread = std::thread::Builder::new()
            .name("Query server".into())
            .spawn(move || worker.run(control_rx, feed_rx));
        let thread = match thread {
            Ok(thread) => thread,
            Err(e) => {
                logger.log(&format!("Query server error: {e}"), ConsoleColor::Gray);
                return None;
            }
        };
        Some(Self {
            hardened_delegation,
            control: control_tx,
            feed: feed_tx,
            dropped_feeds,
            events: event_rx,
            rights,
            clients,
            subscriptions,
            port,
            local_addrs,
            thread: Some(thread),
            logger,
        })
    }

    /// Whether delegated Query commands must stay within both principals' rights.
    pub fn hardened_delegation(&self) -> bool {
        self.hardened_delegation
    }

    /// The query port.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// The addresses the listeners are bound to.
    pub fn local_addrs(&self) -> &[SocketAddr] {
        &self.local_addrs
    }

    /// Revalidates a command accepted by the worker against the client's *current*
    /// rights right before the game loop executes it. Returns `None` when the client
    /// is gone (disconnected or never authenticated). The executed mask is the
    /// *intersection* of acceptance-time and current rights: a reload that revoked
    /// rights narrows the queued command, while a reload that widened rights never
    /// retroactively elevates a command accepted under the narrower mask.
    /// The snapshot is refreshed by the worker every pass and immediately on reload;
    /// this check itself only takes one short lock and runs once per command.
    pub fn validate_command(&self, command: &QueryCommand) -> Option<QueryCommand> {
        let rights = self.rights.lock().unwrap_or_else(|e| e.into_inner());
        let &(permissions, kick_power) = rights.rights.get(&command.client)?;
        let mut validated = command.clone();
        validated.permissions = permissions & command.permissions;
        validated.kick_power = kick_power.min(command.kick_power);
        Some(validated)
    }

    /// Commands and server log lines since the last call. Never blocks.
    pub fn poll(&self) -> Vec<QueryEvent> {
        let events: Vec<QueryEvent> = self.events.try_iter().collect();
        if !events.is_empty() {
            let _ = self.control.send(Control::Drained(events.len()));
        }
        events
    }

    /// `QueryCommandSender.Print`: console output for the client (`ConsoleString`).
    pub fn print(&self, client: QueryClientId, text: &str) {
        self.send(
            client,
            ClientContentType::ConsoleString,
            text.as_bytes().to_vec(),
        );
    }

    /// `QueryCommandSender.RaReply`: a command response. Dropped with `SuppressRaResponses`,
    /// serialized with `RemoteAdminMetadata`, otherwise plain text typed by `success`.
    pub fn ra_reply(
        &self,
        client: QueryClientId,
        text: &str,
        success: bool,
        log_to_console: bool,
        override_display: &str,
    ) {
        let _ = self.control.send(Control::RaReply {
            client,
            text: text.to_owned(),
            success,
            log_to_console,
            override_display: override_display.to_owned(),
        });
    }

    /// `CommandSender.Respond`: `RaReply(message, success, logToConsole: true, "")`.
    pub fn respond(&self, client: QueryClientId, text: &str, success: bool) {
        self.ra_reply(client, text, success, true, "");
    }

    fn send(&self, client: QueryClientId, content_type: ClientContentType, payload: Vec<u8>) {
        let _ = self.control.send(Control::Send {
            client,
            content_type,
            payload,
        });
    }

    /// The one feed state used by handshake flags, commands and disconnects.
    pub fn feed_subscriptions(&self) -> Arc<Mutex<FeedSubscriptions>> {
        self.subscriptions.clone()
    }

    /// `ServerLogs` live feed: the line goes to clients subscribed to server logs.
    pub fn live_log(&self, text: &str) {
        enqueue_feed(
            &self.feed,
            &self.dropped_feeds,
            FeedMessage::new(FeedKind::LiveLog, text),
        );
    }

    /// `ServerConsole.PrintOnOutputs`: the line goes to clients subscribed to the console feed.
    pub fn console_feed(&self, text: &str) {
        enqueue_feed(
            &self.feed,
            &self.dropped_feeds,
            FeedMessage::new(FeedKind::Console, text),
        );
    }

    /// An output for [`Logger::add_output`] that forwards the server console to subscribed
    /// clients (`ServerConsole.ConsoleOutputs`).
    pub fn console_output(&self) -> ConsoleOutput {
        let feed = self.feed.clone();
        let dropped = self.dropped_feeds.clone();
        Box::new(move |text, _color| {
            enqueue_feed(&feed, &dropped, FeedMessage::new(FeedKind::Console, text));
        })
    }

    /// `QueryServer.Users` as the `query` command lists them (`QueryUser.ToString`).
    pub fn clients(&self) -> Vec<String> {
        self.clients.lock().map(|c| c.clone()).unwrap_or_default()
    }

    /// `QueryServer.ReloadConfig`: the live settings (permissions, kick power, timeout,
    /// clock tolerance, client limit). Listeners, password and buffer size are fixed at
    /// start, as in the C# (they are read by the constructor only).
    ///
    /// The rights snapshot is cleared synchronously here: until the worker applies the
    /// reload and republishes (within one pass), `validate_command` rejects queued
    /// commands instead of executing them with pre-reload privileges. The window is at
    /// most one worker pass and only follows a config reload — fail-closed by design.
    pub fn reload_config(&self, settings: &QuerySettings) {
        // Fail-closed synchronously: bump the shared generation and clear the mask.
        // The worker republishes only for the generation carried by its Reload
        // message (see `Worker::handle_control`), so a pass that began before this
        // reload — or an earlier of two rapid reloads — cannot resurrect stale rights.
        // Poison recovery is explicit: a poisoned snapshot is cleared and bumped too,
        // never silently skipped (that would freeze the pre-reload mask forever).
        let generation = {
            let mut snapshot = self.rights.lock().unwrap_or_else(|e| e.into_inner());
            snapshot.generation = snapshot.generation.wrapping_add(1);
            snapshot.rights.clear();
            snapshot.generation
        };
        let _ = self.control.send(Control::Reload {
            generation,
            extended: settings.extended_permissions,
            permissions: settings.permissions,
            kick_power: settings.kick_power,
            timeout: settings.timeout_ms.max(MIN_TIMEOUT_MS),
            maximum_time_difference: settings.maximum_time_difference.max(0),
            clients_limit: usize::try_from(settings.clients_limit.max(1)).unwrap_or(1),
        });
    }

    /// `QueryServer.DisconnectAllClients`. Takes effect for `validate_command`
    /// synchronously: every currently published client is tombstoned first, so queued
    /// commands from any of them stop validating immediately instead of at the
    /// worker's next publish.
    pub fn disconnect_all(&self) {
        let generation = {
            let mut snapshot = self.rights.lock().unwrap_or_else(|e| e.into_inner());
            // Bump the generation too (like reload_config): a Reload still in flight
            // to the worker carries the older generation and its publish stays gated
            // off, so clients whose rights were just cleared by that reload cannot be
            // republished by it after kickall. The generation rides the control
            // message: the worker adopts it in `DisconnectAll` handling (FIFO order
            // preserves the bump-before-reload ordering), so publishing resumes for
            // reconnected clients instead of staying gated forever.
            snapshot.generation = snapshot.generation.wrapping_add(1);
            let published: Vec<QueryClientId> = snapshot.rights.keys().copied().collect();
            snapshot.revoked.extend(published);
            snapshot.rights.clear();
            snapshot.generation
        };
        let _ = self.control.send(Control::DisconnectAll { generation });
    }

    /// `QueryCommandSender.Disconnect`: one client (`disconnect` command). Synchronous
    /// for revalidation (see `disconnect_all`): the client is removed from the rights
    /// snapshot and tombstoned before the control message is sent.
    pub fn disconnect(&self, client: QueryClientId) {
        {
            let mut snapshot = self.rights.lock().unwrap_or_else(|e| e.into_inner());
            snapshot.rights.remove(&client);
            snapshot.revoked.insert(client);
        }
        let _ = self.control.send(Control::DisconnectOne(client));
    }

    /// `QueryServer.StopServer`: tells every client the server is shutting down and closes.
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        if let Some(thread) = self.thread.take() {
            self.logger
                .log("Stopping query server...", ConsoleColor::Gray);
            let _ = self.control.send(Control::Stop);
            let _ = thread.join();
        }
    }
}

impl Drop for QueryServer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// `QueryCommand.Execute` (the `query` console and RA command) after its permission check
/// (`ServerConsoleCommands`). Returns the success flag and the response. For `kickall` the
/// caller also writes the `"<sender> disconnected all query clients."` server log
/// (`Modules.Administrative`, `RemoteAdminActivity_Misc`).
pub fn query_command(server: Option<&QueryServer>, arguments: &[&str]) -> (bool, String) {
    let Some(server) = server else {
        return (false, "Query server is not initialized.".into());
    };
    let Some(first) = arguments.first() else {
        let clients = server.clients();
        if clients.is_empty() {
            return (true, "There are no query clients connected.".into());
        }
        let mut response = String::from("Connected query clients:\n");
        for client in clients {
            response.push_str(&format!(" - {client}\n"));
        }
        return (true, response);
    };
    let sub = first.to_lowercase();
    if sub == "kickall" || sub == "ka" {
        server.disconnect_all();
        return (true, "All query clients have been disconnected.".into());
    }
    // HelpProviderExtensions.DisplayCommandUsage: "[usage] " per entry.
    (
        false,
        "Unknown subcommand.\nUsage: query [kickall (optional)] .".into(),
    )
}

fn bind_listener(endpoint: SocketAddr, dual_mode: bool, linger: bool) -> io::Result<TcpListener> {
    let socket = socket2::Socket::new(
        socket2::Domain::for_address(endpoint),
        socket2::Type::STREAM,
        None,
    )?;
    if endpoint.is_ipv6() {
        // Socket.DualMode = false means IPV6_V6ONLY.
        socket.set_only_v6(!dual_mode)?;
    }
    socket.set_nodelay(true)?;
    if linger {
        socket.set_linger(Some(Duration::ZERO))?;
    }
    socket.bind(&endpoint.into())?;
    socket.listen(128)?;
    socket.set_nonblocking(true)?;
    Ok(socket.into())
}

/// Writes all of `data` within `WRITE_TIMEOUT` on a non-blocking stream.
fn write_with_timeout(stream: &mut TcpStream, mut data: &[u8]) -> io::Result<()> {
    let deadline = Instant::now() + WRITE_TIMEOUT;
    while !data.is_empty() {
        // Absolute deadline on every iteration: a trickling reader accepting a few
        // bytes at a time must not roll the timeout forward forever.
        if Instant::now() >= deadline {
            return Err(io::ErrorKind::TimedOut.into());
        }
        match stream.write(data) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(n) => data = &data[n..],
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(1));
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// How a user leaves (`QueryUser.DisconnectInternal` arguments).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Disconnect {
    server_shutdown: bool,
    force: bool,
}

const FORCE: Disconnect = Disconnect {
    server_shutdown: false,
    force: true,
};

/// `QueryUser`.
struct User {
    id: QueryClientId,
    stream: TcpStream,
    remote: SocketAddr,
    pending: Vec<u8>,
    length_to_read: u16,
    last_rx: Instant,
    authenticated: bool,
    disconnect: bool,
    closed: bool,
    client_max_size: u16,
    rx_counter: u32,
    tx_counter: u32,
    challenge: [u8; CHALLENGE_LENGTH],
    flags: ClientFlags,
    permissions: u64,
    kick_power: u8,
    /// Rights the client asked for in its handshake (`QueryHandshake.Permissions` /
    /// `KickPower`). Kept so a config reload can recompute the granted mask the same way
    /// the handshake did: `global & requested` (and `min` for kick power). The original
    /// `QueryServer.ReloadConfig` only updates the statics and never touches live
    /// `QueryUser`s; recomputing on reload is a deliberate security extension here so a
    /// revoked mask actually revokes queued and future commands.
    requested_permissions: u64,
    requested_kick_power: u8,
    sender_id: String,
}

impl User {
    /// `QueryUser.ToString`.
    fn display(&self) -> String {
        if self.authenticated {
            self.sender_id.clone()
        } else {
            format!("{} [UNAUTHENTICATED]", self.sender_id)
        }
    }
}

struct Worker {
    listeners: Vec<TcpListener>,
    users: Vec<User>,
    next_id: u64,
    key: [u8; 32],
    buffer_length: u16,
    timeout: u16,
    maximum_time_difference: i32,
    clients_limit: usize,
    permissions: u64,
    kick_power: u8,
    logger: Logger,
    events: mpsc::Sender<QueryEvent>,
    /// Events handed to the game loop but not yet drained (bounded queue).
    pending_events: usize,
    /// Incremented on every `ReloadConfig`; commands carry the generation at acceptance.
    generation: u64,
    /// Current granted rights per authenticated, still-connected client, with the
    /// config generation they belong to. Published for the game loop's
    /// pre-execution revalidation (see `QueryServer::validate_command`).
    rights: Arc<Mutex<RightsSnapshot>>,
    clients: Arc<Mutex<Vec<String>>>,
    subscriptions: Arc<Mutex<FeedSubscriptions>>,
    dropped_feeds: Arc<AtomicUsize>,
}

impl Worker {
    /// `QueryServer.HandleUsers`.
    fn run(&mut self, control: mpsc::Receiver<Control>, feed: mpsc::Receiver<FeedMessage>) {
        'serve: loop {
            loop {
                match control.try_recv() {
                    Ok(Control::Stop) | Err(mpsc::TryRecvError::Disconnected) => break 'serve,
                    Ok(message) => self.handle_control(message),
                    Err(mpsc::TryRecvError::Empty) => break,
                }
            }
            for message in feed.try_iter().take(MAX_FEEDS_PER_PASS) {
                self.handle_feed(message);
            }
            let dropped = self.dropped_feeds.swap(0, Ordering::Relaxed);
            if dropped != 0 {
                self.logger.log_hidden(
                    &format!("Query feed dropped {dropped} lines because its queue was full."),
                    ConsoleColor::Yellow,
                );
            }
            for i in (0..self.users.len()).rev() {
                self.receive(i);
            }
            self.users.retain(|u| !u.closed);
            for l in 0..self.listeners.len() {
                self.accept(l);
            }
            self.publish_clients();
            std::thread::sleep(LOOP_SLEEP);
        }
        self.listeners.clear();
        for i in (0..self.users.len()).rev() {
            self.disconnect(
                i,
                Disconnect {
                    server_shutdown: true,
                    force: true,
                },
            );
        }
        self.users.clear();
        self.publish_clients();
        self.logger.log("Query server stopped.", ConsoleColor::Gray);
    }

    fn publish_clients(&self) {
        if let Ok(mut clients) = self.clients.lock() {
            *clients = self.users.iter().map(User::display).collect();
        }
        self.publish_rights();
    }

    /// Refreshes the shared rights snapshot the game loop revalidates commands against.
    /// Only authenticated, not-yet-closed users appear; a disconnected client is absent
    /// and therefore rejected by `QueryServer::validate_command`.
    ///
    /// Generation-gated: if the game loop has already bumped the shared generation for
    /// a reload this worker has not applied yet, publishing is suppressed and the
    /// cleared snapshot stands (fail-closed). The `Reload` handler adopts the shared
    /// generation before publishing its recomputed rights.
    fn publish_rights(&self) {
        // Poison recovery matches `validate_command`: the worker is the source of
        // truth, so a recovered snapshot is fully rebuilt below instead of freezing.
        let mut snapshot = self.rights.lock().unwrap_or_else(|e| e.into_inner());
        if snapshot.generation != self.generation {
            return;
        }
        snapshot.rights.clear();
        for user in &self.users {
            if user.authenticated
                && !user.closed
                && !user.disconnect
                && !snapshot.revoked.contains(&user.id)
            {
                snapshot
                    .rights
                    .insert(user.id, (user.permissions, user.kick_power));
            }
        }
        // Tombstones for users the worker no longer holds can be dropped.
        snapshot
            .revoked
            .retain(|id| self.users.iter().any(|u| u.id == *id));
    }

    fn user_index(&self, client: QueryClientId) -> Option<usize> {
        self.users.iter().position(|u| u.id == client && !u.closed)
    }

    fn handle_control(&mut self, message: Control) {
        match message {
            Control::Send {
                client,
                content_type,
                payload,
            } => {
                if let Some(i) = self.user_index(client) {
                    self.send_bytes(i, &payload, content_type);
                }
            }
            Control::RaReply {
                client,
                text,
                success,
                log_to_console,
                override_display,
            } => {
                let Some(i) = self.user_index(client) else {
                    return;
                };
                let flags = self.users[i].flags;
                if flags.contains(ClientFlags::SUPPRESS_RA_RESPONSES) {
                    return;
                }
                if flags.contains(ClientFlags::REMOTE_ADMIN_METADATA) {
                    let data =
                        serialize_ra_response(&text, success, log_to_console, &override_display);
                    self.send_bytes(i, &data, ClientContentType::RemoteAdminSerializedResponse);
                } else if success {
                    self.send_text(i, &text, ClientContentType::RemoteAdminPlaintextResponse);
                } else {
                    self.send_text(
                        i,
                        &text,
                        ClientContentType::RemoteAdminUnsuccessfulPlaintextResponse,
                    );
                }
            }
            Control::DisconnectAll { generation } => {
                self.generation = generation;
                for user in &mut self.users {
                    user.disconnect = true;
                }
                // Republish under the adopted generation (empty for disconnected
                // users): without this the gate in `publish_rights` suppresses every
                // later publish forever and tombstones are never pruned.
                self.publish_rights();
            }
            Control::DisconnectOne(client) => {
                if let Some(i) = self.user_index(client) {
                    self.users[i].disconnect = true;
                }
            }
            Control::Drained(n) => {
                self.pending_events = self.pending_events.saturating_sub(n);
            }
            Control::Reload {
                generation,
                extended,
                permissions,
                kick_power,
                timeout,
                maximum_time_difference,
                clients_limit,
            } => {
                self.permissions = permissions;
                self.kick_power = kick_power;
                self.timeout = timeout;
                self.maximum_time_difference = maximum_time_difference;
                self.clients_limit = clients_limit;
                self.generation = generation;
                if extended {
                    // Extended mode (opt-in): recompute live clients' granted rights
                    // from their handshake request so a narrowed `query_permissions`
                    // revokes queued/future commands. Publishing is gated on the
                    // *message* generation in `publish_rights`.
                    for user in &mut self.users {
                        if user.authenticated && !user.closed && !user.disconnect {
                            user.permissions = permissions & user.requested_permissions;
                            user.kick_power = kick_power.min(user.requested_kick_power);
                        }
                    }
                }
                // Strict Vanilla (default): live clients keep their handshake mask;
                // only the globals above move, for future handshakes.
                self.publish_rights();
                // Extended only: prune feed subscriptions the new mask no longer
                // permits, so a revoked client stops receiving live logs/console
                // instead of only losing command execution. Strict Vanilla keeps
                // subscriptions (masks never move for live clients there).
                if extended {
                    let mut subscriptions =
                        self.subscriptions.lock().unwrap_or_else(|e| e.into_inner());
                    for user in &self.users {
                        if user.authenticated && !user.closed {
                            if user.permissions & permissions::SERVER_LOG_LIVE_FEED == 0 {
                                subscriptions.remove(user.id, true);
                            }
                            if user.permissions & permissions::SERVER_LOG_LIVE_FEED == 0
                                || user.permissions & permissions::SERVER_CONSOLE_COMMANDS == 0
                            {
                                subscriptions.remove(user.id, false);
                            }
                        }
                    }
                }
            }
            Control::Stop => {}
        }
    }

    fn handle_feed(&mut self, message: FeedMessage) {
        let log = matches!(message.kind, FeedKind::LiveLog);
        // Defence in depth alongside reload pruning: recheck the granted mask at
        // delivery time so a subscription can never outlive its permission.
        let required = if log {
            permissions::SERVER_LOG_LIVE_FEED
        } else {
            permissions::SERVER_LOG_LIVE_FEED | permissions::SERVER_CONSOLE_COMMANDS
        };
        let recipients: Vec<usize> = {
            let subscriptions = self.subscriptions.lock().unwrap_or_else(|e| e.into_inner());
            (0..self.users.len())
                .filter(|&i| {
                    !self.users[i].closed
                        && self.users[i].authenticated
                        && self.users[i].permissions & required == required
                        && subscriptions
                            .since(self.users[i].id, log)
                            .is_some_and(|since| since <= message.created)
                })
                .collect()
        };
        for i in recipients {
            self.send_text(i, &message.text, ClientContentType::ConsoleString);
        }
    }

    /// `QueryServer.AcceptSocket`, one pending connection per listener and pass.
    fn accept(&mut self, listener: usize) {
        let (stream, remote) = match self.listeners[listener].accept() {
            Ok(accepted) => accepted,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return,
            Err(e) => {
                self.logger.log(
                    &format!("An exception occured when accepting incoming query connection: {e}"),
                    ConsoleColor::Gray,
                );
                return;
            }
        };
        let local = stream
            .local_addr()
            .map_or_else(|_| "?".to_owned(), |a| a.to_string());
        let _ = stream.set_nodelay(true);
        if stream.set_nonblocking(true).is_err() {
            return;
        }
        let mut challenge = [0u8; CHALLENGE_LENGTH];
        rand::rngs::OsRng.fill_bytes(&mut challenge);
        self.next_id += 1;
        self.users.push(User {
            id: QueryClientId(self.next_id),
            stream,
            remote,
            pending: Vec::new(),
            length_to_read: 0,
            last_rx: Instant::now(),
            authenticated: false,
            disconnect: false,
            closed: false,
            client_max_size: 0,
            rx_counter: 0,
            tx_counter: 0,
            challenge,
            flags: ClientFlags::NONE,
            permissions: 0,
            kick_power: 0,
            requested_permissions: 0,
            requested_kick_power: 0,
            sender_id: format!("Query ({remote})"),
        });
        let i = self.users.len() - 1;
        let yellow = ConsoleColor::Yellow;
        if i >= self.clients_limit {
            self.logger.log(
                &format!(
                    "New query connection from {remote} on {local}, but the query server is full."
                ),
                yellow,
            );
            self.send_text(i, "Query server is full.", ClientContentType::QueryMessage);
            self.disconnect(i, FORCE);
            self.users.pop();
        } else if !self.send_handshake(i) {
            self.logger.log(
                &format!(
                    "New query connection from {remote} on {local}, but sending handshake failed."
                ),
                yellow,
            );
            self.users.pop();
        } else {
            self.logger.log(
                &format!("New query connection from {remote} on {local}."),
                ConsoleColor::Gray,
            );
        }
    }

    /// `QueryUser.SendHandshake`.
    fn send_handshake(&mut self, i: usize) -> bool {
        let handshake = Handshake {
            max_packet_size: self.buffer_length,
            timestamp: unix_now(),
            auth_challenge: self.users[i].challenge,
            server_timeout_threshold: self.timeout,
            flags: ClientFlags::NONE,
            permissions: u64::MAX,
            kick_power: u8::MAX,
            username: None,
        };
        let mut packet = Vec::with_capacity(2 + HANDSHAKE_SIZE_TO_CLIENT);
        packet.extend_from_slice(&(HANDSHAKE_SIZE_TO_CLIENT as u16).to_be_bytes());
        packet.extend_from_slice(&handshake.serialize_to_client());
        if self.send_raw(i, &packet) {
            return true;
        }
        self.disconnect(i, FORCE);
        false
    }

    /// `QueryUser.Receive`.
    fn receive(&mut self, i: usize) {
        if self.users[i].closed {
            return;
        }
        if self.users[i].disconnect {
            self.send_text(i, "Closing connection...", ClientContentType::QueryMessage);
            self.disconnect(
                i,
                Disconnect {
                    server_shutdown: false,
                    force: false,
                },
            );
            return;
        }
        if !self.receive_internal(i) {
            self.disconnect(i, FORCE);
        }
    }

    /// Reads what the socket has, up to the end of the current packet. False when the peer
    /// closed the connection or the read failed.
    fn fill(&mut self, i: usize, wanted: usize) -> bool {
        let user = &mut self.users[i];
        while user.pending.len() < wanted {
            let mut chunk = vec![0u8; wanted - user.pending.len()];
            match user.stream.read(&mut chunk) {
                Ok(0) => return false,
                Ok(n) => user.pending.extend_from_slice(&chunk[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return false,
            }
        }
        true
    }

    /// `QueryUser.ReceiveInternal`: handles at most one packet per pass, like the C#.
    fn receive_internal(&mut self, i: usize) -> bool {
        // QueryUser.Connected: the client must send something within the timeout.
        if self.users[i].last_rx.elapsed() >= Duration::from_millis(u64::from(self.timeout)) {
            return false;
        }
        let remote = self.users[i].remote;
        if self.users[i].length_to_read == 0 {
            if !self.fill(i, 2) {
                return false;
            }
            let user = &mut self.users[i];
            if user.pending.len() < 2 {
                return true;
            }
            user.length_to_read = u16::from_be_bytes([user.pending[0], user.pending[1]]);
            user.pending.drain(..2);
            if user.length_to_read > self.buffer_length {
                self.logger.log(
                    &format!("Query connection from {remote} disconnected (packet too large, limit set in gameplay config)."),
                    ConsoleColor::Gray,
                );
                let text = format!(
                    "Query input can't exceed {} bytes (limit set in config).",
                    self.buffer_length
                );
                self.send_text(i, &text, ClientContentType::QueryMessage);
                return false;
            }
        }
        let length = usize::from(self.users[i].length_to_read);
        if !self.fill(i, length) {
            return false;
        }
        let user = &mut self.users[i];
        if user.pending.len() < length {
            return true;
        }
        let packet: Vec<u8> = user.pending.drain(..length).collect();
        user.length_to_read = 0;
        user.last_rx = Instant::now();
        let authenticated = user.authenticated;

        let plain = match sl_crypto::aes::decrypt(&packet, &self.key) {
            Ok(plain) => plain,
            Err(e) => {
                if authenticated {
                    self.logger.log(
                        &format!(
                            "Query connection from {remote} disconnected (can't decrypt data): {e}"
                        ),
                        ConsoleColor::Gray,
                    );
                    self.server_log(format!("Query message from {remote} can't be decrypted"));
                } else {
                    self.logger.log(
                        &format!("Query connection from {remote} disconnected (can't decrypt handshake, likely invalid password was used)): {e}"),
                        ConsoleColor::Gray,
                    );
                    self.server_log(format!(
                        "Query handshake from {remote} can't be decrypted (likely invalid password was used)."
                    ));
                }
                self.send_text(i, "Decryption failed!", ClientContentType::QueryMessage);
                return false;
            }
        };
        if authenticated {
            self.handle_message(i, &plain)
        } else {
            self.handle_handshake(i, &plain)
        }
    }

    /// `QueryUser.HandleMessage`.
    fn handle_message(&mut self, i: usize, plain: &[u8]) -> bool {
        let remote = self.users[i].remote;
        let Some(message) = QueryMessage::deserialize(plain) else {
            self.logger.log(
                &format!(
                    "An exception occured when processing query client {remote}: message too short"
                ),
                ConsoleColor::Gray,
            );
            return false;
        };
        let last = self.users[i].rx_counter;
        self.users[i].rx_counter = last.wrapping_add(1);
        if !message.validate(last, unix_now(), self.maximum_time_difference) {
            self.logger.log(
                &format!("Query message from {remote} failed validation - invalid time, timezone (on server or client) or a reply attack."),
                ConsoleColor::Gray,
            );
            self.server_log(format!(
                "Query message from {remote} failed validation (invalid timestamp)."
            ));
            self.send_text(
                i,
                "Message failed validation!",
                ClientContentType::QueryMessage,
            );
            return false;
        }
        if message.content_type == SERVER_CONTENT_COMMAND {
            // A stalled game loop must not grow the queue without bound: over the limit the
            // client is told and disconnected, as a full server refuses new clients.
            if self.pending_events >= MAX_PENDING_EVENTS {
                self.logger.log(
                    &format!(
                        "Query connection from {remote} disconnected (the server is not processing commands)."
                    ),
                    ConsoleColor::Yellow,
                );
                self.send_text(
                    i,
                    "The server is not processing query commands.",
                    ClientContentType::QueryMessage,
                );
                return false;
            }
            let user = &self.users[i];
            if self
                .events
                .send(QueryEvent::Command(QueryCommand {
                    client: user.id,
                    command: String::from_utf8_lossy(&message.payload).into_owned(),
                    sender_id: user.sender_id.clone(),
                    permissions: user.permissions,
                    kick_power: user.kick_power,
                    generation: self.generation,
                    flags: user.flags,
                }))
                .is_ok()
            {
                self.pending_events += 1;
            }
        } else {
            self.send_text(
                i,
                "Unknown query message content type!",
                ClientContentType::CommandException,
            );
        }
        true
    }

    /// `QueryUser.HandleHandshake`.
    fn handle_handshake(&mut self, i: usize, plain: &[u8]) -> bool {
        let remote = self.users[i].remote;
        let Some(handshake) = Handshake::deserialize_from_client(plain) else {
            self.logger.log(
                &format!(
                    "An exception occured when processing query client {remote}: invalid handshake"
                ),
                ConsoleColor::Gray,
            );
            return false;
        };
        if !timestamp_valid(
            handshake.timestamp,
            unix_now(),
            self.maximum_time_difference,
        ) {
            self.logger.log(
                &format!("Query handshake from {remote} failed validation - invalid time or timezone (on server or client)."),
                ConsoleColor::Gray,
            );
            self.server_log(format!(
                "Query client {remote} failed authentication (invalid timestamp)."
            ));
            self.send_text(
                i,
                "Message failed validation - invalid timestamp!",
                ClientContentType::QueryMessage,
            );
            return false;
        }
        if handshake.auth_challenge != self.users[i].challenge {
            self.logger.log(
                &format!(
                    "Query handshake from {remote} failed validation - invalid auth challenge."
                ),
                ConsoleColor::Gray,
            );
            self.server_log(format!(
                "Query client {remote} failed authentication (invalid auth challenge)."
            ));
            self.send_text(
                i,
                "Message failed validation - invalid auth challenge!",
                ClientContentType::QueryMessage,
            );
            return false;
        }
        let success = format!("Query client {remote} has successfully authenticated.");
        self.logger.log(&success, ConsoleColor::Gray);
        self.server_log(success);

        let user = &mut self.users[i];
        user.authenticated = true;
        user.client_max_size = handshake.max_packet_size;
        user.requested_permissions = handshake.permissions;
        user.requested_kick_power = handshake.kick_power;
        user.permissions = self.permissions & handshake.permissions;
        user.kick_power = self.kick_power.min(handshake.kick_power);
        if let Some(name) = &handshake.username {
            user.sender_id = format!("{name} ({remote})");
        }
        user.flags = handshake.flags;
        let granted = user.permissions;
        // PermissionsHandler.IsPermitted: any of the bits.
        let permitted = |flag: u64| granted & flag != 0;
        self.send_text(
            i,
            "Authentication successful!",
            ClientContentType::QueryMessage,
        );
        if handshake
            .flags
            .contains(ClientFlags::SUBSCRIBE_SERVER_CONSOLE)
        {
            if permitted(permissions::SERVER_LOG_LIVE_FEED)
                && permitted(permissions::SERVER_CONSOLE_COMMANDS)
            {
                self.subscriptions
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .add(self.users[i].id, false);
                self.send_text(
                    i,
                    "You have been subscribed to server console output.",
                    ClientContentType::QueryMessage,
                );
            } else {
                self.send_text(
                    i,
                    "You don't have permissions to subscribe to server console output!",
                    ClientContentType::QueryMessage,
                );
            }
        }
        if handshake.flags.contains(ClientFlags::SUBSCRIBE_SERVER_LOGS) {
            if permitted(permissions::SERVER_LOG_LIVE_FEED) {
                self.subscriptions
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .add(self.users[i].id, true);
                self.send_text(
                    i,
                    "You have been subscribed to live server logs.",
                    ClientContentType::QueryMessage,
                );
            } else {
                self.send_text(
                    i,
                    "You don't have permissions to subscribe to live server logs!",
                    ClientContentType::QueryMessage,
                );
            }
        }
        true
    }

    fn server_log(&mut self, text: String) {
        // Log lines share the bounded queue; over the limit the line is dropped (the
        // console already logged the event itself).
        if self.pending_events >= MAX_PENDING_EVENTS {
            return;
        }
        if self.events.send(QueryEvent::ServerLog(text)).is_ok() {
            self.pending_events += 1;
        }
    }

    /// `QueryUser.Send(string, ...)`: whitespace-only text is not sent.
    fn send_text(&mut self, i: usize, text: &str, content_type: ClientContentType) {
        if text.trim().is_empty() {
            return;
        }
        self.send_bytes(i, text.as_bytes(), content_type);
    }

    /// `QueryUser.Send(byte[], ...)`: raw before authentication, a `QueryMessage` after.
    fn send_bytes(&mut self, i: usize, payload: &[u8], content_type: ClientContentType) {
        if payload.is_empty() {
            return;
        }
        if !self.users[i].authenticated {
            self.send_raw(i, payload);
            return;
        }
        let user = &mut self.users[i];
        user.tx_counter = user.tx_counter.wrapping_add(1);
        let message = QueryMessage {
            sequential_number: user.tx_counter,
            timestamp: unix_now(),
            content_type: content_type as u8,
            payload: payload.to_vec(),
        };
        let packet = encrypt_packet(&message.serialize(), &self.key);
        if packet.len() > usize::from(user.client_max_size) {
            let remote = user.remote;
            let max = user.client_max_size;
            user.tx_counter = user.tx_counter.wrapping_sub(1);
            self.logger.log(
                &format!(
                    "Query message to {remote} exceeds client's max size ({} > {max}).",
                    packet.len()
                ),
                ConsoleColor::Yellow,
            );
            return;
        }
        if !self.send_raw(i, &packet) {
            let user = &mut self.users[i];
            user.tx_counter = user.tx_counter.wrapping_sub(1);
            user.disconnect = true;
        }
    }

    /// `QueryUser.SendRaw`: writes the bytes as they are.
    fn send_raw(&mut self, i: usize, data: &[u8]) -> bool {
        let user = &mut self.users[i];
        if user.closed {
            return false;
        }
        match write_with_timeout(&mut user.stream, data) {
            Ok(()) => true,
            Err(e) => {
                let remote = user.remote;
                self.logger.log(
                    &format!("Can't send query response (byte[]) to {remote}: {e}"),
                    ConsoleColor::Gray,
                );
                false
            }
        }
    }

    /// `QueryUser.DisconnectInternal` + `Dispose`. The user is removed after the pass.
    fn disconnect(&mut self, i: usize, how: Disconnect) {
        if self.users[i].closed {
            return;
        }
        if how.force {
            let _ = socket2::SockRef::from(&self.users[i].stream).set_linger(Some(Duration::ZERO));
        }
        if how.server_shutdown {
            self.send_text(
                i,
                "Server is shutting down...",
                ClientContentType::QueryMessage,
            );
        }
        let id = self.users[i].id;
        let user = &mut self.users[i];
        let _ = user.stream.shutdown(std::net::Shutdown::Both);
        user.closed = true;
        // `QueryUser.Dispose` removes the same output entries the handshake added. The
        // gameplay side shares this map, so a stale query can never keep receiving feeds.
        self.subscriptions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove_all(id);
    }
}

/// The client side of the protocol, for the loopback tests.
#[cfg(test)]
mod client {
    use super::*;

    /// A minimal query client (what LocalAdmin's or a bot's query client does).
    pub struct QueryClient {
        stream: TcpStream,
        key: [u8; 32],
        tx_counter: u32,
        pub server_handshake: Handshake,
    }

    impl QueryClient {
        /// Connects, reads the server handshake and sends ours.
        pub fn connect(
            addr: SocketAddr,
            password: &str,
            flags: ClientFlags,
            restrict: Option<(u64, u8)>,
            username: Option<&str>,
        ) -> io::Result<Self> {
            let mut stream = TcpStream::connect(addr)?;
            stream.set_read_timeout(Some(Duration::from_secs(5)))?;
            let mut length = [0u8; 2];
            stream.read_exact(&mut length)?;
            let mut body = vec![0u8; usize::from(u16::from_be_bytes(length))];
            stream.read_exact(&mut body)?;
            if body.len() != HANDSHAKE_SIZE_TO_CLIENT {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let server_handshake = Handshake {
                max_packet_size: u16::from_be_bytes([body[0], body[1]]),
                timestamp: i64::from_be_bytes(body[2..10].try_into().expect("8 bytes")),
                auth_challenge: body[10..34].try_into().expect("24 bytes"),
                server_timeout_threshold: u16::from_be_bytes([body[34], body[35]]),
                flags: ClientFlags::NONE,
                permissions: u64::MAX,
                kick_power: u8::MAX,
                username: None,
            };
            let mut flags = flags;
            if restrict.is_some() {
                flags = flags | ClientFlags::RESTRICT_PERMISSIONS;
            }
            if username.is_some() {
                flags = flags | ClientFlags::SPECIFY_LOG_USERNAME;
            }
            let (permissions, kick_power) = restrict.unwrap_or((u64::MAX, u8::MAX));
            let ours = Handshake {
                max_packet_size: u16::MAX,
                timestamp: unix_now(),
                auth_challenge: server_handshake.auth_challenge,
                server_timeout_threshold: 0,
                flags,
                permissions,
                kick_power,
                username: username.map(str::to_owned),
            };
            let key = password_key(password);
            stream.write_all(&encrypt_packet(&ours.serialize_to_server(), &key))?;
            Ok(Self {
                stream,
                key,
                tx_counter: 0,
                server_handshake,
            })
        }

        /// Sends a command line.
        pub fn send_command(&mut self, command: &str) -> io::Result<()> {
            self.tx_counter += 1;
            let message = QueryMessage {
                sequential_number: self.tx_counter,
                timestamp: unix_now(),
                content_type: SERVER_CONTENT_COMMAND,
                payload: command.as_bytes().to_vec(),
            };
            self.stream
                .write_all(&encrypt_packet(&message.serialize(), &self.key))
        }

        /// Reads one encrypted message.
        pub fn read_message(&mut self) -> io::Result<QueryMessage> {
            let mut length = [0u8; 2];
            self.stream.read_exact(&mut length)?;
            let mut body = vec![0u8; usize::from(u16::from_be_bytes(length))];
            self.stream.read_exact(&mut body)?;
            let plain = sl_crypto::aes::decrypt(&body, &self.key)
                .map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?;
            QueryMessage::deserialize(&plain).ok_or_else(|| io::ErrorKind::InvalidData.into())
        }

        /// Our side of the connection, which is the server's remote endpoint.
        pub fn local_addr(&self) -> SocketAddr {
            self.stream.local_addr().expect("connected")
        }

        /// Makes the next message reuse the last sequence number.
        pub fn rewind_sequence(&mut self) {
            self.tx_counter -= 1;
        }

        /// Shortens reads so a test can assert that no feed line arrived.
        pub fn set_read_timeout(&self, timeout: Duration) -> io::Result<()> {
            self.stream.set_read_timeout(Some(timeout))
        }

        /// Reads raw bytes (the unauthenticated replies have no framing).
        pub fn read_raw(&mut self, len: usize) -> io::Result<Vec<u8>> {
            let mut out = vec![0u8; len];
            self.stream.read_exact(&mut out)?;
            Ok(out)
        }
    }

    /// Message text keyed by content type, for assertions.
    pub fn text_of(message: &QueryMessage) -> (u8, String) {
        (
            message.content_type,
            String::from_utf8_lossy(&message.payload).into_owned(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::client::{QueryClient, text_of};
    use super::*;

    const PASSWORD: &str = "correct horse";

    #[test]
    fn feed_subscriptions_are_one_state_per_client() {
        let mut feeds = FeedSubscriptions::default();
        let id = QueryClientId(7);
        assert!(feeds.add(id, false));
        assert!(!feeds.add(id, false));
        assert!(feeds.since(id, false).is_some());
        assert!(feeds.since(id, true).is_none());
        assert!(!feeds.remove(id, true));
        assert!(feeds.remove(id, false));
        assert!(feeds.add(id, true));
        assert!(feeds.remove_all(id));
        assert!(feeds.since(id, true).is_none());
        assert!(feeds.since(id, false).is_none());
    }

    #[test]
    fn feed_queue_drops_new_lines_when_full() {
        let (sender, receiver) = mpsc::sync_channel(1);
        let dropped = AtomicUsize::new(0);
        enqueue_feed(
            &sender,
            &dropped,
            FeedMessage::new(FeedKind::LiveLog, "first"),
        );
        enqueue_feed(
            &sender,
            &dropped,
            FeedMessage::new(FeedKind::LiveLog, "second"),
        );
        assert_eq!(dropped.load(Ordering::Relaxed), 1);
        assert!(matches!(receiver.try_recv(), Ok(message) if message.text == "first"));
        assert!(receiver.try_recv().is_err());
    }

    #[test]
    fn handshake_to_client_bytes() {
        let handshake = Handshake {
            max_packet_size: 4096,
            timestamp: 0x0102_0304_0506_0708,
            auth_challenge: [0xAA; CHALLENGE_LENGTH],
            server_timeout_threshold: 10000,
            flags: ClientFlags::NONE,
            permissions: u64::MAX,
            kick_power: u8::MAX,
            username: None,
        };
        let mut expected = vec![0x10, 0x00, 1, 2, 3, 4, 5, 6, 7, 8];
        expected.extend([0xAA; CHALLENGE_LENGTH]);
        expected.extend([0x27, 0x10]);
        assert_eq!(handshake.serialize_to_client().to_vec(), expected);
    }

    #[test]
    fn handshake_from_client_layouts() {
        let mut plain = vec![0xFF, 0xFF, 0, 0, 0, 0, 0, 0, 0, 9];
        plain.extend([7u8; CHALLENGE_LENGTH]);
        // RestrictPermissions | SpecifyLogUsername | SubscribeServerConsole.
        plain.push(0x32);
        plain.extend([0, 0, 0, 0, 0, 1, 0, 0]);
        plain.push(10);
        plain.extend(b"admin");
        let handshake = Handshake::deserialize_from_client(&plain).unwrap();
        assert_eq!(handshake.max_packet_size, u16::MAX);
        assert_eq!(handshake.timestamp, 9);
        assert_eq!(handshake.auth_challenge, [7; CHALLENGE_LENGTH]);
        assert!(
            handshake
                .flags
                .contains(ClientFlags::SUBSCRIBE_SERVER_CONSOLE)
        );
        assert_eq!(handshake.permissions, permissions::SERVER_CONSOLE_COMMANDS);
        assert_eq!(handshake.kick_power, 10);
        assert_eq!(handshake.username.as_deref(), Some("admin"));
        assert_eq!(handshake.serialize_to_server(), plain);

        // Without the optional parts the defaults apply.
        let mut minimal = plain[..34].to_vec();
        minimal.push(0);
        let handshake = Handshake::deserialize_from_client(&minimal).unwrap();
        assert_eq!(handshake.permissions, u64::MAX);
        assert_eq!(handshake.kick_power, u8::MAX);
        assert_eq!(handshake.username, None);
        // Too short, truncated permissions, blank username: the C# throws.
        assert!(Handshake::deserialize_from_client(&plain[..34]).is_none());
        assert!(Handshake::deserialize_from_client(&plain[..40]).is_none());
        let mut blank = minimal.clone();
        blank[34] = ClientFlags::SPECIFY_LOG_USERNAME.0;
        blank.extend(b"  ");
        assert!(Handshake::deserialize_from_client(&blank).is_none());
    }

    #[test]
    fn message_bytes_and_validation() {
        let message = QueryMessage {
            sequential_number: 1,
            timestamp: 1000,
            content_type: ClientContentType::QueryMessage as u8,
            payload: b"ok".to_vec(),
        };
        assert_eq!(
            message.serialize(),
            vec![0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0x03, 0xE8, 2, b'o', b'k']
        );
        assert_eq!(
            QueryMessage::deserialize(&message.serialize()),
            Some(message.clone())
        );
        assert!(QueryMessage::deserialize(&[0; 12]).is_none());
        assert!(message.validate(0, 1120, 120));
        assert!(!message.validate(0, 1121, 120));
        assert!(!message.validate(1, 1000, 120));
        let extreme = QueryMessage {
            timestamp: i64::MIN,
            ..message
        };
        assert!(!extreme.validate(0, 1000, 120));
    }

    #[test]
    fn ra_response_bytes() {
        assert_eq!(
            serialize_ra_response("hi", true, true, "X"),
            vec![3, 0, 0, 0, 2, b'h', b'i', b'X']
        );
        assert_eq!(
            serialize_ra_response("", false, false, ""),
            vec![0, 0, 0, 0, 0]
        );
    }

    #[test]
    fn packets_are_aes_gcm_under_the_password_hash() {
        let key = password_key(PASSWORD);
        let packet = encrypt_packet(b"abc", &key);
        let length = usize::from(u16::from_be_bytes([packet[0], packet[1]]));
        // nonce(32) + data + tag(16)
        assert_eq!(length, sl_crypto::aes::NONCE_SIZE + 3 + 16);
        assert_eq!(packet.len(), 2 + length);
        assert_eq!(sl_crypto::aes::decrypt(&packet[2..], &key).unwrap(), b"abc");
    }

    fn query_startup_fixture(enabled: bool) -> QuerySettings {
        QuerySettings {
            enabled,
            administrator_password: "offline-fixture-only".into(),
            port_shift: 2,
            bind_ip1: "127.0.0.1".into(),
            bind_ip2: "::1".into(),
            hardened_delegation: true,
            ..Default::default()
        }
    }

    #[test]
    fn query_startup_enabled_captures_the_hardened_latch_before_initialization() {
        let mut settings = query_startup_fixture(true);
        let plan = with_query_startup(7777, &settings, quiet_logger(), |plan, _| Some(plan))
            .expect("valid Query startup configuration");
        let expected = [
            "127.0.0.1:7779".parse::<SocketAddr>().unwrap(),
            "[::1]:7779".parse::<SocketAddr>().unwrap(),
        ];
        assert_eq!(plan.port, 7779);
        assert_eq!(
            plan.endpoints
                .iter()
                .map(|(addr, _, _)| *addr)
                .collect::<Vec<_>>(),
            expected,
        );

        settings.hardened_delegation = false;
        assert!(plan.hardened_delegation);
        let next = with_query_startup(7777, &settings, quiet_logger(), |plan, _| Some(plan))
            .expect("valid compatibility configuration");
        assert!(!next.hardened_delegation);
    }

    #[test]
    fn query_startup_disabled_hardening_does_not_invoke_initializer() {
        let mut settings = query_startup_fixture(false);
        let mut starts = 0;
        let disabled = with_query_startup(7777, &settings, quiet_logger(), |_, _| {
            starts += 1;
            Some(())
        });
        assert!(disabled.is_none());
        assert_eq!(starts, 0);

        // These same ordinary dependencies are valid once explicitly enabled.
        settings.enabled = true;
        let enabled = with_query_startup(7777, &settings, quiet_logger(), |plan, _| {
            starts += 1;
            assert!(plan.hardened_delegation);
            Some(())
        });
        assert_eq!(enabled, Some(()));
        assert_eq!(starts, 1);
    }

    fn settings(port_shift: i32) -> QuerySettings {
        QuerySettings {
            enabled: true,
            port_shift,
            administrator_password: PASSWORD.into(),
            bind_ip1: "127.0.0.1".into(),
            bind_ip2: String::new(),
            ..QuerySettings::default()
        }
    }

    fn quiet_logger() -> Logger {
        let logger = Logger::stdout();
        logger.set_stdout_echo(false);
        logger
    }

    /// A free port, bound once to learn its number and released before the query server binds
    /// it again. Another test can take the port in that window, so retry with a fresh one
    /// instead of failing the suite under load.
    fn start_on_free_port(settings: &QuerySettings) -> QueryServer {
        for _ in 0..20 {
            let free = TcpListener::bind("127.0.0.1:0").unwrap();
            let port = free.local_addr().unwrap().port();
            drop(free);
            if let Some(server) = QueryServer::start(port, settings, quiet_logger()) {
                return server;
            }
        }
        panic!("query server starts");
    }

    fn start() -> QueryServer {
        start_on_free_port(&settings(0))
    }

    #[test]
    fn delayed_feed_entry_is_not_delivered_to_a_later_subscriber() {
        let server = start();
        let old_entry = FeedMessage::new(FeedKind::LiveLog, "before subscription");
        let mut client = QueryClient::connect(
            server.local_addrs()[0],
            PASSWORD,
            ClientFlags::SUBSCRIBE_SERVER_LOGS,
            None,
            None,
        )
        .unwrap();
        client.read_message().unwrap(); // authentication
        client.read_message().unwrap(); // subscription

        enqueue_feed(&server.feed, &server.dropped_feeds, old_entry);
        server.live_log("after subscription");
        assert_eq!(
            text_of(&client.read_message().unwrap()).1,
            "after subscription"
        );
        server.stop();
    }

    #[test]
    fn unsubscribe_removes_handshake_subscriptions_and_disconnect_clears_the_rest() {
        let server = start();
        let mut client = QueryClient::connect(
            server.local_addrs()[0],
            PASSWORD,
            ClientFlags::SUBSCRIBE_SERVER_CONSOLE | ClientFlags::SUBSCRIBE_SERVER_LOGS,
            None,
            None,
        )
        .unwrap();
        assert_eq!(
            text_of(&client.read_message().unwrap()).1,
            "Authentication successful!"
        );
        assert_eq!(
            text_of(&client.read_message().unwrap()).1,
            "You have been subscribed to server console output."
        );
        assert_eq!(
            text_of(&client.read_message().unwrap()).1,
            "You have been subscribed to live server logs."
        );

        client.send_command("x").unwrap();
        let command = wait_command(&server);
        {
            let subscriptions = server.feed_subscriptions();
            let feeds = subscriptions.lock().unwrap();
            assert!(feeds.since(command.client, false).is_some());
            assert!(feeds.since(command.client, true).is_some());
        }

        // `unsubscribe` changes the same entries the handshake added.
        assert!(
            server
                .feed_subscriptions()
                .lock()
                .unwrap()
                .remove(command.client, false)
        );
        server.console_feed("console feed after unsubscribe");
        client.set_read_timeout(Duration::from_millis(200)).unwrap();
        assert!(client.read_message().is_err());
        server.live_log("log feed still active");
        assert_eq!(
            text_of(&client.read_message().unwrap()).1,
            "log feed still active"
        );

        // DisconnectInternal/Dispose removes both dictionary entries in the original.
        drop(client);
        let deadline = Instant::now() + Duration::from_secs(5);
        while server
            .feed_subscriptions()
            .lock()
            .unwrap()
            .since(command.client, true)
            .is_some()
            && Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(5));
        }
        {
            let subscriptions = server.feed_subscriptions();
            let feeds = subscriptions.lock().unwrap();
            assert!(feeds.since(command.client, false).is_none());
            assert!(feeds.since(command.client, true).is_none());
        }
        server.stop();
    }

    fn wait_command(server: &QueryServer) -> QueryCommand {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            for event in server.poll() {
                if let QueryEvent::Command(command) = event {
                    return command;
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("no command arrived");
    }

    #[test]
    fn refuses_bad_settings() {
        let logger = quiet_logger();
        let mut s = settings(0);
        s.enabled = false;
        assert!(QueryServer::start(7777, &s, logger.clone()).is_none());
        let mut s = settings(0);
        s.administrator_password = "short".into();
        assert!(QueryServer::start(7777, &s, logger.clone()).is_none());
        let mut s = settings(0);
        s.rx_buffer_size = 3071;
        assert!(QueryServer::start(7777, &s, logger.clone()).is_none());
        assert!(QueryServer::start(1, &settings(-1), logger.clone()).is_none());
        let mut s = settings(0);
        s.bind_ip1 = "not an ip".into();
        assert!(QueryServer::start(7777, &s, logger).is_none());
    }

    #[test]
    fn handshake_and_command_round_trip() {
        let server = start();
        let addr = server.local_addrs()[0];
        let granted = permissions::SERVER_CONSOLE_COMMANDS | permissions::SERVER_LOG_LIVE_FEED | 1;
        let mut client = QueryClient::connect(
            addr,
            PASSWORD,
            ClientFlags::SUBSCRIBE_SERVER_CONSOLE,
            Some((granted, 5)),
            Some("bot"),
        )
        .unwrap();
        assert_eq!(client.server_handshake.max_packet_size, 4096);
        assert_eq!(client.server_handshake.server_timeout_threshold, 10000);

        let welcome = client.read_message().unwrap();
        assert_eq!(welcome.sequential_number, 1);
        assert_eq!(
            text_of(&welcome),
            (
                ClientContentType::QueryMessage as u8,
                "Authentication successful!".into()
            )
        );
        let subscribed = client.read_message().unwrap();
        assert_eq!(subscribed.sequential_number, 2);
        assert_eq!(
            text_of(&subscribed).1,
            "You have been subscribed to server console output."
        );

        client.send_command("players").unwrap();
        let command = wait_command(&server);
        assert_eq!(command.command, "players");
        assert_eq!(command.sender_id, format!("bot ({})", client.local_addr()));
        assert_eq!(command.permissions, granted);
        assert_eq!(command.kick_power, 5);
        assert!(!command.full_permissions());

        server.print(command.client, "printed");
        server.respond(command.client, "done", true);
        server.respond(command.client, "failed", false);
        (server.console_output())("console line", ConsoleColor::Green);
        let replies: Vec<_> = (0..4)
            .map(|_| text_of(&client.read_message().unwrap()))
            .collect();
        assert_eq!(
            replies,
            [
                (ClientContentType::ConsoleString as u8, "printed".into()),
                (
                    ClientContentType::RemoteAdminPlaintextResponse as u8,
                    "done".into()
                ),
                (
                    ClientContentType::RemoteAdminUnsuccessfulPlaintextResponse as u8,
                    "failed".into()
                ),
                (
                    ClientContentType::ConsoleString as u8,
                    "console line".into()
                ),
            ]
        );

        assert_eq!(server.clients(), std::slice::from_ref(&command.sender_id));
        assert_eq!(
            query_command(Some(&server), &[]),
            (
                true,
                format!("Connected query clients:\n - {}\n", command.sender_id)
            )
        );
        assert_eq!(
            query_command(Some(&server), &["nope"]),
            (
                false,
                "Unknown subcommand.\nUsage: query [kickall (optional)] .".to_owned()
            )
        );
        assert_eq!(
            query_command(None, &[]).1,
            "Query server is not initialized."
        );

        // kickall: "Closing connection..." then a normal close.
        assert!(query_command(Some(&server), &["KA"]).0);
        let closing = client.read_message().unwrap();
        assert_eq!(text_of(&closing).1, "Closing connection...");
        server.stop();
    }

    /// A config reload must revoke rights from already-connected clients: a queued or
    /// later command must never carry the pre-reload snapshot once the global mask was
    /// narrowed (the game loop revalidates before executing; the worker applies the new
    /// mask to live users so freshly received commands already carry the narrowed rights).
    #[test]
    fn reload_revokes_permissions_of_live_clients() {
        let server = start();
        let addr = server.local_addrs()[0];
        let granted = permissions::SERVER_CONSOLE_COMMANDS | permissions::SERVER_LOG_LIVE_FEED | 1;
        let mut client = QueryClient::connect(
            addr,
            PASSWORD,
            ClientFlags::NONE,
            Some((granted, 5)),
            Some("bot"),
        )
        .unwrap();
        client.read_message().unwrap(); // authentication successful

        client.send_command("first").unwrap();
        let first = wait_command(&server);
        assert_eq!(first.permissions, granted);
        assert_eq!(first.kick_power, 5);

        // Narrow the global mask: keep only bit 1, kick power 2.
        let mut revoked = settings(0);
        revoked.permissions = 1;
        revoked.extended_permissions = true;
        revoked.kick_power = 2;
        server.reload_config(&revoked);
        // Poll the revalidation result instead of sleeping a fixed subject to worker
        // scheduling: the snapshot clears fail-closed on reload and is republished by
        // the worker on its next pass with the narrowed mask.
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match server.validate_command(&first) {
                Some(current) if current.permissions == 1 && current.kick_power == 2 => break,
                _ => {
                    assert!(
                        Instant::now() < deadline,
                        "reload was not applied by the worker"
                    );
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        }

        client.send_command("second").unwrap();
        let second = wait_command(&server);
        assert_eq!(second.permissions, 1);
        assert_eq!(second.kick_power, 2);
        server.stop();
    }

    /// A command accepted before a revocation must be revalidated to the client's
    /// current (narrowed) rights, and a disconnected client's queued command must be
    /// rejected outright instead of executing with its acceptance-time snapshot.
    #[test]
    fn validate_command_rejects_disconnected_and_revoked() {
        let server = start();
        let addr = server.local_addrs()[0];
        let granted = permissions::SERVER_CONSOLE_COMMANDS | permissions::SERVER_LOG_LIVE_FEED | 1;
        let mut client = QueryClient::connect(
            addr,
            PASSWORD,
            ClientFlags::NONE,
            Some((granted, 5)),
            Some("bot"),
        )
        .unwrap();
        client.read_message().unwrap(); // authentication successful

        client.send_command("queued").unwrap();
        let queued = wait_command(&server);
        assert_eq!(queued.permissions, granted);

        // Revoke down to bit 1 / kick 2: revalidation must narrow the queued command.
        let mut revoked = settings(0);
        revoked.permissions = 1;
        revoked.extended_permissions = true;
        revoked.kick_power = 2;
        server.reload_config(&revoked);
        let deadline = Instant::now() + Duration::from_secs(5);
        let narrowed = loop {
            match server.validate_command(&queued) {
                Some(current) if current.permissions == 1 && current.kick_power == 2 => {
                    break current;
                }
                _ if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                other => panic!("command was not narrowed after reload: {other:?}"),
            }
        };
        assert_eq!(narrowed.permissions, 1);
        assert_eq!(narrowed.kick_power, 2);

        // Disconnect: queued commands from the gone client must be rejected.
        drop(client);
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if server.validate_command(&queued).is_none() {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "client still validated after disconnect"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        server.stop();
    }

    #[test]
    fn metadata_and_suppressed_ra_replies() {
        let server = start();
        let addr = server.local_addrs()[0];
        let mut client = QueryClient::connect(
            addr,
            PASSWORD,
            ClientFlags::REMOTE_ADMIN_METADATA,
            None,
            None,
        )
        .unwrap();
        assert_eq!(
            text_of(&client.read_message().unwrap()).1,
            "Authentication successful!"
        );
        client.send_command("x").unwrap();
        let command = wait_command(&server);
        assert!(command.full_permissions());
        server.ra_reply(command.client, "ok", true, false, "OV");
        let reply = client.read_message().unwrap();
        assert_eq!(
            reply.content_type,
            ClientContentType::RemoteAdminSerializedResponse as u8
        );
        assert_eq!(
            reply.payload,
            serialize_ra_response("ok", true, false, "OV")
        );

        let mut quiet = QueryClient::connect(
            addr,
            PASSWORD,
            ClientFlags::SUPPRESS_RA_RESPONSES,
            None,
            None,
        )
        .unwrap();
        assert_eq!(
            text_of(&quiet.read_message().unwrap()).1,
            "Authentication successful!"
        );
        quiet.send_command("y").unwrap();
        let command = wait_command(&server);
        server.respond(command.client, "dropped", true);
        server.print(command.client, "kept");
        assert_eq!(text_of(&quiet.read_message().unwrap()).1, "kept");
    }

    #[test]
    fn wrong_password_gets_raw_decryption_failure() {
        let server = start();
        let addr = server.local_addrs()[0];
        let mut client =
            QueryClient::connect(addr, "wrong password", ClientFlags::NONE, None, None).unwrap();
        // Unauthenticated replies are raw UTF-8 without a length prefix.
        assert_eq!(client.read_raw(18).unwrap(), b"Decryption failed!");
        let expected = QueryEvent::ServerLog(format!(
            "Query handshake from {} can't be decrypted (likely invalid password was used).",
            client.local_addr()
        ));
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut events = Vec::new();
        while !events.contains(&expected) && Instant::now() < deadline {
            events.extend(server.poll());
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(events.contains(&expected));
    }

    #[test]
    fn replayed_sequence_number_is_rejected() {
        let server = start();
        let addr = server.local_addrs()[0];
        let mut client =
            QueryClient::connect(addr, PASSWORD, ClientFlags::NONE, None, None).unwrap();
        assert_eq!(
            text_of(&client.read_message().unwrap()).1,
            "Authentication successful!"
        );
        client.send_command("a").unwrap();
        assert_eq!(wait_command(&server).command, "a");
        client.rewind_sequence();
        client.send_command("b").unwrap();
        assert_eq!(
            text_of(&client.read_message().unwrap()).1,
            "Message failed validation!"
        );
    }

    #[test]
    fn full_server_answers_raw() {
        let mut s = settings(0);
        s.clients_limit = 0;
        let server = start_on_free_port(&s);
        let addr = server.local_addrs()[0];
        // The limit is clamped to 1: the first client gets in, the second does not.
        let _first = QueryClient::connect(addr, PASSWORD, ClientFlags::NONE, None, None).unwrap();
        let mut second = TcpStream::connect(addr).unwrap();
        second
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut text = [0u8; 21];
        second.read_exact(&mut text).unwrap();
        assert_eq!(&text, b"Query server is full.");
    }

    #[test]
    fn several_clients_run_commands_independently() {
        // A fixed loopback port: the bind-0-then-rebind trick races with other tests'
        // servers when the whole suite runs in parallel.
        let server = QueryServer::start(27811, &settings(0), quiet_logger()).unwrap();
        let addr = server.local_addrs()[0];
        let mut a =
            QueryClient::connect(addr, PASSWORD, ClientFlags::NONE, None, Some("alice")).unwrap();
        let mut b =
            QueryClient::connect(addr, PASSWORD, ClientFlags::NONE, None, Some("bob")).unwrap();
        assert_eq!(
            text_of(&a.read_message().unwrap()).1,
            "Authentication successful!"
        );
        assert_eq!(
            text_of(&b.read_message().unwrap()).1,
            "Authentication successful!"
        );
        a.send_command("players").unwrap();
        b.send_command("uptime").unwrap();
        // Both commands arrive; their order depends on the worker's pass.
        let mut commands = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(5);
        while commands.len() < 2 && Instant::now() < deadline {
            for event in server.poll() {
                if let QueryEvent::Command(command) = event {
                    commands.push(command);
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(commands.len(), 2, "commands: {commands:?}");
        commands.sort_by(|x, y| x.command.cmp(&y.command));
        assert_eq!(commands[0].command, "players");
        assert_eq!(commands[1].command, "uptime");
        let first = commands
            .iter()
            .find(|c| c.command == "players")
            .unwrap()
            .clone();
        let second = commands
            .iter()
            .find(|c| c.command == "uptime")
            .unwrap()
            .clone();
        assert!(first.sender_id.starts_with("alice ("));
        assert!(second.sender_id.starts_with("bob ("));
        assert_ne!(first.client, second.client);
        // Each reply reaches only its own client.
        server.respond(first.client, "for alice", true);
        server.respond(second.client, "for bob", true);
        assert_eq!(text_of(&a.read_message().unwrap()).1, "for alice");
        assert_eq!(text_of(&b.read_message().unwrap()).1, "for bob");
        assert_eq!(server.clients().len(), 2);
        // Disconnecting one leaves the other working.
        server.disconnect(first.client);
        assert_eq!(
            text_of(&a.read_message().unwrap()).1,
            "Closing connection..."
        );
        b.send_command("ping").unwrap();
        assert_eq!(wait_command(&server).command, "ping");
        server.stop();
    }

    #[test]
    fn oversized_packet_is_refused_before_decryption() {
        let server = start();
        let addr = server.local_addrs()[0];
        let mut stream = TcpStream::connect(addr).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        // Read the server handshake, then claim a packet larger than query_rx_buffer_size.
        let mut length = [0u8; 2];
        stream.read_exact(&mut length).unwrap();
        let mut body = vec![0u8; usize::from(u16::from_be_bytes(length))];
        stream.read_exact(&mut body).unwrap();
        let mut claim = (4096u16 + 1).to_be_bytes().to_vec();
        claim.extend([0u8; 8]);
        stream.write_all(&claim).unwrap();
        let text = b"Query input can't exceed 4096 bytes (limit set in config).";
        let mut got = vec![0u8; text.len()];
        stream.read_exact(&mut got).unwrap();
        assert_eq!(got, text);
        // The connection is closed afterwards (a force disconnect resets it on Windows).
        let mut end = [0u8; 1];
        match stream.read(&mut end) {
            Ok(0) => {}
            Err(e) if e.kind() == io::ErrorKind::ConnectionReset => {}
            other => panic!("expected a closed connection, got {other:?}"),
        }
        server.stop();
    }

    #[test]
    fn silent_client_is_dropped_after_the_timeout() {
        let free = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = free.local_addr().unwrap().port();
        drop(free);
        let mut s = settings(0);
        // The constructor clamps to 500 ms.
        s.timeout_ms = 100;
        let server = QueryServer::start(port, &s, quiet_logger()).unwrap();
        let addr = server.local_addrs()[0];
        let mut stream = TcpStream::connect(addr).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut length = [0u8; 2];
        stream.read_exact(&mut length).unwrap();
        let mut body = vec![0u8; usize::from(u16::from_be_bytes(length))];
        stream.read_exact(&mut body).unwrap();
        // No handshake: the server drops the connection after the timeout.
        let mut end = [0u8; 1];
        assert_eq!(stream.read(&mut end).unwrap(), 0);
        server.stop();
    }

    /// Round-2 review: `disconnect()` must take effect for revalidation synchronously,
    /// not at the worker's next publish (up to a pass + 15 ms later), during which a
    /// queued command from the disconnected client would still validate.
    #[test]
    fn disconnect_takes_effect_for_validation_immediately() {
        let server = start();
        let addr = server.local_addrs()[0];
        let mut client = QueryClient::connect(
            addr,
            PASSWORD,
            ClientFlags::NONE,
            Some((u64::MAX, u8::MAX)),
            Some("bot"),
        )
        .unwrap();
        client.read_message().unwrap();
        client.send_command("queued").unwrap();
        let queued = wait_command(&server);
        assert!(server.validate_command(&queued).is_some());

        server.disconnect(queued.client);
        assert!(
            server.validate_command(&queued).is_none(),
            "command of a disconnected client must not validate even briefly"
        );
        server.stop();
    }

    /// Round-2 review: a poisoned rights mutex must not freeze the pre-reload mask in
    /// place forever (fail-open). Reload must still clear/narrow after recovery.
    #[test]
    fn poisoned_rights_snapshot_still_revokes_on_reload() {
        let server = start();
        let addr = server.local_addrs()[0];
        let mut client = QueryClient::connect(
            addr,
            PASSWORD,
            ClientFlags::NONE,
            Some((permissions::SERVER_CONSOLE_COMMANDS | 1, 5)),
            Some("bot"),
        )
        .unwrap();
        client.read_message().unwrap();
        client.send_command("queued").unwrap();
        let queued = wait_command(&server);
        assert_eq!(queued.permissions, permissions::SERVER_CONSOLE_COMMANDS | 1);

        // Poison the snapshot mutex: panic while holding the guard.
        let rights = server.rights.clone();
        let _ = std::thread::spawn(move || {
            let _guard = rights.lock().unwrap();
            panic!("intentional poison for regression");
        })
        .join();

        let mut revoked = settings(0);
        revoked.permissions = 1;
        revoked.extended_permissions = true;
        revoked.kick_power = 2;
        server.reload_config(&revoked);
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match server.validate_command(&queued) {
                Some(current) if current.permissions == 1 && current.kick_power == 2 => break,
                None => break, // fail-closed rejection is also acceptable
                other => {
                    assert!(
                        Instant::now() < deadline,
                        "stale rights survived poisoned reload: {other:?}"
                    );
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        }
        server.stop();
    }

    /// Strict Vanilla (default mode): a reload must NOT change a live client's granted
    /// mask — rights stay fixed at handshake, exactly like the original
    /// (`QueryUser` rights are set once; `ReloadConfig` moves only the statics).
    /// Disconnect rejection must still apply in this mode.
    #[test]
    fn strict_vanilla_keeps_handshake_rights_across_reload_but_rejects_disconnected() {
        let server = start();
        let addr = server.local_addrs()[0];
        let granted = permissions::SERVER_CONSOLE_COMMANDS | permissions::SERVER_LOG_LIVE_FEED | 1;
        let mut client = QueryClient::connect(
            addr,
            PASSWORD,
            ClientFlags::NONE,
            Some((granted, 5)),
            Some("bot"),
        )
        .unwrap();
        client.read_message().unwrap();
        client.send_command("first").unwrap();
        let first = wait_command(&server);
        assert_eq!(first.permissions, granted);

        // Narrow the global mask to nothing. Strict Vanilla: the live client keeps
        // its handshake rights; only future handshakes see the new mask.
        let mut narrowed = settings(0);
        narrowed.permissions = 0;
        narrowed.kick_power = 0;
        assert!(!narrowed.extended_permissions);
        server.reload_config(&narrowed);

        client.send_command("second").unwrap();
        let second = wait_command(&server);
        assert_eq!(second.permissions, granted);
        assert_eq!(second.kick_power, 5);
        assert_eq!(
            server.validate_command(&first).map(|c| c.permissions),
            Some(granted)
        );

        // Disconnect rejection applies in Strict Vanilla too.
        server.disconnect(second.client);
        assert!(server.validate_command(&second).is_none());
        server.stop();
    }

    /// Round-2 diagnostic D6-F1: `disconnect_all` issued right after a reload (which
    /// cleared the snapshot) must not let the in-flight Reload republish the client:
    /// disconnect_all bumps the snapshot generation, gating the older Reload off.
    #[test]
    fn disconnect_all_after_reload_never_revalidates() {
        let server = start();
        let addr = server.local_addrs()[0];
        let mut client = QueryClient::connect(
            addr,
            PASSWORD,
            ClientFlags::NONE,
            Some((u64::MAX, u8::MAX)),
            Some("bot"),
        )
        .unwrap();
        client.read_message().unwrap();
        client.send_command("queued").unwrap();
        let queued = wait_command(&server);
        assert!(server.validate_command(&queued).is_some());

        server.reload_config(&settings(0));
        server.disconnect_all();
        let deadline = Instant::now() + Duration::from_millis(500);
        while Instant::now() < deadline {
            assert!(
                server.validate_command(&queued).is_none(),
                "command validated after disconnect_all in the reload window"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        server.stop();
    }

    /// Independent verification V4-F1: after `disconnect_all`, reconnected clients must
    /// be able to execute commands again without an intervening config reload (the
    /// worker adopts the disconnect_all generation instead of staying gated forever).
    #[test]
    fn reconnect_after_kickall_can_execute_again() {
        let server = start();
        let addr = server.local_addrs()[0];
        let mut first = QueryClient::connect(
            addr,
            PASSWORD,
            ClientFlags::NONE,
            Some((u64::MAX, u8::MAX)),
            Some("first"),
        )
        .unwrap();
        first.read_message().unwrap();
        server.disconnect_all();

        let mut second = QueryClient::connect(
            addr,
            PASSWORD,
            ClientFlags::NONE,
            Some((u64::MAX, u8::MAX)),
            Some("second"),
        )
        .unwrap();
        second.read_message().unwrap();
        second.send_command("after-kickall").unwrap();
        let command = wait_command(&server);
        assert_eq!(command.command, "after-kickall");
        // Publishing may lag one worker pass; poll briefly instead of assuming.
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if server.validate_command(&command).is_some() {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "reconnected client never validated after kickall"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        server.stop();
    }

    /// Round-2 review: revoking the feed bits by reload must stop live-log delivery to
    /// already-subscribed clients (subscriptions must not outlive the mask).
    #[test]
    fn reload_prunes_feed_subscriptions_of_revoked_clients() {
        let server = start();
        let addr = server.local_addrs()[0];
        let mut client = QueryClient::connect(
            addr,
            PASSWORD,
            ClientFlags::SUBSCRIBE_SERVER_LOGS,
            Some((permissions::SERVER_LOG_LIVE_FEED, 0)),
            Some("bot"),
        )
        .unwrap();
        client.read_message().unwrap(); // authentication
        client.read_message().unwrap(); // subscribed

        let mut revoked = settings(0);
        revoked.permissions = 0;
        revoked.extended_permissions = true;
        server.reload_config(&revoked);
        // Wait until the worker has applied the reload (snapshot republished).
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let still = server
                .rights
                .lock()
                .unwrap()
                .rights
                .values()
                .next()
                .copied();
            if still == Some((0, 0)) || Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        server.live_log("must not arrive after revocation");
        client.set_read_timeout(Duration::from_millis(500)).unwrap();
        match client.read_message() {
            Err(_) => {}
            Ok(message) => panic!(
                "revoked client received a feed line: {:?}",
                text_of(&message)
            ),
        }
        server.stop();
    }
}
