//! The LCZ decontamination: `LightContainmentZoneDecontamination.DecontaminationController`.
//!
//! The phase announcements (sound) run client-side from the synced `RoundStartTime`; the server
//! sends the subtitles, opens and locks the doors and kills the players inside
//! (`Decontaminating` effect: `MaxHealth / 10 + 5 * ticks` every second, `UniversalDamageHandler`).

use std::collections::HashMap;
use std::path::Path;

use serde::Deserialize;
use serde_json::json;
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer};
use sl_proto::{ObjectTemplate, Schema};

use crate::doors::{Doors, OpenerEvent, lock};
use crate::elevators::group;
use crate::objects::set_sync_var;
use crate::players::Players;
use crate::session::Session;
use crate::subtitles::{self, ty as subtitle};
use crate::zones::zone;

/// `LightContainmentZoneDecontamination.DecontaminationController`.
pub const CONTROLLER: &str = "LightContainmentZoneDecontamination.DecontaminationController";

/// `DecontaminationController.DecontaminationStatus`.
pub mod status {
    pub const NONE: u8 = 0;
    pub const DISABLED: u8 = 1;
    pub const FORCED: u8 = 2;
}

/// `DecontaminationPhase.PhaseFunction`.
pub mod function {
    pub const NONE: u8 = 0;
    pub const GLOBALLY_AUDIBLE: u8 = 1;
    pub const OPEN_CHECKPOINTS: u8 = 2;
    pub const FINAL: u8 = 3;
}

/// `CustomPlayerEffects.Decontaminating.TimeBetweenTicks`.
const TICK_SECONDS: f32 = 1.0;
/// `CustomPlayerEffects.Decontaminating.OnTick`: `MaxHealth / 10 + 5 * ticks`.
const DAMAGE_PER_TICK: f32 = 5.0;

/// A `DecontaminationPhase` (its `TimeTrigger` is in minutes, ×60 like `Start` does).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct Phase {
    #[serde(rename = "time_trigger")]
    pub time_trigger: f32,
    #[serde(rename = "function", default)]
    pub function: u8,
    #[serde(rename = "announcement", default)]
    pub announcement: bool,
}

impl Phase {
    /// `DecontaminationController.Start`: the triggers are minutes.
    fn trigger_seconds(&self) -> f64 {
        (self.time_trigger * 60.0) as f64
    }
}

/// The decontamination's data from `identities.json` (the `decontamination` key of the
/// controller behaviour).
#[derive(Clone, Debug, Default)]
pub struct DecontaminationData {
    pub phases: Vec<Phase>,
}

impl DecontaminationData {
    /// From `data/world/identities.json`.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let json: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        for group in ["scene", "prefabs", "nested"] {
            let Some(entries) = json.get(group).and_then(|g| g.as_array()) else {
                continue;
            };
            for entry in entries {
                for b in entry
                    .get("behaviours")
                    .and_then(|b| b.as_array())
                    .map(Vec::as_slice)
                    .unwrap_or(&[])
                {
                    if b.get("script").and_then(|s| s.as_str()) == Some(CONTROLLER)
                        && let Some(phases) = b
                            .get("decontamination")
                            .and_then(|d| serde_json::from_value::<Vec<Phase>>(d.clone()).ok())
                    {
                        return Ok(Self { phases });
                    }
                }
            }
        }
        Ok(Self::default())
    }
}

/// The decontamination's server state.
pub struct Decontamination {
    controller: Option<(u32, ObjectTemplate, usize)>,
    phases: Vec<Phase>,
    /// `RoundStartTime`.
    round_start_time: f64,
    /// `_decontaminationOverride`.
    override_status: u8,
    /// The override set but whose side effects did not run yet (they need the doors and the
    /// elevator chambers, which spawn after the scene objects).
    override_pending: Option<u8>,
    /// `_nextPhase`.
    next_phase: usize,
    /// `_decontaminationBegun`.
    begun: bool,
    /// `_stopUpdating`.
    stop_updating: bool,
    /// The `Decontaminating` effect's tick counter per player (reset when the player leaves the
    /// LCZ, like the effect's `Disabled` does).
    ticks: HashMap<ConnectionId, u32>,
    tick_timer: f32,
}

