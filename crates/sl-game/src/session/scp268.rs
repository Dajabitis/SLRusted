//! `Session` integration for `Scp268`: the usable request, the completed use that turns the
//! owner invisible, the fifteen second stopwatch, the personal cooldown and holstering.

use std::collections::HashMap;

use sl_net::{ConnectionId, MirrorServer, world::World};

use super::Session;
use crate::effects::Effect;
use crate::players::Players;

impl Session {
    /// `Scp268.ServerOnUsingCompleted`: `SetState(true)` enables `Invisible` and
    /// `ServerSetPersonalCooldown(120)`.
    fn on_scp268_worn(&mut self, conn: ConnectionId, players: &Players, world: &mut World) {
        self.effects.set_state(
            conn,
            Effect::Invisible,
            1,
            0.0,
            self.simulation_now,
            players,
            world,
        );
        self.scp268.start_cooldown(conn, self.simulation_now);
        // `Scp268.IsWorn = true` enables `WearableElements.Scp268Hat` on the server.
        if let Some(inv) = &mut self.inventories {
            inv.set_scp268_wearable(conn, true);
        }
    }

    /// `Scp268.SetState(false)`: the effect goes and a still held hat is holstered
    /// (`ServerSelectItem(0)`).
    pub(super) fn on_scp268_removed(
        &mut self,
        conn: ConnectionId,
        serial: u16,
        players: &Players,
        world: &mut World,
    ) {
        self.effects
            .disable(conn, Effect::Invisible, players, world);
        // `Scp268.SetState(false)` clears `IsWorn` and disables the hat wearable bit.
        if let Some(inv) = &mut self.inventories {
            inv.set_scp268_wearable(conn, false);
            if inv.current(conn).is_some_and(|(held, _)| held == serial) {
                inv.select_serial(conn, 0, players, world);
            }
        }
    }

    pub(super) fn unlock_scp268_use(&mut self, serial: u16) {
        if let Some(inv) = &mut self.inventories {
            inv.use_lock(serial, None);
        }
    }

    pub(super) fn cancel_scp268_use_for_drop(
        &mut self,
        conn: ConnectionId,
        server: &mut MirrorServer,
        now: f64,
    ) {
        if let Some(serial) = self.scp268.cancel_pre_worn_use(conn) {
            self.unlock_scp268_use(serial);
            self.dispatch_item_use_cancelled(conn, serial, crate::inventory::item::SCP268);
            self.broadcast_use(serial, false, server, now);
        }
    }

    /// `Scp268.EquipUpdate` and `OnHolstered` for every owner of the hat, every frame.
    pub(crate) fn update_scp268(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let held: HashMap<ConnectionId, (u16, i32)> = self
            .order
            .iter()
            .filter_map(|&c| Some((c, self.inventories.as_ref()?.current(c)?)))
            .collect();
        let invisible = self.effects.owners(Effect::Invisible, now);
        for event in
            self.scp268
                .advance_with_level_time(&held, &invisible, now, self.simulation_now)
        {
            match event {
                crate::scp268::Event::Worn(conn, serial) => {
                    self.unlock_scp268_use(serial);
                    self.on_scp268_worn(conn, players, world);
                    if let Some((serial, item_type)) =
                        self.inventories.as_ref().and_then(|inv| inv.current(conn))
                    {
                        self.dispatch_item_use_completed(conn, serial, item_type);
                    }
                }
                crate::scp268::Event::Cancelled(conn, serial) => {
                    self.unlock_scp268_use(serial);
                    self.dispatch_item_use_cancelled(conn, serial, crate::inventory::item::SCP268);
                    self.broadcast_use(serial, false, server, now);
                }
                crate::scp268::Event::Removed(conn, serial) => {
                    self.on_scp268_removed(conn, serial, players, world);
                }
            }
        }
    }

    /// `Scp268.OnHolstered` on a role change or a disconnect.
    pub(crate) fn reset_scp268(
        &mut self,
        conn: ConnectionId,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        for event in self.scp268.reset(conn) {
            match event {
                crate::scp268::Event::Cancelled(_, serial) => {
                    self.unlock_scp268_use(serial);
                    self.broadcast_use(serial, false, server, now);
                }
                crate::scp268::Event::Removed(conn, serial) => {
                    self.on_scp268_removed(conn, serial, players, world);
                }
                crate::scp268::Event::Worn(..) => {}
            }
        }
    }
}
