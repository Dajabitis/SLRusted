//! `WaveManager`, `WaveTimer`, and the two primary reinforcement waves.

use mirror_proto::{NetworkWriter, message_id, pack};
use rand::Rng;

use crate::roles::{role, team};

pub const WAVE_UPDATE: &str = "Respawning.WaveUpdateMessage";
pub const INFLUENCE_UPDATE: &str = "Respawning.InfluenceUpdateMessage";
pub const UNIT_NAME: &str = "Respawning.NamingRules.UnitNameMessage";
// NtfSpawnWave/ChaosSpawnWave.InitialSpawnInterval and InitialRespawnTokens.
const INITIAL_INTERVAL: f64 = 330.0;
const INITIAL_TOKENS: i32 = 1;
// TimeBasedWave.AdditionalSecondsPerSpawn and WaveTimer.CountdownPauseThresholdSeconds.
const SECONDS_PER_PLAYER: f64 = 10.0;
const COUNTDOWN_PAUSE_THRESHOLD: f64 = 30.0;
// RespawnTokensManager.InitialTokensPool and DefaultMilestone.
const EXTRA_TOKENS: u8 = 2;
const MILESTONES: [f32; 4] = [40.0, 80.0, 150.0, 200.0];

// Respawning.UpdateMessageFlags.
const TIMER: u8 = 1;
const PAUSE: u8 = 2;
const TRIGGER: u8 = 4;
const TOKENS: u8 = 8;
const SPAWN: u8 = 16;
const MAX: u8 = 32;

/// `NineTailedFoxNamingRule`: unique NATO letter and unit number pairs for one scene.
#[derive(Default)]
pub struct UnitNames {
    names: Vec<[u8; 2]>,
}

impl UnitNames {
    pub fn add(&mut self, rng: &mut impl Rng) -> Option<Vec<u8>> {
        if self.names.len() > usize::from(u8::MAX) {
            return None;
        }
        loop {
            // The integer Random.Range excludes its upper bound (PossibleCodes.Length - 1, 19).
            let name = [rng.gen_range(0..25), rng.gen_range(1..19)];
            if !self.names.contains(&name) {
                self.names.push(name);
                return Some(Self::packet(name));
            }
        }
    }

    fn packet([letter, number]: [u8; 2]) -> Vec<u8> {
        pack(
            message_id(UNIT_NAME),
            &[team::FOUNDATION_FORCES, letter, number],
        )
    }

    pub fn messages(&self) -> impl Iterator<Item = Vec<u8>> + '_ {
        self.names.iter().copied().map(Self::packet)
    }

    pub fn current_id(&self) -> u8 {
        self.names.len().saturating_sub(1) as u8
    }
}

/// The order in `WaveManager.Waves` is also the message index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Wave {
    Ntf = 0,
    Chaos = 1,
}

impl Wave {
    pub const ALL: [Self; 2] = [Self::Ntf, Self::Chaos];

    pub fn for_team(team: u8) -> Option<Self> {
        match team {
            team::FOUNDATION_FORCES | team::SCIENTISTS => Some(Self::Ntf),
            team::CHAOS_INSURGENCY | team::CLASS_D => Some(Self::Chaos),
            _ => None,
        }
    }

    fn faction_id(self) -> u8 {
        // PlayerRoles.Faction.FoundationStaff / FoundationEnemy.
        match self {
            Self::Ntf => 1,
            Self::Chaos => 2,
        }
    }

    pub fn animation_duration(self) -> f64 {
        match self {
            Self::Ntf => 17.95,
            Self::Chaos => 13.49,
        }
    }

    pub fn capacity(self, hub_count: usize) -> usize {
        // PrimaryWaveConfig.SizePercentage (default 0.65).
        (hub_count as f32 * 0.65).ceil() as usize
    }

