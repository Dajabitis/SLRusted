//! Session wiring for the facility landline phones
//! (`PlayerRoles.Voice.LandlinePhones.LandlinePhone` + `LandlineCallManager`).
//!
//! The phone is a plain SyncVar object (`CurState`, `PhoneName`); all call
//! behaviour is server state: the state machine driven by FPC interaction and
//! SCP-079's phone subroutine, plus the `SyncPhoneUsers` registry fed by
//! `SelfReportMessage` and broadcast as `LandlineSyncMessage`. There is no
//! landline audio channel: the registry only feeds the proximity-visibility
//! exception in voice distribution, and the vanilla clients render the
//! landline playback duplicate from their own replica of the registry.

use mirror_proto::{NetworkReader, NetworkWriter, ReadError, message_id, pack};
use serde_json::json;
use sl_mapgen::curve::AnimationCurve;
use sl_mapgen::data::AnimationCurveData;
use sl_net::server::RELIABLE;
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer};
use sl_proto::ObjectTemplate;

use super::Session;
use crate::fpc::write_player_id;
use crate::geometry::{Vec3, add, length, normalized, rotate, scale, sqr_distance, sub};
use crate::objects::set_sync_var;
use crate::players::Players;
use crate::roles::role;
use crate::scp079::{Action, Params, Recipients};
use crate::vision::Vision;
use crate::voice::VoiceRole;

/// The phone behaviour's full script name (exact-match lookup).
pub const SCRIPT: &str = "PlayerRoles.Voice.LandlinePhones.LandlinePhone";
/// `LandlineCallManager.SelfReportMessage` (client -> server).
pub const SELF_REPORT: &str =
    "PlayerRoles.Voice.LandlinePhones.LandlineCallManager+SelfReportMessage";
/// `LandlineCallManager.LandlineSyncMessage` (server -> all).
pub const SYNC_MESSAGE: &str =
    "PlayerRoles.Voice.LandlinePhones.LandlineCallManager+LandlineSyncMessage";

/// `LandlinePhone.PhoneState` values (serialized as i32 on the wire).
pub mod phone_state {
    pub const IDLE: i32 = 0;
    pub const DIALING_OUT: i32 = 1;
    pub const RINGING: i32 = 2;
    pub const IN_CALL: i32 = 3;
    pub const LINE_BUSY: i32 = 4;
    pub const DISCONNECTED: i32 = 5;
}

/// `LandlineCallManager.VolumeResendThld`: a volume code must move by at
/// least this much before the server rebroadcasts it.
const VOLUME_RESEND_THRESHOLD: i32 = 3;
/// `LocalPlayerLandlineDetector.SelfReportCooldown`: honest clients report at
/// most this often (0.12 s nominal). The server enforces a minimum interval
/// on accepted phone switches (the vanilla server has no limiter; a modified
/// client switching between two phones would otherwise amplify into reliable
/// broadcasts). 0.10 s stays below the honest client's nominal spacing so
/// receipt jitter cannot drop a legitimate switch.
const SELF_REPORT_MIN_INTERVAL: f64 = 0.10;
/// `LandlineSyncMessage` removal sentinel (`sbyte.MinValue`).
const REMOVAL_CODE: i8 = i8::MIN;
/// `StandardDistanceVerification`: 2.42 m max distance, 1.4 lag compensation.
const INTERACT_MAX_DISTANCE: f32 = 2.42 * 1.4;

/// `LandlineCallManager.VolumeToCode`: `(sbyte)(Clamp01(volume) * 127)`
/// (truncation, not rounding).
fn volume_to_code(volume: f32) -> i8 {
    (volume.clamp(0.0, 1.0) * 127.0) as i8
}

/// Writes a `NetworkBehaviour` reference (u32 net id, plus the component
/// index when non-null; a null reference is just the zero net id).
pub(crate) fn write_behaviour(w: &mut NetworkWriter, reference: Option<(u32, u8)>) {
    match reference {
        Some((net_id, component)) => {
            w.write_u32(net_id);
            w.write_u8(component);
        }
        None => {
            w.write_u32(0);
        }
    }
}

