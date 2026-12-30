//! Central Server listing IO. The owner thread alone applies the returned effects.

use std::{
    fs,
    io::{self, Read, Write},
    net::IpAddr,
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock,
        mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError},
    },
    time::{Duration, Instant},
};

use sl_auth::{
    authenticator::{
        HEARTBEAT_INTERVAL, ListingClient, ListingInfo, ListingReply, ListingRequest, PlayerObject,
        PlayerObjects, PlayersList,
    },
    central::CentralError,
};

const TOKEN_FILE_LIMIT: u64 = 64 * 1024;
const MAX_PENDING_PLAYERS: usize = 4096;
/// `ServerInitializer`: how long to wait after a failed request for the address.
const ADDRESS_RETRY: Duration = Duration::from_secs(180);

/// `ServerConsole.Ip`, once it is known.
pub type Address = Arc<OnceLock<IpAddr>>;

/// The configured address. Without one, a server on the list or with a report webhook asks the
/// Central Server for it, in the background.
pub fn find_address(config: &sl_config::Config) -> io::Result<Address> {
    find_address_with_client(config, ListingClient::official())
}

fn find_address_with_client(
    config: &sl_config::Config,
    client: ListingClient,
) -> io::Result<Address> {
    let known = Address::default();
    if let Some(address) = config.central_server.address {
        if address.is_unspecified() || address.is_multicast() {
            return Err(io::Error::other("central_server.address is not usable"));
        }
        let _ = known.set(address);
    } else if config.network.online
        && (config.central_server.listing || config.reports.webhook().is_some())
    {
        let found = known.clone();
        std::thread::Builder::new()
            .name("Server address".to_owned())
            .spawn(move || {
                // Nobody waits for it any more when this is the last one.
                while Arc::strong_count(&found) > 1 {
                    match client.external_address() {
                        Ok(address) => {
                            super::log(format!("the server's IP address is {address}"));
                            let _ = found.set(address);
                            break;
                        }
                        Err(error) => super::log(format!(
                            "could not get the server's IP address: {error}. Trying again in {} seconds",
                            ADDRESS_RETRY.as_secs()
                        )),
                    }
                    std::thread::sleep(ADDRESS_RETRY);
                }
            })?;
    }
    Ok(known)
}

enum Work {
    Report(ListingRequest),
    Command {
        address: IpAddr,
        name: String,
        args: String,
        passcode: String,
    },
}

/// `GameCore.Version.VersionString`. The schema has only the number, which preauthentication uses.
pub fn listing_version(schema_version: Option<&str>) -> &str {
    let version = schema_version.unwrap_or_default();
    match sl_admin::config_file::GAME_VERSION.split_once('-') {
        Some((number, _)) if number == version => sl_admin::config_file::GAME_VERSION,
        _ => version,
    }
}

pub struct Registration {
    request: SyncSender<Work>,
    reply: Receiver<Result<ListingReply, CentralError>>,
    address: Address,
    port: u16,
    next: Instant,
    iteration: u8,
    passcode: String,
    pending: Vec<PlayerObject>,
    last_full: Option<ListingInfo>,
    sent_initial_report: bool,
    inflight: bool,
    contact_configured: bool,
    token_path: PathBuf,
    is_verified: bool,
}

impl Registration {
    pub fn start(config: &sl_config::Config, address: &Address) -> std::io::Result<Option<Self>> {
        Self::start_with_client(config, address, ListingClient::official())
    }

    fn start_with_client(
        config: &sl_config::Config,
        address: &Address,
        client: ListingClient,
    ) -> std::io::Result<Option<Self>> {
        let listing = &config.central_server;
        if !listing.listing || !config.network.online {
            return Ok(None);
        }
        let port = listing.port.unwrap_or(config.network.port);
        if port == 0 {
            return Err(std::io::Error::other(
                "invalid Central Server reporting port",
            ));
        }
        let token_path = config.admin.app_folder.join("verkey.txt");
        let saved = read_passcode(&token_path);
        let is_verified = saved.is_some();
        let passcode = saved.unwrap_or_default();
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
                        Work::Command {
                            address,
                            name,
                            args,
                            passcode,
                        } => {
                            match client.run_command(address, port, &name, &args, &passcode) {
                                Ok(answer) => super::log(command_answer(&name, &answer, &passcode)),
                                Err(error) => super::log(format!(
                                    "could not execute the central server command \"{name}\": {error}"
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
            address: address.clone(),
            port,
            next: Instant::now(),
            iteration: 0,
            passcode,
            pending: Vec::new(),
            last_full: None,
            sent_initial_report: false,
            inflight: false,
            contact_configured,
            token_path,
            is_verified,
        }))
    }

    /// `CustomNetworkManager.IsVerified`: there is a verification token. As in the game, a failed
    /// request or a refusal does not take it back while the server runs.
    pub fn is_verified(&self) -> bool {
        self.is_verified
    }

    /// `ServerConsole.RefreshToken`: the token file may have been put there by hand.
    fn refresh_token(&mut self) {
        let Some(token) = read_passcode(&self.token_path) else {
            return;
        };
        self.is_verified = true;
        if token != self.passcode {
            super::log("Verification token reloaded.");
            self.passcode = token;
            self.last_full = None;
        }
    }

    /// A console command that starts with `!`, without that. The answer goes to the log.
    pub fn request_command(&self, name: &str, args: &str) -> Result<(), &'static str> {
        if name.starts_with("verify") && !self.contact_configured {
            return Err("Configure a Central Server contact address first.");
        }
        let Some(&address) = self.address.get() else {
            return Err("The server does not know its IP address yet.");
        };
        self.request
            .try_send(Work::Command {
                address,
                name: name.to_owned(),
                args: args.to_owned(),
                passcode: self.passcode.clone(),
            })
            .map_err(|_| "The Central Server worker is busy or unavailable.")
    }

