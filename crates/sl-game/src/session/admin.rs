//! Per-player state the Remote Admin reads and changes: `AdminFlagsStat` (noclip, god mode,
//! bypass mode) and the voice chat mute flags (`VoiceChatMutes`).

use mirror_proto::{NetworkWriter, message_id, pack};
use sl_net::world::HOST_CONNECTION;
use sl_net::{ConnectionId, MirrorServer, server::RELIABLE};

use super::Session;
use super::plugins::decisions::{Subject, action};
use crate::damage::{DamageHandler, Outcome, translation};
use crate::fpc::write_player_id;
use crate::players::Players;
use crate::stats::{StatValues, SyncMode, write_stat};
use sl_net::world::World;

/// `PlayerStatsSystem.AdminFlags`.
pub mod admin_flag {
    pub const NOCLIP: u8 = 1;
    pub const GOD_MODE: u8 = 2;
    pub const BYPASS_MODE: u8 = 4;
}

/// `VoiceChat.VcMuteFlags`.
pub mod mute_flag {
    pub const LOCAL_REGULAR: u8 = 1;
    pub const LOCAL_INTERCOM: u8 = 2;
    pub const GLOBAL_REGULAR: u8 = 4;
    pub const GLOBAL_INTERCOM: u8 = 8;
    /// The members in declaration order, for `EnumUtils<VcMuteFlags>.Values`.
    pub const ALL: [(u8, &str); 4] = [
        (LOCAL_REGULAR, "LocalRegular"),
        (LOCAL_INTERCOM, "LocalIntercom"),
        (GLOBAL_REGULAR, "GlobalRegular"),
        (GLOBAL_INTERCOM, "GlobalIntercom"),
    ];
}

/// One wave's line of `RaTeamStatus`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WaveStatus {
    /// `ILimitedWave.RespawnTokens`.
    pub tokens: i32,
    /// `FactionInfluenceManager.Get` (mini waves: `IMiniWave.GetInfluenceDifference`).
    pub influence: f32,
    /// The next token threshold, -1 without one (mini waves: 10).
    pub threshold: f32,
    /// `WaveTimer.TimeLeft`.
    pub time_left: f32,
    /// `WaveTimer.IsForcefullyPaused`.
    pub paused: bool,
}

/// `FpcNoclipToggleMessage`: the client asks to turn noclip on or off.
pub const NOCLIP_TOGGLE_MESSAGE: &str =
    "PlayerRoles.FirstPersonControl.NetworkMessages.FpcNoclipToggleMessage";

/// `VoiceChatMuteIndicator.SyncMuteMessage`.
pub const SYNC_MUTE_MESSAGE: &str = "VoiceChat.VoiceChatMuteIndicator+SyncMuteMessage";

/// `AdminFlagsStat`'s index among the synced stat modules (`PlayerStats.DefinedModules`).
const ADMIN_FLAGS_SYNC_ID: u8 = 3;

/// World interaction records awaiting Session dispatch to plugins.
pub(crate) enum PendingWorldEvent {
    ElevatorUsed {
        conn: ConnectionId,
        net_id: u32,
        collider_id: i32,
    },
    LockerToggled {
        conn: ConnectionId,
        locker_net_id: u32,
        chamber: u32,
        collider_id: i32,
        opened: bool,
    },
    WarheadStarted {
        automatic: bool,
    },
    WarheadDetonated,
    DoorInteracted {
        conn: ConnectionId,
        door_net_id: u32,
        collider_id: i32,
        opened: bool,
    },
    GeneratorStarted {
        conn: ConnectionId,
        generator_net_id: u32,
    },
    GeneratorEngaged {
        actor: Option<ConnectionId>,
        generator_net_id: u32,
    },
    TeslaShocked {
        conn: ConnectionId,
        tesla_gate_net_id: u32,
    },
    DecontaminationPhaseChanged {
        phase_index: i32,
        elapsed: f32,
    },
    PlayerEscaped {
        conn: ConnectionId,
        scenario: i32,
        new_role: i32,
    },
    PlayerTeleported {
        conn: ConnectionId,
        from: [f32; 3],
        to: [f32; 3],
    },
    AdminToyInteracted {
        conn: ConnectionId,
        toy_net_id: u32,
        collider_id: i32,
        permitted: bool,
        destroyed: bool,
    },
    LandlineUsed {
        conn: ConnectionId,
        phone_net_id: u32,
        state: i32,
    },
    PocketDimensionCaptured {
        victim: ConnectionId,
        attacker: Option<ConnectionId>,
    },
    PocketDimensionEscaped {
        victim: ConnectionId,
    },
    PocketDimensionFailed {
        victim: ConnectionId,
        /// Incarnation captured before the lethal decay damage (the victim's
        /// incarnation advances with the spectator transition that follows).
        incarnation: u64,
    },
    IntercomUsageStarted {
        conn: ConnectionId,
    },
    IntercomUsageEnded,
    Scp914Activated {
        conn: ConnectionId,
        setting: i32,
    },
    ThrowableThrown {
        conn: ConnectionId,
        serial: u32,
        item_type: i32,
        projectile_net_id: u32,
        full: bool,
        cooked: bool,
    },
    WarheadCancelled {
        actor: Option<ConnectionId>,
    },
    PlayerHandcuffed {
        target: ConnectionId,
        attacker: Option<ConnectionId>,
    },
    PlayerHandcuffsRemoved {
        target: ConnectionId,
        cause: i32,
    },
    CassieAnnouncementQueued {
        content: Box<str>,
        background: bool,
        subtitles_mode: i32,
        priority: f32,
        generation: u64,
    },
    SpectatingTargetChanged {
        observer: ConnectionId,
        previous_net_id: u32,
        new_net_id: u32,
        target: Option<ConnectionId>,
        previous_target: Option<ConnectionId>,
    },
    WarheadLeverToggled {
        conn: ConnectionId,
        panel_net_id: u32,
        enabled: bool,
    },
    GeneratorUnlocked {
        conn: ConnectionId,
        generator_net_id: u32,
    },
    GeneratorDoorToggled {
        conn: ConnectionId,
        generator_net_id: u32,
        opened: bool,
    },
    GeneratorActivationStopped {
        conn: ConnectionId,
        generator_net_id: u32,
        via_cancel_button: bool,
    },
    VoiceChannelChanged {
        conn: ConnectionId,
        channel: i32,
    },
    MuteFlagsChanged {
        conn: ConnectionId,
        flags: i32,
    },
    Scp914KnobChanged {
        conn: ConnectionId,
        previous: i32,
        current: i32,
    },
    GrenadeExploded {
        attacker: Option<ConnectionId>,
        position: [f32; 3],
    },
    RoundRestartRequested {
        automatic: bool,
    },
    RoundRestarted,
    JailbirdAttacked {
        conn: ConnectionId,
        serial: u16,
        charged: bool,
        hit_player: bool,
        damage: f32,
    },
    JailbirdExploded {
        conn: ConnectionId,
        serial: u16,
    },
    Scp914ItemOutcome(sl_plugin_api::Scp914ItemOutcome),
    Scp914CycleCompleted {
        activator: Option<ConnectionId>,
        setting: i32,
        mode: i32,
    },
    WarheadPanelUnlocked {
        conn: ConnectionId,
        panel_net_id: u32,
    },
    VoiceStartedTransmitting {
        conn: ConnectionId,
    },
    MicroHidExploded {
        conn: ConnectionId,
        serial: u16,
    },
    MicroHidWindDown {
        conn: ConnectionId,
        serial: u16,
        readiness: f32,
    },
    /// Identity captured at disconnect (the connection may be gone at drain).
    CustomEffectRemoved {
        connection_id: ConnectionId,
        net_id: u32,
        player_id: i32,
        player_incarnation: u64,
        type_id: String,
        instance_generation: u64,
        cause: i32,
    },
}

impl Session {
    /// Trusted plugin role assignment: same lifecycle as RA, not a direct field write.
    #[allow(clippy::too_many_arguments)]
    pub fn plugin_set_role(
        &mut self,
        conn: ConnectionId,
        role: i8,
        flags: u8,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        if !self.roles.contains_key(&conn)
            || !crate::roles::is_supported(role)
            || (role == crate::roles::role::SCP_953 && !self.scp953_available())
            || (role == crate::roles::role::DRIVABLE_CHAOS_CAR && !self.chaoscar_available())
        {
            return false;
        }
        let committed = self.set_role_with_flags_and_context(
            conn,
            role,
            flags,
            players,
            world,
            server,
            now,
            &mut rand::thread_rng(),
            "slforge",
            "plugin",
        );
        self.drain_effect_changes(server, players);
        committed && self.role(conn).is_some_and(|state| state.role == role)
    }

    /// Exact class or GameObject name, unlike the RA prefix lookup.
    fn plugin_effect(name: &str) -> Option<crate::effects::Effect> {
        crate::effects::ALL.into_iter().find(|e| {
            e.name().eq_ignore_ascii_case(name)
                || e.script().eq_ignore_ascii_case(name)
                || e.script()
                    .rsplit('.')
                    .next()
                    .is_some_and(|s| s.eq_ignore_ascii_case(name))
        })
    }

    pub fn plugin_effect_intensity(&self, conn: ConnectionId, name: &str) -> Option<u8> {
        self.roles.get(&conn)?;
        Some(self.effects.intensity(conn, Self::plugin_effect(name)?))
    }

    /// Reuse RA's special PocketCorroding / Hypothermia paths. Success means the request
    /// was accepted, not that game rules allowed every requested intensity or duration.
    #[allow(clippy::too_many_arguments)]
    pub fn plugin_set_effect(
        &mut self,
        conn: ConnectionId,
        name: &str,
        intensity: u8,
        duration: f32,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        if !duration.is_finite() || duration < 0.0 || !self.roles.contains_key(&conn) {
            return false;
        }
        let Some(effect) = Self::plugin_effect(name) else {
            return false;
        };
        self.set_effect(
            conn, effect, intensity, duration, now, players, world, server,
        );
        true
    }