enum BehaviourRef {
    Null,
    Ref(u32, u8),
}

/// Strict `WriteNetworkBehaviour` decode for a standalone payload: exact
/// length, no trailing bytes. `None` is malformed (the handler contract is
/// disconnect; a well-formed null is ignored by the caller).
fn decode_behaviour_ref(payload: &[u8]) -> Option<BehaviourRef> {
    let mut reader = NetworkReader::new(payload);
    let net_id = reader.read_u32().ok()?;
    if net_id == 0 {
        return (reader.remaining() == 0).then_some(BehaviourRef::Null);
    }
    let component = reader.read_u8().ok()?;
    (reader.remaining() == 0).then_some(BehaviourRef::Ref(net_id, component))
}

/// One spawned phone plus its extracted tuning (`LandlinePhone` settings).
pub struct PhoneRuntime {
    net_id: u32,
    component: usize,
    template: ObjectTemplate,
    position: Vec3,
    rotation: [f32; 4],
    state: i32,
    state_since: f64,
    remaining_auto_hangup: f32,
    max_ringing: f32,
    disconnect_cooldown: f32,
    audible_range: f32,
    auto_hangup: f32,
    curve: AnimationCurveData,
}

fn owned_component(template: &ObjectTemplate) -> Option<usize> {
    template
        .behaviours
        .iter()
        .position(|b| b.script == SCRIPT && b.enabled && b.path == template.object)
}

impl PhoneRuntime {
    /// Registration requires the behaviour on the template's own GameObject
    /// (a parent room identity lists the phone among its nested components;
    /// only the phone's own identity is a phone) and the full extracted
    /// settings set.
    fn new(
        net_id: u32,
        component: usize,
        template: &ObjectTemplate,
        position: Vec3,
        rotation: [f32; 4],
    ) -> Option<Self> {
        let behaviour = template.behaviours.get(component)?;
        let setting = |name: &str| {
            behaviour
                .settings
                .get(name)
                .and_then(serde_json::Value::as_f64)
                .map(|v| v as f32)
        };
        let curve_data: AnimationCurveData = serde_json::from_value(
            behaviour
                .settings
                .get("transmitter_volume_over_distance")?
                .clone(),
        )
        .ok()?;
        AnimationCurve::new(&curve_data).ok()?;
        Some(Self {
            net_id,
            component,
            template: template.clone(),
            position,
            rotation,
            state: phone_state::IDLE,
            state_since: 0.0,
            remaining_auto_hangup: 0.0,
            max_ringing: setting("max_ringing_time_before_busy")?,
            disconnect_cooldown: setting("on_disconnect_cooldown")?,
            audible_range: setting("audible_range")?,
            auto_hangup: setting("auto_hangup_without_usage_time")?,
            curve: curve_data,
        })
    }
}

/// One registered phone user (`LandlineCallManager.ServerPhoneUsers` entry).
#[derive(Clone, Copy)]
pub struct PhoneUser {
    phone: u32,
    volume_code: i8,
    last_switch: f64,
}

impl Session {
    fn phone_index(&self, net_id: u32) -> Option<usize> {
        self.phones.iter().position(|p| p.net_id == net_id)
    }

    /// Registers a spawned landline phone (called for every facility object).
    pub fn add_phone(
        &mut self,
        net_id: u32,
        template: &ObjectTemplate,
        position: Vec3,
        rotation: [f32; 4],
    ) {
        let Some(component) = owned_component(template) else {
            return;
        };
        match PhoneRuntime::new(net_id, component, template, position, rotation) {
            Some(phone) => {
                // Re-registration of the same net id replaces the entry
                // (the vanilla lists are keyed by object identity).
                if let Some(index) = self.phone_index(net_id) {
                    self.phones[index] = phone;
                } else {
                    self.phones.push(phone);
                }
            }
            None => log::warn!(
                "Landline phone at net id {net_id} has no usable settings: re-run tools/asset-extract identities"
            ),
        }
    }

