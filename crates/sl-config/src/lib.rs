//! Server configuration: `slrusted.toml`.
//!
//! Every setting has a default; a missing file is created from [`TEMPLATE`], which documents
//! them. Unknown keys are errors, so typos do not go unnoticed.

use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// The default configuration file, with every setting explained.
pub const TEMPLATE: &str = r#"# SL: Rusted server configuration.
# Command line flags (see --help) override these settings.

[network]
# Address to listen on: 0.0.0.0 for every IPv4 interface, :: for IPv6 (and IPv4 where the
# system allows dual stack), 127.0.0.1 for this machine only, or one interface's address.
bind = "0.0.0.0"
# UDP port.
port = 7777
# Player slots (max_players).
slots = 20
# Send rate in ticks per second (server_tickrate).
tickrate = 60
# Authenticate players through the Central Server. false: offline mode (clients must be
# offline too).
online = true

[world]
# Extracted game data (see README: tools/schema-extract and tools/asset-extract).
data = "data"
# Map seed; 0 picks a random one every start (map_seed).
seed = 0

[lobby]
# Seconds of countdown once two players are in (lobby_waiting_time).
waiting_time = 20
# Text at the top of the player list; Unity rich text works (player_list_title).
player_list_title = "<color=red>SL: Rusted</color>"

[roles]
# Teams handed out at round start, one digit per player: 0 SCPs, 1 Foundation Forces,
# 3 Scientists, 4 Class-D (team_respawn_queue).
team_queue = "4014314031441404134041434414"
# More SCP slots than there are SCPs (allow_scp_overflow).
allow_scp_overflow = false
# Seconds after the round start during which joining players still spawn (late_join_time).
late_join_time = 0.0

[gameplay]
# Teammates can hurt each other (friendly_fire), taking this share of the damage
# (friendly_fire_multiplier).
friendly_fire = false
friendly_fire_multiplier = 0.4

[warhead]
# Seconds the panels wait after a cancellation (warhead_cooldown).
cooldown = 40.0
# The start scenario with this countdown is used (warhead_tminus_start_duration).
tminus_start_duration = 90
# Minutes until the automatic start; 0 disables it (auto_warhead_start_minutes).
auto_start_minutes = 0.0
# An automatic start locks the controls (auto_warhead_lock).
auto_lock = false
# Doors open and lock with TimeToDetonate seconds left (open_doors_on_countdown).
open_doors = true
# Checkpoints lock with Isolation instead of opening (isolate_zones_on_countdown).
isolate_checkpoints = false

[decontamination]
# The LCZ decontamination is off (disable_decontamination).
disable = false

[authentication]
# Seconds a client has to authenticate (authentication_timeout).
timeout = 45
# Kick players whose token was issued to another IP address (enforce_same_ip), except on
# local addresses (no_enforcement_for_local_ip_addresses).
enforce_same_ip = true
skip_enforcement_for_local = true
# Honour global bans (use_global_bans).
use_global_bans = true
# Let one account join more than once (same_account_joining).
same_account_joining = false
"#;

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Network {
    pub bind: IpAddr,
    pub port: u16,
    pub slots: u16,
    pub tickrate: u32,
    pub online: bool,
}

