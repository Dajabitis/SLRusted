//! The scenario engine: TOML scenarios of actions and assertions run against a private
//! offline server, with per-step timeouts, bounded retries for transient waits, a structured
//! JSON report and a failure snapshot (last network events + the executed step sequence).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::json;
use sl_game::roles::{is_flamingo, is_human, is_scp, parse_role, role};

use crate::bot::{Bot, NetEvent};
use crate::metrics;
use crate::server::{ServerOptions, TestServer};

/// One step of a scenario. `do` names the action; the remaining fields are its parameters.
#[derive(Clone, Debug, Deserialize)]
pub struct Step {
    #[serde(rename = "do")]
    pub action: String,
    /// Which bot the step acts on (default 0).
    #[serde(default)]
    pub bot: usize,
    /// Per-step timeout in seconds (waits only).
    pub timeout: Option<f64>,
    /// Retries for transient failures (wait timeouts), never for assertions.
    #[serde(default)]
    pub retry: u32,
    #[serde(flatten)]
    pub params: toml::Table,
}

impl Step {
    fn str(&self, key: &str) -> Result<String, String> {
        self.params
            .get(key)
            .and_then(|v| v.as_str())
            .map(str::to_owned)
            .ok_or_else(|| format!("step '{}' needs '{key}'", self.action))
    }

    fn opt_str(&self, key: &str) -> Option<String> {
        self.params
            .get(key)
            .and_then(|v| v.as_str())
            .map(str::to_owned)
    }

    fn num(&self, key: &str) -> Result<f64, String> {
        self.params
            .get(key)
            .and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
            .ok_or_else(|| format!("step '{}' needs number '{key}'", self.action))
    }

    fn opt_num(&self, key: &str) -> Option<f64> {
        self.params
            .get(key)
            .and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
    }

    fn opt_bool(&self, key: &str) -> bool {
        self.params
            .get(key)
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    }

    fn step_timeout(&self, default: f64) -> Duration {
        Duration::from_secs_f64(self.timeout.unwrap_or(default))
    }

