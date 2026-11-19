//! `Scp021J.OnEffectsActivated`: the Christmas consumable that clears the artificial health
//! and leaves one persistent 450 point process, disabling a list of effects on the way.

use sl_net::{ConnectionId, MirrorServer, world::World};

use super::Session;
use crate::effects::Effect;
use crate::players::Players;

/// `Scp021J.MaxEvilAHP`, also the process' limit, amount, efficacy `1` and no decay.
const MAX_EVIL_AHP: f32 = 450.0;

/// `Scp021J.DisableEffectConditionally`: the effects of `AllEffects` whose instances it turns
/// off. `BodyshotReduction`, `MovementBoost`, `RainbowTaste`, `Vitality`, `CardiacArrest` and
/// `MarshmallowEffect` are not ported; the marshmallow items have no evil to release.
const DISABLED: [Effect; 7] = [
    Effect::Invigorated,
    Effect::Blurred,
    Effect::Burned,
    Effect::Concussed,
    Effect::Deafened,
    Effect::Scp207,
    Effect::AntiScp207,
];

impl Session {
    pub(crate) fn on_scp021_j(
        &mut self,
        conn: ConnectionId,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        if let Some(health) = self.health.get_mut(&conn) {
            // `AhpStat.ServerKillAllProcesses`, then `ServerAddProcess(450, 450, 0, 1, 0, true)`.
            health.ahp.kill_all_processes();
            health
                .ahp
                .add_process(MAX_EVIL_AHP, MAX_EVIL_AHP, 0.0, 1.0, 0.0, true);
        }
        for effect in DISABLED {
            self.effects.disable(conn, effect, players, world);
        }
        self.send_health(conn, players, server, now);
    }
}
