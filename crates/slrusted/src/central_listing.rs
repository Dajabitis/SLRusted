//! Central Server listing IO. The owner thread alone applies the returned effects.

use std::{
    fs,
    io::{self, Read, Write},
    net::IpAddr,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError},
    time::Instant,
};

use sl_auth::{
    authenticator::{
        HEARTBEAT_INTERVAL, ListingClient, ListingInfo, ListingReply, ListingRequest,
        OperatorCommand, PlayerObject, PlayerObjects, PlayersList, VerificationMode,
    },
    central::CentralError,
};

const TOKEN_FILE_LIMIT: u64 = 64 * 1024;
const MAX_PENDING_PLAYERS: usize = 4096;
/// `GameCore.Version.VersionString` in Dedicated PB2 build 27538155. The paired
/// runtime schema stores only the numeric version, which is also used for preauth.
const PB2_LISTING_VERSION: &str = "15.0.0-public-beta-2-78f82a89";

pub fn listing_version(schema_version: Option<&str>) -> &str {
    match schema_version {
        Some("15.0.0") => PB2_LISTING_VERSION,
        version => version.unwrap_or_default(),
    }
}

enum Work {
    Report(ListingRequest),
    Command {
        command: OperatorCommand,
        passcode: String,
    },
}

/// Parses only operator commands documented by Northwood, with no arbitrary endpoint forwarding.
pub fn parse_operator_command(line: &str) -> Option<Result<OperatorCommand, &'static str>> {
    let mut args = line.split_whitespace();
    let name = args.next()?.strip_prefix('!')?.to_ascii_lowercase();
    let arg = args.next();
    let extra = args.next().is_some();
    Some(match name.as_str() {
        "verify" => match (arg, extra) {
            (Some(arg), false) if arg.eq_ignore_ascii_case("static") => {
                Ok(OperatorCommand::Verify(VerificationMode::Static))
            }
            (Some(arg), false) if arg.eq_ignore_ascii_case("dynamic") => {
                Ok(OperatorCommand::Verify(VerificationMode::Dynamic))
            }
            _ => Err("Usage: !verify static or !verify dynamic"),
        },
        "public" if arg.is_none() => Ok(OperatorCommand::Public),
        "private" if arg.is_none() => Ok(OperatorCommand::Private),
        "terminate" if arg.is_none() => Ok(OperatorCommand::Terminate),
        "public" | "private" | "terminate" => {
            Err("This Central Server command does not take arguments.")
        }
        _ => return None,
    })
}

pub struct Registration {
    request: SyncSender<Work>,
    reply: Receiver<Result<ListingReply, CentralError>>,
    address: IpAddr,
    port: u16,
    next: Instant,
    iteration: u8,
    passcode: String,
    token_path: PathBuf,
    disk_passcode: Option<String>,
    pending: Vec<PlayerObject>,
    last_full: Option<ListingInfo>,
    sent_initial_report: bool,
    inflight: bool,
    contact_configured: bool,
}

impl Registration {
    pub fn start(config: &sl_config::Config) -> std::io::Result<Option<Self>> {
        Self::start_with_client(config, ListingClient::official())
    }

