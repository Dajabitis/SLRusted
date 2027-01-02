//! Remote Admin on the server: `QueryProcessor`, `CommandProcessor`, `ServerRoles` and the
//! `RemoteAdmin.Communication` requests the client's admin panel sends.
//!
//! A query arrives on the player's encrypted channel (`EncryptedChannelManager`, RemoteAdmin
//! channel). `$<id> <data>` is a panel request (player list, player info, server status...);
//! anything else is a command line for the `RemoteAdminCommandHandler`. Replies travel back on
//! the same channel as a serialized `RemoteAdminResponse`. The server console runs the same
//! commands as `ServerConsoleSender`, which has every permission.

pub mod broadcast;
pub mod chat;
pub mod command;
pub mod commands;
pub mod comms;
pub mod detector;
pub mod password;
mod plugins;
pub mod reports;
pub mod roles;
pub mod sender;
pub mod targets;
pub mod text;

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use plugins::CommandType;
use sl_admin::AdminData;
use sl_auth::channel::Channel;
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer};
use sl_proto::Schema;

use crate::auth::Authentication;
use crate::doors::Doors;
use crate::players::Players;
use crate::session::Session;

pub use command::{CommandDef, Outcome, Registry};
pub use commands::{Entry, Handlers};
pub use roles::{AdminPlayer, ServerRoles};
pub use sender::{QuerySender, Sender};

/// `QueryProcessor.CommandDescriptionSyncMaxLength`.
pub const COMMAND_DESCRIPTION_SYNC_MAX_LENGTH: usize = 80;

/// The `ConsoleColor` of a server console line.
pub use sl_console::ConsoleColor as LogColor;

/// What a command asks of the server loop beyond the game state it changes directly.
#[derive(Debug, Default)]
pub struct Requests {
    /// Server console lines (`ServerConsole.AddLog`).
    pub logs: Vec<(String, LogColor)>,
    /// Commands for the Central Server and their arguments (`ServerConsole.EnterCommand`, `!`).
    pub central_commands: Vec<(String, String)>,
    /// Stop the server (`quit`, `ServerShutdown`).
    pub shutdown: bool,
    /// Restart the whole server at once (`AuthenticatorQuery.HandleAction("Restart")`).
    pub restart_server: bool,
    /// Restart the round (`roundrestart`, `RoundRestart.InitiateRoundRestart`).
    pub restart_round: bool,
    /// What happens once the current round ends (`ServerStatic.StopNextRound`).
    pub next_round: Option<NextRoundAction>,
    /// Re-read `config_remoteadmin.txt` and the ban/whitelist/reserved slot files.
    pub reload_admin_data: bool,
    /// Re-read the gameplay config too (`config reload`, `ConfigFile.ReloadGameConfigs`).
    pub reload_game_config: bool,
    /// `IdleMode.SetIdleMode`.
    pub idle: Option<bool>,
    /// `ServerStatic.ShutdownRedirectPort`.
    pub redirect_port: Option<u16>,
    /// `QueryServer.DisconnectAllClients` (`query kickall`).
    pub query_kick_all: bool,
    /// Explicit local operator request for the Central Server's reported IP.
    pub central_ip_lookup: bool,
    /// `QueryCommandSender.Disconnect` (`disconnect` from a query client).
    pub query_disconnect: Option<sl_console::QueryClientId>,
    /// `TranslationReader.Refresh` (`reloadtranslations`).
    pub reload_translations: bool,
    /// `ReferenceHub.OnPlayerAdded` for dummy hubs wakes `IdleMode`.
    pub dummy_hub_added: bool,
    /// `ReferenceHub.OnPlayerRemoved` for dummy hubs can enter `IdleMode`.
    pub dummy_hub_removed: bool,
    /// `ServerLogs.LiveLogOutput` for `RemoteAdmin.PlayerCommandSender` outputs.
    pub log_feed_players: HashSet<ConnectionId>,
    /// `ServerLogs.LiveLogOutput` contains the server console sender.
    pub log_feed_console: bool,
    /// `ServerConsole.ConsoleOutputs` for Remote Admin player outputs.
    pub console_feed_players: HashSet<ConnectionId>,
    /// The query feeds, shared with the query thread: handshake flags, `subscribe` and
    /// `unsubscribe` all change this map (and a disconnect removes its owner there).
    pub query_feeds: Arc<Mutex<sl_console::query::FeedSubscriptions>>,
}

/// Which `CommandHandler` runs the command (`HelpCommand` and `RefreshCommandsCommand` take
/// theirs in the constructor).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HandlerKind {
    #[default]
    RemoteAdmin,
    GameConsole,
    Client,
}

/// A permission a plugin told about.
#[derive(Clone, Debug)]
pub struct DeclaredPermission {
    pub name: String,
    pub plugin: String,
    pub about: String,
}