    fn nickname_settle_delay(&self) -> Duration {
        self.step_timeout(0.2).min(Duration::from_millis(200))
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Scenario {
    pub name: String,
    #[serde(default = "default_seed")]
    pub seed: i32,
    /// Whole-scenario deadline in seconds.
    #[serde(default = "default_timeout")]
    pub timeout: f64,
    #[serde(default)]
    pub server: ServerSection,
    pub steps: Vec<Step>,
}

fn default_seed() -> i32 {
    12345
}

fn default_timeout() -> f64 {
    180.0
}

fn is_assigned_playable_role(id: i8) -> bool {
    is_human(id) || is_scp(id) || is_flamingo(id) || id == role::SCP_079
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ServerSection {
    #[serde(default)]
    pub slots: Option<u32>,
    /// Server tickrate ([network] tickrate); None keeps the server default.
    #[serde(default)]
    pub tickrate: Option<u32>,
    /// Enable the loopback Prometheus endpoint and report tick/frame percentiles
    /// plus missed tick deadlines in the JSON report.
    #[serde(default)]
    pub metrics: bool,
    /// Extra TOML for the server config.
    #[serde(default)]
    pub settings: String,
    /// Enable the offline RA password login with this password (for permission-gated paths).
    pub ra_password: Option<String>,
}

impl Scenario {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// The result of one executed step.
#[derive(Clone, Debug)]
pub struct StepResult {
    pub index: usize,
    pub action: String,
    pub ok: bool,
    pub attempts: u32,
    pub millis: u128,
    pub error: Option<String>,
}

/// The structured report of a scenario run.
pub struct Report {
    pub name: String,
    pub seed: i32,
    pub ok: bool,
    pub millis: u128,
    pub steps: Vec<StepResult>,
    /// Tick/frame percentiles and missed deadlines when the scenario enabled metrics.
    pub metrics: Option<serde_json::Value>,
    /// On failure: the failing step, the bot's last network events and the minimal reproducing
    /// sequence (the executed steps up to and including the failure).
    pub failure: Option<serde_json::Value>,
}

impl Report {
    pub fn to_json(&self) -> serde_json::Value {
        json!({
            "name": self.name,
            "seed": self.seed,
            "ok": self.ok,
            "duration_ms": self.millis as u64,
            "steps": self.steps.iter().map(|s| json!({
                "index": s.index,
                "action": s.action,
                "ok": s.ok,
                "attempts": s.attempts,
                "duration_ms": s.millis as u64,
                "error": s.error,
            })).collect::<Vec<_>>(),
            "metrics": self.metrics,
            "failure": self.failure,
        })
    }
}

/// The runtime: the server, the bots and the shared schema/templates.
pub struct Runner {
    pub server: TestServer,
    pub bots: Vec<Option<Bot>>,
    schema: sl_proto::Schema,
    templates: sl_proto::Templates,
    firearms: sl_game::firearms::FirearmTemplates,
    /// Last world point each bot was teleported to by `tp_to_bot` (the bot's own
    /// waypoint table does not cover every server anchor, so later aim math uses
    /// commanded/spawn world positions instead of relative conversions).
    teleported: std::collections::BTreeMap<usize, [f32; 3]>,
    /// Horizontal door forward recorded by `tp_to_door_point` (the door object's
    /// facing): room-side offsets for `tp_to_bot_facing` use it.
    teleported_facing: std::collections::HashMap<usize, [f32; 3]>,
    /// Player net ids captured when a `restart` step issues the command, so a
    /// later bot's `wait_restarted` still compares against the pre-restart id
    /// even when that bot finished restarting during an earlier bot's wait.
    restart_ids: std::collections::HashMap<usize, u32>,
    data: PathBuf,
    deadline: Instant,
    ra_password: Option<String>,
    last_opened_door: Option<u32>,
}

impl Runner {
    fn bot(&mut self, index: usize) -> Result<&mut Bot, String> {
        self.bots
            .get_mut(index)
            .and_then(|b| b.as_mut())
            .ok_or_else(|| format!("bot {index} is not connected"))
    }

    fn player_id(&mut self, index: usize) -> Result<i32, String> {
        self.bot(index)?
            .player_id
            .ok_or_else(|| format!("bot {index} has no player id yet"))
    }

    fn time_left(&self) -> Duration {
        self.deadline.saturating_duration_since(Instant::now())
    }

    fn capped(&self, timeout: Duration) -> Duration {
        timeout.min(self.time_left())
    }

    /// Runs one step; `Err` is a failure (assertion or action), `Ok` success.
    fn run_step(&mut self, step: &Step) -> Result<(), String> {
        let deadline = self.deadline;
        let t = |default: f64| {
            let timeout = step.step_timeout(default);
            timeout.min(deadline.saturating_duration_since(Instant::now()))
        };
        match step.action.as_str() {
            "join" | "late_join" => {
                let nick = step
                    .opt_str("nick")
                    .unwrap_or_else(|| format!("Bot{}", step.bot));
                let mut bot = Bot::connect_with(
                    self.server.addr,
                    self.schema.clone(),
                    self.templates.clone(),
                    t(40.0),
                    || self.poll_bots(),
                )?;
                bot.wait_joined_with(t(60.0), || self.poll_bots())?;
                let _ = bot.set_nick(&nick);
                // Give the nickname command a moment to reach the server.
                bot.wait_until_with(
                    self.capped(step.nickname_settle_delay()),
                    |_| false,
                    || self.poll_bots(),
                )?;
                if self.bots.len() <= step.bot {
                    self.bots.resize_with(step.bot + 1, || None);
                }
                self.bots[step.bot] = Some(bot);
                Ok(())
            }
            // Connects, and does not expect to get in at once.
            "knock" => {
                let bot = Bot::connect_with(
                    self.server.addr,
                    self.schema.clone(),
                    self.templates.clone(),
                    t(40.0),
                    || self.poll_bots(),
                )?;
                if self.bots.len() <= step.bot {
                    self.bots.resize_with(step.bot + 1, || None);
                }
                self.bots[step.bot] = Some(bot);
                Ok(())
            }
            "wait_popup" => {
                let needle = step.str("contains")?;
                let seen = self.wait_for_bot(step.bot, t(10.0), |b| {
                    b.popup.as_ref().is_some_and(|text| text.contains(&needle))
                })?;
                let bot = self.bot(step.bot)?;
                if !seen {
                    Err(format!("popup is {:?}, not {needle:?}", bot.popup))
                } else if bot.scene_seen {
                    Err("got the scene while waiting".into())
                } else {
                    Ok(())
                }
            }
            // Let in after a wait: the popup is gone and the player is there.
            "wait_entered" => {
                let entered = self.wait_for_bot(step.bot, t(60.0), |b| b.net_id != 0)?;
                let bot = self.bot(step.bot)?;
                if !entered || bot.popup.is_some() {
                    Err(format!("entered: {entered}, popup: {:?}", bot.popup))
                } else {
                    Ok(())
                }
            }
            "wait_disconnected" => {
                // Waiting on a bot that is disconnected fails.
                let _ = self.wait_for_bot(step.bot, t(10.0), |b| b.disconnected.is_some());
                if self.bot(step.bot)?.disconnected.is_some() {
                    Ok(())
                } else {
                    Err("still connected".into())
                }
            }
            "console" => self.server.console(&step.str("line")?),
            "clear_events" => {
                for bot in self.bots.iter_mut().flatten() {
                    bot.events.clear();
                }
                Ok(())
            }
            "wait_log" => {
                let needle = step.str("contains")?;
                let until = Instant::now() + t(30.0);
                while Instant::now() < until {
                    self.poll_bots()?;
                    if self.server.log_text().contains(&needle) {
                        return Ok(());
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(format!("log never contained {needle:?}"))
            }
            "sleep" => {
                let seconds = step.num("seconds")?;
                let until = Instant::now() + Duration::from_secs_f64(seconds).min(self.time_left());
                while Instant::now() < until {
                    self.poll_bots()?;
                    std::thread::sleep(Duration::from_millis(10));
                }
                Ok(())
            }
            "forceclass" => {
                let id = self.player_id(step.bot)?;
                let role_name = step.str("role")?;
                let role_id = parse_role(&role_name).ok_or(format!("unknown role {role_name}"))?;
                self.server
                    .console(&format!("/forceclass {id} {role_name}"))?;
                let ok = self.wait_for_bot(step.bot, t(30.0), |b| {
                    b.role.as_ref().is_some_and(|r| r.role == role_id)
                })?;
                if ok {
                    Ok(())
                } else {
                    Err(format!("role {role_name} never synced"))
                }
            }
            "wait_role" => {
                let role_name = step.str("role")?;
                let role_id = parse_role(&role_name).ok_or(format!("unknown role {role_name}"))?;
                let ok = self.wait_for_bot(step.bot, t(30.0), |b| {
                    b.role.as_ref().is_some_and(|r| r.role == role_id)
                })?;
                if ok {
                    Ok(())
                } else {
                    Err(format!("role {role_name} not active"))
                }
            }
            "wait_assigned_role" => {
                let ok = self.wait_for_bot(step.bot, t(30.0), |b| {
                    b.role
                        .as_ref()
                        .is_some_and(|r| is_assigned_playable_role(r.role))
                })?;
                if ok {
                    Ok(())
                } else {
                    Err("no playable role was synced".into())
                }
            }
            "tp" => {
                let id = self.player_id(step.bot)?;
                let (x, y, z) = (step.num("x")?, step.num("y")?, step.num("z")?);
                self.server.console(&format!("tp {id} {x} {y} {z}"))?;
                let ok = self.wait_for_bot(step.bot, t(10.0), |b| {
                    b.events
                        .iter()
                        .any(|(_, e)| matches!(e, NetEvent::PositionOverride(_)))
                })?;
                if ok {
                    Ok(())
                } else {
                    Err("no position override after tp".into())
                }
            }
            "tp_to_object" => {
                // Teleport next to a spawned object (by net id), then wait for the override.
                let target = step.num("net_id")? as u32;
                let id = self.player_id(step.bot)?;
                let position = self
                    .bot(step.bot)?
                    .world
                    .objects
                    .get(&target)
                    .map(|o| o.spawn.position)
                    .ok_or(format!("object {target} not spawned"))?;
                self.server.console(&format!(
                    "tp {id} {} {} {}",
                    position[0],
                    position[1] + 0.2,
                    position[2]
                ))?;
                let ok = self.wait_for_bot(step.bot, t(10.0), |b| {
                    b.events
                        .iter()
                        .any(|(_, e)| matches!(e, NetEvent::PositionOverride(_)))
                })?;
                if ok {
                    Ok(())
                } else {
                    Err("no position override after tp".into())
                }
            }
            "tp_to_bot" => {
                // Teleport next to another bot. The base point is the target player
                // object's spawn position as this bot received it (world coordinates
                // straight from the spawn broadcast; the bot's waypoint table does
                // not cover every server anchor, so relative conversions can lie).
                let target_bot = step.num("target_bot")? as usize;
                let target_net_id = self.bot(target_bot)?.net_id;
                // Prefer the target's last commanded teleport point (its player
                // object spawn position predates any forceclass/teleport moves).
                let point = self
                    .teleported
                    .get(&target_bot)
                    .copied()
                    .or_else(|| {
                        self.bot(step.bot)
                            .ok()
                            .and_then(|b| b.world.objects.get(&target_net_id))
                            .map(|o| o.spawn.position)
                    })
                    .ok_or("target bot object not spawned for this bot")?;
                let offset =
                    [0, 1, 2].map(|i| step.opt_num(["dx", "dy", "dz"][i]).unwrap_or(0.0) as f32);
                let dest = [
                    point[0] + offset[0],
                    point[1] + offset[1],
                    point[2] + offset[2],
                ];
                let id = self.player_id(step.bot)?;
                self.server
                    .console(&format!("tp {id} {} {} {}", dest[0], dest[1], dest[2]))?;
                self.teleported.insert(step.bot, dest);
                let ok = self.wait_for_bot(step.bot, t(10.0), |b| {
                    b.events
                        .iter()
                        .any(|(_, e)| matches!(e, NetEvent::PositionOverride(_)))
                })?;
                if ok {
                    Ok(())
                } else {
                    Err("no position override after tp_to_bot".into())
                }
            }
            "tp_to_nearest_pickup" => {
                // Teleport onto the nearest floor pickup (spawn-broadcast world
                // position): a known, conversion-free anchor point for the bot.
                let teleported_point = self.teleported.get(&step.bot).copied();
                let point = {
                    let bot = self.bot(step.bot)?;
                    let reference = teleported_point
                        .or_else(|| bot.world.objects.get(&bot.net_id).map(|o| o.spawn.position))
                        .ok_or("bot object not spawned")?;
                    let mut best: Option<([f32; 3], f32)> = None;
                    for object in bot.world.objects.values() {
                        let is_pickup = object
                            .components
                            .values()
                            .any(|c| c.var("Info").is_some_and(|v| v.get("ItemId").is_some()));
                        if !is_pickup {
                            continue;
                        }
                        let p = object.spawn.position;
                        let d: f32 = (0..3).map(|i| (reference[i] - p[i]).powi(2)).sum();
                        if best.is_none_or(|(_, bd)| d < bd) {
                            best = Some((p, d));
                        }
                    }
                    best.map(|(p, _)| p).ok_or("no floor pickup in the map")?
                };
                let dest = [point[0], point[1] + 0.2, point[2]];
                let id = self.player_id(step.bot)?;
                self.server
                    .console(&format!("tp {id} {} {} {}", dest[0], dest[1], dest[2]))?;
                self.teleported.insert(step.bot, dest);
                let ok = self.wait_for_bot(step.bot, t(10.0), |b| {
                    b.events
                        .iter()
                        .any(|(_, e)| matches!(e, NetEvent::PositionOverride(_)))
                })?;
                if ok {
                    Ok(())
                } else {
                    Err("no position override after tp_to_nearest_pickup".into())
                }
            }
            "interact" => {
                let target = step.num("net_id")? as u32;
                let collider = step.opt_num("collider").unwrap_or(0.0) as u8;
                self.bot(step.bot)?.interact(target, collider)
            }
            "open_locker" => {
                // Opens every chamber of one locker of this prefab, standing in
                // front of it, and waits for `OpenedChambers` to say so.
                self.open_locker(step)
            }
            "open_door" => {
                // Finds the closest door the bot can open, teleports to its button, interacts
                // and waits for TargetState = open in the door's EntityState.
                self.open_door(step)
            }
            "ordinary_door_witness" => self.ordinary_door_witness(step),
            "tp_to_door_point" => self.tp_to_door_point(step),
            "tp_to_bot_facing" => {
                // Teleport to `dist` metres from the target bot along the door
                // forward recorded for it (room side of the door): point-blank
                // shooting geometry that cannot land inside the door's wall.
                let target_bot = step.num("target_bot")? as usize;
                let dist = step.opt_num("dist").unwrap_or(0.9) as f32;
                let base = self
                    .teleported
                    .get(&target_bot)
                    .copied()
                    .ok_or("target bot has no recorded teleport point")?;
                let facing = self
                    .teleported_facing
                    .get(&target_bot)
                    .copied()
                    .or_else(|| self.teleported_facing.get(&step.bot).copied())
                    .ok_or("target bot has no recorded door facing")?;
                let dest = sl_game::geometry::add(base, sl_game::geometry::scale(facing, dist));
                let id = self.player_id(step.bot)?;
                self.server
                    .console(&format!("tp {id} {} {} {}", dest[0], dest[1], dest[2]))?;
                self.teleported.insert(step.bot, dest);
                self.teleported_facing.insert(step.bot, facing);
                let ok = self.wait_for_bot(step.bot, t(10.0), |b| {
                    b.events
                        .iter()
                        .any(|(_, e)| matches!(e, NetEvent::PositionOverride(_)))
                })?;
                if ok {
                    Ok(())
                } else {
                    Err("no position override after tp_to_bot_facing".into())
                }
            }
            "give" => {
                let id = self.player_id(step.bot)?;
                let item = step.str("item")?;
                let item_type = parse_item(&item)?;
                // GiveCommand.ParseItems accepts numeric ItemType ids only.
                self.server.console(&format!("/give {id} {item_type}"))?;
                let timeout = self.capped(step.step_timeout(10.0));
                let ok = self.wait_for_bot(step.bot, timeout, |b| {
                    b.inventory.iter().any(|(t, _)| *t == item_type)
                })?;
                if ok {
                    Ok(())
                } else {
                    Err(format!("item {item} never arrived in inventory"))
                }
            }
            "select" => {
                let item = step.str("item")?;
                let item_type = parse_item(&item)?;
                let bot = self.bot(step.bot)?;
                let serial = bot
                    .inventory
                    .iter()
                    .find(|(t, _)| *t == item_type)
                    .map(|(_, s)| *s)
                    .ok_or(format!("item {item} not in inventory"))?;
                bot.select_item(serial)
            }
            "drop" => {
                let item = step.str("item")?;
                let item_type = parse_item(&item)?;
                let throw = step.opt_bool("throw");
                let bot = self.bot(step.bot)?;
                let serial = bot
                    .inventory
                    .iter()
                    .find(|(t, _)| *t == item_type)
                    .map(|(_, s)| *s)
                    .ok_or(format!("item {item} not in inventory"))?;
                bot.drop_item(serial, throw)?;
                let ok = self.wait_for_bot(step.bot, t(10.0), |b| {
                    !b.inventory
                        .iter()
                        .any(|(t, s)| *t == item_type && *s == serial)
                })?;
                if ok {
                    Ok(())
                } else {
                    Err("dropped item stayed in inventory".into())
                }
            }
            "pickup" => {
                // Teleports to the nearest floor pickup and collects it with the search protocol.
                self.pickup_nearest(step)
            }
            "shoot" => self.shoot(step),
            "reload" => self.reload(step),
            "effect" => {
                let id = self.player_id(step.bot)?;
                let name = step.str("name")?;
                let intensity = step.opt_num("intensity").unwrap_or(1.0) as u32;
                let duration = step.opt_num("duration").unwrap_or(5.0);
                self.server
                    .console(&format!("/effect {name} {intensity} {duration} {id}"))
            }
            "kill" => {
                let id = self.player_id(step.bot)?;
                self.server.console(&format!("/kill {id}"))?;
                let ok = self.wait_for_bot(step.bot, t(15.0), |b| {
                    b.role.as_ref().is_some_and(|r| r.role == role::SPECTATOR)
                })?;
                if ok {
                    Ok(())
                } else {
                    Err("death did not turn the bot into a spectator".into())
                }
            }
            "report" => {
                let target_bot = step.num("target_bot")? as usize;
                let target = self
                    .bots
                    .get(target_bot)
                    .and_then(|b| b.as_ref())
                    .map(|b| b.net_id)
                    .ok_or("report target not connected")?;
                let reason = step.str("reason")?;
                let to_northwood = step.opt_bool("to_northwood");
                self.bot(step.bot)?.report(target, &reason, to_northwood)
            }
            // A line in the player's own console, such as `.help`. Needs `ra_login` for the channel.
            "game_console" => {
                let line = step.str("line")?;
                self.bot(step.bot)?.game_console(&line)
            }
            "spectate" => {
                let target_bot = step.opt_num("target_bot").unwrap_or(0.0) as usize;
                let target = self
                    .bots
                    .get(target_bot)
                    .and_then(|b| b.as_ref())
                    .map(|b| b.net_id)
                    .ok_or("spectate target not connected")?;
                self.bot(step.bot)?.spectate(target);
                Ok(())
            }
            "restart" => {
                self.teleported.clear();
                self.teleported_facing.clear();
                self.restart_ids = self
                    .bots
                    .iter()
                    .enumerate()
                    .filter_map(|(i, b)| b.as_ref().map(|b| (i, b.net_id)))
                    .collect();
                self.server.console("roundrestart")?;
                Ok(())
            }
            "wait_restarted" => {
                // A fast restart: NotReady, RoundRestartMessage, a new Scene + Seed, then the
                // bot re-readies and gets a fresh player object.
                let old_net_id = self
                    .restart_ids
                    .get(&step.bot)
                    .copied()
                    .unwrap_or_else(|| self.bot(step.bot).map(|b| b.net_id).unwrap_or(0));
                let ok = self.wait_for_bot(step.bot, t(60.0), |b| {
                    b.world.restart.is_some()
                        && b.net_id != 0
                        && b.net_id != old_net_id
                        && b.world.spawn_finished
                })?;
                if ok {
                    Ok(())
                } else {
                    Err("round restart did not complete".into())
                }
            }
            "arrival_repeat_add_player" => self.arrival_repeat_add_player(step),
            "reconnect" => {
                let nick = step
                    .opt_str("nick")
                    .unwrap_or_else(|| format!("Bot{}", step.bot));
                if let Some(mut bot) = self.bots.get_mut(step.bot).and_then(|b| b.take()) {
                    bot.disconnect();
                    // Let the server process the disconnect.
                    std::thread::sleep(Duration::from_millis(300));
                }
                let mut bot = Bot::connect_with(
                    self.server.addr,
                    self.schema.clone(),
                    self.templates.clone(),
                    t(40.0),
                    || self.poll_bots(),
                )?;
                bot.wait_joined_with(t(60.0), || self.poll_bots())?;
                let _ = bot.set_nick(&nick);
                if self.bots.len() <= step.bot {
                    self.bots.resize_with(step.bot + 1, || None);
                }
                self.bots[step.bot] = Some(bot);
                Ok(())
            }
            "disconnect" => {
                if let Some(mut bot) = self.bots.get_mut(step.bot).and_then(|b| b.take()) {
                    bot.disconnect();
                }
                Ok(())
            }
            "ra_login" => {
                let password = step
                    .opt_str("password")
                    .or_else(|| self.ra_password.clone())
                    .ok_or("ra_login needs a password (step or server.ra_password)")?;
                let bot = self.bot(step.bot)?;
                bot.password_login(&password)?;
                // The override group arrives as a ServerRoles delta (the badge text).
                let timeout = t(10.0);
                let granted = self.wait_for_bot(step.bot, timeout, |b| b.ra_granted)?;
                let bot = self.bot(step.bot)?;
                if bot.disconnected.is_some() {
                    Err(format!(
                        "password login disconnected: {:?}",
                        bot.disconnected
                    ))
                } else if !granted {
                    Err("password login did not grant a group (wrong password or salt?)".into())
                } else {
                    Ok(())
                }
            }
            "sss_example" => {
                let index = step.num("index")? as u32;
                self.server
                    .console(&format!("/sssimplementationexample {index}"))
            }
            "sss_respond_null" => {
                // Answers a plaintext setting with a null string (the SSS regression), or with `text`.
                let label = step.str("label")?;
                let bot = self.bot(step.bot)?;
                let entry = bot
                    .sss_entries
                    .iter()
                    .find(|e| e.type_code == 5 && e.label.contains(&label))
                    .ok_or(format!("no plaintext setting labelled {label:?}"))?
                    .clone();
                let mut w = mirror_proto::NetworkWriter::new();
                w.write_string(step.opt_str("text").as_deref());
                bot.sss_respond(entry.type_code, entry.id, w.as_bytes());
                // The server must not disconnect over a legal null value.
                let _ = self.wait_for_bot(step.bot, t(3.0), |_| false)?;
                let bot = self.bot(step.bot)?;
                if bot.disconnected.is_some() {
                    Err(format!(
                        "null plaintext disconnected: {:?}",
                        bot.disconnected
                    ))
                } else {
                    Ok(())
                }
            }
            "fpc" => {
                let state = step.opt_num("state").unwrap_or(2.0) as u8;
                let bot = self.bot(step.bot)?;
                let position = bot
                    .role
                    .as_ref()
                    .and_then(|r| r.position)
                    .unwrap_or(sl_game::waypoints::RelativePosition::NONE);
                bot.send_fpc(&sl_game::fpc::SyncData {
                    movement_state: state,
                    position: Some(position),
                    rotation: Some((0, 0)),
                    custom: false,
                });
                Ok(())
            }
            "assert" => self.assert(step),
            other => Err(format!("unknown action {other:?}")),
        }
    }

    fn poll_bots(&mut self) -> Result<(), String> {
        for bot in self.bots.iter_mut().flatten() {
            bot.poll()?;
        }
        Ok(())
    }

    /// Wait for one bot while continuing to service every other connected bot.
    fn wait_for_bot(
        &mut self,
        index: usize,
        timeout: Duration,
        predicate: impl FnMut(&Bot) -> bool,
    ) -> Result<bool, String> {
        if index >= self.bots.len() {
            return Err(format!("bot {index} is not connected"));
        }
        let (before, remaining) = self.bots.split_at_mut(index);
        let (target, after) = remaining.split_first_mut().ok_or("missing target bot")?;
        let target = target
            .as_mut()
            .ok_or_else(|| format!("bot {index} is not connected"))?;
        target.wait_until_with(timeout, predicate, || {
            for bot in before.iter_mut().chain(after.iter_mut()).flatten() {
                bot.poll()?;
            }
            Ok(())
        })
    }

    fn tp_to_door_point(&mut self, step: &Step) -> Result<(), String> {
        // Teleport onto a door button point: a floor-backed anchor (pickup
        // points can float inside lockers/shelves, where the motor drops the
        // player through the world). The door is the smallest-net-id candidate,
        // so with a fixed map seed every bot and every run picks the same door
        // and the surrounding geometry is identical across runs.
        let t = self.capped(step.step_timeout(15.0));
        let (point, facing) = {
            let bot = self.bot(step.bot)?;
            let (net_id, _, point) = bot
                .world
                .objects
                .values()
                .filter_map(|o| {
                    let template = o.template.as_ref()?;
                    let door_index = template
                        .behaviours
                        .iter()
                        .position(|b| b.door.is_some() && !b.path.contains('/'))?;
                    let door_script = &template.behaviours[door_index].script;
                    let door_object = template.behaviours[door_index]
                        .path
                        .rsplit('/')
                        .next()
                        .unwrap_or("");
                    template.colliders.iter().find_map(|c| {
                        let target = c.target.as_ref()?;
                        (target.script == *door_script && target.object == door_object).then(|| {
                            (
                                o.spawn.net_id,
                                local_to_world(o.spawn.position, o.spawn.rotation, c.point),
                            )
                        })
                    })
                })
                .min_by_key(|(net_id, _)| *net_id)
                .map(|(net_id, point)| (net_id, 0u8, point))
                .ok_or("no door with a button in the map")?;
            let rotation = bot
                .world
                .objects
                .get(&net_id)
                .map(|o| o.spawn.rotation)
                .unwrap_or([0.0, 0.0, 0.0, 1.0]);
            let mut forward = sl_game::geometry::rotate(rotation, [0.0, 0.0, 1.0]);
            forward[1] = 0.0;
            let forward = sl_game::geometry::normalized(forward);
            let forward = if forward == [0.0; 3] {
                [0.0, 0.0, 1.0]
            } else {
                forward
            };
            (point, forward)
        };
        self.teleported_facing.insert(step.bot, facing);
        let id = self.player_id(step.bot)?;
        self.server
            .console(&format!("tp {id} {} {} {}", point[0], point[1], point[2]))?;
        self.teleported.insert(step.bot, point);
        let ok = self.wait_for_bot(step.bot, t, |b| {
            b.events
                .iter()
                .any(|(_, e)| matches!(e, NetEvent::PositionOverride(_)))
        })?;
        if ok {
            Ok(())
        } else {
            Err("no position override after tp_to_door_point".into())
        }
    }

    fn open_door(&mut self, step: &Step) -> Result<(), String> {
        let t = self.capped(step.step_timeout(30.0));
        let bot = self.bot(step.bot)?;
        let position = bot.position().ok_or("bot has no position (no role yet)")?;
        let (net_id, collider, point) =
            door_point(bot, position, false).ok_or("no door with a button in the map")?;
        let id = self.player_id(step.bot)?;
        self.server
            .console(&format!("tp {id} {} {} {}", point[0], point[1], point[2]))?;
        self.wait_for_bot(step.bot, t, |b| {
            b.events
                .iter()
                .any(|(_, e)| matches!(e, NetEvent::PositionOverride(_)))
        })?;
        self.bot(step.bot)?.interact(net_id, collider)?;
        let ok = self.wait_for_bot(step.bot, t, |b| {
            b.world
                .objects
                .get(&net_id)
                .and_then(|o| o.var("Interactables.Interobjects.BasicDoor", "TargetState"))
                .and_then(|v| v.as_bool())
                == Some(true)
                || b.world
                    .objects
                    .get(&net_id)
                    .map(|o| {
                        o.components
                            .values()
                            .any(|c| c.var("TargetState").and_then(|v| v.as_bool()) == Some(true))
                    })
                    .unwrap_or(false)
        })?;
        if ok {
            self.last_opened_door = Some(net_id);
            Ok(())
        } else {
            Err(format!(
                "door {net_id} did not open (permissions or distance?)"
            ))
        }
    }

    // Arrival regression only: resend the stock handshake request on the same live peer.
    fn arrival_repeat_add_player(&mut self, step: &Step) -> Result<(), String> {
        let deadline = Instant::now() + self.capped(step.step_timeout(10.0));
        let old_log = self.server.log_text();
        let bot = self.bot(step.bot)?;
        let net = bot.net_id;
        if net == 0 || !bot.world.spawn_finished || bot.disconnected.is_some() {
            return Err("duplicate AddPlayer needs a fully joined live bot".into());
        }
        bot.send_messages(&[mirror_proto::Message::AddPlayer.encode()]);
        loop {
            self.poll_bots()?;
            let bot = self.bot(step.bot)?;
            if bot.net_id != net || bot.disconnected.is_some() {
                return Err("duplicate AddPlayer changed or disconnected the live bot".into());
            }
            let log = self.server.log_text();
            let delta = log
                .strip_prefix(old_log.as_str())
                .ok_or("server log was replaced")?;
            if delta
                .lines()
                .any(|line| line.contains(" asked for a second player"))
            {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err("server did not reject the repeated AddPlayer".into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    // Installed offline CLI fixture: use the same Bot::interact protocol command and
    // require a new state edge, unlike a generic scenario which accepts already open.
    fn ordinary_door_witness(&mut self, step: &Step) -> Result<(), String> {
        let timeout = self.capped(step.step_timeout(15.0));
        let bot = self.bot(step.bot)?;
        let position = bot.position().ok_or("bot has no role position")?;
        let (target, collider, point) =
            door_point(bot, position, true).ok_or("no closed, authored ordinary door 12m away")?;
        let player_net = bot.net_id;
        let player_id = self.player_id(step.bot)?;
        let old_log = self.server.log_text();
        self.bot(step.bot)?.interact(target, collider)?;
        // Require the real ordinary command handler to report the negative request
        // before teleporting; do not make a local NoOp or hide a missing command.
        let deadline = Instant::now() + timeout;
        loop {
            let log = self.server.log_text();
            let delta = log
                .strip_prefix(old_log.as_str())
                .ok_or("server log was replaced")?;
            if delta.lines().any(|line| {
                line.contains("connection ") && line.contains(": door interaction Ignored")
            }) {
                break;
            }
            if Instant::now() >= deadline {
                return Err("server did not ignore the distant interaction".into());
            }
            self.poll_bots()?;
            std::thread::sleep(Duration::from_millis(20));
        }
        let old_event = self
            .bot(step.bot)?
            .events
            .back()
            .map_or(-1.0, |(time, _)| *time);
        self.server.console(&format!(
            "tp {player_id} {} {} {}",
            point[0], point[1], point[2]
        ))?;
        if !self.wait_for_bot(step.bot, timeout, |b| {
            b.events.iter().any(|(time, event)| {
                *time > old_event && matches!(event, NetEvent::PositionOverride(_))
            })
        })? || door_target_state(self.bot(step.bot)?, target) != Some(false)
        {
            return Err("no fresh teleport acknowledgement, or door did not stay closed".into());
        }
        self.bot(step.bot)?.interact(target, collider)?;
        if !self.wait_for_bot(step.bot, timeout, |b| {
            door_target_state(b, target) == Some(true)
        })? {
            return Err(format!(
                "ordinary door {target} did not transition closed to open"
            ));
        }
        eprintln!(
            "DOOR_ROUTE_CLIENT target={target} collider={collider} actor_net={player_net} actor_id={player_id} before=0 after=1"
        );
        Ok(())
    }

    fn open_locker(&mut self, step: &Step) -> Result<(), String> {
        let name = step.str("object")?;
        let chambers = step.num("chambers")? as u8;
        let id = self.player_id(step.bot)?;
        let bot = self.bot(step.bot)?;
        let (locker, at, turn) = bot
            .world
            .objects
            .iter()
            .filter(|(_, o)| o.template.as_ref().is_some_and(|t| t.object == name))
            .map(|(net_id, o)| (*net_id, o.spawn.position, o.spawn.rotation))
            .min_by_key(|(net_id, ..)| *net_id)
            .ok_or(format!("no {name} in this facility"))?;
        let pickups = |bot: &Bot| {
            let is_pickup = |o: &&crate::bot::BotObject| {
                let mut components = o.components.values();
                components.any(|c| c.var("Info").is_some_and(|v| v.get("ItemId").is_some()))
            };
            bot.world.objects.values().filter(is_pickup).count()
        };
        let before = pickups(bot);
        let ahead = sl_game::geometry::rotate(turn, [0.0, 0.0, 1.0]);
        self.server.console(&format!(
            "tp {id} {} {} {}",
            at[0] + ahead[0],
            at[1] + 1.0,
            at[2] + ahead[2]
        ))?;
        self.wait_for_bot(step.bot, Duration::from_secs(1), |_| false)?;
        for chamber in 0..chambers {
            self.bot(step.bot)?.interact(locker, chamber)?;
            self.wait_for_bot(step.bot, Duration::from_millis(300), |_| false)?;
        }
        let expected = (1u64 << chambers) - 1;
        let timeout = self.capped(step.step_timeout(5.0));
        let opened = |bot: &Bot| {
            let mut components = bot.world.objects.get(&locker)?.components.values();
            components.find_map(|c| c.var("OpenedChambers")?.as_u64())
        };
        self.wait_for_bot(step.bot, timeout, |b| opened(b) == Some(expected))?;
        let bot = self.bot(step.bot)?;
        let state = opened(bot);
        println!(
            "{name} {locker}: opened {state:?}, {} more pickups",
            pickups(bot) as i64 - before as i64
        );
        if state == Some(expected) {
            Ok(())
        } else {
            Err(format!(
                "{name} {locker} has {state:?} open, expected {expected}"
            ))
        }
    }

    fn pickup_nearest(&mut self, step: &Step) -> Result<(), String> {
        let t = self.capped(step.step_timeout(30.0));
        // Reference point for candidate ordering: the last commanded teleport
        // destination when the bot was moved with tp verbs (its waypoint-table
        // position can be wrong for anchors the table does not cover).
        let teleported_point = self.teleported.get(&step.bot).copied();
        let bot = self.bot(step.bot)?;
        let position = teleported_point
            .or_else(|| bot.position())
            .ok_or("bot has no position (no role yet)")?;
        // Floor pickups: spawned objects with a PickupSyncInfo (Info SyncVar), sorted by
        // distance. Try the nearest few: a pickup can sit behind a wall or inside a locker
        // where the search distance check refuses it, so fall through to the next candidate.
        let mut candidates: Vec<(u32, [f32; 3], f32)> = Vec::new();
        for object in bot.world.objects.values() {
            let is_pickup = object
                .components
                .values()
                .any(|c| c.var("Info").is_some_and(|v| v.get("ItemId").is_some()));
            if !is_pickup {
                continue;
            }
            let p = object.spawn.position;
            let d: f32 = (0..3).map(|i| (position[i] - p[i]).powi(2)).sum();
            candidates.push((object.spawn.net_id, p, d));
        }
        candidates.sort_by(|a, b| a.2.total_cmp(&b.2));
        if candidates.is_empty() {
            return Err("no floor pickup in the map".into());
        }
        let id = self.player_id(step.bot)?;
        for (net_id, point, _) in candidates.into_iter().take(5) {
            self.server
                .console(&format!("tp {id} {} {} {}", point[0], point[1], point[2]))?;
            self.wait_for_bot(step.bot, t, |b| {
                b.events
                    .iter()
                    .any(|(_, e)| matches!(e, NetEvent::PositionOverride(_)))
            })?;
            // Let the motor settle at the teleported position before searching.
            let _ = self.wait_for_bot(step.bot, Duration::from_millis(300).min(t), |_| false)?;
            let bot = self.bot(step.bot)?;
            let before = bot.inventory.len();
            bot.search(42, net_id);
            let ok = self.wait_for_bot(step.bot, Duration::from_secs(5).min(t), |b| {
                b.inventory.len() > before && !b.world.objects.contains_key(&net_id)
            })?;
            if ok {
                let bot = self.bot(step.bot)?;
                let serials: Vec<u16> = bot.inventory.iter().map(|(_, s)| *s).collect();
                bot.confirm_acquisition(&serials)?;
                self.teleported.insert(step.bot, point);
                return Ok(());
            }
        }
        Err("no nearby pickup could be collected".into())
    }

    /// `AutomaticActionModule.MessageHeader.CmdShoot` requests (`shots` of them, spaced by
    /// `interval` seconds): the autosync payload carries the backtrack (owner position, aim
    /// quaternion, claimed target) the server resolves hits from. `sky = true` fires upward
    /// with no claimed target (spending magazine ammunition without hitting anyone).
    fn shoot(&mut self, step: &Step) -> Result<(), String> {
        let item_type = parse_item(&step.str("item")?)?;
        let action = self
            .firearms
            .get(item_type)
            .ok_or_else(|| format!("no firearm template for item {item_type}"))?
            .action_sync_id();
        let shots = step.opt_num("shots").unwrap_or(1.0);
        if !(1.0..=200.0).contains(&shots) {
            return Err(format!("shoot: implausible shot count {shots}"));
        }
        let interval =
            Duration::from_secs_f64(step.opt_num("interval").unwrap_or(0.15).clamp(0.0, 5.0));
        // World position without waypoint conversion: the last commanded
        // `tp_to_bot` destination, else this bot's own spawn broadcast point.
        let teleported_point = self.teleported.get(&step.bot).copied();
        let (serial, owner_pos, owner_world) = {
            let bot = self.bot(step.bot)?;
            let serial = bot
                .inventory
                .iter()
                .find(|(t, _)| *t == item_type)
                .map(|(_, s)| *s)
                .ok_or_else(|| format!("item {item_type} not in shooter inventory"))?;
            let rel = bot
                .role
                .as_ref()
                .and_then(|r| r.position)
                .ok_or("shooter has no position (no role yet)")?;
            let world = teleported_point
                .or_else(|| bot.world.objects.get(&bot.net_id).map(|o| o.spawn.position))
                .ok_or("shooter has no world position")?;
            (serial, rel, world)
        };
        let (quat, target_pid, target_pos) = if step.opt_bool("sky") {
            let to = sl_game::geometry::add(owner_world, [0.0, 10.0, 0.5]);
            (aim_quaternion(owner_world, to), 0, owner_pos)
        } else {
            let target_bot = step.num("target_bot")? as usize;
            let target = self.bot(target_bot)?;
            let trel = target
                .role
                .as_ref()
                .and_then(|r| r.position)
                .ok_or("target bot has no position (no role yet)")?;
            let tpid = target.player_id.ok_or("target bot has no player id")?;
            let target_net_id = target.net_id;
            // The victim's world point: its last commanded teleport destination
            // when it was moved with tp verbs, else the spawn broadcast point as
            // the SHOOTER received it (no waypoint-table conversion on either side).
            let teleported_target = self.teleported.get(&target_bot).copied();
            let tworld = teleported_target
                .or_else(|| {
                    self.bot(step.bot)
                        .ok()
                        .and_then(|b| b.world.objects.get(&target_net_id))
                        .map(|o| o.spawn.position)
                })
                .ok_or("target bot object not spawned for the shooter")?;
            let from = sl_game::geometry::add(owner_world, [0.0, 1.55, 0.0]);
            let to = sl_game::geometry::add(tworld, [0.0, 1.0, 0.0]);
            (aim_quaternion(from, to), tpid, trel)
        };
        let payload = shoot_payload(action, owner_pos, quat, target_pid, target_pos);
        let mut w = mirror_proto::NetworkWriter::new();
        sl_game::firearms::write_autosync(&mut w, serial, item_type, &payload);
        let message = w.into_bytes();
        let id = mirror_proto::message_id(sl_game::firearms::AUTOSYNC_MESSAGE);
        for _ in 0..shots as usize {
            self.bot(step.bot)?.send_message(id, &message);
            self.poll_bots()?;
            if !interval.is_zero() {
                std::thread::sleep(interval.min(self.time_left()));
            }
        }
        Ok(())
    }

    /// `AnimatorReloaderModuleBase.ReloaderMessageHeader.Reload` (0) for one inventory firearm.
    /// The caller waits out the reload animation (a `sleep` step); a refused request (busy,
    /// full magazine, no reserve) surfaces as the following shots dealing no damage.
    fn reload(&mut self, step: &Step) -> Result<(), String> {
        let item_type = parse_item(&step.str("item")?)?;
        let reloader = self
            .firearms
            .get(item_type)
            .ok_or_else(|| format!("no firearm template for item {item_type}"))?
            .reloader_sync_id();
        let serial = {
            let bot = self.bot(step.bot)?;
            bot.inventory
                .iter()
                .find(|(t, _)| *t == item_type)
                .map(|(_, s)| *s)
                .ok_or_else(|| format!("item {item_type} not in inventory"))?
        };
        let mut w = mirror_proto::NetworkWriter::new();
        sl_game::firearms::write_autosync(&mut w, serial, item_type, &[reloader, 0]);
        self.bot(step.bot)?.send_message(
            mirror_proto::message_id(sl_game::firearms::AUTOSYNC_MESSAGE),
            &w.into_bytes(),
        );
        self.poll_bots()?;
        Ok(())
    }

    fn assert(&mut self, step: &Step) -> Result<(), String> {
        let check = step.str("check")?;
        match check.as_str() {
            "rpc_only_to" => {
                let signature = step.str("signature")?;
                let script = step.str("component")?;
                let target = self.bot(step.bot)?;
                let net_id = target.net_id;
                let component = target
                    .component_index(&script)
                    .ok_or("target component not found")?;
                let hash = mirror_proto::function_hash(&signature);
                let mut observations = Vec::new();
                for (index, bot) in self.bots.iter().enumerate() {
                    let Some(bot) = bot else { continue };
                    if bot.disconnected.is_some() {
                        return Err(format!("bot {index} disconnected during RPC observation"));
                    }
                    if bot.events.len() >= bot.event_limit {
                        return Err(format!("bot {index} event ring may have overflowed"));
                    }
                    let seen = bot
                        .events
                        .iter()
                        .any(|(_, event)| matches_rpc(event, net_id, component, hash));
                    observations.push((index, seen));
                }
                check_rpc_recipients(step.bot, &observations)
            }
            "all_connected_unique" => {
                let expected = step
                    .params
                    .get("value")
                    .and_then(|v| v.as_integer())
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or("all_connected_unique needs a non-negative integer value")?;
                let clients: Vec<_> = self
                    .bots
                    .iter()
                    .flatten()
                    .map(|b| (b.net_id, b.player_id, b.disconnected.is_none()))
                    .collect();
                check_clients(&clients, expected)
            }
            "no_duplicate_spawns_all" => {
                let duplicates: u64 = self
                    .bots
                    .iter()
                    .flatten()
                    .map(|b| b.world.duplicate_spawns)
                    .sum();
                if duplicates == 0 {
                    Ok(())
                } else {
                    Err(format!("{duplicates} repeated active-id spawns"))
                }
            }
            "connected" => {
                let bot = self.bot(step.bot)?;
                if bot.disconnected.is_some() {
                    Err(format!("bot disconnected: {:?}", bot.disconnected))
                } else {
                    Ok(())
                }
            }
            "role" => {
                let expected = parse_role(&step.str("role")?).ok_or("unknown role")?;
                let bot = self.bot(step.bot)?;
                let actual = bot.role.as_ref().map(|r| r.role);
                if actual == Some(expected) {
                    Ok(())
                } else {
                    Err(format!("role: expected {expected}, got {actual:?}"))
                }
            }
            "health" | "hume_shield" | "hume_shield_max" | "stamina" => {
                let (sync_id, max) = match check.as_str() {
                    "health" => (0, false),
                    "stamina" => (2, false),
                    "hume_shield_max" => (4, true),
                    _ => (4, false),
                };
                let timeout = self.capped(step.step_timeout(10.0));
                let op = step.str("op").unwrap_or_else(|_| "eq".into());
                let expected = step.num("value")?;
                // Wait for the synced value to satisfy the comparison, not merely
                // for the stat to exist (a damage sync can lag the shot by a tick).
                self.wait_for_bot(step.bot, timeout, |b| {
                    b.stats
                        .get(&(sync_id, max))
                        .is_some_and(|v| compare(*v, &op, expected).is_ok())
                })?;
                let bot = self.bot(step.bot)?;
                let actual = bot
                    .stats
                    .get(&(sync_id, max))
                    .copied()
                    .ok_or(format!("no {check} stat synced yet"))?;
                compare(
                    actual,
                    &step.str("op").unwrap_or_else(|_| "eq".into()),
                    step.num("value")?,
                )
            }
            "seed" => {
                let expected = step.num("value")? as i32;
                let bot = self.bot(step.bot)?;
                if bot.world.seed == Some(expected) {
                    Ok(())
                } else {
                    Err(format!(
                        "seed: expected {expected}, got {:?}",
                        bot.world.seed
                    ))
                }
            }
            // A line of the bot's game console or of the admin chat.
            "console_has" => {
                let text = step.str("contains")?;
                let limit = self.capped(step.step_timeout(5.0));
                let seen = self.wait_for_bot(step.bot, limit, |b| {
                    b.console_lines.iter().any(|line| line.contains(&text))
                })?;
                if seen {
                    Ok(())
                } else {
                    let lines = &self.bot(step.bot)?.console_lines;
                    Err(format!("no console line has {text:?}: {lines:?}"))
                }
            }
            "inventory_has" => {
                let item = parse_item(&step.str("item")?)?;
                let timeout = self.capped(step.step_timeout(10.0));
                self.wait_for_bot(step.bot, timeout, |b| {
                    b.inventory.iter().any(|(t, _)| *t == item)
                })?;
                let bot = self.bot(step.bot)?;
                if bot.inventory.iter().any(|(t, _)| *t == item) {
                    Ok(())
                } else {
                    Err(format!("inventory lacks item {item}: {:?}", bot.inventory))
                }
            }
            "inventory_lacks" => {
                let item = parse_item(&step.str("item")?)?;
                let timeout = self.capped(step.step_timeout(10.0));
                self.wait_for_bot(step.bot, timeout, |b| {
                    !b.inventory.iter().any(|(t, _)| *t == item)
                })?;
                let bot = self.bot(step.bot)?;
                if bot.inventory.iter().any(|(t, _)| *t == item) {
                    Err(format!("inventory still has item {item}"))
                } else {
                    Ok(())
                }
            }
            "door_open" => {
                let net_id = step.num("net_id")? as u32;
                let expected = step.opt_bool("open");
                let bot = self.bot(step.bot)?;
                let actual = bot
                    .world
                    .objects
                    .get(&net_id)
                    .and_then(|o| {
                        o.components
                            .values()
                            .find_map(|c| c.var("TargetState").and_then(|v| v.as_bool()))
                    })
                    .ok_or(format!("door {net_id} has no TargetState"))?;
                if actual == expected {
                    Ok(())
                } else {
                    Err(format!(
                        "door {net_id}: TargetState {actual}, expected {expected}"
                    ))
                }
            }
            "last_opened_door_state_matches" => {
                let net_id = self
                    .last_opened_door
                    .ok_or("no door was opened by this scenario")?;
                let reference = step
                    .params
                    .get("reference_bot")
                    .and_then(|v| v.as_integer())
                    .map(usize::try_from)
                    .transpose()
                    .map_err(|_| "invalid reference bot")?
                    .unwrap_or(0);
                self.poll_bots()?;
                let state = |bot: &Bot| {
                    bot.world.objects.get(&net_id).and_then(|object| {
                        object.components.values().find_map(|component| {
                            component.var("TargetState").and_then(|v| v.as_bool())
                        })
                    })
                };
                let reference_state = self.bot(reference).map(|b| state(b))?;
                let actual_state = self.bot(step.bot).map(|b| state(b))?;
                eprintln!("door state: reference={reference_state:?}, joining={actual_state:?}");
                compare_door_states(reference_state, actual_state)
            }
            "object_exists" => {
                let net_id = step.num("net_id")? as u32;
                let bot = self.bot(step.bot)?;
                if bot.world.objects.contains_key(&net_id) {
                    Ok(())
                } else {
                    Err(format!("object {net_id} not spawned"))
                }
            }
            "object_gone" => {
                let net_id = step.num("net_id")? as u32;
                let bot = self.bot(step.bot)?;
                if bot.world.objects.contains_key(&net_id) {
                    Err(format!("object {net_id} still spawned (stale state)"))
                } else {
                    Ok(())
                }
            }
            "objects_min" => {
                let min = step.num("value")? as usize;
                let bot = self.bot(step.bot)?;
                if bot.world.objects.len() >= min {
                    Ok(())
                } else {
                    Err(format!(
                        "only {} objects, expected >= {min}",
                        bot.world.objects.len()
                    ))
                }
            }
            "no_undecodable" => {
                let bot = self.bot(step.bot)?;
                if bot.undecodable.is_empty() {
                    Ok(())
                } else {
                    let sample: Vec<String> = bot
                        .undecodable
                        .iter()
                        .take(10)
                        .map(|(id, e)| format!("id {id}: {e}"))
                        .collect();
                    Err(format!(
                        "{} undecodable messages: {sample:?}",
                        bot.traffic.undecodable
                    ))
                }
            }
            "event_seen" => {
                let kind = step.str("kind")?;
                let timeout = self.capped(step.step_timeout(10.0));
                self.wait_for_bot(step.bot, timeout, |b| {
                    b.events.iter().any(|(_, e)| event_kind(e) == kind)
                })?;
                let bot = self.bot(step.bot)?;
                let seen = bot.events.iter().any(|(_, e)| event_kind(e) == kind);
                if seen {
                    Ok(())
                } else {
                    Err(format!("no {kind} event in the ring"))
                }
            }
            "no_stale_objects" => {
                // A net id is not a timestamp: compare the generation assigned on receipt.
                let bot = self.bot(step.bot)?;
                if bot.world.restart.is_none() {
                    return Err("no restart happened".into());
                }
                let stale = bot.world.stale_object_count();
                if stale == 0 {
                    Ok(())
                } else {
                    Err(format!("{stale} objects retained from an earlier scene"))
                }
            }
            "no_duplicate_spawns" => {
                let bot = self.bot(step.bot)?;
                if bot.world.duplicate_spawns == 0 {
                    Ok(())
                } else {
                    Err(format!(
                        "{} repeated spawns for active ids (last {:?})",
                        bot.world.duplicate_spawns, bot.world.last_duplicate_spawn
                    ))
                }
            }
            other => Err(format!("unknown assertion {other:?}")),
        }
    }
}

fn matches_rpc(event: &NetEvent, net_id: u32, component: u8, hash: u16) -> bool {
    matches!(event, NetEvent::Rpc { net_id: id, component: c, hash: h, .. }
        if *id == net_id && *c == component && *h == hash)
}

fn check_rpc_recipients(target: usize, observations: &[(usize, bool)]) -> Result<(), String> {
    if observations.len() < 2 {
        return Err("RPC recipient check requires at least two connected bots".into());
    }
    if !observations
        .iter()
        .any(|&(index, seen)| index == target && seen)
    {
        return Err("target bot did not observe the RPC".into());
    }
    if observations
        .iter()
        .any(|&(index, seen)| index != target && seen)
    {
        return Err("another bot observed the target RPC".into());
    }
    Ok(())
}

fn check_clients(clients: &[(u32, Option<i32>, bool)], expected: usize) -> Result<(), String> {
    use std::collections::BTreeSet;
    if clients.len() != expected {
        return Err(format!(
            "expected {expected} clients, found {}",
            clients.len()
        ));
    }
    let mut net_ids = BTreeSet::new();
    let mut player_ids = BTreeSet::new();
    for &(net_id, player_id, connected) in clients {
        if !connected || net_id == 0 || !net_ids.insert(net_id) {
            return Err("disconnected client or duplicate/missing player net id".into());
        }
        if !player_id.is_some_and(|id| player_ids.insert(id)) {
            return Err("duplicate or missing player id".into());
        }
    }
    Ok(())
}

fn compare_door_states(reference: Option<bool>, actual: Option<bool>) -> Result<(), String> {
    match (reference, actual) {
        (Some(a), Some(b)) if a == b => Ok(()),
        (Some(_), Some(_)) => Err("door states differ between clients".into()),
        (None, Some(_)) => Err("door state missing from reference client".into()),
        (Some(_), None) => Err("door state missing from joining client".into()),
        (None, None) => Err("door state missing from both clients".into()),
    }
}

fn event_kind(event: &NetEvent) -> &'static str {
    match event {
        NetEvent::Scene(_) => "scene",
        NetEvent::Seed(_) => "seed",
        NetEvent::Spawn { .. } => "spawn",
        NetEvent::DuplicateSpawn(_) => "duplicate_spawn",
        NetEvent::Despawn(_) => "despawn",
        NetEvent::EntityState { .. } => "entity_state",
        NetEvent::Rpc { .. } => "rpc",
        NetEvent::Role(_) => "role",
        NetEvent::Stat(_) => "stat",
        NetEvent::SearchPromise { .. } => "search_promise",
        NetEvent::PositionOverride(_) => "position_override",
        NetEvent::Restart(_) => "restart",
        NetEvent::NotReady => "not_ready",
        NetEvent::SpawnFinished => "spawn_finished",
        NetEvent::SssPack(_) => "sss_pack",
        NetEvent::Game { .. } => "game",
        NetEvent::Undecodable { .. } => "undecodable",
        NetEvent::Disconnected(_) => "disconnected",
    }
}

// Errors and payloads can contain passwords, nicknames or server-generated data. Persist
// only an allowlisted summary; the scenario file remains the source of step parameters.
fn error_summary(error: &str) -> &'static str {
    match error {
        "door states differ between clients" => return "door states differ between clients",
        "door state missing from reference client" => {
            return "door state missing from reference client";
        }
        "door state missing from joining client" => return "door state missing from joining client",
        "door state missing from both clients" => return "door state missing from both clients",
        _ => {}
    }
    let lower = error.to_ascii_lowercase();
    if lower.contains("timeout") || lower.contains("timed out") || lower.contains("deadline") {
        "timeout or deadline exceeded"
    } else if lower.contains("disconnect") {
        "connection was disconnected"
    } else {
        "step failed"
    }
}

fn failure_snapshot(
    index: usize,
    step: &Step,
    error: &str,
    steps: &[Step],
    events: &[(f64, NetEvent)],
) -> serde_json::Value {
    json!({
        "step": index,
        "action": step.action,
        "error": error_summary(error),
        "repro": steps.iter().map(|s| json!({"do": s.action, "bot": s.bot})).collect::<Vec<_>>(),
        "last_events": events.iter().map(|(t, e)| json!({"t": t, "kind": event_kind(e)})).collect::<Vec<_>>(),
    })
}

fn compare(actual: f64, op: &str, expected: f64) -> Result<(), String> {
    let ok = match op {
        "eq" => (actual - expected).abs() < 1e-6,
        "lt" => actual < expected,
        "le" => actual <= expected,
        "gt" => actual > expected,
        "ge" => actual >= expected,
        _ => return Err(format!("unknown comparison {op:?}")),
    };
    if ok {
        Ok(())
    } else {
        Err(format!("{actual} {op} {expected} is false"))
    }
}

/// The `CmdShoot` autosync payload: action sync id, header 0, predicted reserve and
/// correction version (both 0), then the `ShotBacktrackData` (owner position, aim
/// quaternion, claimed target player id and position).
fn shoot_payload(
    action: u8,
    owner: sl_game::waypoints::RelativePosition,
    quat: [f32; 4],
    target_pid: i32,
    target_pos: sl_game::waypoints::RelativePosition,
) -> Vec<u8> {
    let mut w = mirror_proto::NetworkWriter::new();
    w.write_u8(action).write_u8(0).write_u8(0).write_u8(0);
    owner.write(&mut w);
    for component in quat {
        w.write_f32(component);
    }
    sl_game::fpc::write_player_id(&mut w, target_pid);
    target_pos.write(&mut w);
    w.into_bytes()
}

/// A camera quaternion whose forward axis points from `from` to `to` (Unity Euler:
/// yaw about Y, then pitch about X; static waypoints carry no rotation, so the
/// world-space aim is also the claimed space the server resolves).
fn aim_quaternion(from: [f32; 3], to: [f32; 3]) -> [f32; 4] {
    let d = sl_game::geometry::sub(to, from);
    let len = sl_game::geometry::length(d).max(1e-5);
    let yaw = (d[0] / len).atan2(d[2] / len).to_degrees();
    let pitch = (d[1] / len).clamp(-1.0, 1.0).asin().to_degrees();
    // `euler` pitches the forward axis down for a positive x angle (verified by
    // `aim_quaternion_points_forward_at_the_target`), hence the negation.
    sl_game::geometry::euler(-pitch, yaw, 0.0)
}

/// Scrapes the metrics endpoint until it answers (bounded retries while the server starts).
fn scrape_retry(addr: std::net::SocketAddr, started: Instant) -> Option<metrics::Snapshot> {
    for _ in 0..40 {
        if let Ok(snapshot) = metrics::scrape(addr, started.elapsed().as_millis() as u64) {
            return Some(snapshot);
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    None
}

/// Like `scrape_retry`, but only accepts a snapshot whose tick/frame histograms
/// parse validly (a scrape racing the live counters can tear a histogram).
fn scrape_retry_complete(
    addr: std::net::SocketAddr,
    started: Instant,
) -> Option<metrics::Snapshot> {
    for _ in 0..40 {
        if let Ok(snapshot) = metrics::scrape(addr, started.elapsed().as_millis() as u64)
            && snapshot.histograms.contains_key("game_tick")
            && snapshot.histograms.contains_key("frame")
        {
            return Some(snapshot);
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    None
}

/// Bounds from two snapshots: percentile upper bounds for one histogram plus the samples
/// that exceeded the tick budget (missed deadlines at the configured tickrate).
fn histogram_summary(
    start: &metrics::Histogram,
    end: &metrics::Histogram,
    budget_s: f64,
) -> Option<serde_json::Value> {
    let percentiles = metrics::interval(start, end)?;
    let samples = percentiles.samples as i64;
    let mut missed = samples;
    for ((bound, b), (_, a)) in end.buckets.iter().zip(start.buckets.iter()) {
        let Some(bound) = bound else { continue };
        if *bound <= budget_s {
            missed = samples - (*b as i64 - *a as i64);
        }
    }
    Some(json!({
        "samples": samples,
        "p50_ms": percentiles.p50_upper_ms,
        "p95_ms": percentiles.p95_upper_ms,
        "p99_ms": percentiles.p99_upper_ms,
        "missed_deadlines": missed,
    }))
}

/// The metrics section of a scenario report: game-tick and frame percentiles with
/// missed tick deadlines (samples above the tick budget) at the configured tickrate.
fn metrics_report(
    start: &metrics::Snapshot,
    end: &metrics::Snapshot,
    budget_s: f64,
) -> Option<serde_json::Value> {
    // A start snapshot taken during server start-up may legitimately have no
    // samples yet; treat it as zeroes over the end snapshot's buckets.
    let zero_like = |h: &metrics::Histogram| metrics::Histogram {
        count: 0,
        buckets: h.buckets.iter().map(|(b, _)| (*b, 0)).collect(),
    };
    let tick_end = end.histograms.get("game_tick")?;
    let tick_start = start
        .histograms
        .get("game_tick")
        .cloned()
        .unwrap_or_else(|| zero_like(tick_end));
    let frame_end = end.histograms.get("frame")?;
    let frame_start = start
        .histograms
        .get("frame")
        .cloned()
        .unwrap_or_else(|| zero_like(frame_end));
    Some(json!({
        "tick_budget_ms": budget_s * 1000.0,
        "game_tick": histogram_summary(&tick_start, tick_end, budget_s)?,
        "frame": histogram_summary(&frame_start, frame_end, budget_s)?,
        "values": end.values,
    }))
}

/// The nearest door with an interactable collider whose target is a door component,
/// as `(net id, collider id, button world point)` from the bot's spawn broadcasts.
fn door_target_state(bot: &Bot, target: u32) -> Option<bool> {
    let object = bot.world.objects.get(&target)?;
    let template = object.template.as_ref()?;
    let door = template
        .behaviours
        .iter()
        .find(|behaviour| behaviour.door.is_some() && !behaviour.path.contains('/'))?;
    object.var(&door.script, "TargetState")?.as_bool()
}

fn door_point(bot: &Bot, position: [f32; 3], witness: bool) -> Option<(u32, u8, [f32; 3])> {
    let mut best: Option<(u32, u8, [f32; 3], f32)> = None;
    for object in bot.world.objects.values() {
        let Some(template) = &object.template else {
            continue;
        };
        let Some(door_index) = template
            .behaviours
            .iter()
            .position(|b| b.door.is_some() && !b.path.contains('/'))
        else {
            continue;
        };
        if witness {
            let door = template.behaviours[door_index].door.as_ref().unwrap();
            if template
                .behaviours
                .iter()
                .any(|b| b.elevator.is_some() || b.airlock.is_some() || b.blast.is_some())
                || door.permissions != 0
                || !door.sub_doors.is_empty()
                || !door.damageable
                || door_target_state(bot, object.spawn.net_id) != Some(false)
            {
                continue;
            }
        }
        let door_script = &template.behaviours[door_index].script;
        let door_object = template.behaviours[door_index]
            .path
            .rsplit('/')
            .next()
            .unwrap_or("");
        for collider in &template.colliders {
            let Some(target) = &collider.target else {
                continue;
            };
            if target.script != *door_script || target.object != door_object {
                continue;
            }
            // The collider point is local to the object's transform; rotate and offset.
            let world =
                local_to_world(object.spawn.position, object.spawn.rotation, collider.point);
            let d: f32 = (0..3).map(|i| (position[i] - world[i]).powi(2)).sum();
            if witness && (!d.is_finite() || d < 12.0_f32.powi(2)) {
                continue;
            }
            if best.is_none_or(|(id, idx, _, bd)| {
                d < bd
                    || (witness
                        && d == bd
                        && (object.spawn.net_id, collider.collider_id) < (id, idx))
            }) {
                best = Some((object.spawn.net_id, collider.collider_id, world, d));
            }
        }
    }
    best.map(|(net_id, collider, point, _)| (net_id, collider, point))
}

/// Unity's `Transform.TransformPoint` for a scale-1 object (collider points of doors).
fn local_to_world(position: [f32; 3], rotation: [f32; 4], point: [f32; 3]) -> [f32; 3] {
    let rotated = sl_game::geometry::rotate(rotation, point);
    std::array::from_fn(|i| position[i] + rotated[i])
}

/// Item names for scenarios: the game's `ItemType` member names (without the `Gun` prefix the
/// Rust constants add) or a number.
fn parse_item(name: &str) -> Result<i32, String> {
    if let Ok(n) = name.parse::<i32>() {
        return Ok(n);
    }
    use sl_game::inventory::item;
    let table: &[(&str, i32)] = &[
        ("KeycardJanitor", item::KEYCARD_JANITOR),
        ("KeycardScientist", item::KEYCARD_SCIENTIST),
        (
            "KeycardResearchCoordinator",
            item::KEYCARD_RESEARCH_COORDINATOR,
        ),
        ("KeycardZoneManager", item::KEYCARD_ZONE_MANAGER),
        ("KeycardGuard", item::KEYCARD_GUARD),
        ("KeycardMTFPrivate", item::KEYCARD_MTF_PRIVATE),
        (
            "KeycardContainmentEngineer",
            item::KEYCARD_CONTAINMENT_ENGINEER,
        ),
        ("KeycardMTFOperative", item::KEYCARD_MTF_OPERATIVE),
        ("KeycardMTFCaptain", item::KEYCARD_MTF_CAPTAIN),
        ("KeycardFacilityManager", item::KEYCARD_FACILITY_MANAGER),
        ("KeycardChaosInsurgency", item::KEYCARD_CHAOS_INSURGENCY),
        ("KeycardO5", item::KEYCARD_O5),
        ("Radio", item::RADIO),
        ("GunCOM15", item::GUN_COM15),
        ("Medkit", item::MEDKIT),
        ("Flashlight", item::FLASHLIGHT),
        ("MicroHID", item::MICRO_HID),
        ("SCP500", item::SCP500),
        ("SCP207", item::SCP207),
        ("Ammo12gauge", item::AMMO_12GAUGE),
        ("GunE11SR", item::GUN_E11SR),
        ("GunCrossvec", item::GUN_CROSSVEC),
        ("Ammo556", item::AMMO_556),
        ("GunFSP9", item::GUN_FSP9),
        ("GunLogicer", item::GUN_LOGICER),
        ("GrenadeHE", item::GRENADE_HE),
        ("GrenadeFlash", item::GRENADE_FLASH),
        ("Ammo44cal", item::AMMO_44CAL),
        ("Ammo762", item::AMMO_762),
        ("Ammo9mm", item::AMMO_9),
        ("GunCOM18", item::GUN_COM18),
        ("SCP018", item::SCP018),
        ("SCP268", item::SCP268),
        ("Adrenaline", item::ADRENALINE),
        ("Painkillers", item::PAINKILLERS),
        ("Coin", item::COIN),
        ("ArmorLight", item::ARMOR_LIGHT),
        ("ArmorCombat", item::ARMOR_COMBAT),
        ("ArmorHeavy", item::ARMOR_HEAVY),
        ("GunRevolver", item::GUN_REVOLVER),
        ("GunAK", item::GUN_AK),
        ("GunShotgun", item::GUN_SHOTGUN),
        ("SCP330", item::SCP330),
        ("SCP2176", item::SCP2176),
        ("SCP244a", item::SCP244A),
        ("SCP244b", item::SCP244B),
        ("SCP1853", item::SCP1853),
        ("ParticleDisruptor", item::PARTICLE_DISRUPTOR),
        ("GunCOM45", item::GUN_COM45),
        ("SCP1576", item::SCP1576),
        ("Jailbird", item::JAILBIRD),
        ("AntiSCP207", item::ANTI_SCP207),
        ("GunFRMG0", item::GUN_FRMG0),
        ("GunA7", item::GUN_A7),
        ("Lantern", item::LANTERN),
        ("SCP1344", item::SCP1344),
        ("SurfaceAccessPass", item::SURFACE_ACCESS_PASS),
        ("GunSCP127", item::GUN_SCP127),
        ("SCP1509", item::SCP1509),
        ("SCP021J", item::SCP021J),
    ];
    table
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, t)| *t)
        .ok_or_else(|| format!("unknown item {name:?}"))
}

/// Runs a scenario against a fresh private server. The report is returned; the caller writes it.
pub fn run(scenario: &Scenario, data: &Path, binary: Option<PathBuf>) -> Report {
    let started = Instant::now();
    let mut report = Report {
        name: scenario.name.clone(),
        seed: scenario.seed,
        ok: false,
        millis: 0,
        steps: Vec::new(),
        metrics: None,
        failure: None,
    };
    let mut options = ServerOptions::new(data);
    options.seed = scenario.seed;
    options.slots = scenario.server.slots.unwrap_or(20);
    options.tickrate = scenario.server.tickrate;
    options.settings = scenario.server.settings.clone();
    let metrics_addr = if scenario.server.metrics {
        let port = std::net::UdpSocket::bind("127.0.0.1:0")
            .ok()
            .and_then(|s| s.local_addr().ok())
            .map(|a| a.port());
        match port {
            Some(port) => {
                options.settings.push_str(&format!(
                    "\n[metrics]\nenabled = true\nprometheus_bind = \"127.0.0.1:{port}\"\n"
                ));
                Some(std::net::SocketAddr::from(([127, 0, 0, 1], port)))
            }
            None => {
                report.millis = started.elapsed().as_millis();
                report.failure = Some(json!({"error": "could not reserve a metrics port"}));
                return report;
            }
        }
    } else {
        None
    };
    options.ra_password = scenario.server.ra_password.clone();
    options.binary = binary;
    let server = match TestServer::start(options) {
        Ok(server) => server,
        Err(_) => {
            report.millis = started.elapsed().as_millis();
            report.failure = Some(json!({"error": "test server failed to start"}));
            return report;
        }
    };
    let schema = match sl_proto::Schema::load(&data.join("schema/schema.json")) {
        Ok(schema) => schema,
        Err(_) => {
            report.millis = started.elapsed().as_millis();
            report.failure = Some(json!({"error": "schema could not be loaded"}));
            return report;
        }
    };
    let templates = match sl_proto::Templates::load(&schema, &data.join("world/identities.json")) {
        Ok(templates) => templates,
        Err(_) => {
            report.millis = started.elapsed().as_millis();
            report.failure = Some(json!({"error": "templates could not be loaded"}));
            return report;
        }
    };
    let firearms = match std::fs::read_to_string(data.join("world/items.json"))
        .ok()
        .and_then(|text| sl_game::firearms::FirearmTemplates::parse(&text).ok())
    {
        Some(firearms) => firearms,
        None => {
            report.millis = started.elapsed().as_millis();
            report.failure = Some(json!({"error": "firearm templates could not be loaded"}));
            return report;
        }
    };
    let mut runner = Runner {
        server,
        bots: Vec::new(),
        schema,
        templates,
        firearms,
        teleported: std::collections::BTreeMap::new(),
        teleported_facing: std::collections::HashMap::new(),
        restart_ids: std::collections::HashMap::new(),
        data: data.to_path_buf(),
        deadline: started + Duration::from_secs_f64(scenario.timeout),
        ra_password: scenario.server.ra_password.clone(),
        last_opened_door: None,
    };
    let _ = &runner.data;
    let metrics_start = metrics_addr.map(|addr| scrape_retry(addr, started));

    for (index, step) in scenario.steps.iter().enumerate() {
        let step_started = Instant::now();
        let mut attempts = 0;
        let mut last_error = None;
        // Retries apply to transient wait failures only; assertions never retry.
        let max_attempts = if step.action == "assert" {
            1
        } else {
            step.retry + 1
        };
        while attempts < max_attempts {
            attempts += 1;
            match runner.run_step(step) {
                Ok(()) => {
                    last_error = None;
                    break;
                }
                Err(e) => last_error = Some(e),
            }
        }
        let result = StepResult {
            index,
            action: step.action.clone(),
            ok: last_error.is_none(),
            attempts,
            millis: step_started.elapsed().as_millis(),
            error: last_error.as_deref().map(|e| error_summary(e).to_owned()),
        };
        report.steps.push(result);
        if let Some(error) = last_error {
            let events = runner
                .bots
                .get(step.bot)
                .and_then(|b| b.as_ref())
                .map(|b| b.event_snapshot())
                .unwrap_or_default();
            report.failure = Some(failure_snapshot(
                index,
                step,
                &error,
                &scenario.steps[..=index],
                &events,
            ));
            break;
        }
        if Instant::now() > runner.deadline {
            report.failure = Some(json!({"error": "scenario deadline exceeded", "step": index}));
            break;
        }
    }
    report.ok = report.failure.is_none() && report.steps.iter().all(|s| s.ok);
    report.millis = started.elapsed().as_millis();
    if let Some(addr) = metrics_addr {
        let budget_s = 1.0 / f64::from(scenario.server.tickrate.unwrap_or(60).max(1));
        let summary = match (&metrics_start, scrape_retry_complete(addr, started)) {
            (Some(Some(start_snap)), Some(end_snap)) => {
                metrics_report(start_snap, &end_snap, budget_s)
            }
            _ => None,
        };
        match summary {
            Some(summary) => report.metrics = Some(summary),
            None => {
                report.ok = false;
                if report.failure.is_none() {
                    report.failure = Some(json!({"error": "metrics percentiles unavailable"}));
                }
            }
        }
    }
    // Disconnect the bots and ask the private server to exit gracefully.
    for bot in runner.bots.iter_mut().flatten() {
        bot.disconnect();
    }
    let server = runner.server;
    if server.stop().is_err() {
        report.ok = false;
        if report.failure.is_none() {
            report.failure = Some(json!({"error": "test server did not exit cleanly"}));
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aim_quaternion_points_forward_at_the_target() {
        for to in [
            [0.0, 0.0, 5.0],
            [3.0, 0.5, -2.0],
            [-4.0, 8.0, 0.5],
            [0.0, 10.0, 0.5],
        ] {
            let from = [1.0, 1.5, -1.0];
            let quat = aim_quaternion(from, to);
            let forward = sl_game::geometry::rotate(quat, [0.0, 0.0, 1.0]);
            let want = sl_game::geometry::normalized(sl_game::geometry::sub(to, from));
            let dot = sl_game::geometry::dot(forward, want);
            assert!(
                dot > 0.999,
                "aim {from:?}->{to:?}: forward {forward:?}, want {want:?}"
            );
        }
    }

    #[test]
    fn shoot_payload_carries_action_and_backtrack() {
        use sl_game::waypoints::RelativePosition;
        let owner = RelativePosition {
            waypoint: 32,
            x: 256,
            y: 512,
            z: 768,
            out_of_range: false,
        };
        let target = RelativePosition {
            waypoint: 32,
            x: -256,
            y: 0,
            z: 1280,
            out_of_range: false,
        };
        let payload = shoot_payload(
            7,
            owner,
            [
                0.0,
                0.0,
                std::f32::consts::FRAC_1_SQRT_2,
                std::f32::consts::FRAC_1_SQRT_2,
            ],
            41,
            target,
        );
        let mut r = mirror_proto::NetworkReader::new(&payload);
        assert_eq!(r.read_u8().unwrap(), 7, "action sync id");
        assert_eq!(r.read_u8().unwrap(), 0, "CmdShoot header");
        assert_eq!(r.read_u8().unwrap(), 0, "predicted reserve");
        assert_eq!(r.read_u8().unwrap(), 0, "correction version");
        let backtrack = sl_game::firearms::Backtrack::read(&mut r, 1.0).unwrap();
        assert_eq!(backtrack.owner_position, owner);
        assert_eq!(backtrack.target, 41);
        assert_eq!(backtrack.target_position, target);
        assert!((backtrack.owner_rotation[3] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-4);
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn assigned_role_wait_accepts_playable_roles_but_not_spectators() {
        assert!(is_assigned_playable_role(role::CLASS_D));
        assert!(is_assigned_playable_role(role::SCP_939));
        assert!(is_assigned_playable_role(role::SCP_079));
        assert!(!is_assigned_playable_role(role::SPECTATOR));
        assert!(!is_assigned_playable_role(role::NONE));
    }

    #[test]
    fn waiting_for_one_bot_keeps_other_clients_alive_with_local_data() {
        let Some(data) = std::env::var_os("SLRUSTED_TEST_DATA").map(PathBuf::from) else {
            eprintln!("skipped: set SLRUSTED_TEST_DATA to a private local extraction");
            return;
        };
        if !data.join("schema/schema.json").exists() || !data.join("world/identities.json").exists()
        {
            eprintln!("skipped: extracted data missing");
            return;
        }
        let schema = sl_proto::Schema::load(&data.join("schema/schema.json")).unwrap();
        let templates =
            sl_proto::Templates::load(&schema, &data.join("world/identities.json")).unwrap();
        let mut options = ServerOptions::new(&data);
        options.settings =
            "[idle]\nidle_mode_enabled = false\n\n[roles]\nlate_join_time = 3600\n".into();
        let server = TestServer::start(options).unwrap();
        let firearms = sl_game::firearms::FirearmTemplates::parse(
            &std::fs::read_to_string(data.join("world/items.json")).unwrap(),
        )
        .unwrap();
        let mut runner = Runner {
            server,
            bots: Vec::new(),
            schema,
            templates,
            firearms,
            teleported: std::collections::BTreeMap::new(),
            teleported_facing: std::collections::HashMap::new(),
            restart_ids: std::collections::HashMap::new(),
            data,
            deadline: Instant::now() + Duration::from_secs(120),
            ra_password: None,
            last_opened_door: None,
        };
        for index in 0..2 {
            let join: Step = toml::from_str(&format!("do = 'join'\nbot = {index}\n")).unwrap();
            runner.run_step(&join).unwrap();
        }
        let wait: Step =
            toml::from_str("do = 'wait_role'\nbot = 0\nrole = 'Scp939'\ntimeout = 8\n").unwrap();
        assert!(
            runner.run_step(&wait).is_err(),
            "the role should not arrive before round start"
        );
        for _ in 0..30 {
            runner.poll_bots().unwrap();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            runner.bot(1).unwrap().disconnected.is_none(),
            "the other bot timed out while waiting"
        );
        let wait_log: Step = toml::from_str(
            "do = 'wait_log'\ncontains = 'synthetic-log-never-produced'\ntimeout = 8\n",
        )
        .unwrap();
        assert!(runner.run_step(&wait_log).is_err());
        for _ in 0..30 {
            runner.poll_bots().unwrap();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            runner.bot(0).unwrap().disconnected.is_none(),
            "the bot timed out while waiting for the log"
        );
        assert!(
            runner.bot(1).unwrap().disconnected.is_none(),
            "the other bot timed out while waiting for the log"
        );
        let plaintext = sl_game::sss::Kind::Plaintext {
            default_text: None,
            placeholder: String::new(),
            char_limit: 0,
            content_type: 0,
        };
        let bot = runner.bot(0).unwrap();
        bot.sss_entries.push(crate::decode::SssEntry {
            type_code: plaintext.type_code(),
            id: 0,
            label: "synthetic".into(),
            server_only: false,
        });
        bot.disconnected = Some("synthetic disconnect".into());
        let null: Step = toml::from_str("do = 'sss_respond_null'\nlabel = 'synthetic'\n").unwrap();
        assert!(
            runner.run_step(&null).is_err(),
            "disconnect must fail the null-response check"
        );
        runner.server.stop().unwrap();
    }

    /// The local multiplayer acceptance loop against a real private server process
    /// (offline loopback, 120 TPS): deterministic roles, pickup, shooting with an
    /// in-game reload and real damage, death drop collected by another player, late
    /// observer, reconnect and a round restart РІР‚вЂќ then the core loop again in the
    /// same process. Bots are not original-client acceptance.
    #[test]
    fn multiplayer_acceptance_scenario_passes() {
        let Some(data) = std::env::var_os("SLRUSTED_TEST_DATA").map(PathBuf::from) else {
            eprintln!("skipped: set SLRUSTED_TEST_DATA to a private local extraction");
            return;
        };
        if !data.join("schema/schema.json").exists() || !data.join("world/identities.json").exists()
        {
            eprintln!("skipped: extracted data missing");
            return;
        }
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/multiplayer-acceptance.toml");
        let scenario = Scenario::load(&path).unwrap();
        let report = run(&scenario, &data, None);
        assert!(
            report.ok,
            "multiplayer-acceptance failed: {}",
            serde_json::to_string_pretty(&report.to_json()).unwrap()
        );
        assert!(
            report.metrics.is_some(),
            "acceptance report must carry tick percentiles"
        );
    }

    #[test]
    fn rpc_recipient_check_requires_target_and_rejects_other_recipients() {
        assert!(check_rpc_recipients(0, &[(0, true), (1, false)]).is_ok());
        assert!(check_rpc_recipients(0, &[(0, false), (1, false)]).is_err());
        assert!(check_rpc_recipients(0, &[(0, true), (1, true)]).is_err());
        assert!(check_rpc_recipients(0, &[(0, true)]).is_err());
    }

    #[test]
    fn rpc_observation_matches_object_component_and_hash() {
        let event = NetEvent::Rpc {
            net_id: 7,
            component: 2,
            hash: 9,
            len: 0,
        };
        assert!(matches_rpc(&event, 7, 2, 9));
        assert!(!matches_rpc(&event, 8, 2, 9));
        assert!(!matches_rpc(&event, 7, 3, 9));
        assert!(!matches_rpc(&event, 7, 2, 10));
        assert!(!matches_rpc(&NetEvent::Despawn(7), 7, 2, 9));
    }

    #[test]
    fn failure_report_does_not_persist_scenario_secrets_or_event_contents() {
        let step: Step =
            toml::from_str("do = 'ra_login'\npassword = 'synthetic-secret'\n").unwrap();
        let events = vec![(1.0, NetEvent::Scene("synthetic-private-name".into()))];
        let snapshot = failure_snapshot(
            0,
            &step,
            "synthetic-secret was rejected",
            std::slice::from_ref(&step),
            &events,
        );
        let encoded = snapshot.to_string();
        assert!(!encoded.contains("synthetic-secret"));
        assert!(!encoded.contains("synthetic-private-name"));
        assert_eq!(snapshot["last_events"][0]["kind"], "scene");
        assert_eq!(snapshot["error"], "step failed");
    }

    #[test]
    fn client_check_rejects_missing_disconnected_and_duplicate_ids() {
        assert!(check_clients(&[(1, Some(10), true), (2, Some(11), true)], 2).is_ok());
        assert!(check_clients(&[(1, Some(10), true)], 2).is_err());
        assert!(check_clients(&[(1, Some(10), false)], 1).is_err());
        assert!(check_clients(&[(1, Some(10), true), (1, Some(11), true)], 2).is_err());
        assert!(check_clients(&[(1, Some(10), true), (2, Some(10), true)], 2).is_err());
        assert!(check_clients(&[(1, None, true)], 1).is_err());
    }

    #[test]
    fn late_join_door_comparison_requires_matching_known_state() {
        assert!(compare_door_states(Some(true), Some(true)).is_ok());
        assert!(compare_door_states(Some(false), Some(false)).is_ok());
        assert!(compare_door_states(Some(true), Some(false)).is_err());
        assert!(compare_door_states(None, None).is_err());
    }

    #[test]
    fn long_join_timeout_does_not_extend_nickname_settle_delay() {
        let step: Step = toml::from_str("do = 'late_join'\ntimeout = 60\n").unwrap();
        assert_eq!(step.nickname_settle_delay(), Duration::from_millis(200));
    }
}