    /// `StatusEffectBase.ServerSetState` that adds to the time the effect has.
    #[allow(clippy::too_many_arguments)]
    pub fn plugin_extend_effect(
        &mut self,
        conn: ConnectionId,
        name: &str,
        intensity: u8,
        duration: f32,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let Some(effect) = Self::plugin_effect(name)
            .filter(|_| duration.is_finite() && duration >= 0.0 && self.roles.contains_key(&conn))
        else {
            return false;
        };
        self.set_stock_effect_with_room_visuals(
            conn, effect, intensity, duration, true, now, players, world,
        );
        self.drain_effect_changes(server, players);
        true
    }

    /// `StatusEffectBase.Intensity`: how long the effect lasts stays as it is.
    #[allow(clippy::too_many_arguments)]
    pub fn plugin_assign_effect(
        &mut self,
        conn: ConnectionId,
        name: &str,
        intensity: u8,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        use crate::effects::Effect;
        let Some(effect) = Self::plugin_effect(name).filter(|_| self.roles.contains_key(&conn))
        else {
            return false;
        };
        if matches!(effect, Effect::PocketCorroding | Effect::Hypothermia) {
            self.set_effect(conn, effect, intensity, 0.0, now, players, world, server);
        } else {
            self.effects
                .assign_intensity(conn, effect, intensity, now, players, world);
            self.drain_effect_changes(server, players);
        }
        true
    }

    /// `StatusEffectBase.DisableEffect`.
    pub fn plugin_end_effect(
        &mut self,
        conn: ConnectionId,
        name: &str,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
    ) -> bool {
        let Some(effect) = Self::plugin_effect(name).filter(|_| self.roles.contains_key(&conn))
        else {
            return false;
        };
        self.effects.end_one(conn, effect, players, world);
        self.drain_effect_changes(server, players);
        true
    }

    /// Drops a carried item by serial through the client drop path (jar,
    /// primed-grenade and holster side effects included). False when the
    /// player does not carry the serial or dropping it is not allowed.
    pub fn plugin_drop_item(
        &mut self,
        conn: ConnectionId,
        serial: u16,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let carries = self.inventories.as_ref().is_some_and(|inv| {
            inv.item_by_serial(conn, serial).is_some() && inv.allow_dropping(serial)
        });
        if !carries {
            return false;
        }
        let mut payload = Vec::with_capacity(3);
        payload.extend_from_slice(&serial.to_le_bytes());
        payload.push(0);
        self.on_drop(conn, &payload, players, world, server, now);
        // on_drop silently no-ops for rappelling / non-human / missing-role
        // carriers; success means the serial actually left the inventory.
        self.inventories
            .as_ref()
            .is_some_and(|inv| inv.item_by_serial(conn, serial).is_none())
    }