impl Decontamination {
    /// The controller of the spawned scene objects. `disable` is `disable_decontamination`
    /// (`Start` sets `DecontaminationOverride = Disabled`).
    pub fn new(
        controller: Option<(u32, ObjectTemplate)>,
        data: DecontaminationData,
        disable: bool,
    ) -> Self {
        let controller = controller.map(|(net_id, t)| {
            let component = t
                .behaviours
                .iter()
                .position(|b| b.script == CONTROLLER)
                .unwrap_or_default();
            (net_id, t, component)
        });
        let mut decon = Self {
            controller,
            phases: data.phases,
            round_start_time: 0.0,
            override_status: status::NONE,
            override_pending: None,
            next_phase: 0,
            begun: false,
            stop_updating: false,
            ticks: HashMap::new(),
            tick_timer: TICK_SECONDS,
        };
        if disable {
            decon.set_override(status::DISABLED);
        }
        decon
    }

    /// The `DecontaminationOverride` property: the SyncVar and the side effect of the value,
    /// applied on the next update (they need the doors and the chambers).
    pub fn set_override(&mut self, value: u8) {
        if self.override_status == value {
            return;
        }
        self.override_status = value;
        self.override_pending = Some(value);
    }

    /// The current `DecontaminationOverride`.
    pub fn override_is(&self, value: u8) -> bool {
        self.override_status == value
    }

    /// The console's `decon status` (`DecontaminationCommand`).
    pub fn status_text(&self) -> String {
        let state = match self.override_status {
            status::DISABLED => "DISABLED",
            status::FORCED => "FORCED",
            _ => "ENABLED",
        };
        if self.begun {
            format!("{state}, in progress")
        } else if self.round_start_time > 0.0 {
            format!(
                "{state}, phase {} of {}",
                (self.next_phase + 1).min(self.phases.len()),
                self.phases.len()
            )
        } else {
            format!("{state}, waiting for the round")
        }
    }

    /// `DecontaminationController.FinishDecontamination`: the LCZ doors close and lock, the LCZ
    /// elevators are locked and sent to the surface... to level 1 (`GroupsToLock`).
    fn finish_decontamination(
        &mut self,
        schema: &Schema,
        world: &mut World,
        doors: &mut Doors,
        session: &mut Session,
    ) {
        doors.trigger_action(world, OpenerEvent::DeconFinish, |_| zone::NONE, false);
        let elevators = session.elevators_mut();
        for g in [
            group::LCZ_A01,
            group::LCZ_A02,
            group::LCZ_B01,
            group::LCZ_B02,
        ] {
            let Some(index) = elevators.chamber_index(g) else {
                continue;
            };
            elevators.lock_floor_doors(world, doors, index, lock::DECONT_LOCKDOWN, true);
            if elevators.destination_level(index) != 1 {
                elevators.set_destination(schema, world, index, 1, true);
            }
        }
        self.begun = true;
    }

    /// `DecontaminationController.ServerDisableDecontamination`: the LCZ doors unlock and the
    /// `Decontaminating` effect is disabled (the tick counters reset).
    fn server_disable(&mut self, world: &mut World, doors: &mut Doors) {
        doors.trigger_action(world, OpenerEvent::DeconReset, |_| zone::NONE, false);
        self.ticks.clear();
    }

    /// `ElevatorChamber.ServerLockAllDoors(DecontLockdown, false)` of the LCZ groups.
    fn enable_elevators(&self, world: &mut World, doors: &mut Doors, session: &mut Session) {
        let elevators = session.elevators_mut();
        for g in [
            group::LCZ_A01,
            group::LCZ_A02,
            group::LCZ_B01,
            group::LCZ_B02,
        ] {
            if let Some(index) = elevators.chamber_index(g) {
                elevators.lock_floor_doors(world, doors, index, lock::DECONT_LOCKDOWN, false);
            }
        }
    }

