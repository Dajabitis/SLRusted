use super::plugins::decisions::{Subject, listen};
use super::*;
use crate::disarming::{Disarming, RELEASE_DISTANCE_SQUARED, REQUEST_DISTANCE_SQUARED};

impl Session {
    pub fn is_disarmed(&self, conn: ConnectionId) -> bool {
        self.disarming.entries.contains_key(&conn)
    }

    /// `DisarmingHandlers.ServerProcessDisarmMessage`, resolved against the sender's own hub.
    pub fn on_disarm(
        &mut self,
        conn: ConnectionId,
        payload: &[u8],
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let Some((net_id, cuff)) = Disarming::read(payload) else {
            return false;
        };
        if !server.is_ready(conn) || !self.disarming.accept(conn, now) {
            return true;
        }
        let target = self
            .order
            .iter()
            .copied()
            .find(|c| players.get(*c).is_some_and(|p| p.net_id == net_id));
        let Some(target) = target else {
            server.send_packed(conn, &self.disarming.snapshot(players), RELIABLE, now);
            return true;
        };
        let Some(inv) = &self.inventories else {
            return true;
        };
        if sqr_distance(self.position_of(conn), self.position_of(target)) > REQUEST_DISTANCE_SQUARED
            || !inv.cuffable(target)
        {
            return true;
        }
        if self.is_disarmed(target) && !cuff {
            if !self.is_disarmed(conn)
                && self
                    .roles
                    .get(&conn)
                    .is_some_and(|r| crate::roles::is_human(r.role))
            {
                if !self.may_cuff(conn, net_id, cuff, players) {
                    return true;
                }
                self.disarming.release(target);
                if target >= 0 {
                    self.pending_world_events.push(
                        crate::session::admin::PendingWorldEvent::PlayerHandcuffsRemoved {
                            target,
                            cause: sl_plugin_api::handcuffs_removed_cause::VOLUNTARY_RELEASE,
                        },
                    );
                }
            }
        } else if cuff
            && !self.is_disarmed(target)
            && !self.is_disarmed(conn)
            && self.custody_allowed(conn, target)
            && inv.can_disarm(conn)
            && self.disarming.entries.len() < u8::MAX as usize
        {
            if !self.may_cuff(conn, net_id, cuff, players) {
                return true;
            }
            self.disarming.entries.insert(target, conn);
            self.disarming.dirty = true;
            if target >= 0 {
                self.pending_world_events.push(
                    crate::session::admin::PendingWorldEvent::PlayerHandcuffed {
                        target,
                        attacker: (conn >= 0).then_some(conn),
                    },
                );
            }
        } else {
            server.send_packed(conn, &self.disarming.snapshot(players), RELIABLE, now);
        }
        self.sync_disarming(players, server, now);
        true
    }

    /// `PlayerEvents.Cuffing` and `PlayerEvents.Uncuffing`.
    fn may_cuff(&self, conn: ConnectionId, target: u32, cuff: bool, players: &Players) -> bool {
        let subject = Subject {
            net_id: target,
            detail: i32::from(cuff),
            ..Subject::default()
        };
        self.plugin_allows(listen::CUFF, Some(conn), subject, [0.0; 3], players)
    }

    fn custody_allowed(&self, owner: ConnectionId, target: ConnectionId) -> bool {
        let owner_human = self
            .roles
            .get(&owner)
            .is_some_and(|r| crate::roles::is_human(r.role));
        if !owner_human {
            return false;
        }
        let Some(target_role) = self.roles.get(&target).map(|r| r.role) else {
            return false;
        };
        // Scp3114Role.AllowDisarming: only while disguised, against another faction
        // (the stolen role's faction, not Team.SCPs).
        if target_role == crate::roles::role::SCP_3114 {
            return self.scp3114_allow_disarming(target, owner);
        }
        crate::roles::is_human(target_role) && is_enemy(self.team_of(owner), self.team_of(target))
    }

    pub(super) fn update_disarming(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let entries: Vec<_> = self
            .disarming
            .entries
            .iter()
            .map(|(&t, &o)| (t, o))
            .collect();
        for (target, owner) in entries {
            // DisarmedPlayers.ValidateEntry: disarmer 0 (DisarmCommand) skips every check;
            // the entry lives until release or a role change.
            if owner != HOST_CONNECTION
                && (!self.custody_allowed(owner, target)
                    || self
                        .inventories
                        .as_ref()
                        .is_none_or(|inv| !inv.carries_weapon(owner))
                    || sqr_distance(self.position_of(owner), self.position_of(target))
                        > RELEASE_DISTANCE_SQUARED)
            {
                self.disarming.release(target);
                if target >= 0 {
                    self.pending_world_events.push(
                        crate::session::admin::PendingWorldEvent::PlayerHandcuffsRemoved {
                            target,
                            cause: sl_plugin_api::handcuffs_removed_cause::CUSTODY_LAPSED,
                        },
                    );
                }
                continue;
            }
            self.reset_medicine(target, players, world, server, now);
            self.searches.cancel(target, world, server, now);
            self.admin_toys.cancel(target, world, server, now);
            self.cancel_candy_use(target);
            self.drop_items_at(
                target,
                self.position_of(target),
                players,
                world,
                server,
                now,
                crate::inventory::item_event::DROP_DISARMED,
            );
            if let Some(inv) = &mut self.inventories {
                for (item, amount) in inv.ammo_entries(target) {
                    self.searches.drop_ammo_all(
                        target,
                        item,
                        amount,
                        self.roles[&target].position,
                        inv,
                        players,
                        world,
                        server,
                        now,
                        &self.waypoints,
                    );
                }
            }
        }
        self.sync_disarming(players, server, now);
    }

    fn sync_disarming(&mut self, players: &Players, server: &mut MirrorServer, now: f64) {
        if !std::mem::take(&mut self.disarming.dirty) {
            return;
        }
        let packed = self.disarming.snapshot(players);
        for &conn in &self.order {
            if server.is_ready(conn) {
                server.send_packed(conn, &packed, RELIABLE, now);
            }
        }
    }
}