    pub fn roles(self, count: usize) -> impl Iterator<Item = i8> {
        let (top, top_share, mid, low) = match self {
            // NtfSpawnWave.CaptainPercent / ChaosSpawnWave.LogicerPercent.
            Self::Ntf => (
                role::NTF_CAPTAIN,
                0.125,
                role::NTF_SERGEANT,
                role::NTF_PRIVATE,
            ),
            Self::Chaos => (
                role::CHAOS_REPRESSOR,
                0.2,
                role::CHAOS_MARAUDER,
                role::CHAOS_RIFLEMAN,
            ),
        };
        let top_count = (count as f32 * top_share).floor() as usize;
        // NtfSpawnWave.SergeantPercent / ChaosSpawnWave.ShotgunPercent.
        let mid_count = (count as f32 * 0.3).floor() as usize;
        std::iter::repeat_n(top, top_count)
            .chain(std::iter::repeat_n(mid, mid_count))
            .chain(std::iter::repeat_n(low, count - top_count - mid_count))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Trigger(Wave),
    Spawn(Wave),
}

#[derive(Debug, Default)]
enum Phase {
    #[default]
    Idle,
    Waiting(Wave),
    Animating {
        wave: Wave,
        ends_at: f64,
    },
}

#[derive(Debug)]
struct Clock {
    interval: f64,
    elapsed: f64,
    tokens: i32,
    influence: f32,
    milestone: usize,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            interval: INITIAL_INTERVAL,
            elapsed: 0.0,
            tokens: INITIAL_TOKENS,
            influence: 0.0,
            milestone: 0,
        }
    }
}

#[derive(Debug)]
pub struct Waves {
    clocks: [Clock; 2],
    extra_tokens: u8,
    phase: Phase,
    last_update: Option<f64>,
    dirty: bool,
}

impl Default for Waves {
    fn default() -> Self {
        Self {
            clocks: Default::default(),
            extra_tokens: EXTRA_TOKENS,
            phase: Phase::Idle,
            last_update: None,
            dirty: false,
        }
    }
}

impl Waves {
    pub fn begin(&mut self, now: f64) {
        self.last_update = Some(now);
        self.dirty = true;
    }

    pub fn request(&mut self, wave: Wave) -> bool {
        if self.last_update.is_none()
            || !matches!(self.phase, Phase::Idle)
            || self.clocks[wave as usize].tokens <= 0
        {
            return false;
        }
        self.phase = Phase::Waiting(wave);
        true
    }

    pub fn advance(&mut self, now: f64, spectators_available: bool) -> Option<Event> {
        let last = self.last_update?;
        self.last_update = Some(now);
        let dt = (now - last).max(0.0);
        let animation_pause = match self.phase {
            Phase::Animating { ends_at, .. } => (ends_at - last).clamp(0.0, dt),
            _ => 0.0,
        };
        for clock in &mut self.clocks {
            let paused = if clock.tokens <= 0 {
                dt
            } else {
                animation_pause
            };
            let until_threshold =
                (clock.interval - clock.elapsed - COUNTDOWN_PAUSE_THRESHOLD).max(0.0);
            clock.elapsed += paused.min(until_threshold) + (dt - paused);
        }
        if matches!(self.phase, Phase::Idle)
            && let Some(wave) = Wave::ALL.into_iter().find(|wave| {
                let c = &self.clocks[*wave as usize];
                c.tokens > 0 && c.elapsed >= c.interval
            })
        {
            self.phase = Phase::Waiting(wave);
        }
        if !spectators_available {
            return None;
        }
        match self.phase {
            Phase::Waiting(wave) => {
                self.phase = Phase::Animating {
                    wave,
                    ends_at: now + wave.animation_duration(),
                };
                Some(Event::Trigger(wave))
            }
            Phase::Animating { wave, ends_at } if now >= ends_at => Some(Event::Spawn(wave)),
            _ => None,
        }
    }

    pub fn complete_spawn(&mut self, wave: Wave, count: usize) {
        for clock in &mut self.clocks {
            clock.elapsed = 0.0;
        }
        let spawned = &mut self.clocks[wave as usize];
        spawned.interval = INITIAL_INTERVAL + count as f64 * SECONDS_PER_PLAYER;
        spawned.tokens -= 1;
        self.phase = Phase::Idle;
    }