impl Default for Network {
    fn default() -> Self {
        Self {
            bind: IpAddr::from([0, 0, 0, 0]),
            port: 7777,
            slots: 20,
            tickrate: 60,
            online: true,
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct World {
    pub data: PathBuf,
    /// 0 for a random seed.
    pub seed: i32,
}

impl Default for World {
    fn default() -> Self {
        Self {
            data: PathBuf::from("data"),
            seed: 0,
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Lobby {
    pub waiting_time: i16,
    pub player_list_title: String,
}

impl Default for Lobby {
    fn default() -> Self {
        Self {
            waiting_time: 20,
            player_list_title: "<color=red>SL: Rusted</color>".into(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Roles {
    pub team_queue: String,
    pub allow_scp_overflow: bool,
    pub late_join_time: f64,
}

impl Default for Roles {
    fn default() -> Self {
        Self {
            team_queue: "4014314031441404134041434414".into(),
            allow_scp_overflow: false,
            late_join_time: 0.0,
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Gameplay {
    pub friendly_fire: bool,
    pub friendly_fire_multiplier: f32,
}

impl Default for Gameplay {
    fn default() -> Self {
        Self {
            friendly_fire: false,
            friendly_fire_multiplier: 0.4,
        }
    }
}

impl Gameplay {
    /// `AttackerDamageHandler._ffMultiplier`.
    pub fn effective_friendly_fire(&self) -> f32 {
        if self.friendly_fire {
            self.friendly_fire_multiplier
        } else {
            0.0
        }
    }
}

/// `AlphaWarheadController.Start` reads these keys of `config_gameplay.txt`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Warhead {
    /// `warhead_cooldown`: seconds the panel waits after a cancellation.
    pub cooldown: f64,
    /// `warhead_tminus_start_duration`: the start scenario with this `TimeToDetonate` is used.
    pub tminus_start_duration: i32,
    /// `auto_warhead_start_minutes`: minutes until the automatic start; 0 disables it.
    pub auto_start_minutes: f32,
    /// `auto_warhead_lock`: an automatic start locks the controls.
    pub auto_lock: bool,
    /// `open_doors_on_countdown`: doors open and lock at `TimeToDetonate` left.
    pub open_doors: bool,
    /// `isolate_zones_on_countdown`: checkpoints lock instead of opening.
    pub isolate_checkpoints: bool,
}

impl Default for Warhead {
    fn default() -> Self {
        Self {
            cooldown: 40.0,
            tminus_start_duration: 90,
            auto_start_minutes: 0.0,
            auto_lock: false,
            open_doors: true,
            isolate_checkpoints: false,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Decontamination {
    /// `disable_decontamination`: the decontamination is off (`DecontaminationStatus.Disabled`).
    pub disable: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Authentication {
    pub timeout: u32,
    pub enforce_same_ip: bool,
    pub skip_enforcement_for_local: bool,
    pub use_global_bans: bool,
    pub same_account_joining: bool,
}

impl Default for Authentication {
    fn default() -> Self {
        Self {
            timeout: 45,
            enforce_same_ip: true,
            skip_enforcement_for_local: true,
            use_global_bans: true,
            same_account_joining: false,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub network: Network,
    pub world: World,
    pub lobby: Lobby,
    pub roles: Roles,
    pub gameplay: Gameplay,
    pub warhead: Warhead,
    pub decontamination: Decontamination,
    pub authentication: Authentication,
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("{0}: {1}")]
    Io(String, std::io::Error),
    #[error("{0}: {1}")]
    Parse(String, toml::de::Error),
    #[error("{0}: {1}")]
    Invalid(String, String),
}

impl Config {
    pub fn parse(text: &str, name: &str) -> Result<Self, ConfigError> {
        let config: Config =
            toml::from_str(text).map_err(|e| ConfigError::Parse(name.into(), e))?;
        config
            .validate()
            .map_err(|e| ConfigError::Invalid(name.into(), e))?;
        Ok(config)
    }

    fn validate(&self) -> Result<(), String> {
        if self.network.slots == 0 {
            return Err("network.slots must be at least 1".into());
        }
        if self.network.tickrate == 0 {
            return Err("network.tickrate must be at least 1".into());
        }
        if !self
            .roles
            .team_queue
            .chars()
            .any(|c| matches!(c, '0'..='7'))
        {
            return Err("roles.team_queue needs at least one team digit".into());
        }
        Ok(())
    }

    /// Reads the file, or creates it from [`TEMPLATE`] when it does not exist. Returns whether
    /// it was created.
    pub fn load_or_create(path: &Path) -> Result<(Self, bool), ConfigError> {
        let name = path.display().to_string();
        match std::fs::read_to_string(path) {
            Ok(text) => Ok((Self::parse(&text, &name)?, false)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                std::fs::write(path, TEMPLATE).map_err(|e| ConfigError::Io(name.clone(), e))?;
                Ok((Self::parse(TEMPLATE, &name)?, true))
            }
            Err(e) => Err(ConfigError::Io(name, e)),
        }
    }

    pub fn bind_address(&self) -> SocketAddr {
        SocketAddr::new(self.network.bind, self.network.port)
    }

    /// The configured seed, or `None` for a random one.
    pub fn seed(&self) -> Option<i32> {
        (self.world.seed >= 1).then_some(self.world.seed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_is_the_defaults() {
        assert_eq!(
            Config::parse(TEMPLATE, "template").unwrap(),
            Config::default()
        );
        assert_eq!(Config::parse("", "empty").unwrap(), Config::default());
    }

    #[test]
    fn partial_files_and_errors() {
        let c = Config::parse("[network]\nbind = \"127.0.0.1\"\nport = 7778\n", "x").unwrap();
        assert_eq!(c.bind_address(), "127.0.0.1:7778".parse().unwrap());
        assert_eq!(c.network.slots, 20);
        let v6 = Config::parse("[network]\nbind = \"::\"\n", "x").unwrap();
        assert!(v6.network.bind.is_ipv6());
        assert!(matches!(
            Config::parse("[network]\nprot = 1\n", "x"),
            Err(ConfigError::Parse(..))
        ));
        assert!(matches!(
            Config::parse("[network]\nbind = \"localhost\"\n", "x"),
            Err(ConfigError::Parse(..))
        ));
        assert!(matches!(
            Config::parse("[network]\nslots = 0\n", "x"),
            Err(ConfigError::Invalid(..))
        ));
    }
}