    /// A phone the map editor moved, which spawned it again: its call goes on.
    pub(crate) fn move_phone(
        &mut self,
        old_id: u32,
        net_id: u32,
        template: &ObjectTemplate,
        position: Vec3,
        rotation: [f32; 4],
    ) {
        let Some(index) = self.phone_index(old_id) else {
            return;
        };
        let phone = &mut self.phones[index];
        phone.net_id = net_id;
        phone.template = template.clone();
        phone.position = position;
        phone.rotation = rotation;
        for user in self.phone_users.values_mut() {
            if user.phone == old_id {
                user.phone = net_id;
            }
        }
    }

    pub(crate) fn remove_phone(&mut self, net_id: u32) {
        self.phones.retain(|phone| phone.net_id != net_id);
    }

    pub fn phone_handles(&self, net_id: u32) -> bool {
        self.phone_index(net_id).is_some()
    }

    /// The phone's `CurState` (`PhoneState` value) for tests and tooling.
    pub fn phone_state(&self, net_id: u32) -> Option<i32> {
        self.phones
            .iter()
            .find(|p| p.net_id == net_id)
            .map(|p| p.state)
    }

    /// The phone a connection is registered on, if any.
    pub fn landline_user_phone(&self, conn: ConnectionId) -> Option<u32> {
        self.phone_users.get(&conn).map(|u| u.phone)
    }

    fn phone_users_on(&self, net_id: u32) -> usize {
        self.phone_users
            .values()
            .filter(|u| u.phone == net_id)
            .count()
    }

    fn sync_phone_state(&self, index: usize, world: &mut World) {
        let phone = &self.phones[index];
        if let Some(object) = world.get_mut(phone.net_id) {
            let _ = set_sync_var(
                &self.schema,
                &phone.template,
                object,
                SCRIPT,
                "<CurState>k__BackingField",
                json!(phone.state),
            );
        }
    }

    /// `LandlinePhone.OnStateChanged` bookkeeping that is observable on the
    /// server: entering `InCall` rearms the auto-hangup timer; entering
    /// `Disconnected` with exactly one phone left in call hangs that survivor
    /// up too (the >= 3 conference keeps going).
    fn set_phone_state(&mut self, index: usize, state: i32, now: f64, world: &mut World) {
        {
            let phone = &mut self.phones[index];
            if phone.state == state {
                return;
            }
            phone.state = state;
            phone.state_since = now;
            if state == phone_state::IN_CALL {
                phone.remaining_auto_hangup = phone.auto_hangup;
            }
        }
        self.sync_phone_state(index, world);
        if state == phone_state::DISCONNECTED {
            let survivors: Vec<usize> = self
                .phones
                .iter()
                .enumerate()
                .filter(|(_, p)| p.state == phone_state::IN_CALL)
                .map(|(i, _)| i)
                .collect();
            if survivors.len() == 1 {
                self.set_phone_state(survivors[0], phone_state::DISCONNECTED, now, world);
            }
        }
    }

    /// `LandlinePhone.ServerDialOut`: this phone dials, every other phone
    /// rings unconditionally (whatever state it was in).
    fn dial_out(&mut self, index: usize, now: f64, world: &mut World) {
        self.set_phone_state(index, phone_state::DIALING_OUT, now, world);
        for other in 0..self.phones.len() {
            if other != index {
                self.set_phone_state(other, phone_state::RINGING, now, world);
            }
        }
    }