    fn start_with_client(
        config: &sl_config::Config,
        client: ListingClient,
    ) -> std::io::Result<Option<Self>> {
        let listing = &config.central_server;
        if !listing.listing || !config.network.online {
            return Ok(None);
        }
        let address = listing
            .address
            .filter(|ip| !ip.is_unspecified() && !ip.is_multicast())
            .ok_or_else(|| {
                std::io::Error::other("central_server.listing requires central_server.address")
            })?;
        let port = listing.port.unwrap_or(config.network.port);
        if port == 0 {
            return Err(std::io::Error::other(
                "invalid Central Server reporting port",
            ));
        }
        let token_path = config.admin.app_folder.join("verkey.txt");
        let disk_passcode = read_passcode(&token_path);
        let passcode = disk_passcode.clone().unwrap_or_default();
        let worker_token_path = token_path.clone();
        let contact = contact_address(config).to_owned();
        let contact_configured = !contact.is_empty();
        let (request, work) = mpsc::sync_channel(1);
        let (result, reply) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("Central Server listing".to_owned())
            .spawn(move || {
                while let Ok(item) = work.recv() {
                    let request = match item {
                        Work::Report(request) => request,
                        Work::Command { command, passcode } => {
                            let name = command.name();
                            match client.send_operator_command(address, port, command, &passcode) {
                                Ok(reply) => {
                                    let reply = verification_message(&reply, &passcode, &contact);
                                    super::log(format!("[{name}] {reply}"));
                                }
                                Err(error) => super::log(format!(
                                    "Central Server command {name} failed: {error}"
                                )),
                            }
                            continue;
                        }
                    };
                    let reply = client.send(&request);
                    let token = reply
                        .as_ref()
                        .ok()
                        .and_then(|reply| reply.token.as_deref())
                        .filter(|token| {
                            !token.is_empty() && token.len() as u64 <= TOKEN_FILE_LIMIT
                        });
                    if let Some(token) = token
                        && let Err(error) = cache_passcode(&worker_token_path, token)
                    {
                        super::log(format!(
                            "could not save the Central Server verification token: {error}"
                        ));
                    }
                    let report_contact = reply.as_ref().is_ok_and(|reply| {
                        reply
                            .effects
                            .actions
                            .iter()
                            .any(|action| action == "GetContactAddress")
                    });
                    if report_contact
                        && let Err(error) = client.send_contact(
                            request.address,
                            request.port,
                            &contact,
                            token.unwrap_or(&request.passcode),
                        )
                    {
                        super::log(format!("Central Server contact update failed: {error}"));
                    }
                    if result.send(reply).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Some(Self {
            request,
            reply,
            address,
            port,
            next: Instant::now(),
            iteration: 0,
            passcode,
            token_path,
            disk_passcode,
            pending: Vec::new(),
            last_full: None,
            sent_initial_report: false,
            inflight: false,
            contact_configured,
        }))
    }

    pub fn request_verification(&self, mode: VerificationMode) -> Result<(), &'static str> {
        self.request_operator_command(OperatorCommand::Verify(mode))
    }

    pub fn request_operator_command(&self, command: OperatorCommand) -> Result<(), &'static str> {
        if matches!(command, OperatorCommand::Verify(_)) {
            if !self.contact_configured {
                return Err("Configure a Central Server contact address first.");
            }
        } else if self.passcode.is_empty() {
            return Err("Central Server command requires the local verification token.");
        }
        self.request
            .try_send(Work::Command {
                command,
                passcode: self.passcode.clone(),
            })
            .map_err(|_| "The Central Server worker is busy or unavailable.")
    }

    pub fn add_player(&mut self, player: PlayerObject) {
        if self.pending.len() < MAX_PENDING_PLAYERS {
            self.pending.push(player);
        }
    }

