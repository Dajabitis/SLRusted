//! Sends the reports of players in the background, like the threads of `CheaterReport`.

use std::net::IpAddr;
use std::sync::mpsc::{self, Receiver, SyncSender};

use sl_auth::authenticator::ListingClient;
use sl_auth::report::{Appearance, ReportedPlayers, post_webhook, webhook_body};
use sl_game::admin::reports::Report;
use sl_net::ConnectionId;

/// More than this waiting means that nothing gets through.
const MAX_WAITING: usize = 32;

/// How this server is known to Northwood.
#[derive(Clone)]
pub struct Registered {
    pub address: IpAddr,
    pub port: u16,
    pub passcode: String,
}

struct Job {
    report: Report,
    webhook: Option<(String, Appearance)>,
    endpoint: String,
    registered: Option<Registered>,
}

/// What came of a report, for the player who made it.
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    pub reporter: ConnectionId,
    pub reported_net_id: u32,
    pub is_delivered: bool,
    pub messages: Vec<(String, &'static str)>,
    pub errors: Vec<String>,
}

pub struct Sender {
    jobs: SyncSender<Job>,
    outcomes: Receiver<Outcome>,
}

impl Sender {
    pub fn start() -> std::io::Result<Self> {
        Self::start_with_client(ListingClient::official())
    }

    fn start_with_client(central: ListingClient) -> std::io::Result<Self> {
        let (jobs, waiting) = mpsc::sync_channel::<Job>(MAX_WAITING);
        let (done, outcomes) = mpsc::channel();
        std::thread::Builder::new()
            .name("Player reports".to_owned())
            .spawn(move || {
                while let Ok(job) = waiting.recv() {
                    if done.send(send(&central, &job)).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self { jobs, outcomes })
    }

    /// False when it cannot be sent now.
    pub fn send(
        &self,
        report: Report,
        config: &sl_config::Reports,
        endpoint: String,
        registered: Option<Registered>,
    ) -> bool {
        let webhook = config.webhook().map(|url| {
            let look = Appearance {
                username: config.username.clone(),
                avatar_url: config.avatar_url.clone(),
                color: config.color,
                server_name: config.server_name.clone(),
                header: config.header.clone(),
                content: config.content.clone(),
            };
            (url.to_owned(), look)
        });
        if webhook.is_none() && report.cheater.is_none() {
            return true;
        }
        self.jobs
            .try_send(Job {
                report,
                webhook,
                endpoint,
                registered,
            })
            .is_ok()
    }

    pub fn poll(&self) -> Option<Outcome> {
        self.outcomes.try_recv().ok()
    }
}

fn send(central: &ListingClient, job: &Job) -> Outcome {
    let report = &job.report;
    let mut outcome = Outcome {
        reporter: report.reporter,
        reported_net_id: report.reported_net_id,
        ..Outcome::default()
    };
    if let (Some(cheater), Some(server)) = (&report.cheater, &job.registered) {
        match central.report_cheater(server.address, server.port, cheater, &server.passcode) {
            Ok(answer) => {
                outcome.is_delivered = answer == "OK";
                outcome.messages.push(match answer.as_str() {
                    "OK" => ("Player report successfully sent.".to_owned(), "green"),
                    "ReportedUserIDAlreadyReported" => (
                        "A report for this User ID already exists!\n".to_owned(),
                        "yellow",
                    ),
                    "RateLimited" => (
                        "You are Ratelimited! Try again tomorrow.\n".to_owned(),
                        "red",
                    ),
                    other => (
                        format!("Error during **PROCESSING** player report:\n{other}"),
                        "red",
                    ),
                });
            }
            Err(error) => {
                outcome
                    .errors
                    .push(format!("A report could not be sent to Northwood: {error}"));
                outcome.messages.push((
                    "Error during **SENDING** player report.".to_owned(),
                    "yellow",
                ));
            }
        }
    }
    if let Some((url, look)) = &job.webhook {
        let players = ReportedPlayers {
            reporter_id: &report.reporter_id,
            reporter_name: &report.reporter_name,
            reported_id: &report.reported_id,
            reported_name: &report.reported_name,
            reported_net_id: report.reported_net_id,
            reason: &report.reason,
        };
        let sent = webhook_body(look, &job.endpoint, &players, chrono::Local::now())
            .and_then(|body| post_webhook(url, &body));
        match sent {
            Ok(()) if report.cheater.is_some() => {}
            Ok(()) => {
                outcome.is_delivered = true;
                outcome.messages.push((
                    "Player report successfully sent to local administrators by webhooks."
                        .to_owned(),
                    "green",
                ));
            }
            Err(error) => {
                outcome
                    .errors
                    .push(format!("Failed to send report by webhook: {error}"));
                outcome.messages.push((
                    "Failed to send report to local administrators by webhooks.".to_owned(),
                    "red",
                ));
            }
        }
    }
    outcome
}