    /// `LandlinePhone.ServerInteract` (its parameters are ignored). FPC
    /// interaction and SCP-079's phone ability both land here.
    pub(crate) fn server_interact_phone(
        &mut self,
        net_id: u32,
        now: f64,
        world: &mut World,
    ) -> bool {
        let Some(index) = self.phone_index(net_id) else {
            return false;
        };
        match self.phones[index].state {
            phone_state::IDLE => {
                if self.phones.iter().any(|p| p.state == phone_state::IN_CALL) {
                    self.set_phone_state(index, phone_state::IN_CALL, now, world);
                } else {
                    self.dial_out(index, now, world);
                }
            }
            phone_state::RINGING => {
                self.set_phone_state(index, phone_state::IN_CALL, now, world);
            }
            phone_state::IN_CALL if self.phone_users_on(net_id) <= 1 => {
                self.set_phone_state(index, phone_state::DISCONNECTED, now, world);
            }
            _ => {}
        }
        true
    }

    /// FPC interaction (`CmdServerInteract` with `StandardDistanceVerification`).
    /// Returns whether the command targeted a phone at all.
    pub fn interact_phone(
        &mut self,
        conn: ConnectionId,
        target: u32,
        collider: u8,
        players: &Players,
        world: &mut World,
        now: f64,
    ) -> bool {
        let Some(index) = self.phone_index(target) else {
            return false;
        };
        if !self.can_interact(conn) {
            return true;
        }
        let point = {
            let phone = &self.phones[index];
            phone
                .template
                .colliders
                .iter()
                .find(|c| {
                    c.collider_id == collider
                        && c.target.as_ref().is_some_and(|t| t.script == SCRIPT)
                })
                .map_or(phone.position, |c| {
                    add(phone.position, rotate(phone.rotation, c.point))
                })
        };
        let Some(role_state) = self.roles.get(&conn).copied() else {
            return true;
        };
        if sqr_distance(point, role_state.position) > INTERACT_MAX_DISTANCE.powi(2) {
            return true;
        }
        // `StandardDistanceVerification._cancel268`.
        self.effects
            .disable(conn, crate::effects::Effect::Invisible, players, world);
        let previous_state = self.phones[index].state;
        self.server_interact_phone(target, now, world);
        let state = self.phones[index].state;
        if conn >= 0 && state != previous_state {
            self.pending_world_events.push(
                crate::session::admin::PendingWorldEvent::LandlineUsed {
                    conn,
                    phone_net_id: target,
                    state,
                },
            );
        }
        true
    }

    /// `ILandlinePhoneVoiceModule.LandlineUserPosition` for this player.
    fn landline_user_position(&self, conn: ConnectionId) -> Option<Vec3> {
        let state = self.roles.get(&conn)?;
        if state.role == role::SCP_079 {
            if let Some(net_id) = self.scp079.get(&conn).and_then(|s| s.phone)
                && let Some(index) = self.phone_index(net_id)
            {
                return Some(self.phones[index].position);
            }
            if let Some(camera) = self.scp079.get(&conn).map(|s| s.camera)
                && let Some(position) = self.scp079_cameras.position_of(camera)
            {
                return Some(position);
            }
            // `Scp079VoiceModule`: with no current camera the base module's
            // position (the role transform) is the fallback.
            return Some(state.position);
        }
        // Human/SCP modules measure from the FPC position. (Spectator-family
        // roles never reach here: `validate_phone_user` refuses them.)
        Some(state.position)
    }