    pub fn poll(&mut self) -> Option<Result<ListingReply, CentralError>> {
        let reply = match self.reply.try_recv() {
            Ok(reply) => reply,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) if self.inflight => {
                Err(CentralError::Http("listing worker stopped".to_owned()))
            }
            Err(TryRecvError::Disconnected) => return None,
        };
        self.inflight = false;
        // ServerConsole sleeps after each request, including the time spent waiting for HTTP.
        self.next = Instant::now() + HEARTBEAT_INTERVAL;
        if let Ok(reply) = &reply {
            if let Some(token) = reply
                .token
                .as_ref()
                .filter(|token| !token.is_empty() && token.len() as u64 <= TOKEN_FILE_LIMIT)
            {
                self.passcode.clone_from(token);
                self.last_full = None;
            }
            if reply
                .effects
                .actions
                .iter()
                .any(|action| action == "UpdateData")
            {
                self.last_full = None;
            }
        }
        Some(reply)
    }

    pub fn tick(
        &mut self,
        now: Instant,
        slots: u16,
        snapshot: impl FnOnce() -> (PlayersList, ListingInfo),
    ) {
        if self.inflight || now < self.next {
            return;
        }
        self.next = now + HEARTBEAT_INTERVAL;
        // ServerConsole.RefreshToken checks the file after iteration 15, and on
        // iterations 5 and 12 while waiting for an initial passcode.
        if self.iteration == 15
            || (self.passcode.is_empty() && matches!(self.iteration + 1, 5 | 12))
        {
            if let Some(value) = read_passcode(&self.token_path)
                && self.disk_passcode.as_ref() != Some(&value)
            {
                if self.passcode != value {
                    self.passcode.clone_from(&value);
                    self.last_full = None;
                }
                self.disk_passcode = Some(value);
            }
        }
        self.iteration = self.iteration % 15 + 1;
        if self.sent_initial_report && self.passcode.is_empty() && self.iteration != 15 {
            return;
        }
        let (players_list, info) = snapshot();
        let full = self.last_full.as_ref() != Some(&info) || self.iteration == 10;
        let request = ListingRequest {
            address: self.address,
            port: self.port,
            players: players_list.objects.len(),
            slots,
            new_players: PlayerObjects {
                objects: std::mem::take(&mut self.pending),
            },
            players_list,
            full: full.then(|| info.clone()),
            passcode: self.passcode.clone(),
        };
        match self.request.try_send(Work::Report(request)) {
            Ok(()) => {
                self.sent_initial_report = true;
                if full {
                    self.last_full = Some(info);
                }
                self.inflight = true;
            }
            Err(TrySendError::Full(Work::Report(request))) => {
                self.pending = request.new_players.objects;
            }
            Err(_) => (),
        }
    }
}

/// Display the actual `ServerConsole.RunCentralServerCommand` reply without
/// emitting local credentials or allowing control characters into the console.
fn verification_message(reply: &str, passcode: &str, contact: &str) -> String {
    let mut reply = reply.to_owned();
    for secret in [passcode, contact] {
        if !secret.is_empty() {
            reply = reply.replace(secret, "[redacted]");
        }
    }
    let cleaned: String = reply
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .take(4096)
        .collect();
    if cleaned.trim().is_empty() {
        "Central Server returned an empty reply".to_owned()
    } else {
        cleaned.trim().to_owned()
    }
}

pub fn contact_address(config: &sl_config::Config) -> &str {
    let address = &config.central_server.contact_address;
    if address.is_empty() {
        &config.admin.contact_email
    } else {
        address
    }
}

fn read_passcode(path: &Path) -> Option<String> {
    let mut value = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(TOKEN_FILE_LIMIT + 1)
        .read_to_string(&mut value)
        .ok()?;
    (value.len() as u64 <= TOKEN_FILE_LIMIT).then(|| value.trim().to_owned())
}

fn cache_passcode(path: &Path, passcode: &str) -> io::Result<()> {
    let name = path.file_name().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "verification cache has no file name",
        )
    })?;
    // The configured directory and its ancestors are a trust boundary. Resolve it
    // once to keep both paths in the same directory without changing directory ACLs.
    let directory = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .canonicalize()?;
    let destination = directory.join(name);
    let temporary = directory.join(format!(
        ".slrusted-verify-{:032x}.tmp",
        rand::random::<u128>()
    ));

    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // Set the mode before writing any credential bytes. Windows uses the
        // directory's inherited ACL, which must be configured by the operator.
        options.mode(0o600);
    }

    let mut file = options.open(&temporary)?;
    let written = file
        .write_all(passcode.as_bytes())
        .and_then(|()| file.sync_all());
    // Close the handle before replacement or cleanup, including on Windows.
    drop(file);
    let saved = written.and_then(|()| fs::rename(&temporary, destination));
    if saved.is_err() {
        let _ = fs::remove_file(temporary);
    }
    saved
}

#[cfg(test)]
mod tests {
    use std::{
        io::{Read, Write},
        net::{IpAddr, Ipv4Addr, TcpListener},
        path::PathBuf,
        time::Duration,
    };

    use super::*;