/// What commands report about the server process.
#[derive(Clone, Debug)]
pub struct ServerInfo {
    /// `Time.unscaledTime` at 0.
    pub started: std::time::Instant,
    /// `RoundRestart.UptimeRounds`.
    pub rounds: u32,
    /// `ServerStatic.ServerTickrate`.
    pub tickrate: u32,
    /// `1 / Time.smoothDeltaTime` of the game loop.
    pub tps: f64,
    pub port: u16,
    /// `SeedSynchronizer.Seed`.
    pub seed: i32,
    /// `PlayerAuthenticationManager.OnlineMode`.
    pub online: bool,
    /// Effective Central Server switches at process startup, not worker health.
    pub central_http_key_refresh: bool,
    pub central_http_listing: bool,
    /// `max_players`.
    pub max_players: u32,
    /// `server_name`.
    pub server_name: String,
    /// `enable_whitelist`.
    pub whitelist: bool,
    /// `IdleMode.IdleModeActive`.
    pub idle: bool,
    /// `StartupArgs.Args`.
    pub args: Vec<String>,
    /// `contact_email`.
    pub contact_email: String,
    /// `serverinfo_pastebin_id`.
    pub pastebin: String,
    /// `server_ip`: the address the server binds to.
    pub ip: String,
    /// `map_seed` as configured (-1: random every round).
    pub config_seed: i32,
    /// `ServerStatic.StopNextRound`.
    pub next_round: NextRoundAction,
    /// `ServerStatic.ShutdownRedirectPort`.
    pub redirect_port: u16,
    pub bans: BanSettings,
    /// The loaded `config_gameplay.txt` for `config value` (`None` without the file).
    pub gameplay_config: Option<std::sync::Arc<sl_admin::YamlConfig>>,
    /// Effective values and their sources for the principal gameplay settings.
    pub effective_gameplay: std::collections::HashMap<String, String>,
    /// `enable_query` and `query_port_shift` for `srvcfg`.
    pub query_enabled: bool,
    pub query_port_shift: i32,
    /// `TranslationReader`: the server's translation files (`None` when not loaded).
    pub translations: Option<std::sync::Arc<crate::translations::Translations>>,
    /// `EncryptedChannelManager.CryptographyDebug` (`enable_crypto_debug`): the `enkey`
    /// command is disabled unless this is set.
    pub crypto_debug: bool,
    /// The permissions plugins told about, for `perm permissions`.
    pub declared_permissions: Option<fn() -> Vec<DeclaredPermission>>,
    /// What the `rspark` command shows; `None` when it is turned off.
    pub rspark: Option<std::rc::Rc<std::cell::RefCell<sl_metrics::rspark::Rspark>>>,
}

/// The gameplay config keys `BanCommand` and `BanPlayer` read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BanSettings {
    /// `ip_banning`.
    pub ip_banning: bool,
    pub gban_ban_ip: bool,
    /// `broadcast_kicks`, `broadcast_kick_text`, `broadcast_kick_duration`.
    pub broadcast_kicks: bool,
    pub broadcast_kick_text: String,
    pub broadcast_kick_duration: u16,
    /// `broadcast_bans`, `broadcast_ban_text`, `broadcast_ban_duration`.
    pub broadcast_bans: bool,
    pub broadcast_ban_text: String,
    pub broadcast_ban_duration: u16,
    /// `ban_nickname_maxlength`.
    pub nickname_max_length: i32,
    /// `ban_nickname_trimunicode`.
    pub nickname_trim_unicode: bool,
}

impl Default for BanSettings {
    /// The `ConfigFile.ServerConfig` defaults the C# passes (`ip_banning` as in the config
    /// template).
    fn default() -> Self {
        Self {
            ip_banning: true,
            gban_ban_ip: false,
            broadcast_kicks: false,
            broadcast_kick_text: "%nick% has been kicked from this server.".to_owned(),
            broadcast_kick_duration: 5,
            broadcast_bans: true,
            broadcast_ban_text: "%nick% has been banned from this server.".to_owned(),
            broadcast_ban_duration: 5,
            nickname_max_length: 30,
            nickname_trim_unicode: true,
        }
    }
}

impl Default for ServerInfo {
    fn default() -> Self {
        Self {
            started: std::time::Instant::now(),
            rounds: 0,
            tickrate: 60,
            tps: 60.0,
            port: 7777,
            seed: 0,
            online: true,
            central_http_key_refresh: false,
            central_http_listing: false,
            max_players: 20,
            server_name: String::new(),
            whitelist: false,
            idle: false,
            args: Vec::new(),
            contact_email: String::new(),
            pastebin: String::new(),
            ip: String::new(),
            config_seed: -1,
            next_round: NextRoundAction::DoNothing,
            redirect_port: 0,
            bans: BanSettings::default(),
            gameplay_config: None,
            effective_gameplay: Default::default(),
            query_enabled: false,
            query_port_shift: 0,
            translations: None,
            crypto_debug: false,
            declared_permissions: None,
            rspark: None,
        }
    }
}