    /// `LandlinePhone.ValidatePlayer`: the phone is in call, the role has a
    /// landline voice module, and the user stands within audible range.
    /// Returns the transmitter volume (server-computed from the curve).
    fn validate_phone_user(&self, conn: ConnectionId, index: usize) -> Option<f32> {
        let phone = &self.phones[index];
        if phone.state != phone_state::IN_CALL {
            return None;
        }
        let state = self.roles.get(&conn)?;
        VoiceRole::for_role(state.role)?;
        // Spectator-family modules would measure from the spectator camera's
        // last position (`SpectatorVoiceModule.LandlineUserPosition`). On a
        // dedicated server that is a process-global constant, never a phone
        // position, so vanilla spectators effectively never register — and
        // this server has no spectator-camera position at all: the frozen
        // death position would let a spectator who died at a phone pin the
        // call forever. Refuse the family outright.
        if matches!(state.role, role::SPECTATOR | role::OVERWATCH | role::NONE) {
            return None;
        }
        let user_position = self.landline_user_position(conn)?;
        let distance_sqr = sqr_distance(phone.position, user_position);
        if distance_sqr > phone.audible_range * phone.audible_range {
            return None;
        }
        let curve = AnimationCurve::new(&phone.curve).ok()?;
        Some(curve.evaluate(distance_sqr.sqrt()))
    }

    fn broadcast_landline_sync(
        &self,
        player_id: i32,
        code: i8,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let mut w = NetworkWriter::new();
        write_player_id(&mut w, player_id);
        w.write_i8(code);
        let message = pack(message_id(SYNC_MESSAGE), w.as_bytes());
        for &conn in &self.order {
            if players.get(conn).is_some() && server.is_ready(conn) {
                server.send_packed(conn, &message, RELIABLE, now);
            }
        }
    }

    fn landline_sync_payload(player_id: i32, code: i8) -> Vec<u8> {
        let mut w = NetworkWriter::new();
        write_player_id(&mut w, player_id);
        w.write_i8(code);
        pack(message_id(SYNC_MESSAGE), w.as_bytes())
    }

    /// `LandlineCallManager.ServerReceiveRequestMessage`. False means the
    /// payload was not a well-formed reference (disconnect contract).
    pub fn on_landline_self_report(
        &mut self,
        conn: ConnectionId,
        payload: &[u8],
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) -> bool {
        let reference = match decode_behaviour_ref(payload) {
            Some(reference) => reference,
            None => return false,
        };
        let BehaviourRef::Ref(net_id, component) = reference else {
            return true; // a null phone is ignored, never registered
        };
        if !server.is_ready(conn) {
            return true;
        }
        let Some(index) = self.phone_index(net_id) else {
            return true;
        };
        if self.phones[index].component as u8 != component {
            return true;
        }
        if let Some(existing) = self.phone_users.get(&conn) {
            if existing.phone == net_id {
                return true; // duplicate report: no rebroadcast, no volume refresh
            }
            if now - existing.last_switch < SELF_REPORT_MIN_INTERVAL {
                return true; // accepted-switch rate limit (see the constant)
            }
        }
        let Some(volume) = self.validate_phone_user(conn, index) else {
            return true;
        };
        let Some(handle) = players.get(conn) else {
            return true;
        };
        let player_id = handle.player_id;
        let code = volume_to_code(volume);
        self.phone_users.insert(
            conn,
            PhoneUser {
                phone: net_id,
                volume_code: code,
                last_switch: now,
            },
        );
        self.broadcast_landline_sync(player_id, code, players, server, now);
        true
    }

    /// `LandlineCallManager.OnPlayerAdded`: a newly ready client receives
    /// every current phone user with its stored volume code.
    pub fn send_landline_initial(
        &self,
        conn: ConnectionId,
        players: &Players,
        server: &mut MirrorServer,
        now: f64,
    ) {
        let entries: Vec<(i32, i8)> = self
            .phone_users
            .iter()
            .filter_map(|(&user, entry)| {
                players.get(user).map(|h| (h.player_id, entry.volume_code))
            })
            .collect();
        for (player_id, code) in entries {
            let message = Self::landline_sync_payload(player_id, code);
            server.send_packed(conn, &message, RELIABLE, now);
        }
    }

    /// `LandlineCallManager.OnPlayerRemoved`: drop the registration silently
    /// (no removal broadcast; the clients clean their own dictionaries).
    pub fn on_landline_disconnected(&mut self, conn: ConnectionId) {
        self.phone_users.remove(&conn);
    }

