//! `Scp021J.OnEffectsActivated`: the Christmas consumable that clears the artificial health
//! and leaves one persistent 450 point process, disabling a list of effects on the way.

use sl_net::{ConnectionId, MirrorServer, world::World};

use super::Session;
use crate::effects::Effect;
use crate::firearms::To;
use crate::inventory::item;
use crate::players::Players;

/// `Scp021J.MaxEvilAHP`, also the process' limit, amount, efficacy `1` and no decay.
const MAX_EVIL_AHP: f32 = 450.0;

/// `Scp021J.DisableEffectConditionally`: the effects of `AllEffects` whose instances it turns
/// off. `MarshmallowEffect` is the one effect in `AllEffects` it raises instead of disabling.
const DISABLED: [Effect; 12] = [
    Effect::BodyshotReduction,
    Effect::Invigorated,
    Effect::MovementBoost,
    Effect::RainbowTaste,
    Effect::Vitality,
    Effect::Blurred,
    Effect::Burned,
    Effect::Concussed,
    Effect::Deafened,
    Effect::CardiacArrest,
    Effect::Scp207,
    Effect::AntiScp207,
];

/// `MarshmallowItem.RpcType.Evil`, sent by `MarshmallowItem.ReleaseEvil`.
const MARSHMALLOW_EVIL_RPC: u8 = 3;

impl Session {
    pub(crate) fn on_scp021_j(
        &mut self,
        conn: ConnectionId,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        // `Owner.playerEffectsController.AllEffects.ForEach(DisableEffectConditionally)` runs
        // before the AHP processes are replaced.
        for effect in DISABLED {
            self.effects.disable(conn, effect, players, world);
        }
        self.effects
            .set_state(conn, Effect::MarshmallowEffect, 1, 0.0, now, players, world);

        // `AhpStat.ServerKillAllProcesses`, then `ServerAddProcess(450, 450, 0, 1, 0, true)`.
        if let Some(health) = self.health.get_mut(&conn) {
            health.ahp.kill_all_processes();
            health
                .ahp
                .add_process(MAX_EVIL_AHP, MAX_EVIL_AHP, 0.0, 1.0, 0.0, true);
        }

        // `ReleaseEvil(evilProcess)` marks every held marshmallow and sends its public RPC.
        // The AHP-on-kill, cackle and holster behaviour is documented in the parity audit.
        let marshmallows = self
            .inventories
            .as_ref()
            .map(|inv| {
                inv.items(conn)
                    .into_iter()
                    .filter_map(|(serial, item_type)| {
                        (item_type == item::MARSHMALLOW).then_some(serial)
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        for serial in marshmallows {
            if let Some(inv) = &mut self.inventories {
                inv.marshmallows.mark_evil(serial);
            }
            self.send_autosync_to(
                conn,
                serial,
                item::MARSHMALLOW,
                To::All,
                &[MARSHMALLOW_EVIL_RPC],
                players,
                server,
                now,
            );
        }

        self.send_health(conn, players, server, now);
    }
}