    /// `DecontaminationController.Update`.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        schema: &Schema,
        world: &mut World,
        server: &mut MirrorServer,
        doors: &mut Doors,
        session: &mut Session,
        players: &Players,
        subscribers: &[ConnectionId],
        round_started: bool,
        dt: f32,
        now: f64,
    ) -> Vec<String> {
        let mut logs = Vec::new();
        // The side effects of the override property (deferred to the first update, when the
        // doors and the chambers exist).
        if let Some(value) = self.override_pending.take() {
            match value {
                status::FORCED => {
                    if self.finish_decontamination_checked(schema, world, doors, session, &mut logs)
                    {
                        self.sync_override(schema, world);
                    }
                }
                _ => {
                    self.enable_elevators(world, doors, session);
                    self.server_disable(world, doors);
                    self.sync_override(schema, world);
                    if value == status::DISABLED {
                        logs.push("the LCZ decontamination is disabled".into());
                    }
                }
            }
        }
        if self.stop_updating {
            return logs;
        }
        // ServersideSetup: the round start time is recorded once the round has started.
        if self.override_status == status::NONE && self.round_start_time == 0.0 && round_started {
            self.round_start_time = now;
            self.sync_round_start_time(schema, world);
        }
        self.update_time(world, server, doors, session, subscribers, now, &mut logs);
        self.update_decontaminating(
            session,
            players,
            subscribers,
            dt,
            now,
            world,
            server,
            &mut logs,
        );
        logs
    }

    /// `LczDecontaminationStarting` (no cancellations here): the game logs and starts.
    fn finish_decontamination_checked(
        &mut self,
        schema: &Schema,
        world: &mut World,
        doors: &mut Doors,
        session: &mut Session,
        logs: &mut Vec<String>,
    ) -> bool {
        if self.begun {
            return false;
        }
        logs.push("the LCZ decontamination started".into());
        self.finish_decontamination(schema, world, doors, session);
        true
    }

    /// `DecontaminationController.UpdateTime`: the phase announcements and triggers.
    #[allow(clippy::too_many_arguments)]
    fn update_time(
        &mut self,
        world: &mut World,
        server: &mut MirrorServer,
        doors: &mut Doors,
        session: &mut Session,
        subscribers: &[ConnectionId],
        now: f64,
        logs: &mut Vec<String>,
    ) {
        // The server stops the phases when the decontamination is not `None`.
        if self.override_status != status::NONE || self.round_start_time <= 0.0 {
            return;
        }
        let server_time = now - self.round_start_time;
        while self.next_phase < self.phases.len()
            && server_time > self.phases[self.next_phase].trigger_seconds()
        {
            let phase = self.phases[self.next_phase];
            let index = self.next_phase;
            if phase.announcement {
                self.announce(index, phase.function, session, subscribers, server, now);
            }
            if phase.function == function::FINAL {
                self.set_override(status::FORCED);
            }
            if phase.function == function::OPEN_CHECKPOINTS {
                doors.trigger_action(world, OpenerEvent::DeconEvac, |_| zone::NONE, false);
            }
            logs.push(format!(
                "decontamination phase {index} ({} s in) done",
                server_time as i32
            ));
            if self.next_phase == self.phases.len() - 1 {
                self.stop_updating = true;
                return;
            }
            self.next_phase += 1;
        }
    }

    /// The subtitle of a phase announcement (by the phase's index), to the players it is
    /// audible for (`IsAudibleForClient`: everyone for `Final` and `GloballyAudible`, the LCZ
    /// otherwise). The `SendToSpectatorsOf` spectators are not ported.
    fn announce(
        &self,
        index: usize,
        function_type: u8,
        session: &mut Session,
        subscribers: &[ConnectionId],
        server: &mut MirrorServer,
        now: f64,
    ) {
        let part: (u8, &[&str]) = match index {
            0 => (subtitle::DECONTAMINATION_START, &[]),
            1 => (subtitle::DECONTAMINATION_MINUTES, &["10"]),
            2 => (subtitle::DECONTAMINATION_MINUTES, &["5"]),
            3 => (subtitle::DECONTAMINATION_ONE_MINUTE, &[]),
            4 => (subtitle::DECONTAMINATION_COUNTDOWN, &[]),
            6 => (subtitle::DECONTAMINATION_LOCKDOWN, &[]),
            _ => return,
        };
        let everyone =
            function_type == function::FINAL || function_type == function::GLOBALLY_AUDIBLE;
        let audience: Vec<ConnectionId> = subscribers
            .iter()
            .copied()
            .filter(|c| {
                everyone
                    || session.role(*c).is_some_and(|r| r.is_alive())
                        && session.zone_of_alive(*c) == zone::LIGHT_CONTAINMENT
            })
            .collect();
        subtitles::send(server, audience, &[part], now);
    }

    /// The `Decontaminating` effect and its `KillPlayers` coroutine: the LCZ players take
    /// `MaxHealth / 10 + 5 * ticks` every second; leaving the LCZ resets the counter.
    #[allow(clippy::too_many_arguments)]
    fn update_decontaminating(
        &mut self,
        session: &mut Session,
        players: &Players,
        subscribers: &[ConnectionId],
        dt: f32,
        now: f64,
        world: &mut World,
        server: &mut MirrorServer,
        logs: &mut Vec<String>,
    ) {
        if !self.begun || self.override_status != status::FORCED {
            return;
        }
        self.tick_timer -= dt;
        if self.tick_timer > 0.0 {
            return;
        }
        self.tick_timer += TICK_SECONDS;
        let victims: Vec<(ConnectionId, bool)> = subscribers
            .iter()
            .copied()
            .map(|c| {
                let in_lcz = session.role(c).is_some_and(|r| r.is_alive())
                    && session.zone_of_alive(c) == zone::LIGHT_CONTAINMENT;
                (c, in_lcz)
            })
            .collect();
        for (c, in_lcz) in victims {
            if !in_lcz {
                self.ticks.remove(&c);
                continue;
            }
            let Some(max) = session.max_health(c) else {
                continue;
            };
            let tick = self.ticks.entry(c).or_insert(0);
            let damage = max / 10.0 + DAMAGE_PER_TICK * *tick as f32;
            *tick += 1;
            let (outcome, applied) = session.deal_damage(
                c,
                crate::damage::DamageHandler::universal(
                    crate::damage::translation::DECONTAMINATION,
                    damage,
                ),
                None,
                players,
                world,
                server,
                now,
            );
            if outcome == crate::damage::Outcome::Death {
                logs.push(format!(
                    "connection {c} died to the decontamination ({applied})"
                ));
            }
        }
    }

    /// The `RoundStartTime` SyncVar.
    fn sync_round_start_time(&mut self, schema: &Schema, world: &mut World) {
        let Some((net_id, template, _)) = &self.controller else {
            return;
        };
        let value = json!(self.round_start_time);
        let Some(object) = world.get_mut(*net_id) else {
            return;
        };
        let _ = set_sync_var(
            schema,
            template,
            object,
            CONTROLLER,
            "RoundStartTime",
            value,
        );
    }

    /// The `_decontaminationOverride` SyncVar.
    fn sync_override(&mut self, schema: &Schema, world: &mut World) {
        let Some((net_id, template, _)) = &self.controller else {
            return;
        };
        let value = json!(self.override_status);
        let Some(object) = world.get_mut(*net_id) else {
            return;
        };
        let _ = set_sync_var(
            schema,
            template,
            object,
            CONTROLLER,
            "_decontaminationOverride",
            value,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phases_trigger_in_seconds() {
        let phases: Vec<Phase> = serde_json::from_str(
            r#"[
                {"time_trigger": 0.7, "function": 0, "announcement": true},
                {"time_trigger": 11.25, "function": 2, "announcement": false},
                {"time_trigger": 11.75, "function": 3, "announcement": true}
            ]"#,
        )
        .unwrap();
        // `Start` multiplies the triggers by 60.
        assert!((phases[0].trigger_seconds() - 42.0).abs() < 1e-3);
        assert!((phases[1].trigger_seconds() - 675.0).abs() < 1e-3);
        assert_eq!(phases[1].function, function::OPEN_CHECKPOINTS);
        assert_eq!(phases[2].function, function::FINAL);
    }

    #[test]
    fn config_disable_sets_the_override() {
        let d = Decontamination::new(None, DecontaminationData::default(), true);
        assert_eq!(d.override_status, status::DISABLED);
        assert_eq!(d.override_pending, Some(status::DISABLED));
        // No override when it is on.
        let d = Decontamination::new(None, DecontaminationData::default(), false);
        assert_eq!(d.override_status, status::NONE);
        assert_eq!(d.override_pending, None);
    }
}