    /// Defender against reused connection ids: a fresh incarnation must not
    /// inherit a registration the disconnect path missed.
    pub(crate) fn on_landline_player_added(&mut self, conn: ConnectionId) {
        self.phone_users.remove(&conn);
    }

    /// `LandlineCallManager.ServerUpdate` plus `LandlinePhone.Update`:
    /// revalidate every registered user (dropping failures with the removal
    /// broadcast and refreshing the auto-hangup timer of the rest), then run
    /// the phone state timers.
    pub fn update_landline(
        &mut self,
        players: &Players,
        world: &mut World,
        server: &mut MirrorServer,
        now: f64,
        dt: f64,
    ) {
        if !dt.is_finite() || dt < 0.0 {
            return;
        }
        let users: Vec<ConnectionId> = self.phone_users.keys().copied().collect();
        for conn in users {
            let Some(entry) = self.phone_users.get(&conn).copied() else {
                continue;
            };
            let Some(index) = self.phone_index(entry.phone) else {
                self.phone_users.remove(&conn);
                continue;
            };
            match self.validate_phone_user(conn, index) {
                None => {
                    self.phone_users.remove(&conn);
                    if let Some(handle) = players.get(conn) {
                        let player_id = handle.player_id;
                        self.broadcast_landline_sync(player_id, REMOVAL_CODE, players, server, now);
                    }
                }
                Some(volume) => {
                    // `ServerConfirmUsage`: any still-valid user keeps the
                    // phone's auto-hangup timer reset.
                    let auto_hangup = self.phones[index].auto_hangup;
                    self.phones[index].remaining_auto_hangup = auto_hangup;
                    let code = volume_to_code(volume);
                    if (i32::from(code) - i32::from(entry.volume_code)).abs()
                        >= VOLUME_RESEND_THRESHOLD
                    {
                        if let Some(user) = self.phone_users.get_mut(&conn) {
                            user.volume_code = code;
                        }
                        if let Some(handle) = players.get(conn) {
                            let player_id = handle.player_id;
                            self.broadcast_landline_sync(player_id, code, players, server, now);
                        }
                    }
                }
            }
        }
        if self.phones.is_empty() {
            return;
        }
        // Sequential, like the vanilla Update loop: each phone's decision
        // reads the states the previous phones' transitions left behind
        // (a snapshot would admit outcomes no ordering of the vanilla loop
        // produces when a call expires in the same tick a dialer joins).
        for index in 0..self.phones.len() {
            let (state, elapsed, max_ringing, cooldown) = {
                let phone = &self.phones[index];
                (
                    phone.state,
                    now - phone.state_since,
                    f64::from(phone.max_ringing),
                    f64::from(phone.disconnect_cooldown),
                )
            };
            let target = match state {
                phone_state::DIALING_OUT => {
                    let other_in_call = self
                        .phones
                        .iter()
                        .enumerate()
                        .any(|(i, p)| i != index && p.state == phone_state::IN_CALL);
                    if other_in_call {
                        Some(phone_state::IN_CALL)
                    } else if elapsed > max_ringing {
                        Some(phone_state::LINE_BUSY)
                    } else {
                        None
                    }
                }
                phone_state::RINGING if elapsed > max_ringing => Some(phone_state::IDLE),
                phone_state::LINE_BUSY | phone_state::DISCONNECTED if elapsed >= cooldown => {
                    Some(phone_state::IDLE)
                }
                phone_state::IN_CALL => {
                    self.phones[index].remaining_auto_hangup -= dt as f32;
                    (self.phones[index].remaining_auto_hangup <= 0.0)
                        .then_some(phone_state::DISCONNECTED)
                }
                _ => None,
            };
            if let Some(target) = target {
                self.set_phone_state(index, target, now, world);
            }
        }
    }