/// `ServerStatic.NextRoundAction`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NextRoundAction {
    #[default]
    DoNothing,
    Restart,
    Shutdown,
}

/// Everything a Remote Admin command may read or change: the server loop lends it for one
/// query.
pub struct Ctx<'a> {
    pub handlers: &'a Handlers,
    /// The handler of the command being run.
    pub handler: HandlerKind,
    /// The token actually typed by the sender. C# passes `ArraySegment` over the remaining
    /// arguments, but `arguments.Array[0]` still holds the invoked name or alias; responses that
    /// quote the command must use this token, not `CommandDef.name`.
    pub invoked_as: String,
    pub info: &'a ServerInfo,
    pub session: &'a mut Session,
    pub players: &'a mut Players,
    pub world: &'a mut World,
    pub server: &'a mut MirrorServer,
    pub doors: &'a mut Doors,
    pub auth: &'a mut Authentication,
    pub roles: &'a mut ServerRoles,
    pub data: &'a mut AdminData,
    /// `ReferenceHub.AllHubs` without the host: connected players in join order.
    pub join_order: &'a [ConnectionId],
    pub schema: &'a Schema,
    /// Mirror time.
    pub now: f64,
    pub utc: DateTime<Utc>,
    pub requests: &'a mut Requests,
    /// The running query server, for `QueryCommandSender` replies and the `query` command.
    /// `None` when the query server is disabled or not started.
    pub query: Option<&'a sl_console::QueryServer>,
}