    fn passcode_fixture_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "slrusted-passcode-fixture-{:032x}",
            rand::random::<u128>()
        ));
        fs::create_dir(&dir).unwrap();
        dir
    }

    #[test]
    fn passcode_cache_replaces_complete_file_with_private_mode() {
        let dir = passcode_fixture_dir();
        let path = dir.join("verkey.txt");
        cache_passcode(&path, "first fixture value").unwrap();
        assert_eq!(read_passcode(&path).as_deref(), Some("first fixture value"));
        cache_passcode(&path, "second fixture").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "second fixture");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
        }

        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_file(&path).unwrap();
        fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn passcode_cache_keeps_destination_and_cleans_failed_replace() {
        let dir = passcode_fixture_dir();
        let path = dir.join("verkey.txt");
        // A deployment mistake can leave a directory at the destination.
        fs::create_dir(&path).unwrap();
        assert!(cache_passcode(&path, "unused fixture value").is_err());
        assert!(path.is_dir());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir(&path).unwrap();
        fs::remove_dir(&dir).unwrap();
    }

    fn test_config(app_folder: PathBuf, online: bool, listing: bool) -> sl_config::Config {
        let mut config = sl_config::Config::default();
        config.network.online = online;
        config.network.port = 7777;
        config.admin.app_folder = app_folder;
        config.central_server.listing = listing;
        config.central_server.address = Some(IpAddr::V4(Ipv4Addr::new(203, 0, 113, 10)));
        config.central_server.contact_address = "ops@example.invalid".to_owned();
        config
    }

    fn listing_info() -> (PlayersList, ListingInfo) {
        (
            PlayersList {
                objects: vec!["76561198000000000@steam".to_owned()],
            },
            ListingInfo {
                game_version: "15.0.0".to_owned(),
                title: "Loopback Test".to_owned(),
                pastebin: "7wV681fT".to_owned(),
                private_beta: false,
                staff_ra: false,
                friendly_fire: false,
                geoblocking: 0,
                modded: true,
                transparently_modded: false,
                whitelist: false,
                access_restriction: false,
                contact_address: "ops@example.invalid".to_owned(),
                enforce_same_ip: false,
            },
        )
    }

    fn read_http_request(stream: &mut std::net::TcpStream) -> (String, String) {
        let mut raw = Vec::new();
        let mut buf = [0u8; 4096];
        let header_end = loop {
            let n = stream.read(&mut buf).unwrap();
            assert!(n > 0, "unexpected EOF reading HTTP request");
            raw.extend_from_slice(&buf[..n]);
            if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                break pos + 4;
            }
        };
        let headers = String::from_utf8_lossy(&raw[..header_end]).into_owned();
        let content_len = headers
            .lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("content-length")
                    .then(|| value.trim().parse::<usize>().ok())
                    .flatten()
            })
            .unwrap_or(0);
        while raw.len() - header_end < content_len {
            let n = stream.read(&mut buf).unwrap();
            assert!(n > 0, "unexpected EOF reading HTTP body");
            raw.extend_from_slice(&buf[..n]);
        }
        let body = String::from_utf8_lossy(&raw[header_end..header_end + content_len]).into_owned();
        let request_line = headers.lines().next().unwrap_or_default().to_owned();
        (request_line, body)
    }

    fn write_http_response(stream: &mut std::net::TcpStream, status: &str, body: &str) {
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(response.as_bytes()).unwrap();
    }

    fn poll_reply(reg: &mut Registration) -> Result<ListingReply, CentralError> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(reply) = reg.poll() {
                return reply;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for listing reply"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn parses_only_documented_console_operations() {
        assert_eq!(
            parse_operator_command(" !VeRiFy   DYNAMIC "),
            Some(Ok(OperatorCommand::Verify(VerificationMode::Dynamic)))
        );
        assert_eq!(
            parse_operator_command("!public"),
            Some(Ok(OperatorCommand::Public))
        );
        assert_eq!(
            parse_operator_command("!private"),
            Some(Ok(OperatorCommand::Private))
        );
        assert_eq!(
            parse_operator_command("!terminate"),
            Some(Ok(OperatorCommand::Terminate))
        );
        assert!(
            parse_operator_command("!public unexpected")
                .unwrap()
                .is_err()
        );
        assert!(
            parse_operator_command("!verify static extra")
                .unwrap()
                .is_err()
        );
        assert!(parse_operator_command("!all").is_none());
    }

    #[test]
    fn registration_is_opt_in_and_requires_online_mode() {
        let dir = std::env::temp_dir().join(format!("slrusted-cs-optin-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        assert!(
            Registration::start(&test_config(dir.clone(), true, false))
                .unwrap()
                .is_none()
        );
        assert!(
            Registration::start(&test_config(dir.clone(), false, true))
                .unwrap()
                .is_none()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pb2_listing_uses_the_extended_dedicated_version() {
        assert_eq!(
            listing_version(Some("15.0.0")),
            "15.0.0-public-beta-2-78f82a89"
        );
        assert_eq!(listing_version(Some("15.0.0-other")), "15.0.0-other");
    }

    #[test]
    fn verification_message_reports_the_service_reply_without_local_credentials() {
        assert_eq!(
            verification_message(
                "Declined: tok-1\r\nops@example.invalid",
                "tok-1",
                "ops@example.invalid"
            ),
            "Declined: [redacted]  [redacted]",
        );
        assert_eq!(
            verification_message("\n", "", ""),
            "Central Server returned an empty reply"
        );
    }

    #[test]
    fn update_data_preserves_the_unregistered_heartbeat_cadence() {
        let dir = passcode_fixture_dir();
        let config = test_config(dir.clone(), true, true);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let mock = std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let (route, body) = read_http_request(&mut stream);
                assert!(route.starts_with("POST /v5/authenticator.php "));
                assert!(body.contains("update=1"));
                assert!(!body.contains("passcode="));
                write_http_response(
                    &mut stream,
                    "200 OK",
                    r#"{"success":true,"verified":false,"actions":["UpdateData"]}"#,
                );
            }
        });
        let mut reg = Registration::start_with_client(&config, ListingClient::loopback(port))
            .unwrap()
            .unwrap();
        reg.tick(reg.next, 20, listing_info);
        assert!(!poll_reply(&mut reg).unwrap().effects.verified);
        assert!(reg.last_full.is_none());
        for _ in 2..15 {
            reg.tick(reg.next, 20, || {
                panic!("sent unrelated update before iteration 15")
            });
        }
        reg.tick(reg.next, 20, listing_info);
        assert!(!poll_reply(&mut reg).unwrap().effects.verified);
        drop(reg);
        mock.join().unwrap();
        fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn registration_heartbeat_challenge_actions_and_revocations_round_trip() {
        let dir = std::env::temp_dir().join(format!("slrusted-cs-mock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (verify_sent, verify_observed) = mpsc::sync_channel(1);
        let mock = std::thread::spawn(move || {
            let responses = [
                // 1. Initial registration: issues token, challenge, GetContactAddress + UpdateData
                (
                    "200 OK",
                    r#"{"success":true,"verified":true,"token":"tok-1","actions":["GetContactAddress","UpdateData"],"verificationChallenge":"chal-1","verificationResponse":"resp-1"}"#,
                ),
                // 2. Contact address update triggered automatically by GetContactAddress
                ("200 OK", "OK"),
                // 3. Second heartbeat (full because UpdateData cleared last_full)
                (
                    "200 OK",
                    r#"{"success":true,"verified":true,"actions":["RoundRestart","RefreshKey"],"authRejected":[{"Id":"76561198000000000@steam","Reason":"revoked"}]}"#,
                ),
                // 4. Third heartbeat (minimal, no update=1)
                ("200 OK", r#"{"success":true,"verified":true}"#),
                // 5. !verify static
                ("200 OK", "OK"),
                // 6. Failure response drops verified state
                ("500 Internal Server Error", "err"),
            ];
            let mut captured = Vec::new();
            for (status, body) in responses {
                let (mut stream, peer) = listener.accept().unwrap();
                assert!(peer.is_ipv4() && peer.ip().is_loopback());
                stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let req = read_http_request(&mut stream);
                write_http_response(&mut stream, status, body);
                if req.0.starts_with("POST /centralcommands/verify.php ") {
                    verify_sent.send(()).unwrap();
                }
                captured.push(req);
            }
            captured
        });

        let config = test_config(dir.clone(), true, true);
        let mut reg =
            Registration::start_with_client(&config, ListingClient::loopback(addr.port()))
                .unwrap()
                .expect("listing enabled");

        reg.add_player(PlayerObject {
            id: "76561198000000000@steam".to_owned(),
            ip: "203.0.113.5".to_owned(),
            request_ip: "203.0.113.5".to_owned(),
            asn: "64500".to_owned(),
            auth_serial: "serial-1".to_owned(),
            vac_session: None,
        });

        // 1. Registration + challenge + GetContactAddress + UpdateData
        let mut now = Instant::now();
        reg.tick(now, 20, listing_info);
        let first = poll_reply(&mut reg).unwrap();
        assert!(first.effects.verified);
        assert_eq!(
            first.effects.verification,
            Some(("chal-1".to_owned(), "resp-1".to_owned()))
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("verkey.txt")).unwrap(),
            "tok-1"
        );

        // 2. Second heartbeat (UpdateData forced update=1) + revocations + RoundRestart/RefreshKey
        now = Instant::now() + HEARTBEAT_INTERVAL;
        reg.tick(now, 20, listing_info);
        let second = poll_reply(&mut reg).unwrap();
        assert!(second.effects.verified);
        assert_eq!(second.effects.actions, ["RoundRestart", "RefreshKey"]);
        assert_eq!(second.effects.auth_rejected.len(), 1);
        assert_eq!(
            second.effects.auth_rejected[0].id,
            "76561198000000000@steam"
        );
        assert_eq!(
            second.effects.auth_rejected[0].reason.as_deref(),
            Some("revoked")
        );

        // 3. Third heartbeat (minimal)
        now = Instant::now() + HEARTBEAT_INTERVAL;
        reg.tick(now, 20, listing_info);
        let third = poll_reply(&mut reg).unwrap();
        assert!(third.effects.verified);

        // 4. !verify static
        reg.request_verification(VerificationMode::Static).unwrap();
        verify_observed
            .recv_timeout(Duration::from_secs(5))
            .unwrap();

        // 5. The native reload cadence picks up a changed credential. A
        // subsequent HTTP failure still cannot grant verified state.
        fs::write(dir.join("verkey.txt"), " tok-2\r\n").unwrap();
        reg.iteration = 15;
        now = Instant::now() + HEARTBEAT_INTERVAL;
        reg.tick(now, 20, listing_info);
        let failed = poll_reply(&mut reg);
        assert!(failed.is_err());

        drop(reg);
        let captured = mock.join().unwrap();
        assert!(captured[0].0.starts_with("POST /v5/authenticator.php "));
        assert!(captured[0].1.contains("update=1"));
        assert!(!captured[0].1.contains("passcode="));
        assert!(captured[1].0.starts_with("POST /v5/contactaddress.php "));
        assert!(captured[1].1.contains("passcode=tok-1"));
        assert!(captured[2].0.starts_with("POST /v5/authenticator.php "));
        assert!(captured[2].1.contains("update=1"));
        assert!(captured[2].1.contains("passcode=tok-1"));
        assert!(captured[3].0.starts_with("POST /v5/authenticator.php "));
        assert!(!captured[3].1.contains("update=1"));
        assert!(captured[3].1.contains("passcode=tok-1"));
        assert!(
            captured[4]
                .0
                .starts_with("POST /centralcommands/verify.php ")
        );
        assert!(captured[4].1.contains("passcode=tok-1"));
        assert!(captured[5].0.starts_with("POST /v5/authenticator.php "));
        assert!(captured[5].1.contains("passcode=tok-2"));
        assert!(captured[5].1.contains("update=1"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