    /// `Scp079LandlinePhoneAbility.ValidateCameraInteraction`.
    fn validate_camera_interaction(&self, camera: u16, net_id: u32) -> bool {
        let Some(index) = self.phone_index(net_id) else {
            return false;
        };
        let phone_position = self.phones[index].position;
        let physics = self.physics.as_ref();
        let Some(phone_room) = self.rooms.room_at(phone_position, physics) else {
            return false;
        };
        if self.scp079_camera_room(camera) != Some(phone_room) {
            return false;
        }
        let closest = self
            .scp079_cameras
            .closest_in_room(phone_room, phone_position, |pos| {
                self.rooms.room_at(pos, physics)
            });
        if closest == Some(camera) {
            return true;
        }
        let Some(camera_position) = self.scp079_cameras.position_of(camera) else {
            return false;
        };
        // `Physics.Linecast(camera + dir * 0.05, phone - dir * 0.05, VisionLayerMask)`.
        let delta = sub(phone_position, camera_position);
        if length(delta) == 0.0 {
            // `normalized(zero)` is the zero vector; the degenerate linecast
            // from the point to itself hits nothing.
            return true;
        }
        let direction = normalized(delta);
        let from = add(camera_position, scale(direction, 0.05));
        let to = sub(phone_position, scale(direction, 0.05));
        physics.is_none_or(|world| Vision::new(world).unobstructed(from, to))
    }

    /// `Scp079LandlinePhoneAbility.ServerProcessCmd`: a non-null target is
    /// validated against the current camera and interacted with; a null
    /// target interacts with (leaves) the previous phone. The new `CurPhone`
    /// is always broadcast.
    pub(crate) fn scp079_phone_command(
        &mut self,
        conn: ConnectionId,
        p: &Params,
        s: &mut crate::scp079::Scp079,
        payload: &[u8],
        world: &mut World,
        now: f64,
    ) -> Result<Vec<Action>, ReadError> {
        let mut reader = NetworkReader::new(payload);
        let net_id = reader.read_u32()?;
        let component = if net_id == 0 { 0 } else { reader.read_u8()? };
        let previous = s.phone;
        let mut current: Option<u32> = None;
        // An unresolvable reference reads as null in vanilla
        // (`ReadNetworkBehaviour` returns null), landing on the same
        // leave-the-previous-phone path as an explicit null.
        let resolved = net_id != 0
            && self
                .phone_index(net_id)
                .is_some_and(|index| self.phones[index].component as u8 == component);
        if resolved {
            if self.validate_camera_interaction(s.camera, net_id) {
                let previous_state = self
                    .phone_index(net_id)
                    .map(|index| self.phones[index].state);
                self.server_interact_phone(net_id, now, world);
                if conn >= 0
                    && let Some(index) = self.phone_index(net_id)
                    && Some(self.phones[index].state) != previous_state
                {
                    self.pending_world_events.push(
                        crate::session::admin::PendingWorldEvent::LandlineUsed {
                            conn,
                            phone_net_id: net_id,
                            state: self.phones[index].state,
                        },
                    );
                }
                current = Some(net_id);
            }
        } else if let Some(previous) = previous {
            let previous_state = self
                .phone_index(previous)
                .map(|index| self.phones[index].state);
            self.server_interact_phone(previous, now, world);
            if conn >= 0
                && let Some(index) = self.phone_index(previous)
                && Some(self.phones[index].state) != previous_state
            {
                self.pending_world_events.push(
                    crate::session::admin::PendingWorldEvent::LandlineUsed {
                        conn,
                        phone_net_id: previous,
                        state: self.phones[index].state,
                    },
                );
            }
        }
        s.phone = current;
        Ok(vec![self.scp079_phone_rpc(p, current)])
    }

