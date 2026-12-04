//! Central Server listing IO. The owner thread alone applies the returned effects.

use std::{
    io::Read,
    net::IpAddr,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError},
    time::Instant,
};

use sl_auth::{
    authenticator::{
        HEARTBEAT_INTERVAL, ListingClient, ListingInfo, ListingReply, ListingRequest, PlayerObject,
        PlayerObjects, PlayersList, VerificationMode,
    },
    central::CentralError,
};

const TOKEN_FILE_LIMIT: u64 = 64 * 1024;
const MAX_PENDING_PLAYERS: usize = 4096;

enum Work {
    Report(ListingRequest),
    Verify {
        mode: VerificationMode,
        passcode: String,
    },
}

pub struct Registration {
    request: SyncSender<Work>,
    reply: Receiver<Result<ListingReply, CentralError>>,
    address: IpAddr,
    port: u16,
    next: Instant,
    iteration: u8,
    passcode: String,
    pending: Vec<PlayerObject>,
    last_full: Option<ListingInfo>,
    inflight: bool,
    contact_configured: bool,
}

impl Registration {
    pub fn start(config: &sl_config::Config) -> std::io::Result<Option<Self>> {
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
        let passcode = read_passcode(&token_path).unwrap_or_default();
        let contact = contact_address(config).to_owned();
        let contact_configured = !contact.is_empty();
        let (request, work) = mpsc::sync_channel(1);
        let (result, reply) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("Central Server listing".to_owned())
            .spawn(move || {
                let client = ListingClient::official();
                while let Ok(item) = work.recv() {
                    let request = match item {
                        Work::Report(request) => request,
                        Work::Verify { mode, passcode } => {
                            match client.request_verification(address, port, mode, &passcode) {
                                Ok(()) => {
                                    super::log("Central Server received the verification request")
                                }
                                Err(error) => super::log(format!(
                                    "Central Server verification request failed: {error}"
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
                        && let Err(error) = cache_passcode(&token_path, token)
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
            pending: Vec::new(),
            last_full: None,
            inflight: false,
            contact_configured,
        }))
    }

    pub fn request_verification(&self, mode: VerificationMode) -> Result<(), &'static str> {
        if !self.contact_configured {
            return Err("Configure a Central Server contact address first.");
        }
        self.request
            .try_send(Work::Verify {
                mode,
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
        self.iteration = self.iteration % 15 + 1;
        if self.last_full.is_some() && self.passcode.is_empty() && self.iteration != 15 {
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

fn cache_passcode(path: &Path, passcode: &str) -> std::io::Result<()> {
    let temporary: PathBuf = path.with_extension("tmp");
    std::fs::write(&temporary, passcode)?;
    std::fs::rename(temporary, path)
}