impl Ctx<'_> {
    /// `ServerConsole.AddLog`.
    pub fn log(&mut self, text: impl Into<String>) {
        self.requests.logs.push((text.into(), LogColor::Gray));
    }

    pub fn log_color(&mut self, text: impl Into<String>, color: LogColor) {
        self.requests.logs.push((text.into(), color));
    }

    /// `CommandSender.RaReply`: the console prints the text; a player gets a
    /// `RemoteAdminResponse` on the Remote Admin channel; a query client gets it through the
    /// query server (which applies its SuppressRaResponses/RemoteAdminMetadata flags).
    pub fn reply(
        &mut self,
        sender: &Sender,
        text: &str,
        success: bool,
        log_to_console: bool,
        override_display: &str,
    ) {
        match sender {
            Sender::Console => self.log_color(
                text,
                if success {
                    LogColor::Green
                } else {
                    LogColor::Red
                },
            ),
            Sender::Player(conn) => {
                let response =
                    text::serialize_response(text, success, log_to_console, override_display);
                self.auth.send_channel(
                    self.server,
                    *conn,
                    Channel::RemoteAdmin,
                    &response,
                    self.now,
                );
            }
            Sender::Query(q) => {
                if let Some(query) = self.query {
                    query.ra_reply(q.client, text, success, log_to_console, override_display);
                }
            }
        }
    }

    /// `CommandSender.Print`: plain console output for the sender (query clients get a
    /// `ConsoleString`; the console logs; players have no Print channel in the game).
    pub fn print(&mut self, sender: &Sender, text: &str) {
        match sender {
            Sender::Console => self.log(text),
            Sender::Player(_) => {}
            Sender::Query(q) => {
                if let Some(query) = self.query {
                    query.print(q.client, text);
                }
            }
        }
    }

    /// `GameConsoleTransmission.SendToClient`.
    pub fn game_console(&mut self, conn: ConnectionId, text: &str, color: &str) {
        self.auth.console(self.server, conn, text, color, self.now);
    }

    /// A scope remains active even if its actor disappears. Failed identity or
    /// role lookup grants no authority instead of falling back to vanilla.
    fn hardened_delegation_rights(&self, sender: &Sender) -> Option<roles::DelegationRights> {
        let scope = self.roles.query_delegation()?;
        let Some(conn) = sender.conn() else {
            return Some(roles::DelegationRights::default());
        };
        let Some(role) = self
            .roles
            .get(conn)
            .filter(|_| self.players.get(conn).is_some())
        else {
            return Some(roles::DelegationRights::default());
        };
        Some(scope.current(
            conn,
            self.session.plugin_player_incarnation(conn),
            roles::DelegationRights {
                permissions: role.effective_permissions(),
                kick_power: role.kick_power(),
            },
        ))
    }

    fn accepts_delegated_sender(&self, sender: &Sender) -> bool {
        self.hardened_delegation_rights(sender)
            .is_none_or(|rights| rights.permissions != 0)
    }

    /// `CommandSender.Permissions`.
    pub fn permissions(&self, sender: &Sender) -> u64 {
        if let Some(rights) = self.hardened_delegation_rights(sender) {
            return rights.permissions;
        }
        match sender {
            Sender::Console => u64::MAX,
            Sender::Player(conn) => self
                .roles
                .get(*conn)
                .map_or(0, |p| p.effective_permissions()),
            Sender::Query(q) => q.permissions,
        }
    }

    /// `Misc.CheckPermission(sender, perm)`: the console has every permission.
    pub fn has_permission(&self, sender: &Sender, perm: u64) -> bool {
        (self.roles.query_delegation().is_none() && sender.full_permissions())
            || sl_admin::PermissionsHandler::is_permitted(self.permissions(sender), perm)
    }

    /// `Misc.CheckPermission(sender, perm, out response)`.
    pub fn check_permission(&self, sender: &Sender, perm: u64) -> Result<(), String> {
        if self.has_permission(sender, perm) {
            Ok(())
        } else {
            Err(format!(
                "You don't have permissions to execute this command.\nRequired permission: {}",
                text::permission_flags_name(perm)
            ))
        }
    }

    /// For a permission that only `perm` knows. Nobody else can use it in a player's name.
    pub fn check_named_permission(&self, sender: &Sender, name: &str) -> Result<(), String> {
        let given = self.roles.query_delegation().is_none()
            && match sender {
                _ if sender.full_permissions() => true,
                Sender::Player(conn) => self.data.perm.as_ref().is_some_and(|store| {
                    let (id, instead) = self.rank_holder(*conn);
                    store.ask(&self.player_nickname(*conn), name, |book| {
                        book.player(&id, instead.as_deref())
                    })
                }),
                _ => false,
            };
        if given {
            Ok(())
        } else {
            Err(format!(
                "You don't have permissions to execute this command.\nRequired permission: {name}"
            ))
        }
    }

    /// The user id `perm` knows a player by, and the rank that counts instead of theirs.
    pub(super) fn rank_holder(&self, conn: ConnectionId) -> (String, Option<String>) {
        let role = self.roles.get(conn);
        (
            self.auth.user_id(conn).unwrap_or_default().to_lowercase(),
            role.and_then(|role| role.instead().map(str::to_owned)),
        )
    }

    /// `Misc.CheckPermission(sender, perms[], out response)`: any one of them.
    pub fn check_any_permission(&self, sender: &Sender, perms: &[u64]) -> Result<(), String> {
        // PermissionsHandler.IsPermitted(perms, check[]): any bit of their union; an empty
        // list always passes. The console's permissions are ulong.MaxValue.
        let union = perms.iter().fold(0, |acc, p| acc | p);
        if perms.is_empty()
            || sl_admin::PermissionsHandler::is_permitted(self.permissions(sender), union)
        {
            Ok(())
        } else {
            Err(format!(
                "You don't have permissions to execute this command.\nYou need at least one of following permissions: {}",
                perms
                    .iter()
                    .map(|p| text::permission_flags_name(*p))
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        }
    }

    /// `CommandSender.KickPower`.
    pub fn kick_power(&self, sender: &Sender) -> u8 {
        if let Some(rights) = self.hardened_delegation_rights(sender) {
            return rights.kick_power;
        }
        match sender {
            Sender::Console => u8::MAX,
            Sender::Player(conn) => self.roles.get(*conn).map_or(0, |p| p.kick_power()),
            Sender::Query(q) => q.kick_power,
        }
    }

    /// `PlayerCommandSender.SenderId` / `ServerConsoleSender.SenderId`.
    pub fn sender_id(&self, sender: &Sender) -> String {
        match sender {
            Sender::Console => sender::CONSOLE_NAME.to_owned(),
            Sender::Player(conn) => self.auth.user_id(*conn).unwrap_or_default().to_owned(),
            Sender::Query(q) => q.sender_id.clone(),
        }
    }

    /// `CommandSender.Nickname`: `NicknameSync.MyNick`.
    pub fn nickname(&self, sender: &Sender) -> String {
        match sender {
            Sender::Console => sender::CONSOLE_NAME.to_owned(),
            Sender::Player(conn) => self.player_nickname(*conn),
            Sender::Query(q) => q.sender_id.clone(),
        }
    }

    /// `CommandSender.LogName`: `Nickname (UserId)` for players.
    pub fn log_name(&self, sender: &Sender) -> String {
        match sender {
            Sender::Console => sender::CONSOLE_NAME.to_owned(),
            Sender::Player(conn) => format!(
                "{} ({})",
                self.player_nickname(*conn),
                self.auth.user_id(*conn).unwrap_or_default()
            ),
            Sender::Query(q) => q.sender_id.clone(),
        }
    }

    /// `NicknameSync.MyNick` of a player.
    pub fn player_nickname(&self, conn: ConnectionId) -> String {
        self.session.nickname(conn).unwrap_or_default().to_owned()
    }

    /// `ReferenceHub.LoggedNameFromRefHub`: `Nickname (UserId)`.
    pub fn logged_name(&self, conn: ConnectionId) -> String {
        format!(
            "{} ({})",
            self.player_nickname(conn),
            self.auth.user_id(conn).unwrap_or_default()
        )
    }

    /// `ReferenceHub.PlayerId`.
    pub fn player_id(&self, conn: ConnectionId) -> Option<i32> {
        self.players.get(conn).map(|h| h.player_id)
    }

    /// `ReferenceHub.TryGetHub(playerId)` among connected players.
    pub fn by_player_id(&self, id: i32) -> Option<ConnectionId> {
        self.target_connections()
            .into_iter()
            .find(|c| self.player_id(*c) == Some(id))
    }

    /// `ReferenceHub.AllHubs` targets other than the dedicated-server host.
    pub fn target_connections(&self) -> Vec<ConnectionId> {
        self.session
            .player_order()
            .iter()
            .copied()
            .filter(|conn| self.players.get(*conn).is_some())
            .collect()
    }

    /// `ServerLogs.AddLog`.
    pub fn server_log(
        &mut self,
        module: sl_admin::logs::Module,
        text: &str,
        kind: sl_admin::logs::LogType,
    ) {
        self.data.logs.add(module, text, kind, self.utc);
    }
}

/// `IOutput.Print` on a subscribed player feed: one plain Remote Admin response per line.
/// Query clients get the same lines from the query thread's feed queue.
pub fn send_feed_line(
    log: bool,
    line: &str,
    requests: &Requests,
    auth: &mut Authentication,
    server: &mut MirrorServer,
    now: f64,
) {
    let players = if log {
        &requests.log_feed_players
    } else {
        &requests.console_feed_players
    };
    let response = text::serialize_response(line, true, true, "");
    for &conn in players {
        if server.is_ready(conn) {
            auth.send_channel(server, conn, Channel::RemoteAdmin, &response, now);
        }
    }
}

/// `QueryProcessor.ServerHandleCommandFromClient` and `CommandProcessor.ProcessQuery`: one
/// Remote Admin query from `sender`. Players need `ServerRoles.RemoteAdmin`.
pub fn process_query(ctx: &mut Ctx, sender: &Sender, query: &str) {
    if let Sender::Player(conn) = sender
        && !ctx.roles.get(*conn).is_some_and(|p| p.remote_admin)
    {
        return;
    }
    if let Some(rest) = query.strip_prefix('$') {
        let parts: Vec<&str> = rest.split(' ').collect();
        if parts.len() <= 1 {
            return;
        }
        let Ok(id) = parts[0].parse::<i32>() else {
            return;
        };
        comms::receive(ctx, sender, id, &parts[1..].join(" "));
        return;
    }
    execute_command(ctx, sender, query);
}

/// The `!` commands of `ServerConsole.EnterCommand`. The answer goes to the server log, also when
/// Remote Admin sent the command. False when the line is something else.
fn request_central_command(ctx: &mut Ctx, line: &str) -> bool {
    let Some(command) = line.strip_prefix('!') else {
        return false;
    };
    let (name, args) = command.split_once(' ').unwrap_or((command, ""));
    if name.is_empty() {
        return false;
    }
    let command = (name.to_ascii_lowercase(), args.trim().to_owned());
    ctx.requests.central_commands.push(command);
    true
}

/// `ServerConsole.EnterCommand(text, sender)` from `RconCommand`: the server console's own
/// parsing, but replies go to `sender` (`CommandSender.Print`, mirrored by the game console
/// channel for players) instead of the server log.
pub fn console_command_as(ctx: &mut Ctx, line: &str, sender: &Sender) {
    if !ctx.accepts_delegated_sender(sender) {
        return;
    }
    if request_central_command(ctx, line) {
        return;
    }
    let admin_chat = line.starts_with('@');
    if (line.starts_with('/') || admin_chat) && line.len() > 1 {
        if admin_chat {
            chat::process_admin_chat(ctx, sender, &line[1..]);
            return;
        }
        let query = line[1..].trim_start_matches('$');
        if query.is_empty() {
            print_to(ctx, sender, "Command cant be empty!", true);
            return;
        }
        process_query(ctx, sender, query);
        return;
    }
    ctx.handler = HandlerKind::GameConsole;
    let args = text::split_query(line.trim());
    let Some(first) = args.first() else {
        return;
    };
    let is_known = ctx.handlers.game_console.get(first).is_some();
    let Some(args) = ctx.command_allowed(sender, CommandType::Console, args, is_known) else {
        return;
    };
    let first = &args[0];
    ctx.invoked_as = first.clone();
    let Some(command) = ctx.handlers.game_console.get(first) else {
        let kind = match sender {
            Sender::Console => sl_plugin_api::command_sender::SERVER_CONSOLE,
            Sender::Player(_) => sl_plugin_api::command_sender::REMOTE_ADMIN,
            Sender::Query(_) => sl_plugin_api::command_sender::QUERY,
        };
        if let Some((success, response)) = plugin_command(ctx, sender, kind, first, &args[1..]) {
            let response = text::close_all_rich_text_tags(&response);
            let (success, response) =
                ctx.command_done(sender, CommandType::Console, &args, success, response);
            if !response.trim().is_empty() {
                print_to(ctx, sender, &response, success);
            }
            return;
        }
        print_to(
            ctx,
            sender,
            &format!("Command {first} does not exist!"),
            false,
        );
        return;
    };
    let rest: Vec<&str> = args[1..].iter().map(String::as_str).collect();
    let (success, response) = (command.run)(&rest, sender, ctx);
    let response = text::close_all_rich_text_tags(&response);
    let (success, response) =
        ctx.command_done(sender, CommandType::Console, &args, success, response);
    if !response.trim().is_empty() {
        print_to(ctx, sender, &response, success);
    }
}

/// `CommandSender.Print(text, color)`: the console logs the text, a player gets it on the
/// Remote Admin response channel (`PlayerCommandSender.Print` uses
/// `QueryProcessor.SendToClient`), a query client gets a `ConsoleString`.
fn print_to(ctx: &mut Ctx, sender: &Sender, text: &str, success: bool) {
    match sender {
        Sender::Console => ctx.log_color(
            text,
            if success {
                LogColor::Green
            } else {
                LogColor::Red
            },
        ),
        Sender::Player(_) => ctx.reply(sender, text, success, true, ""),
        Sender::Query(_) => ctx.print(sender, text),
    }
}

/// Offers a built-in command miss to plugin subscribers. Returns the plugin response
/// and whether it succeeded when a subscriber claimed the command. Runs synchronously on the
/// owner thread. A sticky claim executes without borrowing the event bus, so it may use the live
/// game through `Handlers::plugin_scope`; legacy handlers get none.
fn plugin_command(
    ctx: &mut Ctx,
    sender: &Sender,
    kind: i32,
    name: &str,
    args: &[String],
) -> Option<(bool, String)> {
    if !ctx
        .server
        .plugin_events()
        .has_handlers::<sl_plugin_api::PluginCommandAttempt>()
    {
        return None;
    }
    let (connection_id, player_incarnation) = match sender {
        Sender::Player(conn) => (Some(*conn), ctx.session.plugin_player_incarnation(*conn)),
        Sender::Console | Sender::Query(_) => (None, 0),
    };
    let permissions = ctx.permissions(sender);
    let make_attempt = |permission_query: bool| sl_plugin_api::PluginCommandAttempt {
        name: name.to_owned(),
        args: args.to_vec(),
        sender_kind: kind,
        connection_id,
        player_incarnation,
        permissions,
        permission_query,
        handled: false,
        response: None,
    };
    // Phase 1: a host can explicitly opt into a sticky claim. Legacy handlers
    // still use the original query and execute scans. Native owns all grants.
    use sl_plugin_api::PluginCommandQuery;
    let mut query = make_attempt(true);
    let route = ctx.server.plugin_events().query_plugin_command(&mut query);
    let required = match &route {
        PluginCommandQuery::NoClaim => return None,
        PluginCommandQuery::Refused(_) => {
            return Some((false, "Plugin command is unavailable.".to_owned()));
        }
        PluginCommandQuery::Legacy => query.response.as_deref().filter(|name| !name.is_empty()),
        PluginCommandQuery::Sticky(claim) => claim.permission(),
    };
    if let Some(required) = required {
        let valid_name = !required.is_empty()
            && required.len() <= 64
            && !required
                .chars()
                .any(|c| c.is_whitespace() || c.is_control());
        let bit = if valid_name {
            sl_admin::permissions::permission_value_ci(required).unwrap_or_else(|| {
                ctx.data
                    .permissions
                    .register_permission(required, false, false)
            })
        } else {
            0
        };
        if bit == 0 || !sl_admin::PermissionsHandler::is_permitted(permissions, bit) {
            // Dropping a sticky claim consumes its nonce without executing it.
            return Some((
                false,
                "You do not have permission to execute this command.".to_owned(),
            ));
        }
    }
    if let PluginCommandQuery::Sticky(claim) = route {
        // Never reselect another claimant after a stale or rejected completion.
        let mut claim = Some(claim);
        let mut result = None;
        let mut run = || result = claim.take().map(|claim| claim.execute());
        match &ctx.handlers.plugin_scope {
            Some(scope) => scope(ctx, &mut run),
            None => run(),
        }
        return Some(match result {
            Some(Ok(response)) => (true, response),
            Some(Err(sl_plugin_api::StickyCommandError::Failed(response))) => (false, response),
            Some(Err(_)) | None => (false, "Plugin command is unavailable.".into()),
        });
    }
    // Phase 2 for the unchanged legacy event route.
    let mut attempt = make_attempt(false);
    ctx.server
        .plugin_events()
        .dispatch_first(&mut attempt, |e| e.handled);
    attempt
        .handled
        .then(|| (true, attempt.response.unwrap_or_default()))
}

/// Plugin command names for help listings (empty when no subscriber claims any).
pub fn plugin_command_names(ctx: &mut Ctx) -> Vec<String> {
    if !ctx
        .server
        .plugin_events()
        .has_handlers::<sl_plugin_api::PluginCommandListRequest>()
    {
        return Vec::new();
    }
    let mut request = sl_plugin_api::PluginCommandListRequest::default();
    ctx.server.plugin_events().dispatch(&mut request);
    request.names
}

/// The command half of `CommandProcessor.ProcessQuery`; the console calls it directly.
/// Returns the response text (`null` for none).
pub fn execute_command(ctx: &mut Ctx, sender: &Sender, query: &str) -> Option<String> {
    if !ctx.accepts_delegated_sender(sender) {
        return None;
    }
    ctx.handler = HandlerKind::RemoteAdmin;
    // Split(' ', 512, RemoveEmptyEntries): the 512th piece keeps the rest of the line.
    let args = text::split_query(query.trim());
    let Some(first) = args.first() else {
        // array2[0] throws on an empty query outside the try block.
        return None;
    };
    let name = first.to_uppercase();
    let is_known = ctx.handlers.remote_admin.get(first).is_some();
    let args = ctx.command_allowed(sender, CommandType::RemoteAdmin, args, is_known)?;
    let first = &args[0];
    ctx.invoked_as = first.clone();
    match ctx.handlers.remote_admin.get(first) {
        Some(command) => {
            let rest: Vec<&str> = args[1..].iter().map(String::as_str).collect();
            let (success, response) = (command.run)(&rest, sender, ctx);
            let response = text::close_all_rich_text_tags(&response);
            let (success, response) =
                ctx.command_done(sender, CommandType::RemoteAdmin, &args, success, response);
            if !response.is_empty() {
                ctx.reply(sender, &format!("{name}#{response}"), success, true, "");
            }
            Some(response)
        }
        None => {
            let kind = match sender {
                Sender::Console => sl_plugin_api::command_sender::SERVER_CONSOLE,
                Sender::Player(_) => sl_plugin_api::command_sender::REMOTE_ADMIN,
                Sender::Query(_) => sl_plugin_api::command_sender::QUERY,
            };
            match plugin_command(ctx, sender, kind, first, &args[1..]) {
                Some((success, response)) => {
                    let response = text::close_all_rich_text_tags(&response);
                    let (success, response) = ctx.command_done(
                        sender,
                        CommandType::RemoteAdmin,
                        &args,
                        success,
                        response,
                    );
                    if !response.is_empty() {
                        ctx.reply(sender, &format!("{name}#{response}"), success, true, "");
                    }
                    Some(response)
                }
                None => {
                    ctx.reply(sender, "SYSTEM#Unknown command!", false, true, "");
                    Some("Unknown command!".to_owned())
                }
            }
        }
    }
}

/// Decrypted encrypted-channel messages from players, handled by channel. Every channel
/// shares the player's "commands" rate limit; going over it kicks (`ratelimit_kick`).
pub fn on_channel_message(ctx: &mut Ctx, conn: ConnectionId, channel: Channel, content: &str) {
    if !ctx.roles.allow_command(conn, ctx.now) {
        if ctx.roles.rate_limit_kick {
            ctx.auth.kick(
                ctx.players,
                ctx.world,
                ctx.server,
                conn,
                "Reason: Exceeding rate limit.",
                ctx.now,
            );
        }
        return;
    }
    match channel {
        Channel::RemoteAdmin => process_query(ctx, &Sender::Player(conn), content),
        Channel::AdminChat => chat::process_admin_chat(ctx, &Sender::Player(conn), content),
        Channel::GameConsole => process_game_console_query(ctx, conn, content),
    }
}

/// `QueryProcessor.ProcessGameConsoleQuery`: a player's `.command` from the game console,
/// answered on the game console.
pub fn process_game_console_query(ctx: &mut Ctx, conn: ConnectionId, query: &str) {
    ctx.handler = HandlerKind::Client;
    let args = text::split_query(query.trim());
    let Some(first) = args.first() else {
        return;
    };
    let sender = Sender::Player(conn);
    let is_known = ctx.handlers.client.get(first).is_some();
    let Some(args) = ctx.command_allowed(&sender, CommandType::Client, args, is_known) else {
        let text = "Command execution failed! Reason: Forcefully cancelled by a plugin.";
        ctx.game_console(conn, text, "magenta");
        return;
    };
    let first = &args[0];
    ctx.invoked_as = first.clone();
    let Some(command) = ctx.handlers.client.get(first) else {
        if let Some((success, response)) = plugin_command(
            ctx,
            &Sender::Player(conn),
            sl_plugin_api::command_sender::CLIENT_CONSOLE,
            first,
            &args[1..],
        ) {
            let response = text::close_all_rich_text_tags(&response);
            ctx.game_console(conn, &response, if success { "green" } else { "magenta" });
            // The game tells plugins after the player, who keeps the first answer.
            ctx.command_done(&sender, CommandType::Client, &args, success, response);
            return;
        }
        ctx.game_console(conn, "Command not found.", "red");
        return;
    };
    let rest: Vec<&str> = args[1..].iter().map(String::as_str).collect();
    let (success, response) = (command.run)(&rest, &sender, ctx);
    let response = text::close_all_rich_text_tags(&response);
    ctx.game_console(conn, &response, if success { "green" } else { "magenta" });
    ctx.command_done(&sender, CommandType::Client, &args, success, response);
}

/// `ActionEventHostObject.ExecuteCommandAction`: Remote Admin commands of the map editor's
/// schematics, run as the server. Returns why some did not run.
pub fn run_block_commands(ctx: &mut Ctx) -> Vec<String> {
    let mut problems = Vec::new();
    for (text, user) in ctx.session.map_editor().take_block_commands() {
        let text = text.trim_start_matches('/');
        let typed = text.split_whitespace().next().unwrap_or_default();
        let Some(command) = ctx.handlers.remote_admin.get(typed) else {
            problems.push(format!(
                "a schematic wants to run {typed}, which is not a command"
            ));
            continue;
        };
        if [command.name, typed]
            .iter()
            .any(|name| ctx.session.map_editor().is_banned_for_blocks(name))
        {
            problems.push(format!(
                "a schematic may not run {}: banned_commands_for_actions in config.yml",
                command.name
            ));
            continue;
        }
        let player = user.and_then(|user| ctx.players.get(user));
        let words = text.split_whitespace().map(|word| match player {
            Some(player)
                if ["[p_id]", "{p_id}"]
                    .iter()
                    .any(|p| word.eq_ignore_ascii_case(p)) =>
            {
                player.player_id.to_string()
            }
            _ => word.to_owned(),
        });
        let line = format!("/{}", words.collect::<Vec<_>>().join(" "));
        console_command(ctx, &line);
    }
    problems
}

/// `ServerConsole.EnterCommand` → `GameCore.Console.TypeCommand` for the server console:
/// `/command` runs a Remote Admin command, `@message` writes to the admin chat, anything else
/// is a server console command, or a Remote Admin one when the console has none of that name.
pub fn console_command(ctx: &mut Ctx, line: &str) {
    let sender = Sender::Console;
    if !ctx.accepts_delegated_sender(&sender) {
        return;
    }
    if request_central_command(ctx, line) {
        return;
    }
    let admin_chat = line.starts_with('@');
    if (line.starts_with('/') || admin_chat) && line.len() > 1 {
        if admin_chat {
            chat::process_admin_chat(ctx, &sender, &line[1..]);
            return;
        }
        let query = line[1..].trim_start_matches('$');
        if query.is_empty() {
            ctx.log_color("Command cant be empty!", LogColor::Green);
            return;
        }
        process_query(ctx, &sender, query);
        return;
    }
    ctx.handler = HandlerKind::GameConsole;
    let args = text::split_query(line.trim());
    let Some(first) = args.first() else {
        return;
    };
    let is_known = ctx.handlers.game_console.get(first).is_some();
    // One of Remote Admin's is asked about as such.
    let args = if is_known || ctx.handlers.remote_admin.get(first).is_none() {
        let Some(args) = ctx.command_allowed(&sender, CommandType::Console, args, is_known) else {
            return;
        };
        args
    } else {
        args
    };
    let first = &args[0];
    ctx.invoked_as = first.clone();
    let Some(command) = ctx.handlers.game_console.get(first) else {
        if let Some((success, response)) = plugin_command(
            ctx,
            &sender,
            sl_plugin_api::command_sender::SERVER_CONSOLE,
            first,
            &args[1..],
        ) {
            let response = text::close_all_rich_text_tags(&response);
            let (success, response) =
                ctx.command_done(&sender, CommandType::Console, &args, success, response);
            if !response.trim().is_empty() {
                ctx.log_color(
                    response,
                    if success {
                        LogColor::Green
                    } else {
                        LogColor::Red
                    },
                );
            }
            return;
        }
        // The game insists on the slash here.
        if ctx.handlers.remote_admin.get(first).is_some() {
            process_query(ctx, &sender, line.trim());
            return;
        }
        ctx.log_color(
            format!("Command {first} does not exist!"),
            LogColor::DarkYellow,
        );
        return;
    };
    let rest: Vec<&str> = args[1..].iter().map(String::as_str).collect();
    let (success, response) = (command.run)(&rest, &sender, ctx);
    let response = text::close_all_rich_text_tags(&response);
    let (success, response) =
        ctx.command_done(&sender, CommandType::Console, &args, success, response);
    if !response.trim().is_empty() {
        ctx.log_color(
            response,
            if success {
                LogColor::Green
            } else {
                LogColor::Red
            },
        );
    }
}