    /// The `Scp079LandlinePhoneAbility` RPC payload for a `CurPhone` value.
    pub(crate) fn scp079_phone_rpc(&self, p: &Params, current: Option<u32>) -> Action {
        let mut w = NetworkWriter::new();
        let reference = current.and_then(|net_id| {
            self.phone_index(net_id)
                .map(|index| (net_id, self.phones[index].component as u8))
        });
        write_behaviour(&mut w, reference);
        Action::Rpc {
            index: p.phone,
            payload: w.into_bytes(),
            to: Recipients::All,
        }
    }

    /// Camera changed: an interaction that no longer validates drops
    /// `CurPhone` (without a `ServerInteract`).
    pub(crate) fn scp079_phone_camera_cleared(
        &mut self,
        p: &Params,
        s: &mut crate::scp079::Scp079,
    ) -> Option<Action> {
        let net_id = s.phone?;
        if self.validate_camera_interaction(s.camera, net_id) {
            return None;
        }
        s.phone = None;
        Some(self.scp079_phone_rpc(p, None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_codes_truncate_and_clamp_like_the_manager() {
        // `VolumeToCode`: (sbyte)(Clamp01(volume) * 127f), truncation.
        assert_eq!(volume_to_code(0.0), 0);
        assert_eq!(volume_to_code(0.5), 63);
        assert_eq!(volume_to_code(1.0), 127);
        assert_eq!(volume_to_code(1.5), 127, "clamped at the top");
        assert_eq!(volume_to_code(-0.25), 0, "clamped at the bottom");
        assert_eq!(volume_to_code(0.999), 126, "truncated, not rounded");
    }

    #[test]
    fn self_report_payloads_decode_strictly() {
        // Null: only the zero net id.
        assert!(matches!(
            decode_behaviour_ref(&[0, 0, 0, 0]),
            Some(BehaviourRef::Null)
        ));
        assert!(matches!(
            decode_behaviour_ref(&[42, 0, 0, 0, 0]),
            Some(BehaviourRef::Ref(42, 0))
        ));
        // Truncated, trailing and empty payloads are malformed.
        assert!(decode_behaviour_ref(&[1, 2]).is_none());
        assert!(
            decode_behaviour_ref(&[42, 0, 0, 0]).is_none(),
            "missing component byte"
        );
        assert!(
            decode_behaviour_ref(&[42, 0, 0, 0, 0, 9]).is_none(),
            "trailing byte"
        );
        assert!(
            decode_behaviour_ref(&[0, 0, 0, 0, 0]).is_none(),
            "null with trailing byte"
        );
        assert!(decode_behaviour_ref(&[]).is_none());
    }

    #[test]
    fn sync_payloads_match_the_wire_layout() {
        // `LandlineSyncMessage` id 621 (0x026D): RecyclablePlayerId + sbyte.
        let mut expected = vec![0x6D, 0x02];
        expected.extend_from_slice(&[2, 127]);
        assert_eq!(Session::landline_sync_payload(2, 127), expected);
        let mut expected = vec![0x6D, 0x02, 2];
        expected.push(0x80); // removal sentinel -128
        assert_eq!(Session::landline_sync_payload(2, REMOVAL_CODE), expected);
        // Player ids >= 255 are written in 255-sized chunks.
        let payload = Session::landline_sync_payload(1000, 63);
        assert_eq!(payload, vec![0x6D, 0x02, 0xFF, 0xFF, 0xFF, 0xEB, 0x3F]);
    }

    #[test]
    fn phone_state_values_match_the_enum() {
        assert_eq!(
            [
                phone_state::IDLE,
                phone_state::DIALING_OUT,
                phone_state::RINGING,
                phone_state::IN_CALL,
                phone_state::LINE_BUSY,
                phone_state::DISCONNECTED,
            ],
            [0, 1, 2, 3, 4, 5]
        );
    }

    #[test]
    fn message_ids_match_the_schema() {
        // `SelfReportMessage` id 7079 (0x1BA7), `LandlineSyncMessage` id 621.
        assert_eq!(message_id(SELF_REPORT), 7079);
        assert_eq!(message_id(SYNC_MESSAGE), 621);
    }
}