    /// One item, or explicit reserve ammo amount. Preserve inventory and firearm lifecycle.
    #[allow(clippy::too_many_arguments)]
    pub fn plugin_give_item(
        &mut self,
        conn: ConnectionId,
        item: i32,
        ammo: u16,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Option<u16> {
        if !self.role(conn).is_some_and(|r| r.is_alive())
            || item < 0
            || self.schema.enum_name("ItemType", i64::from(item)).is_none()
        {
            return None;
        }
        let inv = self.inventories.as_mut()?;
        if inv.is_ammo(item) != (ammo > 0) {
            return None;
        }
        inv.give(conn, item, ammo, players, world, server, now)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn plugin_set_reserve_ammo(
        &mut self,
        conn: ConnectionId,
        item: i32,
        amount: u16,
        players: &Players,
        world: &World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        if !self.role(conn).is_some_and(|role| role.is_alive()) {
            return false;
        }
        let changed = self.inventories.as_mut().is_some_and(|inventory| {
            inventory.set_reserve_ammo(conn, item, amount, players, world, server, now)
        });
        if changed {
            self.sync_reserve_ammo(players, server, now);
        }
        changed
    }

    /// Registers a custom item type owned by `owner` (a plugin/module id).
    /// `appearance` is a vanilla `ItemType` value clients see; ammo types and
    /// SCP-330 (whose world pickups require a candy set) are refused.
    /// Registration generations are process-wide; even a new owner of the same ID
    /// cannot revive a previous registration.
    pub fn register_custom_item_type(
        &mut self,
        id: &str,
        appearance: i32,
        owner: &str,
    ) -> Result<u64, crate::custom_items::RegisterError> {
        use crate::custom_items::RegisterError;
        if self
            .schema
            .enum_name("ItemType", i64::from(appearance))
            .is_none()
            || appearance == crate::inventory::item::SCP330
        {
            return Err(RegisterError::Invalid);
        }
        let inv = self.inventories.as_mut().ok_or(RegisterError::Invalid)?;
        if inv.is_ammo(appearance) {
            return Err(RegisterError::Invalid);
        }
        inv.custom_items.register(id, appearance, owner)
    }

    /// On round replacement only definitions follow the plugin host, never live items.
    pub fn carry_custom_item_types(&mut self, previous: &mut Self) {
        if let (Some(next), Some(old)) = (&mut self.inventories, &mut previous.inventories) {
            next.custom_items.inherit_types(&mut old.custom_items);
        }
    }

    pub fn custom_item_type_generation(&self, id: &str) -> Option<u64> {
        Some(
            self.inventories
                .as_ref()?
                .custom_items
                .type_def(id)?
                .generation,
        )
    }

    /// Unregisters one custom item type, destroying its live instances
    /// through the normal removal/destroy funnels. Returns how many
    /// instances were destroyed; unknown ids destroy nothing.
    #[allow(clippy::too_many_arguments)]
    pub fn unregister_custom_item_type(
        &mut self,
        id: &str,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> usize {
        let serials = match &mut self.inventories {
            Some(inv) => inv.custom_items.unregister_type(id),
            None => None,
        };
        let Some(serials) = serials else {
            return 0;
        };
        let mut destroyed = 0;
        for serial in serials {
            if self.destroy_custom_serial(serial, players, world, server, now) {
                destroyed += 1;
            }
        }
        destroyed
    }

    /// Unregisters every custom item type of `owner`, destroying their live
    /// instances through the normal removal/destroy funnels. Returns how
    /// many instances were destroyed. Vanilla items are never touched.
    #[allow(clippy::too_many_arguments)]
    pub fn unregister_custom_item_owner(
        &mut self,
        owner: &str,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> usize {
        let serials = match &mut self.inventories {
            Some(inv) => inv.custom_items.unregister_owner(owner),
            None => return 0,
        };
        let mut destroyed = 0;
        for serial in serials {
            if self.destroy_custom_serial(serial, players, world, server, now) {
                destroyed += 1;
            }
        }
        destroyed
    }

    /// Gives a fresh custom instance of a registered type to a player through
    /// the normal give path, then tags its serial. Returns
    /// `(serial, instance_generation)` — the stable handle pair.
    pub fn spawn_custom_item_to_player(
        &mut self,
        conn: ConnectionId,
        type_id: &str,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Option<(u16, u64)> {
        let appearance = self
            .inventories
            .as_ref()?
            .custom_items
            .type_def(type_id)?
            .appearance;
        let serial = self.plugin_give_item(conn, appearance, 0, players, world, server, now)?;
        match self
            .inventories
            .as_mut()
            .and_then(|inv| inv.custom_items.spawn(serial, type_id))
        {
            Some(generation) => Some((serial, generation)),
            None => {
                // Tagging failed (serial allocator skips live custom serials,
                // so this is unreachable in practice): never leave an
                // untagged twin behind for a live custom serial.
                let _ = self.destroy_custom_serial(serial, players, world, server, now);
                None
            }
        }
    }

    /// Spawns a fresh custom instance as a world pickup with the vanilla
    /// appearance type's model/state, then tags its serial.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_custom_item_world(
        &mut self,
        type_id: &str,
        position: [f32; 3],
        rotation: [f32; 4],
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Option<(u16, u64)> {
        if !position.iter().all(|v| v.is_finite()) || !rotation.iter().all(|v| v.is_finite()) {
            return None;
        }
        let appearance = self
            .inventories
            .as_ref()?
            .custom_items
            .type_def(type_id)?
            .appearance;
        let (_, weight) = self.searches.template(appearance)?;
        let pickup = sl_mapgen::pickups::SpawnedPickup {
            item_type: appearance,
            position,
            rotation,
            weight: *weight,
            locked: false,
            source: sl_mapgen::pickups::PickupSource::Spawnpoint("SLForge".to_owned()),
            deferred: None,
        };
        let (net_id, serial) = self
            .place_pickup_with_serial(
                &pickup,
                crate::session::PickupSpawnState::Default,
                world,
                server,
                now,
            )
            .ok()?;
        match self
            .inventories
            .as_mut()
            .and_then(|inv| inv.custom_items.spawn(serial, type_id))
        {
            Some(generation) => Some((serial, generation)),
            None => {
                let _ = self.plugin_destroy_pickup(net_id, world, server, now);
                None
            }
        }
    }

    /// The `(type_id, state)` behind a custom instance handle, when the
    /// generation is current. Stale handles (previous plugin generation,
    /// previous session, destroyed instance) return `None`.
    pub fn custom_item_info(&self, serial: u16, generation: u64) -> Option<(String, String)> {
        let instance = self
            .inventories
            .as_ref()?
            .custom_items
            .lookup(serial, generation)?;
        Some((instance.type_id.clone(), instance.state.clone()))
    }

    /// Replaces an instance's opaque state. False for stale handles,
    /// unknown serials, or oversized payloads.
    pub fn set_custom_item_state(&mut self, serial: u16, generation: u64, state: &str) -> bool {
        self.inventories
            .as_mut()
            .is_some_and(|inv| inv.custom_items.set_state(serial, generation, state))
    }

    /// Observation-only type lookup by serial (no generation check).
    pub fn custom_item_type_of(&self, serial: u16) -> Option<String> {
        self.inventories
            .as_ref()?
            .custom_items
            .type_id_of(serial)
            .map(str::to_owned)
    }

    /// Destroys one custom instance through the normal funnels (inventory
    /// removal or pickup retirement). False for stale handles or when the
    /// instance no longer exists as an item.
    #[allow(clippy::too_many_arguments)]
    pub fn destroy_custom_item(
        &mut self,
        serial: u16,
        generation: u64,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let valid = self
            .inventories
            .as_ref()
            .is_some_and(|inv| inv.custom_items.lookup(serial, generation).is_some());
        valid && self.destroy_custom_serial(serial, players, world, server, now)
    }

    fn destroy_custom_serial(
        &mut self,
        serial: u16,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        if let Some(owner) = self
            .inventories
            .as_ref()
            .and_then(|inv| inv.owner_of(serial))
        {
            return self.inventories.as_mut().is_some_and(|inv| {
                inv.remove_item_by_serial(owner, serial, players, world, server, now)
            });
        }
        if let Some(net_id) = self.searches.net_id_for_serial(serial) {
            return self.plugin_destroy_pickup(net_id, world, server, now);
        }
        // Orphaned entry (item already gone through another funnel): clear
        // it so the serial cannot alias a future item.
        if let Some(inv) = &mut self.inventories {
            inv.custom_items.on_item_destroyed(serial);
        }
        false
    }

    /// Universal damage through the real `PlayerStats.DealDamage` pipeline (god mode,
    /// protections and death handling all apply). `None` when the victim has no health
    /// component. Amount/translation validity is the caller's contract (FFI checks finite).
    #[allow(clippy::too_many_arguments)]
    pub fn plugin_damage(
        &mut self,
        victim: ConnectionId,
        amount: f32,
        attacker: Option<ConnectionId>,
        translation: u8,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> Option<bool> {
        self.health.get(&victim)?;
        let mut handler = DamageHandler::universal(amount, translation);
        // Real attacker footprint when supplied, so friendly-fire rules, the FF
        // detector and kill credit behave exactly like native damage. Self-damage
        // (attacker == victim) deliberately skips the footprint: native handlers
        // zero self-damage, but an explicit plugin suicide must still apply (the
        // event still reports the attacker).
        if let Some(attacker_conn) = attacker.filter(|a| *a != victim)
            && let Some(handle) = players.get(attacker_conn)
        {
            handler.attacker = Some(crate::damage::Attacker {
                net_id: handle.net_id,
                player_id: handle.player_id,
                nickname: self
                    .nicknames
                    .get(&attacker_conn)
                    .cloned()
                    .unwrap_or_default(),
                role: self
                    .roles
                    .get(&attacker_conn)
                    .map_or(crate::roles::role::NONE, |r| r.role),
                unit_name_id: self.roles.get(&attacker_conn).map_or(0, |r| r.unit_name_id),
            });
        }
        let (outcome, _) = self.deal_damage(victim, handler, attacker, players, world, server, now);
        self.drain_effect_changes(server, players);
        Some(outcome == Outcome::Death)
    }

    /// World-geometry raycast against the collision world (no hitboxes/entities).
    /// Direction is normalized here; `max_distance` is in world units along it.
    pub fn plugin_raycast(
        &self,
        origin: [f32; 3],
        dir: [f32; 3],
        max_distance: f32,
        mask: u32,
    ) -> Option<sl_physics::Hit> {
        let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
        if !len.is_finite() || len == 0.0 || !max_distance.is_finite() || max_distance < 0.0 {
            return None;
        }
        let physics = self.physics.as_ref()?;
        physics.raycast(
            origin,
            [dir[0] / len, dir[1] / len, dir[2] / len],
            max_distance,
            sl_physics::Filter::solid(mask),
        )
    }

    /// World-space hitboxes of one player in the static model pose plus capsule center
    /// of mass and view yaw. `None` when the player has no role/model.
    pub fn plugin_hitboxes(
        &self,
        conn: ConnectionId,
    ) -> Option<([f32; 3], f32, Vec<crate::hitboxes::HitboxPose>)> {
        let state = self.role(conn).filter(|r| r.is_alive())?;
        let model = self.spawnpoints.model(state.role as i32)?;
        let scale = self.scale(conn);
        let yaw = self.view_yaw(conn, state.yaw);
        Some((
            state.position,
            yaw,
            model.hitboxes_world(
                state.position,
                yaw,
                scale,
                self.hitbox_capsule_scale(conn, state.role),
                self.model_root_offset(conn, state.role),
            ),
        ))
    }

    /// Nearest player hit along a ray, mirroring shooting hitreg: capsule gate,
    /// animated pose when available, model-less capsule fallback by relative
    /// height, capped by world geometry. `exclude` skips one connection (the
    /// shooter's own capsule), like hitreg's owner skip.
    /// Returns (connection, hitbox kind, hitbox index, distance).
    pub fn plugin_raycast_players(
        &self,
        origin: [f32; 3],
        dir: [f32; 3],
        max_distance: f32,
        exclude: Option<ConnectionId>,
    ) -> Option<(ConnectionId, u8, u8, f32)> {
        let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
        if !len.is_finite() || len == 0.0 || !max_distance.is_finite() || max_distance < 0.0 {
            return None;
        }
        let dir = [dir[0] / len, dir[1] / len, dir[2] / len];
        let wall = self
            .physics
            .as_ref()
            .and_then(|p| {
                let mask = p.layers().mask(&["Default", "Glass", "CCTV", "Door"]);
                p.raycast(origin, dir, max_distance, mask)
            })
            .map_or(max_distance, |h| h.distance);
        let mut best: Option<(f32, ConnectionId, u8, u8)> = None;
        for &conn in &self.order {
            if conn == HOST_CONNECTION || Some(conn) == exclude || !self.fpc.contains_key(&conn) {
                continue;
            }
            let Some(state) = self.roles.get(&conn).filter(|r| r.is_alive()) else {
                continue;
            };
            let stats = self.spawnpoints.stats(state.role as i32);
            let (radius0, height0) = stats.map_or((0.36, 1.8), |s| (s.radius, s.height));
            let (scale, size) = (self.scale(conn), self.size(conn));
            let radius = radius0 * size[0].max(size[2]);
            let height = height0 * size[1];
            let yaw = self.view_yaw(conn, state.yaw);
            let center = state.position;
            let stretch = self.hitbox_capsule_scale(conn, state.role);
            let offset = self.model_root_offset(conn, state.role);
            let hit = match self.spawnpoints.model(state.role as i32) {
                Some(model) => crate::geometry::ray_capsule(
                    origin,
                    dir,
                    wall,
                    center,
                    height / 2.0,
                    radius + 1.0,
                )
                .and_then(
                    |_| match self.current_pose(conn, state.role, self.simulation_now) {
                        Some(pose) => model.raycast_in_pose_scaled(
                            center, yaw, pose, scale, origin, dir, wall, stretch, offset,
                        ),
                        None => model
                            .raycast_scaled(center, yaw, scale, origin, dir, wall, stretch, offset),
                    },
                )
                .map(|h| (h.distance, h.kind, h.index)),
                None => crate::geometry::ray_capsule(
                    origin,
                    dir,
                    wall,
                    center,
                    height / 2.0,
                    radius + 0.1,
                )
                .map(|d| {
                    let point = [
                        origin[0] + dir[0] * d,
                        origin[1] + dir[1] * d,
                        origin[2] + dir[2] * d,
                    ];
                    let relative = (point[1] - (center[1] - height / 2.0)) / height;
                    let kind = if relative >= 0.85 {
                        crate::damage::Hitbox::Headshot as u8
                    } else if relative < 0.45 {
                        crate::damage::Hitbox::Limb as u8
                    } else {
                        crate::damage::Hitbox::Body as u8
                    };
                    let index = self
                        .spawnpoints
                        .stats(state.role as i32)
                        .map_or(0, |s| s.hitbox_index[kind as usize]);
                    (d, kind, index)
                }),
            };
            if let Some((distance, kind, index)) = hit
                && best.is_none_or(|b| distance < b.0)
            {
                best = Some((distance, conn, kind, index));
            }
        }
        best.map(|(distance, conn, kind, index)| (conn, kind, index, distance))
    }

    /// `Broadcast.RpcAddElement` for everyone, via the host player's Broadcast component
    /// (the same path the RA `broadcast` command uses). Duration is whole seconds.
    #[allow(clippy::too_many_arguments)]
    pub fn plugin_broadcast(
        &mut self,
        text: &str,
        duration_secs: u16,
        flags: u8,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        if text.is_empty() || text.chars().count() > 4000 {
            return false;
        }
        let Some(host) = players.host() else {
            return false;
        };
        let Some(component) = players.factory.component_index("Broadcast") else {
            return false;
        };
        use mirror_proto::{RemoteCall, function_hash};
        let call = RemoteCall {
            net_id: host.net_id,
            component_index: component,
            function_hash: function_hash(
                "System.Void Broadcast::RpcAddElement(System.String,System.UInt16,Broadcast/BroadcastFlags)",
            ),
            payload: crate::admin::broadcast::element_payload(text, duration_secs, flags),
        };
        world.send_rpc(server, call, true, RELIABLE, now);
        true
    }

    /// `Broadcast.TargetAddElement` for one connection.
    #[allow(clippy::too_many_arguments)]
    pub fn plugin_target_broadcast(
        &mut self,
        conn: ConnectionId,
        text: &str,
        duration_secs: u16,
        flags: u8,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        if text.is_empty() || text.chars().count() > 4000 || players.get(conn).is_none() {
            return false;
        }
        let Some(host) = players.host() else {
            return false;
        };
        let Some(component) = players.factory.component_index("Broadcast") else {
            return false;
        };
        use mirror_proto::{RemoteCall, function_hash};
        let call = RemoteCall {
            net_id: host.net_id,
            component_index: component,
            function_hash: function_hash(
                "System.Void Broadcast::TargetAddElement(Mirror.NetworkConnection,System.String,System.UInt16,Broadcast/BroadcastFlags)",
            ),
            payload: crate::admin::broadcast::element_payload(text, duration_secs, flags),
        };
        world.send_target_rpc(server, call, Some(conn), RELIABLE, now);
        true
    }

    /// `NicknameSync.MyNick`.
    pub fn nickname(&self, conn: ConnectionId) -> Option<&str> {
        self.nicknames.get(&conn).map(String::as_str)
    }

    /// `AdminFlagsStat.Flags`.
    pub fn admin_flags(&self, conn: ConnectionId) -> u8 {
        self.admin_flags.get(&conn).copied().unwrap_or(0)
    }

    pub fn has_admin_flag(&self, conn: ConnectionId, flag: u8) -> bool {
        self.admin_flags(conn) & flag == flag
    }

    /// `AdminFlagsStat.SetFlag`: the stat is public, so everyone gets the new value.
    pub fn set_admin_flag(
        &mut self,
        conn: ConnectionId,
        flag: u8,
        status: bool,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let old = self.admin_flags(conn);
        let new = if status { old | flag } else { old & !flag };
        if new == old {
            return;
        }
        if flag == admin_flag::NOCLIP
            && super::movement::motor_trace_player(conn)
            && std::env::var("SLRUSTED_MOTOR_TRACE").as_deref() == Ok("1")
        {
            let state = self
                .motors
                .get(&conn)
                .map(|motor| motor.trace_noclip_state());
            eprintln!(
                "motor trace conn={conn} now={now:.3} noclip_toggle active={status} before=(vertical_velocity,grounded,wants_jump,immunity_since,received)={state:?}"
            );
        }
        self.admin_flags.insert(conn, new);
        let Some(target) = players.get(conn) else {
            return;
        };
        let stat = StatValues {
            sync_id: ADMIN_FLAGS_SYNC_ID,
            mode: SyncMode::Public,
            current: vec![new],
            max: vec![0],
        };
        let mut w = NetworkWriter::new();
        write_stat(&mut w, target.net_id, &stat, false);
        let packed = pack(self.network.stat_id, w.as_bytes());
        for &receiver in self.order.iter().filter(|c| **c != HOST_CONNECTION) {
            server.send_packed(receiver, &packed, RELIABLE, now);
        }
    }

    /// `DoorPermissionsPolicyExtensions.GetCombinedPermissions`: everything in bypass mode,
    /// otherwise the role's permissions plus the held item's. SCP roles grant ScpOverride
    /// (`FpcStandardScp.GetPermissions`); a disguised SCP-3114 only grants what it holds.
    pub fn door_permissions(&self, conn: ConnectionId) -> u16 {
        self.door_permissions_for(conn, None)
    }

    /// `DoorPermissionsPolicyExtensions.GetCombinedPermissions`, with the interacting
    /// `DoorVariant.TargetState` for requester-specific card permissions (`Some(true)` means
    /// the player is closing an open door).
    pub fn door_permissions_for(&self, conn: ConnectionId, target_open: Option<bool>) -> u16 {
        if self.has_admin_flag(conn, admin_flag::BYPASS_MODE) || self.is_interaction_granted(conn) {
            return crate::doors::permission::ALL;
        }
        // `TemporaryBypass.GetPermissions`: intensity 1 grants `ScpOverride`, intensity 2
        // grants `All`. `WhiteCandy.Disabled` sets intensity 2 for three seconds.
        match self
            .effects
            .intensity(conn, crate::effects::Effect::TemporaryBypass)
        {
            1 => return crate::doors::permission::SCP_OVERRIDE,
            intensity if intensity > 1 => return crate::doors::permission::ALL,
            _ => {}
        }
        let held = self
            .inventories
            .as_ref()
            .map_or(0, |i| i.held_permissions_for(conn, target_open));
        let role_permissions = match self.roles.get(&conn).map(|r| r.role) {
            Some(r) if r == crate::roles::role::SCP_3114 => self.scp3114_door_permissions(conn),
            Some(r) if crate::roles::is_scp(r) => crate::doors::permission::SCP_OVERRIDE,
            _ => 0,
        };
        held | role_permissions
    }

    /// Route a door's `PermissionUsed` callback to the held keycard, if it is the provider.
    pub fn on_keycard_permission_used(
        &mut self,
        conn: ConnectionId,
        feedback: &crate::doors::PermissionFeedback,
    ) {
        // A plugin gave the access, not the card in hand.
        if self.is_interaction_granted(conn) {
            return;
        }
        let role = self.roles.get(&conn).map(|r| r.role);
        if role.is_some_and(|r| crate::roles::is_scp(r) && r != crate::roles::role::SCP_3114) {
            return;
        }
        if let Some(inventories) = &mut self.inventories {
            inventories.on_keycard_permission_used(conn, feedback);
        }
    }

    /// `RoundStart.RoundLength`: seconds since Timer=-1, before role assignment.
    pub fn round_length(&self, now: f64) -> Option<f64> {
        self.round_clock_started_at.map(|t| (now - t).max(0.0))
    }

    /// `RoundSummary.RoundLock`.
    pub fn round_locked(&self) -> bool {
        self.summary.as_ref().is_some_and(|s| s.end.locked())
    }

    /// `FpcNoclip.IsPermitted`: noclip was unlocked for the player (`noclip` command).
    pub fn noclip_permitted(&self, conn: ConnectionId) -> bool {
        self.noclip_permitted.contains(&conn)
    }

    /// `FpcNoclip.PermitPlayer` / `UnpermitPlayer`.
    pub fn set_noclip_permitted(&mut self, conn: ConnectionId, permitted: bool) {
        if permitted {
            self.noclip_permitted.insert(conn);
        } else {
            self.noclip_permitted.remove(&conn);
        }
    }

    /// `QueryProcessor.GameplayData`: the holder sees the real roles behind the obfuscated
    /// `Overwatch` (`OverwatchRole.GetRoleForUser`).
    pub fn set_gameplay_data(&mut self, conn: ConnectionId, value: bool) {
        if value {
            self.gameplay_data.insert(conn);
        } else {
            self.gameplay_data.remove(&conn);
        }
    }

    /// Whether the role sync tells this player the real `Overwatch` role.
    pub fn gameplay_data(&self, conn: ConnectionId) -> bool {
        self.gameplay_data.contains(&conn)
    }

    /// `SpectatableVisibilityManager.SetHidden`: the state is kept for later joins, the message
    /// goes to every ready client.
    pub fn set_spectatable_hidden(
        &mut self,
        target: ConnectionId,
        hidden: bool,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) {
        self.spectating.set_hidden(target, hidden);
        let Some(handle) = players.get(target) else {
            return;
        };
        let mut w = NetworkWriter::new();
        write_player_id(&mut w, handle.player_id);
        w.write_bool(hidden);
        let packed = pack(self.network.spectatable_visibility_id, w.as_bytes());
        for &conn in &self.order {
            if conn != HOST_CONNECTION && server.is_ready(conn) {
                server.send_packed(conn, &packed, RELIABLE, now);
            }
        }
    }

    /// `SpectatableVisibilityManager.OnPlayerAdded`: the hidden players a new client missed.
    pub fn send_hidden_spectatables(
        &self,
        conn: ConnectionId,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) {
        for target in self.spectating.hidden_players() {
            let Some(handle) = players.get(target) else {
                continue;
            };
            let mut w = NetworkWriter::new();
            write_player_id(&mut w, handle.player_id);
            w.write_bool(true);
            server.send_packed(
                conn,
                &pack(self.network.spectatable_visibility_id, w.as_bytes()),
                RELIABLE,
                now,
            );
        }
    }

    /// `RaTeamStatus` per wave in `WaveManager.Waves` order.
    pub fn wave_status(&self) -> Vec<WaveStatus> {
        self.waves.ra_status()
    }

    /// `VoiceChatMutes.GetFlags`.
    pub fn mute_flags(&self, conn: ConnectionId) -> u8 {
        self.mute_flags.get(&conn).copied().unwrap_or(0)
    }

    /// `VoiceChatMutes.SetFlags`: the player is told its flags
    /// (`VoiceChatMuteIndicator.SyncMuteMessage`).
    pub fn set_mute_flags(
        &mut self,
        conn: ConnectionId,
        flags: u8,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let flags = flags & 0x0F;
        let previous_flags = self.mute_flags(conn);
        if flags == 0 {
            self.mute_flags.remove(&conn);
        } else {
            self.mute_flags.insert(conn, flags);
        }
        if conn >= 0 && flags != previous_flags {
            self.pending_world_events
                .push(PendingWorldEvent::MuteFlagsChanged {
                    conn,
                    flags: i32::from(flags),
                });
        }
        if self.is_muted(conn) {
            for state in self.scp939.values_mut() {
                state.mimicry.queue_revocation(conn);
            }
        }
        server.send_packed(
            conn,
            &pack(message_id(SYNC_MUTE_MESSAGE), &[flags]),
            RELIABLE,
            now,
        );
    }

    /// `VoiceChatMutes.IsMuted(hub)`: muted for regular voice chat, locally or globally.
    pub fn is_muted(&self, conn: ConnectionId) -> bool {
        self.mute_flags(conn) & (mute_flag::LOCAL_REGULAR | mute_flag::GLOBAL_REGULAR) != 0
    }

    /// `HealthStat.CurValue = value`, then synced. As in the game it may exceed the maximum, which
    /// only limits healing. False without a health stat (spectators).
    pub fn set_health(
        &mut self,
        conn: ConnectionId,
        value: f32,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let Some(h) = self.health.get_mut(&conn) else {
            return false;
        };
        let before = h.health;
        h.health = value.max(0.0);
        let after = h.health;
        self.send_health(conn, players, server, now);
        self.dispatch_player_healed(conn, before, after, players, server);
        true
    }

    /// Reports a health increase through the central health setter. Direct
    /// stat writes in some SCP/item handlers bypass this event.
    pub(crate) fn dispatch_player_healed(
        &self,
        conn: ConnectionId,
        before: f32,
        after: f32,
        players: &Players,
        server: &mut MirrorServer,
    ) {
        if after <= before
            || !server
                .plugin_events()
                .has_handlers::<sl_plugin_api::PlayerHealed>()
        {
            return;
        }
        let handle = players.get(conn);
        server
            .plugin_events()
            .dispatch(&mut sl_plugin_api::PlayerHealed {
                connection_id: conn,
                net_id: handle.map_or(0, |h| h.net_id),
                player_id: handle.map_or(0, |h| h.player_id),
                player_incarnation: self.plugin_player_incarnation(conn),
                amount: after - before,
                health_after: after,
            });
    }

    /// `HealthStat.MaxValue`.
    pub fn max_health(&self, conn: ConnectionId) -> Option<f32> {
        self.health.get(&conn).map(|h| h.max_health)
    }

    /// `HealthStat.MaxValue = value`: the current value is clamped and both are synced.
    pub fn set_max_health(
        &mut self,
        conn: ConnectionId,
        value: f32,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let Some(h) = self.health.get_mut(&conn) else {
            return false;
        };
        if value == h.max_health {
            return true;
        }
        h.max_health = value;
        h.health = h.health.min(value);
        self.send_health(conn, players, server, now);
        self.send_max_stat(conn, players, server, now);
        true
    }

    /// `Inventory.UserInventory.Items` for `playerinventory`.
    pub fn inventory_items(&self, conn: ConnectionId) -> Vec<(u16, i32)> {
        self.inventories
            .as_ref()
            .map_or_else(Vec::new, |inv| inv.items(conn))
    }

    /// `Inventory.CurItem.SerialNumber`.
    pub fn inventory_current(&self, conn: ConnectionId) -> u16 {
        self.inventories
            .as_ref()
            .and_then(|inv| inv.current(conn))
            .map_or(0, |(serial, _)| serial)
    }

    /// `Inventory.ServerSelectItem` for `forceequip`.
    #[allow(clippy::too_many_arguments)]
    pub fn select_inventory_item(
        &mut self,
        conn: ConnectionId,
        serial: u16,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let mut payload = NetworkWriter::new();
        payload.write_u16(serial);
        self.on_select_item(conn, payload.as_bytes(), players, world, server, now);
    }

    /// `RemoveItemCommand.RemoveItem`.
    #[allow(clippy::too_many_arguments)]
    pub fn remove_inventory_item(
        &mut self,
        conn: ConnectionId,
        item_type: i32,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        // `ServerRemoveItem` runs the held item's `OnHolstered`; stop a transmitting headset first.
        if let Some((serial, held)) = self.inventories.as_ref().and_then(|inv| inv.current(conn))
            && held == item_type
        {
            self.holster_scp1576(conn, serial, players, world, server, now);
        }
        let Some(inv) = self.inventories.as_mut() else {
            self.drain_effect_changes(server, players);
            return false;
        };
        let removed = inv.remove_item(conn, item_type, players, world);
        if removed {
            inv.send(conn, players, world, server, now);
        }
        self.drain_effect_changes(server, players);
        removed
    }

    // Hypothermia forced exposure is mirrored into the effects store by
    // update_cold, so its events flow through the pending queue like every
    // other effect (single source, no direct dispatch).

    /// `StatusEffectBase.ServerSetState` for the `effect` command.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn set_effect(
        &mut self,
        conn: ConnectionId,
        effect: crate::effects::Effect,
        intensity: u8,
        duration: f32,
        now: f64,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
    ) {
        if effect == crate::effects::Effect::PocketCorroding {
            self.set_pocket_effect(conn, intensity, duration, players, world, server, now);
        } else if effect == crate::effects::Effect::Hypothermia {
            self.force_cold(conn, intensity, duration);
        } else {
            // WhiteCandy's disable hook starts a timed gameplay effect. External
            // commands carry network time, but that deadline follows simulation time.
            let effect_now = if effect == crate::effects::Effect::WhiteCandy && intensity == 0 {
                self.simulation_now
            } else {
                now
            };
            self.set_stock_effect_with_room_visuals(
                conn, effect, intensity, duration, false, effect_now, players, world,
            );
        }
        self.drain_effect_changes(server, players);
    }

    /// Dispatches queued effects-store changes to plugins in change order.
    /// Called at the end of the frame update and after entry points that
    /// mutate effects outside it (admin/plugin set/clear, role assignment,
    /// damage, inventory removal). No-op without subscribers.
    pub(crate) fn drain_effect_changes(&mut self, server: &mut MirrorServer, players: &Players) {
        // Item and world changes share these drain points (update end + entry points).
        self.drain_item_events(server, players);
        self.drain_world_events(server, players);
        let pending = std::mem::take(&mut self.effects.pending_changes);
        // Keep the visual lifecycle on the real status changes, even when no
        // plugin subscribes. At the owner update, resolve only the final state.
        for &(conn, effect, _) in &pending {
            self.teammate_outlines.note_status(conn, effect);
        }
        if pending.is_empty()
            || !server
                .plugin_events()
                .has_handlers::<sl_plugin_api::EffectStateChanged>()
        {
            return;
        }
        for (conn, effect, intensity) in pending {
            // Skip changes whose connection is gone (or reused): identity is
            // captured at drain time, so a stale entry must never resolve to
            // a different player.
            let Some(handle) = players.get(conn) else {
                continue;
            };
            server
                .plugin_events()
                .dispatch(&mut sl_plugin_api::EffectStateChanged {
                    connection_id: conn,
                    net_id: handle.net_id,
                    player_id: handle.player_id,
                    player_incarnation: self.plugin_player_incarnation(conn),
                    effect_name: effect.name().to_owned(),
                    intensity,
                    enabled: intensity > 0,
                });
        }
    }

    /// Dispatches queued inventory changes (recorded by `Inventories`) in
    /// change order. Called at frame-update end and after entry points that
    /// mutate inventories outside it. No-op without subscribers.
    pub(crate) fn drain_item_events(&mut self, server: &mut MirrorServer, players: &Players) {
        use crate::inventory::PendingItemEvent;
        // Same reentrancy contract as drain_world_events: nested calls defer to
        // this loop so item events keep recording (FIFO) order.
        if self.draining_item_events {
            return;
        }
        self.draining_item_events = true;
        loop {
            let (pending, pending_uses) = {
                let Some(inventories) = &mut self.inventories else {
                    break;
                };
                (
                    std::mem::take(&mut inventories.pending_item_events),
                    std::mem::take(&mut inventories.pending_item_uses),
                )
            };
            if pending.is_empty() && pending_uses.is_empty() {
                break;
            }
            for event in pending {
                let conn = match &event {
                    PendingItemEvent::PickedUp { conn, .. }
                    | PendingItemEvent::Dropped { conn, .. }
                    | PendingItemEvent::Selected { conn, .. }
                    | PendingItemEvent::Removed { conn, .. }
                    | PendingItemEvent::AttachmentChanged { conn, .. }
                    | PendingItemEvent::RadioToggled { conn, .. } => *conn,
                };
                let Some(handle) = players.get(conn) else {
                    continue;
                };
                let (net_id, player_id) = (handle.net_id, handle.player_id);
                let incarnation = self.plugin_player_incarnation(conn);
                match event {
                    PendingItemEvent::PickedUp {
                        serial,
                        item_type,
                        pickup_net_id,
                        from_locker,
                        source,
                        ..
                    } => {
                        if server
                            .plugin_events()
                            .has_handlers::<sl_plugin_api::ItemPickedUp>()
                        {
                            server
                                .plugin_events()
                                .dispatch(&mut sl_plugin_api::ItemPickedUp {
                                    connection_id: conn,
                                    net_id,
                                    player_id,
                                    player_incarnation: incarnation,
                                    serial: u32::from(serial),
                                    item_type,
                                    pickup_net_id,
                                    from_locker,
                                    source,
                                });
                        }
                    }
                    PendingItemEvent::Dropped {
                        serial,
                        item_type,
                        pickup_net_id,
                        reason,
                        ..
                    } => {
                        if server
                            .plugin_events()
                            .has_handlers::<sl_plugin_api::ItemDropped>()
                        {
                            server
                                .plugin_events()
                                .dispatch(&mut sl_plugin_api::ItemDropped {
                                    connection_id: conn,
                                    net_id,
                                    player_id,
                                    player_incarnation: incarnation,
                                    serial: u32::from(serial),
                                    item_type,
                                    pickup_net_id,
                                    reason,
                                });
                        }
                    }
                    PendingItemEvent::Selected {
                        previous_serial,
                        previous_type,
                        serial,
                        item_type,
                        ..
                    } => {
                        if server
                            .plugin_events()
                            .has_handlers::<sl_plugin_api::ItemSelected>()
                        {
                            server
                                .plugin_events()
                                .dispatch(&mut sl_plugin_api::ItemSelected {
                                    connection_id: conn,
                                    net_id,
                                    player_id,
                                    player_incarnation: incarnation,
                                    previous_serial: u32::from(previous_serial),
                                    previous_type,
                                    serial: u32::from(serial),
                                    item_type,
                                });
                        }
                    }
                    PendingItemEvent::Removed {
                        serial,
                        item_type,
                        cause,
                        ..
                    } => {
                        if server
                            .plugin_events()
                            .has_handlers::<sl_plugin_api::ItemRemoved>()
                        {
                            server
                                .plugin_events()
                                .dispatch(&mut sl_plugin_api::ItemRemoved {
                                    connection_id: conn,
                                    net_id,
                                    player_id,
                                    player_incarnation: incarnation,
                                    serial: u32::from(serial),
                                    item_type,
                                    cause,
                                });
                        }
                    }
                    PendingItemEvent::AttachmentChanged {
                        serial,
                        item_type,
                        old_code,
                        new_code,
                        ..
                    } => {
                        if server
                            .plugin_events()
                            .has_handlers::<sl_plugin_api::AttachmentChanged>()
                        {
                            server.plugin_events().dispatch(
                                &mut sl_plugin_api::AttachmentChanged {
                                    connection_id: conn,
                                    net_id,
                                    player_id,
                                    player_incarnation: incarnation,
                                    serial: u32::from(serial),
                                    item_type,
                                    old_code,
                                    new_code,
                                },
                            );
                        }
                    }
                    PendingItemEvent::RadioToggled {
                        serial,
                        enabled,
                        range,
                        ..
                    } => {
                        if server
                            .plugin_events()
                            .has_handlers::<sl_plugin_api::RadioToggled>()
                        {
                            server
                                .plugin_events()
                                .dispatch(&mut sl_plugin_api::RadioToggled {
                                    connection_id: conn,
                                    net_id,
                                    player_id,
                                    player_incarnation: incarnation,
                                    serial: u32::from(serial),
                                    enabled,
                                    range,
                                });
                        }
                    }
                }
            }
            self.drain_item_uses(pending_uses, server, players);
        }
        self.draining_item_events = false;
    }

    fn drain_item_uses(
        &self,
        pending_uses: Vec<crate::inventory::PendingItemUse>,
        server: &mut MirrorServer,
        players: &Players,
    ) {
        for pending in pending_uses {
            let conn = pending.conn;
            let Some(handle) = players.get(conn) else {
                continue;
            };
            let (net_id, player_id) = (handle.net_id, handle.player_id);
            let incarnation = self.plugin_player_incarnation(conn);
            if incarnation != pending.incarnation {
                continue;
            }
            let serial = u32::from(pending.serial);
            let item_type = pending.item_type;
            match pending.phase {
                0 if server
                    .plugin_events()
                    .has_handlers::<sl_plugin_api::ItemUseStarted>() =>
                {
                    server
                        .plugin_events()
                        .dispatch(&mut sl_plugin_api::ItemUseStarted {
                            connection_id: conn,
                            net_id,
                            player_id,
                            player_incarnation: incarnation,
                            serial,
                            item_type,
                        });
                }
                1 if server
                    .plugin_events()
                    .has_handlers::<sl_plugin_api::ItemUseActivated>() =>
                {
                    server
                        .plugin_events()
                        .dispatch(&mut sl_plugin_api::ItemUseActivated {
                            connection_id: conn,
                            net_id,
                            player_id,
                            player_incarnation: incarnation,
                            serial,
                            item_type,
                        });
                }
                2 if server
                    .plugin_events()
                    .has_handlers::<sl_plugin_api::ItemUseCompleted>() =>
                {
                    server
                        .plugin_events()
                        .dispatch(&mut sl_plugin_api::ItemUseCompleted {
                            custom: pending.custom.map(|custom| *custom),
                            connection_id: conn,
                            net_id,
                            player_id,
                            player_incarnation: incarnation,
                            serial,
                            item_type,
                        });
                }
                3 if server
                    .plugin_events()
                    .has_handlers::<sl_plugin_api::ItemUseCancelled>() =>
                {
                    server
                        .plugin_events()
                        .dispatch(&mut sl_plugin_api::ItemUseCancelled {
                            connection_id: conn,
                            net_id,
                            player_id,
                            player_incarnation: incarnation,
                            serial,
                            item_type,
                        });
                }
                _ => {}
            }
        }
    }

    pub(super) fn drain_round_restarted_before_lobby(&mut self, server: &mut MirrorServer) {
        debug_assert!(!self.draining_world_events);
        let Some(index) = self
            .pending_world_events
            .iter()
            .position(|event| matches!(event, PendingWorldEvent::RoundRestarted))
        else {
            return;
        };
        // Leave every other event in FIFO order at the regular drain. Retain the
        // same reentrancy guard so a restart callback cannot drain them early.
        self.pending_world_events.remove(index);
        self.draining_world_events = true;
        Self::dispatch_round_restarted(server);
        self.draining_world_events = false;
    }

    fn dispatch_round_restarted(server: &mut MirrorServer) {
        let bus = server.plugin_events();
        if bus.has_handlers::<sl_plugin_api::RoundRestarted>() {
            bus.dispatch(&mut sl_plugin_api::RoundRestarted);
        }
    }

    pub(crate) fn drain_world_events(&mut self, server: &mut MirrorServer, players: &Players) {
        // Plugin callbacks may re-enter through a draining entry point; the nested
        // call defers to this loop so events keep recording (FIFO) order.
        if self.draining_world_events {
            return;
        }
        self.draining_world_events = true;
        loop {
            let pending = std::mem::take(&mut self.pending_world_events);
            if pending.is_empty() {
                break;
            }
            self.drain_world_event_batch(server, players, pending);
        }
        self.draining_world_events = false;
    }

    fn drain_world_event_batch(
        &mut self,
        server: &mut MirrorServer,
        players: &Players,
        pending: Vec<PendingWorldEvent>,
    ) {
        for event in pending {
            match event {
                PendingWorldEvent::WarheadStarted { automatic } => {
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::WarheadStarted>()
                    {
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::WarheadStarted { automatic });
                    }
                    continue;
                }
                PendingWorldEvent::WarheadDetonated => {
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::WarheadDetonated>()
                    {
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::WarheadDetonated);
                    }
                    continue;
                }
                PendingWorldEvent::ElevatorUsed {
                    conn,
                    net_id: elevator_net_id,
                    collider_id,
                } => {
                    let Some(handle) = players.get(conn) else {
                        continue;
                    };
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::ElevatorUsed>()
                    {
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::ElevatorUsed {
                                connection_id: conn,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(conn),
                                elevator_net_id,
                                collider_id,
                            });
                    }
                }
                PendingWorldEvent::DoorInteracted {
                    conn,
                    door_net_id,
                    collider_id,
                    opened,
                } => {
                    let Some(handle) = players.get(conn) else {
                        continue;
                    };
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::DoorInteracted>()
                    {
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::DoorInteracted {
                                connection_id: conn,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(conn),
                                door_net_id,
                                collider_id,
                                opened,
                            });
                    }
                }
                PendingWorldEvent::LockerToggled {
                    conn,
                    locker_net_id,
                    chamber,
                    collider_id,
                    opened,
                } => {
                    let Some(handle) = players.get(conn) else {
                        continue;
                    };
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::LockerToggled>()
                    {
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::LockerToggled {
                                connection_id: conn,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(conn),
                                locker_net_id,
                                chamber,
                                collider_id,
                                opened,
                            });
                    }
                }
                PendingWorldEvent::GeneratorStarted {
                    conn,
                    generator_net_id,
                } => {
                    let Some(handle) = players.get(conn) else {
                        continue;
                    };
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::GeneratorStarted>()
                    {
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::GeneratorStarted {
                                connection_id: conn,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(conn),
                                generator_net_id,
                            });
                    }
                }
                PendingWorldEvent::GeneratorEngaged {
                    actor,
                    generator_net_id,
                } => {
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::GeneratorEngaged>()
                    {
                        // The engagement happened even if the activator is gone by now:
                        // deliver it with no recorded actor instead of dropping it.
                        let identity = match actor {
                            Some(conn) => players.get(conn).map_or((-1, 0, 0, 0), |handle| {
                                (
                                    conn,
                                    handle.net_id,
                                    handle.player_id,
                                    self.plugin_player_incarnation(conn),
                                )
                            }),
                            None => (-1, 0, 0, 0),
                        };
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::GeneratorEngaged {
                                generator_net_id,
                                connection_id: identity.0,
                                net_id: identity.1,
                                player_id: identity.2,
                                player_incarnation: identity.3,
                            });
                    }
                }
                PendingWorldEvent::TeslaShocked {
                    conn,
                    tesla_gate_net_id,
                } => {
                    let Some(handle) = players.get(conn) else {
                        continue;
                    };
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::TeslaShocked>()
                    {
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::TeslaShocked {
                                connection_id: conn,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(conn),
                                tesla_gate_net_id,
                            });
                    }
                }
                PendingWorldEvent::DecontaminationPhaseChanged {
                    phase_index,
                    elapsed,
                } => {
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::DecontaminationPhaseChanged>()
                    {
                        server.plugin_events().dispatch(
                            &mut sl_plugin_api::DecontaminationPhaseChanged {
                                phase_index,
                                elapsed,
                            },
                        );
                    }
                }
                PendingWorldEvent::PlayerEscaped {
                    conn,
                    scenario,
                    new_role,
                } => {
                    let Some(handle) = players.get(conn) else {
                        continue;
                    };
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::PlayerEscaped>()
                    {
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::PlayerEscaped {
                                connection_id: conn,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(conn),
                                scenario,
                                new_role,
                            });
                    }
                }
                PendingWorldEvent::PlayerTeleported { conn, from, to } => {
                    let Some(handle) = players.get(conn) else {
                        continue;
                    };
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::PlayerTeleported>()
                    {
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::PlayerTeleported {
                                connection_id: conn,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(conn),
                                from,
                                to,
                            });
                    }
                }
                PendingWorldEvent::AdminToyInteracted {
                    conn,
                    toy_net_id,
                    collider_id,
                    permitted,
                    destroyed,
                } => {
                    let Some(handle) = players.get(conn) else {
                        continue;
                    };
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::AdminToyInteracted>()
                    {
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::AdminToyInteracted {
                                connection_id: conn,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(conn),
                                toy_net_id,
                                collider_id,
                                permitted,
                                destroyed,
                            });
                    }
                }
                PendingWorldEvent::LandlineUsed {
                    conn,
                    phone_net_id,
                    state,
                } => {
                    let Some(handle) = players.get(conn) else {
                        continue;
                    };
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::LandlineUsed>()
                    {
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::LandlineUsed {
                                connection_id: conn,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(conn),
                                phone_net_id,
                                state,
                            });
                    }
                }
                PendingWorldEvent::PocketDimensionCaptured { victim, attacker } => {
                    let Some(handle) = players.get(victim) else {
                        continue;
                    };
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::PocketDimensionCaptured>()
                    {
                        let attacker_identity = match attacker {
                            Some(conn) => players.get(conn).map_or((-1, 0, 0, 0), |h| {
                                (
                                    conn,
                                    h.net_id,
                                    h.player_id,
                                    self.plugin_player_incarnation(conn),
                                )
                            }),
                            None => (-1, 0, 0, 0),
                        };
                        server.plugin_events().dispatch(
                            &mut sl_plugin_api::PocketDimensionCaptured {
                                connection_id: victim,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(victim),
                                attacker_connection_id: attacker_identity.0,
                                attacker_net_id: attacker_identity.1,
                                attacker_player_id: attacker_identity.2,
                                attacker_incarnation: attacker_identity.3,
                            },
                        );
                    }
                }
                PendingWorldEvent::PocketDimensionEscaped { victim } => {
                    let Some(handle) = players.get(victim) else {
                        continue;
                    };
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::PocketDimensionEscaped>()
                    {
                        server.plugin_events().dispatch(
                            &mut sl_plugin_api::PocketDimensionEscaped {
                                connection_id: victim,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(victim),
                            },
                        );
                    }
                }
                PendingWorldEvent::PocketDimensionFailed {
                    victim,
                    incarnation,
                } => {
                    let Some(handle) = players.get(victim) else {
                        continue;
                    };
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::PocketDimensionFailed>()
                    {
                        server.plugin_events().dispatch(
                            &mut sl_plugin_api::PocketDimensionFailed {
                                connection_id: victim,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: incarnation,
                            },
                        );
                    }
                }
                PendingWorldEvent::IntercomUsageStarted { conn } => {
                    let Some(handle) = players.get(conn) else {
                        continue;
                    };
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::IntercomUsageStarted>()
                    {
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::IntercomUsageStarted {
                                connection_id: conn,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(conn),
                            });
                    }
                }
                PendingWorldEvent::IntercomUsageEnded => {
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::IntercomUsageEnded>()
                    {
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::IntercomUsageEnded);
                    }
                }
                PendingWorldEvent::Scp914Activated { conn, setting } => {
                    let Some(handle) = players.get(conn) else {
                        continue;
                    };
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::Scp914Activated>()
                    {
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::Scp914Activated {
                                connection_id: conn,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(conn),
                                setting,
                            });
                    }
                }
                PendingWorldEvent::ThrowableThrown {
                    conn,
                    serial,
                    item_type,
                    projectile_net_id,
                    full,
                    cooked,
                } => {
                    let Some(handle) = players.get(conn) else {
                        continue;
                    };
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::ThrowableThrown>()
                    {
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::ThrowableThrown {
                                connection_id: conn,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(conn),
                                serial,
                                item_type,
                                projectile_net_id,
                                full,
                                cooked,
                            });
                    }
                }
                PendingWorldEvent::WarheadCancelled { actor } => {
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::WarheadCancelled>()
                    {
                        let identity = match actor {
                            Some(conn) => players.get(conn).map_or((-1, 0, 0, 0), |h| {
                                (
                                    conn,
                                    h.net_id,
                                    h.player_id,
                                    self.plugin_player_incarnation(conn),
                                )
                            }),
                            None => (-1, 0, 0, 0),
                        };
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::WarheadCancelled {
                                connection_id: identity.0,
                                net_id: identity.1,
                                player_id: identity.2,
                                player_incarnation: identity.3,
                            });
                    }
                }
                PendingWorldEvent::PlayerHandcuffed { target, attacker } => {
                    let Some(handle) = players.get(target) else {
                        continue;
                    };
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::PlayerHandcuffed>()
                    {
                        let attacker_identity = match attacker {
                            Some(conn) => players.get(conn).map_or((-1, 0, 0, 0), |h| {
                                (
                                    conn,
                                    h.net_id,
                                    h.player_id,
                                    self.plugin_player_incarnation(conn),
                                )
                            }),
                            None => (-1, 0, 0, 0),
                        };
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::PlayerHandcuffed {
                                connection_id: target,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(target),
                                attacker_connection_id: attacker_identity.0,
                                attacker_net_id: attacker_identity.1,
                                attacker_player_id: attacker_identity.2,
                                attacker_incarnation: attacker_identity.3,
                            });
                    }
                }
                PendingWorldEvent::PlayerHandcuffsRemoved { target, cause } => {
                    let Some(handle) = players.get(target) else {
                        continue;
                    };
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::PlayerHandcuffsRemoved>()
                    {
                        server.plugin_events().dispatch(
                            &mut sl_plugin_api::PlayerHandcuffsRemoved {
                                connection_id: target,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(target),
                                cause,
                            },
                        );
                    }
                }
                PendingWorldEvent::CassieAnnouncementQueued {
                    content,
                    background,
                    subtitles_mode,
                    priority,
                    generation,
                } => {
                    // Stale-generation queued events (cleared mid-drain) are dropped.
                    if generation == self.cassie_generation
                        && server
                            .plugin_events()
                            .has_handlers::<sl_plugin_api::CassieAnnouncementQueued>()
                    {
                        server.plugin_events().dispatch(
                            &mut sl_plugin_api::CassieAnnouncementQueued {
                                content: String::from(&*content),
                                background,
                                subtitles_mode,
                                priority,
                            },
                        );
                    }
                }
                PendingWorldEvent::SpectatingTargetChanged {
                    observer,
                    previous_net_id,
                    new_net_id,
                    target,
                    previous_target,
                } => {
                    let Some(handle) = players.get(observer) else {
                        continue;
                    };
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::SpectatingTargetChanged>()
                    {
                        let resolve = |conn: ConnectionId| {
                            players.get(conn).map_or((-1, 0, 0), |h| {
                                (conn, h.player_id, self.plugin_player_incarnation(conn))
                            })
                        };
                        let target_identity = match target {
                            Some(conn) => resolve(conn),
                            None => (-1, 0, 0),
                        };
                        let previous_identity = match previous_target {
                            Some(conn) => resolve(conn),
                            None => (-1, 0, 0),
                        };
                        server.plugin_events().dispatch(
                            &mut sl_plugin_api::SpectatingTargetChanged {
                                connection_id: observer,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(observer),
                                previous_target_net_id: previous_net_id,
                                new_target_net_id: new_net_id,
                                new_target_connection_id: target_identity.0,
                                new_target_player_id: target_identity.1,
                                new_target_incarnation: target_identity.2,
                                previous_target_connection_id: previous_identity.0,
                                previous_target_player_id: previous_identity.1,
                                previous_target_incarnation: previous_identity.2,
                            },
                        );
                    }
                }
                PendingWorldEvent::WarheadLeverToggled {
                    conn,
                    panel_net_id,
                    enabled,
                } => {
                    let Some(handle) = players.get(conn) else {
                        continue;
                    };
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::WarheadLeverToggled>()
                    {
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::WarheadLeverToggled {
                                connection_id: conn,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(conn),
                                panel_net_id,
                                enabled,
                            });
                    }
                }
                PendingWorldEvent::GeneratorUnlocked {
                    conn,
                    generator_net_id,
                } => {
                    let Some(handle) = players.get(conn) else {
                        continue;
                    };
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::GeneratorUnlocked>()
                    {
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::GeneratorUnlocked {
                                connection_id: conn,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(conn),
                                generator_net_id,
                            });
                    }
                }
                PendingWorldEvent::GeneratorDoorToggled {
                    conn,
                    generator_net_id,
                    opened,
                } => {
                    let Some(handle) = players.get(conn) else {
                        continue;
                    };
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::GeneratorDoorToggled>()
                    {
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::GeneratorDoorToggled {
                                connection_id: conn,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(conn),
                                generator_net_id,
                                opened,
                            });
                    }
                }
                PendingWorldEvent::GeneratorActivationStopped {
                    conn,
                    generator_net_id,
                    via_cancel_button,
                } => {
                    let Some(handle) = players.get(conn) else {
                        continue;
                    };
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::GeneratorActivationStopped>()
                    {
                        server.plugin_events().dispatch(
                            &mut sl_plugin_api::GeneratorActivationStopped {
                                connection_id: conn,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(conn),
                                generator_net_id,
                                via_cancel_button,
                            },
                        );
                    }
                }
                PendingWorldEvent::VoiceChannelChanged { conn, channel } => {
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::VoiceChannelChanged>()
                        && let Some(handle) = players.get(conn)
                    {
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::VoiceChannelChanged {
                                connection_id: conn,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(conn),
                                channel,
                            });
                    }
                }
                PendingWorldEvent::MuteFlagsChanged { conn, flags } => {
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::MuteFlagsChanged>()
                        && let Some(handle) = players.get(conn)
                    {
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::MuteFlagsChanged {
                                connection_id: conn,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(conn),
                                flags,
                            });
                    }
                }
                PendingWorldEvent::Scp914KnobChanged {
                    conn,
                    previous,
                    current,
                } => {
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::Scp914KnobChanged>()
                        && let Some(handle) = players.get(conn)
                    {
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::Scp914KnobChanged {
                                connection_id: conn,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(conn),
                                previous,
                                current,
                            });
                    }
                }
                PendingWorldEvent::JailbirdAttacked {
                    conn,
                    serial,
                    charged,
                    hit_player,
                    damage,
                } => {
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::JailbirdAttacked>()
                        && let Some(handle) = players.get(conn)
                    {
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::JailbirdAttacked {
                                connection_id: conn,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(conn),
                                serial: u32::from(serial),
                                charged,
                                hit_player,
                                damage,
                            });
                    }
                }
                PendingWorldEvent::JailbirdExploded { conn, serial } => {
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::JailbirdExploded>()
                        && let Some(handle) = players.get(conn)
                    {
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::JailbirdExploded {
                                connection_id: conn,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(conn),
                                serial: u32::from(serial),
                            });
                    }
                }
                PendingWorldEvent::Scp914ItemOutcome(mut outcome) => {
                    server.plugin_events().dispatch(&mut outcome);
                }
                PendingWorldEvent::Scp914CycleCompleted {
                    activator,
                    setting,
                    mode,
                } => {
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::Scp914CycleCompleted>()
                    {
                        let identity = match activator {
                            Some(conn) => players.get(conn).map_or((-1, 0, 0, 0), |h| {
                                (
                                    conn,
                                    h.net_id,
                                    h.player_id,
                                    self.plugin_player_incarnation(conn),
                                )
                            }),
                            None => (-1, 0, 0, 0),
                        };
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::Scp914CycleCompleted {
                                connection_id: identity.0,
                                net_id: identity.1,
                                player_id: identity.2,
                                player_incarnation: identity.3,
                                setting,
                                mode,
                            });
                    }
                }
                PendingWorldEvent::WarheadPanelUnlocked { conn, panel_net_id } => {
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::WarheadPanelUnlocked>()
                        && let Some(handle) = players.get(conn)
                    {
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::WarheadPanelUnlocked {
                                connection_id: conn,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(conn),
                                panel_net_id,
                            });
                    }
                }
                PendingWorldEvent::VoiceStartedTransmitting { conn } => {
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::VoiceStartedTransmitting>()
                        && let Some(handle) = players.get(conn)
                    {
                        server.plugin_events().dispatch(
                            &mut sl_plugin_api::VoiceStartedTransmitting {
                                connection_id: conn,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(conn),
                            },
                        );
                    }
                }
                PendingWorldEvent::MicroHidExploded { conn, serial } => {
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::MicroHidExploded>()
                        && let Some(handle) = players.get(conn)
                    {
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::MicroHidExploded {
                                connection_id: conn,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(conn),
                                serial: u32::from(serial),
                            });
                    }
                }
                PendingWorldEvent::MicroHidWindDown {
                    conn,
                    serial,
                    readiness,
                } => {
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::MicroHidWindDown>()
                        && let Some(handle) = players.get(conn)
                    {
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::MicroHidWindDown {
                                connection_id: conn,
                                net_id: handle.net_id,
                                player_id: handle.player_id,
                                player_incarnation: self.plugin_player_incarnation(conn),
                                serial: u32::from(serial),
                                readiness,
                            });
                    }
                }
                PendingWorldEvent::CustomEffectRemoved {
                    connection_id,
                    net_id,
                    player_id,
                    player_incarnation,
                    type_id,
                    instance_generation,
                    cause,
                } => {
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::CustomEffectRemoved>()
                    {
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::CustomEffectRemoved {
                                connection_id,
                                net_id,
                                player_id,
                                player_incarnation,
                                type_id,
                                instance_generation,
                                cause,
                            });
                    }
                }
                PendingWorldEvent::RoundRestartRequested { automatic } => {
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::RoundRestartRequested>()
                    {
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::RoundRestartRequested { automatic });
                    }
                }
                PendingWorldEvent::RoundRestarted => Self::dispatch_round_restarted(server),
                PendingWorldEvent::GrenadeExploded { attacker, position } => {
                    if server
                        .plugin_events()
                        .has_handlers::<sl_plugin_api::GrenadeExploded>()
                    {
                        let identity = match attacker {
                            Some(conn) => players.get(conn).map_or((-1, 0, 0, 0), |h| {
                                (
                                    conn,
                                    h.net_id,
                                    h.player_id,
                                    self.plugin_player_incarnation(conn),
                                )
                            }),
                            None => (-1, 0, 0, 0),
                        };
                        server
                            .plugin_events()
                            .dispatch(&mut sl_plugin_api::GrenadeExploded {
                                attacker_connection_id: identity.0,
                                attacker_net_id: identity.1,
                                attacker_player_id: identity.2,
                                attacker_incarnation: identity.3,
                                position,
                            });
                    }
                }
            }
        }
    }

    fn record_item_use(&mut self, phase: i32, conn: ConnectionId, serial: u16, item_type: i32) {
        let incarnation = self.plugin_player_incarnation(conn);
        if let Some(inventories) = &mut self.inventories {
            inventories
                .pending_item_uses
                .push(crate::inventory::PendingItemUse {
                    phase,
                    incarnation,
                    custom: if phase == 2 {
                        inventories.custom_items.snapshot(serial)
                    } else {
                        None
                    },
                    conn,
                    serial,
                    item_type,
                });
        }
    }

    pub(crate) fn dispatch_item_use_started(
        &mut self,
        conn: ConnectionId,
        serial: u16,
        item_type: i32,
    ) {
        self.record_item_use(0, conn, serial, item_type);
    }

    pub(crate) fn dispatch_item_use_activated(
        &mut self,
        conn: ConnectionId,
        serial: u16,
        item_type: i32,
    ) {
        self.record_item_use(1, conn, serial, item_type);
    }

    pub(crate) fn dispatch_item_use_completed(
        &mut self,
        conn: ConnectionId,
        serial: u16,
        item_type: i32,
    ) {
        self.record_item_use(2, conn, serial, item_type);
    }

    pub(crate) fn dispatch_item_use_cancelled(
        &mut self,
        conn: ConnectionId,
        serial: u16,
        item_type: i32,
    ) {
        self.record_item_use(3, conn, serial, item_type);
    }

    /// `ClearEffectsCommand`: every effect's intensity set to 0.
    pub fn clear_effects(
        &mut self,
        conn: ConnectionId,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
    ) {
        self.clear_forced_cold(conn);
        self.pocket_dimension.forget(conn);
        self.effects.reset(conn, players, world, None);
        self.drain_effect_changes(server, players);
    }

    /// `StatBase.AddAmount(amount, percentageCap)` on the health stat.
    pub fn add_health(
        &mut self,
        conn: ConnectionId,
        amount: f32,
        percentage_cap: f32,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let Some(h) = self.health.get(&conn) else {
            return false;
        };
        let max = h.max_health * percentage_cap.clamp(0.0, 1.0);
        let value = (h.health + amount).clamp(0.0, max.max(0.0));
        // PlayerHealed dispatch is centralized in set_health.
        self.set_health(conn, value, players, server, now)
    }

    /// `KillCommand`: `DealDamage(new UniversalDamageHandler(-1, DeathTranslations.Unknown))`.
    /// True when the player died.
    pub fn admin_kill(
        &mut self,
        conn: ConnectionId,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let handler = DamageHandler::universal(crate::damage::KILL, translation::UNKNOWN);
        let (outcome, _) = self.deal_damage(conn, handler, None, players, world, server, now);
        self.drain_effect_changes(server, players);
        outcome == Outcome::Death
    }

    /// `StripCommand`: every item and all reserve ammo removed (nothing is dropped).
    pub fn strip(
        &mut self,
        conn: ConnectionId,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        if self.inventories.is_none() {
            return false;
        }
        self.reset_medicine(conn, players, world, server, now);
        self.reset_scp1576(conn, players, world, server, now);
        self.reset_throw(conn, players, world, server, now);
        if let Some(inv) = &mut self.inventories {
            inv.clear(conn, players, world, server, now);
        }
        self.drain_effect_changes(server, players);
        true
    }

    /// `DisarmCommand`: `SetDisarmedStatus(null)`, `ServerDropEverything`, then the entry
    /// with disarmer 0 (the admin sentinel `ValidateEntry` skips). The list goes out at once.
    pub fn admin_disarm(
        &mut self,
        conn: ConnectionId,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        // `HumanRole.AllowDisarming` refuses a target whose blockers contain `BeDisarmed`; keep
        // the admin command from disarming a marshmallow holder too.
        if self.marshmallow_blocks(conn, crate::marshmallow::interaction::BE_DISARMED) {
            return false;
        }
        if self.is_disarmed(conn) {
            self.pending_world_events
                .push(PendingWorldEvent::PlayerHandcuffsRemoved {
                    target: conn,
                    cause: sl_plugin_api::handcuffs_removed_cause::ADMIN_RELEASE,
                });
        }
        self.disarming.release(conn);
        self.drop_items_at(
            conn,
            self.position_of(conn),
            players,
            world,
            server,
            now,
            crate::inventory::item_event::DROP_ADMIN_DISARM,
        );
        if let Some(inv) = &mut self.inventories {
            for (item, amount) in inv.ammo_entries(conn) {
                self.searches.drop_ammo_all(
                    conn,
                    item,
                    amount,
                    self.roles[&conn].position,
                    inv,
                    players,
                    world,
                    server,
                    now,
                    &self.waypoints,
                );
            }
        }
        self.disarming.entries.insert(conn, HOST_CONNECTION);
        if conn >= 0 {
            self.pending_world_events
                .push(PendingWorldEvent::PlayerHandcuffed {
                    target: conn,
                    attacker: None,
                });
        }
        let packed = self.disarming.snapshot(players);
        for &c in &self.order {
            if server.is_ready(c) {
                server.send_packed(c, &packed, RELIABLE, now);
            }
        }
        true
    }

    /// `ReleaseCommand`: `SetDisarmedStatus(null)` and the list, nothing else.
    pub fn admin_release(
        &mut self,
        conn: ConnectionId,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) {
        if self.is_disarmed(conn) {
            self.pending_world_events
                .push(PendingWorldEvent::PlayerHandcuffsRemoved {
                    target: conn,
                    cause: sl_plugin_api::handcuffs_removed_cause::ADMIN_RELEASE,
                });
        }
        self.disarming.release(conn);
        let packed = self.disarming.snapshot(players);
        for &c in &self.order {
            if server.is_ready(c) {
                server.send_packed(c, &packed, RELIABLE, now);
            }
        }
    }

    /// `FpcNoclipToggleMessage.ProcessMessage`: a permitted player with a first-person role
    /// flips its noclip flag; other roles are told noclip is not supported. Returns the
    /// game console line for the player, if any.
    pub fn on_noclip_toggle(
        &mut self,
        conn: ConnectionId,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) -> Option<&'static str> {
        if !self.noclip_permitted(conn) {
            return None;
        }
        if !self.fpc.contains_key(&conn) {
            return Some("Noclip is not supported for this class.");
        }
        let on = !self.has_admin_flag(conn, admin_flag::NOCLIP);
        let subject = Subject {
            detail: i32::from(on),
            action: action::NOCLIP,
            ..Subject::default()
        };
        let player = players.get(conn).map_or(0, |player| player.net_id);
        self.plugin_asker().acts(player, subject)?;
        self.set_admin_flag(conn, admin_flag::NOCLIP, on, players, server, now);
        None
    }
}