    /// What a report to Northwood needs, once this server has it.
    pub fn registered(&self) -> Option<crate::reports::Registered> {
        Some(crate::reports::Registered {
            address: *self.address.get()?,
            port: self.port,
            passcode: Some(self.passcode.clone()).filter(|passcode| !passcode.is_empty())?,
        })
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
                self.is_verified = true;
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
        let Some(&address) = self.address.get() else {
            return;
        };
        self.next = now + HEARTBEAT_INTERVAL;
        self.iteration = self.iteration % 15 + 1;
        if self.iteration == 15 || self.passcode.is_empty() && matches!(self.iteration, 5 | 12) {
            self.refresh_token();
        }
        if self.sent_initial_report && self.passcode.is_empty() && self.iteration != 15 {
            return;
        }
        let (players_list, info) = snapshot();
        let full = self.last_full.as_ref() != Some(&info) || self.iteration == 10;
        let request = ListingRequest {
            address,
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

/// `[name] answer`, on one line and without the passcode.
fn command_answer(name: &str, answer: &str, passcode: &str) -> String {
    let mut answer = answer.trim().replace(char::is_control, " ");
    if !passcode.is_empty() {
        answer = answer.replace(passcode, "[redacted]");
    }
    format!("[{name}] {answer}")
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
    fn registration_is_opt_in_and_requires_online_mode() {
        let dir = std::env::temp_dir().join(format!("slrusted-cs-optin-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        assert!(
            Registration::start(&test_config(dir.clone(), true, false), &Address::default())
                .unwrap()
                .is_none()
        );
        assert!(
            Registration::start(&test_config(dir.clone(), false, true), &Address::default())
                .unwrap()
                .is_none()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_list_gets_the_full_version_of_the_game() {
        assert_eq!(
            listing_version(Some("15.0.0")),
            "15.0.0-public-beta-2-78f82a89"
        );
        assert_eq!(listing_version(Some("15.0.1")), "15.0.1");
        assert_eq!(listing_version(None), "");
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
        let address = find_address(&config).unwrap();
        let mut reg =
            Registration::start_with_client(&config, &address, ListingClient::loopback(port))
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
                // 6. Failure response keeps the verified state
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
        let address = find_address(&config).unwrap();
        let mut reg = Registration::start_with_client(
            &config,
            &address,
            ListingClient::loopback(addr.port()),
        )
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
        assert!(reg.is_verified());

        // 4. !verify static
        reg.request_command("verify", "static").unwrap();
        verify_observed
            .recv_timeout(Duration::from_secs(5))
            .unwrap();

        // 5. Failure response
        now = Instant::now() + HEARTBEAT_INTERVAL;
        reg.tick(now, 20, listing_info);
        let failed = poll_reply(&mut reg);
        assert!(failed.is_err());
        assert!(reg.is_verified(), "one failed request changes nothing");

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

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_saved_token_verifies_the_server_before_the_first_reply() {
        let dir = passcode_fixture_dir();
        let config = test_config(dir.clone(), true, true);
        let address = find_address(&config).unwrap();
        let start = || {
            // Nothing listens there, and nothing is sent.
            let client = ListingClient::loopback(1);
            Registration::start_with_client(&config, &address, client)
                .unwrap()
                .unwrap()
        };
        let mut unverified = start();
        assert!(!unverified.is_verified());
        fs::write(dir.join("verkey.txt"), "fixture token\n").unwrap();
        assert!(start().is_verified());
        unverified.refresh_token();
        assert!(unverified.is_verified());
        assert_eq!(unverified.passcode, "fixture token");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_address_comes_from_the_central_server_without_a_configured_one() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let mock = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 1024];
            let read = stream.read(&mut request).unwrap();
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 13\r\n\r\n203.0.113.77.")
                .unwrap();
            String::from_utf8_lossy(&request[..read]).into_owned()
        });
        let mut config = test_config(PathBuf::new(), true, true);
        config.central_server.address = None;
        let address = find_address_with_client(&config, ListingClient::loopback(port)).unwrap();
        assert!(mock.join().unwrap().starts_with("GET /ip.php "));
        let deadline = Instant::now() + Duration::from_secs(5);
        while address.get().is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            address.get(),
            Some(&IpAddr::V4(Ipv4Addr::new(203, 0, 113, 77)))
        );
    }

    #[test]
    fn command_answers_do_not_show_the_passcode() {
        assert_eq!(
            command_answer("verify", "ok\ncode s3cret ", "s3cret"),
            "[verify] ok code [redacted]"
        );
    }
}