    /// The implemented objectives advance one side's timer and award influence milestones.
    pub fn reward(&mut self, wave: Wave, seconds: f64, influence: f32) {
        let clock = &mut self.clocks[wave as usize];
        clock.elapsed += seconds;
        clock.influence += influence;
        while self.extra_tokens > 0
            && MILESTONES
                .get(clock.milestone)
                .is_some_and(|t| *t <= clock.influence)
        {
            clock.milestone += 1;
            clock.tokens += 1;
            self.extra_tokens -= 1;
        }
        self.dirty = true;
    }

    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    /// `WaveUpdateMessage` writes index, flags, tokens, interval, elapsed, pause and force pause.
    pub fn packets(&self, wave: Wave, event: Option<Event>, now: f64) -> [Vec<u8>; 2] {
        let clock = &self.clocks[wave as usize];
        let pause = match self.phase {
            Phase::Animating { ends_at, .. } => (ends_at - now).max(0.0),
            _ => 0.0,
        };
        let mut flags = TIMER | TOKENS;
        if pause > 0.0 || clock.tokens <= 0 {
            flags |= PAUSE;
        }
        if event == Some(Event::Trigger(wave)) {
            flags |= TRIGGER;
        }
        if event == Some(Event::Spawn(wave)) {
            flags |= SPAWN;
        }
        if self.extra_tokens == 0 {
            flags |= MAX;
        }
        let mut w = NetworkWriter::new();
        w.write_i32(wave as i32)
            .write_u8(flags)
            .write_i32(clock.tokens)
            .write_f32(clock.interval as f32)
            .write_f32(clock.elapsed as f32);
        if flags & PAUSE != 0 {
            w.write_f32(pause as f32);
        }
        w.write_bool(false); // Timer.IsForcefullyPaused
        let timer = pack(message_id(WAVE_UPDATE), w.as_bytes());
        let mut w = NetworkWriter::new();
        w.write_u8(wave.faction_id()).write_f32(clock.influence);
        [timer, pack(message_id(INFLUENCE_UPDATE), w.as_bytes())]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wait_for_spectators_then_animate_spawn_and_spend_a_token() {
        let mut waves = Waves::default();
        waves.begin(10.0);
        assert_eq!(waves.advance(339.9, true), None);
        assert_eq!(waves.advance(340.0, false), None);
        assert_eq!(waves.advance(341.0, true), Some(Event::Trigger(Wave::Ntf)));
        assert_eq!(waves.advance(358.94, true), None);
        assert_eq!(waves.advance(359.0, false), None);
        assert_eq!(waves.advance(359.1, true), Some(Event::Spawn(Wave::Ntf)));
        waves.complete_spawn(Wave::Ntf, 4);
        assert_eq!(waves.clocks[Wave::Ntf as usize].tokens, 0);
        assert_eq!(waves.clocks[Wave::Ntf as usize].interval, 370.0);
        assert!(!waves.request(Wave::Ntf));
        assert_eq!(
            waves.advance(690.0, true),
            Some(Event::Trigger(Wave::Chaos))
        );
    }

    #[test]
    fn faction_milestones_draw_from_one_shared_pool() {
        let mut waves = Waves::default();
        waves.reward(Wave::Ntf, 10.0, 40.0);
        waves.reward(Wave::Chaos, 20.0, 40.0);
        waves.reward(Wave::Ntf, 30.0, 100.0);
        assert_eq!(waves.extra_tokens, 0);
        assert_eq!(
            waves.clocks.map(|c| (c.tokens, c.elapsed)),
            [(2, 40.0), (2, 20.0)]
        );
    }

    #[test]
    fn each_faction_assigns_the_exact_number_of_roles_by_rank() {
        assert_eq!(
            Wave::Ntf.roles(10).collect::<Vec<_>>(),
            [
                vec![role::NTF_CAPTAIN],
                vec![role::NTF_SERGEANT; 3],
                vec![role::NTF_PRIVATE; 6]
            ]
            .concat()
        );
        assert_eq!(
            Wave::Chaos.roles(10).collect::<Vec<_>>(),
            [
                vec![role::CHAOS_REPRESSOR; 2],
                vec![role::CHAOS_MARAUDER; 3],
                vec![role::CHAOS_RIFLEMAN; 5]
            ]
            .concat()
        );
    }
}
