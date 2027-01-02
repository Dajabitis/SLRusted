//! `VoiceTransceiver`: validate a speaker and route Opus frames without decoding them.

use std::collections::HashMap;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use mirror_proto::{NetworkReader, NetworkWriter, message_id, pack};
use sl_net::ConnectionId;

use crate::fpc::{read_player_id, write_player_id};
use crate::roles::{is_human, is_scp, role};
use crate::session::plugins::decisions::{Asker, Subject, action};

pub const MESSAGE: &str = "VoiceChat.Networking.VoiceMessage";
pub const GROUP_MUTE: &str = "PlayerRoles.Voice.VoiceChatReceivePrefs+GroupMuteFlagsMessage";
pub const RADIO_POSITION: &str =
    "VoiceChat.Playbacks.PersonalRadioPlayback+TransmitterPositionMessage";
// VoiceMessageReadersWriters.ReceiveArray.
const MAX_FRAME: usize = 512;
// VoiceModuleBase rate limiter and silence tolerance.
const RATE_WINDOW: f64 = 0.5;
const MAX_PACKETS: u16 = 128;
const RADIO_TAIL: f64 = 0.1;
// StandardScpVoiceModule.CheckProximity (without a custom visibility controller).
pub const SCP_PROXIMITY_RANGE: f32 = 110.0;
// `FpcVisibilityController.NormalMaxRangeSqr` / `SurfaceMaxRangeSqr`.
pub const VISIBILITY_RANGE_SQR: f32 = 1300.0;
pub const VISIBILITY_SURFACE_RANGE_SQR: f32 = 10_000.0;
/// `OverwatchSettingsController.OverwatchSettingsInfoMessage`.
pub const OVERWATCH_SETTINGS: &str =
    "PlayerRoles.Spectating.OverwatchSettingsController+OverwatchSettingsInfoMessage";

/// `PlayerRoles.Visibility.InvisibilityFlags`.
pub mod invisibility {
    pub const NONE: u32 = 0;
    pub const OUT_OF_RANGE: u32 = 1;
    /// The speaker's `Invisible` effect (`CustomPlayerEffects.Invisible`, SCP-268).
    pub const SCP268: u32 = 2;
    pub const SCP106_SINKHOLE: u32 = 4;
    /// `Scp1344.BypassFlags`: an active SCP-1344 visor ignores both.
    pub const SCP1344_BYPASS: u32 = OUT_OF_RANGE | SCP268;
}

/// What `FpcVisibilityController` reads from the two players.
#[derive(Clone, Copy, Debug)]
pub struct VisibilityContext {
    /// The speaker's `Invisible` effect is on.
    pub speaker_invisible: bool,
    /// `Scp106VisibilityController.GetActiveFlags` for this listener: the speaker
    /// is a hidden SCP-106 this listener may not see.
    pub speaker_sinkhole_hidden: bool,
    /// The listener's `Scp1344` effect is on (the visor is active).
    pub listener_scp1344: bool,
    pub speaker_fpc: bool,
    pub listener_fpc: bool,
    pub speaker: [f32; 3],
    pub listener: [f32; 3],
    /// `observer.GetCurrentZone() == FacilityZone.Surface` of the listener.
    pub listener_on_surface: bool,
}

/// `FpcVisibilityController.GetActiveFlags(observer)` of the speaker's controller: the
/// speaker's invisibility, and its distance from the listener (`observer`) against the range
/// of the listener's zone. The distance flag needs both roles to have a first-person body.
pub fn active_flags(ctx: &VisibilityContext) -> u32 {
    let mut flags = invisibility::NONE;
    if ctx.speaker_invisible {
        flags |= invisibility::SCP268;
    }
    if ctx.speaker_sinkhole_hidden {
        flags |= invisibility::SCP106_SINKHOLE;
    }
    if ctx.speaker_fpc && ctx.listener_fpc {
        // FpcVisibilityController.IsInRange limits vertical separation even on Surface.
        let distance = crate::geometry::sqr_distance(ctx.speaker, ctx.listener);
        let dy = ctx.speaker[1] - ctx.listener[1];
        let in_range = distance < VISIBILITY_RANGE_SQR
            || (ctx.listener_on_surface
                && distance < VISIBILITY_SURFACE_RANGE_SQR
                && dy * dy < VISIBILITY_RANGE_SQR);
        if !in_range {
            flags |= invisibility::OUT_OF_RANGE;
        }
    }
    flags
}

/// `FpcVisibilityController.IgnoredFlags` of the listener's controller.
pub fn ignored_flags(ctx: &VisibilityContext) -> u32 {
    if ctx.listener_scp1344 {
        invisibility::SCP1344_BYPASS
    } else {
        invisibility::NONE
    }
}

/// `VisibilityController.ValidateVisibility(speaker)` run by the listener's voice module
/// (`HumanVoiceModule.CheckProximity` / `StandardScpVoiceModule.CheckProximity`). A speaker
/// whose role has no visibility controller is always visible.
pub fn proximity_visible(ctx: &VisibilityContext) -> bool {
    if !ctx.speaker_fpc || !ctx.listener_fpc {
        return true;
    }
    active_flags(ctx) & !ignored_flags(ctx) == 0
}

/// `VoiceChat.VoiceChatChannel`, as the server's voice modules use it.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
#[repr(u8)]
pub enum Channel {
    Proximity = 1,
    Radio = 2,
    ScpChat = 3,
    Spectator = 4,
    RoundSummary = 5,
    Intercom = 6,
    Mimicry = 7,
    Scp1576 = 8,
    PreGameLobby = 9,
    Scp1507 = 10,
}

impl Channel {
    /// Any but `None`, also those that no client may ask for.
    fn any(value: u8) -> Option<Self> {
        [
            Self::Proximity,
            Self::Radio,
            Self::ScpChat,
            Self::Spectator,
            Self::RoundSummary,
            Self::Intercom,
            Self::Mimicry,
            Self::Scp1576,
            Self::PreGameLobby,
            Self::Scp1507,
        ]
        .into_iter()
        .find(|channel| *channel as u8 == value)
    }

    fn client(value: u8) -> Option<Self> {
        [
            Self::Proximity,
            Self::Radio,
            Self::ScpChat,
            Self::Spectator,
            Self::RoundSummary,
            Self::Intercom,
            Self::Mimicry,
            Self::Scp1576,
            Self::PreGameLobby,
            Self::Scp1507,
        ]
        .into_iter()
        .find(|c| *c as u8 == value)
    }
}

pub struct Frame<'a> {
    pub speaker: i32,
    pub channel: Option<Channel>,
    pub opus: &'a [u8],
}

impl<'a> Frame<'a> {
    pub fn read(payload: &'a [u8]) -> Option<Self> {
        // Every supported player id fits a u16 (slot limit plus the dedicated host), written in
        // 255-sized chunks. Reject large payloads before walking their id bytes.
        let max_header = usize::from(u16::MAX) / 255 + 1 + 1 + 2;
        if payload.len() > MAX_FRAME + max_header {
            return None;
        }
        let mut r = NetworkReader::new(payload);
        let speaker = read_player_id(&mut r).ok()?;
        let channel = Channel::client(r.read_u8().ok()?);
        let len = usize::from(r.read_u16().ok()?);
        if len > MAX_FRAME || len != r.remaining() {
            return None;
        }
        Some(Self {
            speaker,
            channel,
            opus: r.read_bytes(len).ok()?,
        })
    }

    pub fn pack(&self, channel: Channel) -> Vec<u8> {
        let mut w = NetworkWriter::new();
        write_player_id(&mut w, self.speaker);
        w.write_u8(channel as u8)
            .write_u16(self.opus.len() as u16)
            .write_bytes(self.opus);
        pack(message_id(MESSAGE), w.as_bytes())
    }
}

/// The channel and, when a plugin has changed it, the sound.
type Heard = (Option<Channel>, Option<Vec<u8>>);

/// `None` when a plugin refuses. Sound that no frame can hold counts as refused too.
fn ask(asker: &Asker, player: u32, subject: Subject, opus: &[u8]) -> Option<(Heard, i32)> {
    let text = BASE64.encode(opus);
    let answer = asker.ask_voice(player, subject, text.clone())?;
    let channel = u8::try_from(answer.subject.item)
        .ok()
        .and_then(Channel::any);
    let sound = if answer.effect == text {
        None
    } else {
        let sound = BASE64.decode(answer.effect.as_bytes()).ok()?;
        if sound.is_empty() || sound.len() > MAX_FRAME {
            return None;
        }
        Some(sound)
    };
    Some(((channel, sound), answer.subject.detail))
}

/// `PlayerEvents.SendingVoiceMessage`: what is sent, and whether the plugin wants to hear of every
/// listener.
pub(crate) fn ask_speaker(
    asker: &Asker,
    speaker: u32,
    channel: Channel,
    opus: &[u8],
) -> Option<(Channel, Option<Vec<u8>>, bool)> {
    let subject = Subject {
        item: channel as i32,
        action: action::VOICE,
        ..Subject::default()
    };
    let ((channel, sound), detail) = ask(asker, speaker, subject, opus)?;
    Some((channel?, sound, detail != 0))
}

/// `PlayerEvents.ReceivingVoiceMessage` of one listener.
pub(crate) fn ask_listener(
    asker: &Asker,
    (speaker, listener): (u32, u32),
    channel: Option<Channel>,
    opus: &[u8],
) -> Option<Heard> {
    let subject = Subject {
        net_id: listener,
        item: channel.map_or(0, |channel| channel as i32),
        action: action::VOICE_HEARD,
        ..Subject::default()
    };
    ask(asker, speaker, subject, opus).map(|(heard, _)| heard)
}

pub fn radio_position(player_id: i32, waypoint: u8) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    write_player_id(&mut w, player_id);
    w.write_u8(waypoint);
    pack(message_id(RADIO_POSITION), w.as_bytes())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoiceRole {
    Human,
    Scp,
    /// `Scp079VoiceModule`: ScpChat on the primary key, Proximity (the room speaker) on alt.
    Scp079,
    Spectator,
    Overwatch,
    Lobby,
}

/// `VoiceChatReceivePrefs.GroupMuteFlags`.
mod group_mute {
    pub const SPECTATORS: u8 = 1;
    pub const ALIVE: u8 = 2;
    pub const LOBBY: u8 = 4;
    pub const SUMMARY: u8 = 8;
}

/// What `VoiceModule.ValidateSend` needs besides the requested channel.
#[derive(Clone, Copy, Debug)]
pub struct SendContext {
    /// `PersonalRadioPlayback.RadioUsable`.
    pub has_radio: bool,
    /// `Scp939VoiceModule.ValidateSend`.
    pub scp939: bool,
    /// `Scp1576Item.ValidatedReceivers.Contains(speaker)`.
    pub scp1576_receiver: bool,
    /// `Scp079SpeakerAbility.CanTransmit` (the signal is not lost).
    pub scp079_can_transmit: bool,
    /// `Scp3114VoiceModule.ValidateSend`: proximity is allowed while disguised.
    pub scp3114_disguised: bool,
    /// `Scp953VoiceModule.ValidateSend`: proximity is allowed while fully disguised.
    pub scp953_disguised: bool,
}

/// What a listener's voice module needs besides the channel the speaker sent.
#[derive(Clone, Copy, Debug)]
pub struct ReceiveContext {
    /// `VoiceModuleBase.ReceiveFlags`.
    pub flags: u8,
    /// `RoundSummary.RoundInProgress()`, i.e. `CharacterClassManager.RoundStarted`.
    pub round_started: bool,
    /// `RoundSummary.SummaryActive`.
    pub summary: bool,
    /// `Intercom.CheckPerms(speaker)`.
    pub intercom: bool,
    /// `FpcVisibilityController.ValidateVisibility(speaker)` as the listener's module runs it:
    /// `HumanVoiceModule.CheckProximity` and `StandardScpVoiceModule.CheckProximity`.
    pub proximity_visible: bool,
    /// `Scp1576Item.ValidatedReceivers.Contains(listener)`.
    pub scp1576_receiver: bool,
    /// The speaker's role derives from `SpectatorRole` (overwatch included).
    pub speaker_is_spectator: bool,
    /// `OverwatchVoiceModule.DisabledChannels`, by `VoiceChatChannel` value.
    pub overwatch_disabled: u32,
    /// `OverwatchVoiceModule.UseSpatialAudio`.
    pub overwatch_spatial: bool,
}

impl VoiceRole {
    pub fn for_role(id: i8) -> Option<Self> {
        Some(match id {
            role::NONE => Self::Lobby,
            role::SPECTATOR => Self::Spectator,
            role::OVERWATCH => Self::Overwatch,
            role::SCP_079 => Self::Scp079,
            _ if is_human(id) => Self::Human,
            _ if is_scp(id) || id == role::SCP_049_2 => Self::Scp,
            _ => return None,
        })
    }

    /// `VoiceModule.ValidateSend`: the channel actually transmitted, if any.
    pub fn validate_send(self, channel: Channel, ctx: &SendContext) -> Option<Channel> {
        match self {
            // `HumanVoiceModule.ValidateSend`: a would-be SCP-1576 transmission outside the
            // validated receiver list goes out as proximity.
            Self::Human => match channel {
                Channel::Proximity => Some(Channel::Proximity),
                Channel::Radio if ctx.has_radio => Some(Channel::Radio),
                Channel::Scp1576 if ctx.scp1576_receiver => Some(Channel::Scp1576),
                Channel::Scp1576 => Some(Channel::Proximity),
                _ => None,
            },
            // `Scp3114VoiceModule.ValidateSend` / `Scp953VoiceModule.ValidateSend`:
            // proximity while disguised (the alt key).
            Self::Scp => match channel {
                Channel::ScpChat => Some(Channel::ScpChat),
                Channel::Mimicry if ctx.scp939 => Some(Channel::Mimicry),
                Channel::Proximity if ctx.scp3114_disguised || ctx.scp953_disguised => {
                    Some(Channel::Proximity)
                }
                _ => None,
            },
            // `Scp079VoiceModule.ProcessInputs`: alt transmits through the room speaker on
            // Proximity while the signal is up; primary is ScpChat.
            Self::Scp079 => match channel {
                Channel::ScpChat => Some(Channel::ScpChat),
                Channel::Proximity if ctx.scp079_can_transmit => Some(Channel::Proximity),
                _ => None,
            },
            Self::Spectator | Self::Overwatch => (channel == Channel::Spectator).then_some(channel),
            Self::Lobby => (channel == Channel::PreGameLobby).then_some(channel),
        }
    }

    /// `VoiceModule.ValidateReceive`: the channel this listener hears, if any.
    pub fn receive(self, channel: Channel, ctx: &ReceiveContext) -> Option<Channel> {
        match self {
            Self::Human => Self::human_receive(channel, ctx),
            Self::Scp | Self::Scp079 => Self::scp_receive(channel, ctx),
            Self::Spectator => Self::spectator_receive(channel, ctx),
            Self::Overwatch => Self::overwatch_receive(channel, ctx),
            Self::Lobby => Self::lobby_receive(channel, ctx),
        }
    }

    /// `StandardVoiceModule.ValidateReceive`; its subclasses start from this channel.
    fn standard_receive(channel: Channel, ctx: &ReceiveContext) -> Channel {
        if channel == Channel::Mimicry {
            return channel;
        }
        if ctx.summary && ctx.flags & group_mute::SUMMARY == 0 {
            return Channel::RoundSummary;
        }
        if ctx.intercom && channel != Channel::Scp1576 {
            return Channel::Intercom;
        }
        channel
    }

    /// `GlobalVoiceModuleBase.ValidateReceive` of a module whose primary channel is `primary`.
    fn global_receive(primary: Channel, channel: Channel, ctx: &ReceiveContext) -> Option<Channel> {
        let channel = Self::standard_receive(channel, ctx);
        if channel == primary {
            return Some(channel);
        }
        match channel {
            Channel::Radio | Channel::Intercom if ctx.speaker_is_spectator => None,
            Channel::Radio | Channel::Intercom => Some(channel),
            Channel::Proximity | Channel::RoundSummary | Channel::Mimicry => Some(channel),
            _ => None,
        }
    }

    /// `HumanVoiceModule.ValidateReceive`: the conversions come first, then the speaker's
    /// original channel decides.
    fn human_receive(channel: Channel, ctx: &ReceiveContext) -> Option<Channel> {
        let converted = Self::standard_receive(channel, ctx);
        if matches!(converted, Channel::Intercom | Channel::RoundSummary) {
            return Some(converted);
        }
        match channel {
            // A spectator heard through an active headset nearby.
            Channel::Spectator if ctx.scp1576_receiver && ctx.proximity_visible => {
                Some(Channel::Scp1576)
            }
            // `case Proximity: if (!CheckProximity) break; goto case Radio`.
            Channel::Proximity if ctx.proximity_visible && !ctx.speaker_is_spectator => {
                Some(Channel::Proximity)
            }
            // The headset only carries a voice the listener can see.
            Channel::Scp1576 if ctx.proximity_visible => Some(Channel::Proximity),
            Channel::Radio | Channel::Mimicry if !ctx.speaker_is_spectator => Some(channel),
            _ => None,
        }
    }

    /// `StandardScpVoiceModule.ValidateReceive`.
    fn scp_receive(channel: Channel, ctx: &ReceiveContext) -> Option<Channel> {
        let channel = Self::global_receive(Channel::ScpChat, channel, ctx)?;
        if channel == Channel::Proximity && !ctx.proximity_visible {
            return None;
        }
        Some(channel)
    }

    /// `SpectatorVoiceModule.ValidateReceive`.
    fn spectator_receive(channel: Channel, ctx: &ReceiveContext) -> Option<Channel> {
        if channel == Channel::PreGameLobby && !ctx.round_started {
            return Some(Channel::Spectator);
        }
        let channel = if channel == Channel::Scp1576 {
            channel
        } else {
            Self::global_receive(Channel::Spectator, channel, ctx)?
        };
        match channel {
            Channel::Spectator if ctx.flags & group_mute::SPECTATORS != 0 => None,
            Channel::Proximity | Channel::Radio | Channel::Intercom | Channel::Scp1576
                if ctx.flags & group_mute::ALIVE != 0 =>
            {
                None
            }
            _ => Some(channel),
        }
    }

    /// `OverwatchVoiceModule.ValidateReceive`: SCP chat, the lobby and the SCP-1576 bypass
    /// `SpectatorVoiceModule`. Without spatial audio the spatial channels fold into the round
    /// summary, and the window's channel mutes drop a channel entirely.
    fn overwatch_receive(channel: Channel, ctx: &ReceiveContext) -> Option<Channel> {
        let channel = match channel {
            Channel::Scp1576 | Channel::ScpChat | Channel::PreGameLobby => channel,
            _ => Self::spectator_receive(channel, ctx)?,
        };
        let disabled = ctx.overwatch_disabled & (1 << channel as u8) != 0;
        if !ctx.overwatch_spatial
            && matches!(
                channel,
                Channel::Proximity | Channel::Mimicry | Channel::Radio
            )
            && !disabled
        {
            return Some(Channel::RoundSummary);
        }
        (!disabled).then_some(channel)
    }

    /// `LobbyVoiceModule.ValidateReceive`: the lobby mute applies to everything, and the role
    /// is not a `SpectatorRole`, so the pre-round rule does not apply to it.
    fn lobby_receive(channel: Channel, ctx: &ReceiveContext) -> Option<Channel> {
        if ctx.flags & group_mute::LOBBY != 0 {
            return None;
        }
        let channel = if channel == Channel::Scp1576 {
            channel
        } else {
            Self::global_receive(Channel::PreGameLobby, channel, ctx)?
        };
        match channel {
            Channel::Spectator if ctx.flags & group_mute::SPECTATORS != 0 => None,
            Channel::Proximity | Channel::Radio | Channel::Intercom | Channel::Scp1576
                if ctx.flags & group_mute::ALIVE != 0 =>
            {
                None
            }
            _ => Some(channel),
        }
    }
}

struct PeerState {
    flags: u8,
    window_start: f64,
    packets: u16,
    radio_until: f64,
    speaking_until: f64,
    /// `VoiceModuleBase.CurrentChannel` of the last accepted frame.
    channel: Option<Channel>,
    /// `OverwatchVoiceModule.DisabledChannels`, as `OverwatchSettingsInfoMessage` packs it.
    overwatch_disabled: u32,
    /// `OverwatchVoiceModule.UseSpatialAudio`, on by default.
    overwatch_spatial: bool,
}

impl Default for PeerState {
    fn default() -> Self {
        Self {
            flags: 0,
            window_start: 0.0,
            packets: 0,
            radio_until: 0.0,
            speaking_until: 0.0,
            channel: None,
            overwatch_disabled: 0,
            overwatch_spatial: true,
        }
    }
}

#[derive(Default)]
pub struct Voice {
    peers: HashMap<ConnectionId, PeerState>,
}

impl Voice {
    pub fn flags(&self, conn: ConnectionId) -> u8 {
        self.peers.get(&conn).map_or(0, |p| p.flags)
    }

    pub fn set_flags(&mut self, conn: ConnectionId, flags: u8) {
        self.peers.entry(conn).or_default().flags = flags;
    }

    /// `OverwatchSettingsController.ProcessMessage`: the window's voice settings.
    pub fn set_overwatch(&mut self, conn: ConnectionId, disabled: u32, spatial: bool) {
        let peer = self.peers.entry(conn).or_default();
        peer.overwatch_disabled = disabled;
        peer.overwatch_spatial = spatial;
    }

    pub fn overwatch_disabled(&self, conn: ConnectionId) -> u32 {
        self.peers.get(&conn).map_or(0, |p| p.overwatch_disabled)
    }

    pub fn overwatch_spatial(&self, conn: ConnectionId) -> bool {
        self.peers.get(&conn).is_none_or(|p| p.overwatch_spatial)
    }

    pub fn on_role_changed(&mut self, conn: ConnectionId) {
        if let Some(peer) = self.peers.get_mut(&conn) {
            *peer = PeerState {
                flags: peer.flags,
                ..PeerState::default()
            };
        }
    }

    pub fn on_disconnected(&mut self, conn: ConnectionId) {
        self.peers.remove(&conn);
    }

    /// `VoiceModuleBase.CheckRateLimit`: at most 128 packets per 0.5 s. Accepted packets keep
    /// `ServerIsSending` true for the 0.1 s silence tolerance.
    pub fn check_rate_limit(&mut self, conn: ConnectionId, now: f64) -> bool {
        let peer = self.peers.entry(conn).or_default();
        if now - peer.window_start >= RATE_WINDOW {
            peer.window_start = now;
            peer.packets = 0;
        }
        if peer.packets >= MAX_PACKETS {
            return false;
        }
        peer.packets += 1;
        peer.speaking_until = now + 0.1;
        true
    }

    /// `VoiceModule.CurrentChannel = channel` for an accepted frame.
    pub fn set_channel(&mut self, conn: ConnectionId, channel: Channel, now: f64) {
        let peer = self.peers.entry(conn).or_default();
        peer.channel = Some(channel);
        peer.radio_until = if channel == Channel::Radio {
            now + RADIO_TAIL
        } else {
            now
        };
    }

    /// `VoiceModuleBase.CurrentChannel` while the player is sending.
    pub fn current_channel(&self, conn: ConnectionId, now: f64) -> Option<Channel> {
        self.peers
            .get(&conn)
            .filter(|peer| now < peer.speaking_until)
            .and_then(|peer| peer.channel)
    }

    /// `VoiceModuleBase.ServerIsSending`: accepted voice has a 0.1 s silence tolerance.
    pub fn is_sending(&self, conn: ConnectionId, now: f64) -> bool {
        self.peers
            .get(&conn)
            .is_some_and(|peer| now < peer.speaking_until)
    }

    pub fn radio_speakers(&self, now: f64) -> impl Iterator<Item = ConnectionId> + '_ {
        self.peers
            .iter()
            .filter_map(move |(&c, p)| (now < p.radio_until).then_some(c))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mirror_proto::unpack;

    fn listening(flags: u8) -> ReceiveContext {
        ReceiveContext {
            flags,
            round_started: true,
            summary: false,
            intercom: false,
            proximity_visible: true,
            scp1576_receiver: false,
            speaker_is_spectator: false,
            overwatch_disabled: 0,
            overwatch_spatial: true,
        }
    }

    #[test]
    fn voice_frames_reuse_the_game_player_id_codec_and_validate_lengths() {
        let bytes = [255, 2, Channel::Radio as u8, 2, 0, 10, 20];
        let frame = Frame::read(&bytes).unwrap();
        assert_eq!(frame.speaker, 257);
        assert_eq!(frame.channel, Some(Channel::Radio));
        assert_eq!(frame.opus, [10, 20]);
        let packed = frame.pack(Channel::ScpChat);
        let (_, payload) = unpack(&packed).unwrap();
        assert_eq!(payload, [255, 2, Channel::ScpChat as u8, 2, 0, 10, 20]);
        assert!(Frame::read(&bytes[..bytes.len() - 1]).is_none());
        assert!(Frame::read(&[1, 2, 1, 2]).is_none());
        let mimicry = [1, Channel::Mimicry as u8, 1, 0, 9];
        assert_eq!(
            Frame::read(&mimicry).and_then(|f| f.channel),
            Some(Channel::Mimicry)
        );
    }

    #[test]
    fn send_rules_follow_the_voice_modules() {
        use Channel::*;
        let none = SendContext {
            has_radio: false,
            scp939: false,
            scp1576_receiver: false,
            scp079_can_transmit: true,
            scp3114_disguised: false,
            scp953_disguised: false,
        };
        let radio = SendContext {
            has_radio: true,
            ..none
        };
        let receiver = SendContext {
            scp1576_receiver: true,
            ..none
        };
        let scp939 = SendContext {
            scp939: true,
            ..none
        };
        assert_eq!(
            VoiceRole::Human.validate_send(Proximity, &none),
            Some(Proximity)
        );
        assert_eq!(VoiceRole::Human.validate_send(Radio, &none), None);
        assert_eq!(VoiceRole::Human.validate_send(Radio, &radio), Some(Radio));
        assert_eq!(VoiceRole::Human.validate_send(Mimicry, &radio), None);
        // A would-be headset transmission outside the receiver list goes out as proximity.
        assert_eq!(
            VoiceRole::Human.validate_send(Scp1576, &none),
            Some(Proximity)
        );
        assert_eq!(
            VoiceRole::Human.validate_send(Scp1576, &receiver),
            Some(Scp1576)
        );
        assert_eq!(VoiceRole::Human.validate_send(Scp1507, &receiver), None);
        assert_eq!(VoiceRole::Scp.validate_send(ScpChat, &none), Some(ScpChat));
        assert_eq!(VoiceRole::Scp.validate_send(Mimicry, &none), None);
        // SCP-079: ScpChat on primary, the room speaker on alt while the signal is up.
        assert_eq!(
            VoiceRole::Scp079.validate_send(ScpChat, &none),
            Some(ScpChat)
        );
        assert_eq!(
            VoiceRole::Scp079.validate_send(Proximity, &none),
            Some(Proximity)
        );
        let lost = SendContext {
            scp079_can_transmit: false,
            ..none
        };
        assert_eq!(VoiceRole::Scp079.validate_send(Proximity, &lost), None);
        assert_eq!(VoiceRole::Scp079.validate_send(Radio, &radio), None);
        assert_eq!(
            VoiceRole::Scp.validate_send(Mimicry, &scp939),
            Some(Mimicry)
        );
        assert_eq!(VoiceRole::Scp.validate_send(Proximity, &scp939), None);
        // A disguised SCP-3114 may speak proximity (the alt voice key).
        let disguised = SendContext {
            scp3114_disguised: true,
            ..none
        };
        assert_eq!(
            VoiceRole::Scp.validate_send(Proximity, &disguised),
            Some(Proximity)
        );
        assert_eq!(VoiceRole::Scp.validate_send(Radio, &disguised), None);
        // A fully disguised SCP-953 may also speak proximity (`Scp953VoiceModule`).
        let disguised_953 = SendContext {
            scp953_disguised: true,
            ..none
        };
        assert_eq!(
            VoiceRole::Scp.validate_send(Proximity, &disguised_953),
            Some(Proximity)
        );
        assert_eq!(VoiceRole::Scp.validate_send(Proximity, &none), None);
        assert_eq!(
            VoiceRole::Spectator.validate_send(Spectator, &none),
            Some(Spectator)
        );
        assert_eq!(VoiceRole::Spectator.validate_send(Proximity, &radio), None);
        assert_eq!(
            VoiceRole::Overwatch.validate_send(Spectator, &none),
            Some(Spectator)
        );
        assert_eq!(
            VoiceRole::Lobby.validate_send(PreGameLobby, &none),
            Some(PreGameLobby)
        );
        assert_eq!(VoiceRole::Lobby.validate_send(ScpChat, &none), None);
    }

    #[test]
    fn receive_matrix_matches_the_voice_modules() {
        use Channel::*;
        let plain = listening(0);
        // Humans hear proximity, the radio and mimicry, but not SCP chat or the lobby.
        assert_eq!(VoiceRole::Human.receive(Proximity, &plain), Some(Proximity));
        assert_eq!(VoiceRole::Human.receive(Radio, &plain), Some(Radio));
        assert_eq!(VoiceRole::Human.receive(Mimicry, &plain), Some(Mimicry));
        assert_eq!(VoiceRole::Human.receive(ScpChat, &plain), None);
        assert_eq!(VoiceRole::Human.receive(PreGameLobby, &plain), None);
        assert_eq!(VoiceRole::Human.receive(Spectator, &plain), None);
        // An SCP hears proximity only within range, and mimicry from anyone.
        let far = ReceiveContext {
            proximity_visible: false,
            ..plain
        };
        assert_eq!(VoiceRole::Scp.receive(Proximity, &plain), Some(Proximity));
        assert_eq!(VoiceRole::Scp.receive(Proximity, &far), None);
        assert_eq!(VoiceRole::Scp.receive(ScpChat, &plain), Some(ScpChat));
        assert_eq!(VoiceRole::Scp.receive(Mimicry, &plain), Some(Mimicry));
        // Spectators hear the living only while alive audio is on, and each other when
        // spectator audio is on.
        assert_eq!(
            VoiceRole::Spectator.receive(Proximity, &plain),
            Some(Proximity)
        );
        assert_eq!(VoiceRole::Spectator.receive(Proximity, &listening(2)), None);
        assert_eq!(
            VoiceRole::Spectator.receive(Spectator, &plain),
            Some(Spectator)
        );
        assert_eq!(VoiceRole::Spectator.receive(Spectator, &listening(1)), None);
        // The lobby folds into the spectator channel before the round starts.
        let lobby = ReceiveContext {
            round_started: false,
            ..plain
        };
        assert_eq!(
            VoiceRole::Spectator.receive(PreGameLobby, &lobby),
            Some(Spectator)
        );
        assert_eq!(VoiceRole::Spectator.receive(PreGameLobby, &plain), None);
        assert_eq!(
            VoiceRole::Overwatch.receive(PreGameLobby, &lobby),
            Some(PreGameLobby)
        );
        // Overwatch gets SCP chat regardless of the alive mute.
        assert_eq!(
            VoiceRole::Overwatch.receive(ScpChat, &listening(2)),
            Some(ScpChat)
        );
        // Lobby players hear the lobby and the living, and their lobby mute silences all.
        assert_eq!(
            VoiceRole::Lobby.receive(PreGameLobby, &plain),
            Some(PreGameLobby)
        );
        assert_eq!(VoiceRole::Lobby.receive(PreGameLobby, &listening(4)), None);
        assert_eq!(VoiceRole::Lobby.receive(Proximity, &listening(2)), None);
        // A spectator's voice does not reach humans, SCPs or the radio of spectators.
        let from_spectator = ReceiveContext {
            speaker_is_spectator: true,
            ..plain
        };
        assert_eq!(VoiceRole::Human.receive(Proximity, &from_spectator), None);
        // SCP chat is the module's primary channel, so it is decided before that check.
        assert_eq!(
            VoiceRole::Scp.receive(ScpChat, &from_spectator),
            Some(ScpChat)
        );
        assert_eq!(VoiceRole::Spectator.receive(Radio, &from_spectator), None);
    }

    #[test]
    fn round_summary_and_intercom_override_the_channel() {
        use Channel::*;
        let summary = ReceiveContext {
            summary: true,
            ..listening(0)
        };
        assert_eq!(
            VoiceRole::Human.receive(Proximity, &summary),
            Some(RoundSummary)
        );
        assert_eq!(
            VoiceRole::Scp.receive(ScpChat, &summary),
            Some(RoundSummary)
        );
        assert_eq!(
            VoiceRole::Spectator.receive(Proximity, &summary),
            Some(RoundSummary)
        );
        // Mimicry is not folded into the summary, and the summary mute keeps the channel.
        assert_eq!(VoiceRole::Human.receive(Mimicry, &summary), Some(Mimicry));
        let muted = ReceiveContext {
            flags: 8,
            ..summary
        };
        assert_eq!(
            VoiceRole::Spectator.receive(Proximity, &muted),
            Some(Proximity)
        );
        // Intercom.CheckPerms turns every non-SCP-1576 channel into the intercom.
        let intercom = ReceiveContext {
            intercom: true,
            ..listening(0)
        };
        assert_eq!(
            VoiceRole::Human.receive(Proximity, &intercom),
            Some(Intercom)
        );
        assert_eq!(VoiceRole::Scp.receive(ScpChat, &intercom), Some(Intercom));
        assert_eq!(
            VoiceRole::Spectator.receive(Proximity, &intercom),
            Some(Intercom)
        );
        let intercom_muted = ReceiveContext {
            flags: 2,
            ..intercom
        };
        assert_eq!(
            VoiceRole::Spectator.receive(Proximity, &intercom_muted),
            None
        );
    }

    #[test]
    fn headset_receivers_and_visibility_follow_the_human_module() {
        use Channel::*;
        let plain = listening(0);
        // A spectator is heard as SCP-1576 through an active nearby headset.
        let heard = ReceiveContext {
            scp1576_receiver: true,
            speaker_is_spectator: true,
            ..plain
        };
        assert_eq!(VoiceRole::Human.receive(Spectator, &heard), Some(Scp1576));
        assert_eq!(VoiceRole::Human.receive(Spectator, &plain), None);
        // The receiver must also be able to see the speaker.
        let hidden = ReceiveContext {
            proximity_visible: false,
            ..heard
        };
        assert_eq!(VoiceRole::Human.receive(Spectator, &hidden), None);
        // The headset itself is heard as proximity, and only when the speaker is visible.
        assert_eq!(VoiceRole::Human.receive(Scp1576, &plain), Some(Proximity));
        assert_eq!(VoiceRole::Human.receive(Scp1576, &hidden), None);
        // Proximity is dropped out of range, the radio is not.
        let far = ReceiveContext {
            proximity_visible: false,
            ..plain
        };
        assert_eq!(VoiceRole::Human.receive(Proximity, &far), None);
        assert_eq!(VoiceRole::Human.receive(Radio, &far), Some(Radio));
        // SCPs use the same visibility check for proximity and always hear SCP chat.
        assert_eq!(VoiceRole::Scp.receive(Proximity, &far), None);
        assert_eq!(VoiceRole::Scp.receive(Proximity, &plain), Some(Proximity));
        assert_eq!(VoiceRole::Scp.receive(ScpChat, &far), Some(ScpChat));
        // Spectators and overwatch hear the headset through their own module.
        assert_eq!(VoiceRole::Spectator.receive(Scp1576, &plain), Some(Scp1576));
        assert_eq!(VoiceRole::Spectator.receive(Scp1576, &listening(2)), None);
        assert_eq!(
            VoiceRole::Overwatch.receive(Scp1576, &listening(2)),
            Some(Scp1576)
        );
    }

    fn visibility(listener_on_surface: bool) -> VisibilityContext {
        VisibilityContext {
            speaker_invisible: false,
            speaker_sinkhole_hidden: false,
            listener_scp1344: false,
            speaker_fpc: true,
            listener_fpc: true,
            speaker: [0.0; 3],
            listener: [0.0; 3],
            listener_on_surface,
        }
    }

    #[test]
    fn proximity_visibility_ranges_match_the_visibility_controller() {
        for (listener, visible) in [
            ([99.0, 0.0, 0.0], true),
            ([100.0, 0.0, 0.0], false),
            ([0.0, 37.0, 0.0], false),
        ] {
            assert_eq!(
                proximity_visible(&VisibilityContext {
                    listener,
                    ..visibility(true)
                }),
                visible
            );
        }
        let indoors = visibility(false);
        assert!(proximity_visible(&VisibilityContext {
            listener: [30.0, 0.0, 0.0],
            ..indoors
        }));
        let out_of_range = VisibilityContext {
            listener: [37.0, 0.0, 0.0],
            ..indoors
        };
        assert!(!proximity_visible(&out_of_range));
        assert_eq!(active_flags(&out_of_range), invisibility::OUT_OF_RANGE);
        assert!(proximity_visible(&VisibilityContext {
            listener: [60.0, 0.0, 0.0],
            ..visibility(true)
        }));
        // A role without a first person body is always visible.
        assert!(proximity_visible(&VisibilityContext {
            speaker_fpc: false,
            listener: [500.0, 0.0, 0.0],
            ..indoors
        }));
        assert!(proximity_visible(&VisibilityContext {
            listener_fpc: false,
            listener: [500.0, 0.0, 0.0],
            ..indoors
        }));
        // The range is the listener's: the same pair is heard from 60 m on the surface.
        assert!(!proximity_visible(&VisibilityContext {
            listener: [60.0, 0.0, 0.0],
            ..indoors
        }));
    }

    #[test]
    fn scp268_invisibility_and_the_scp1344_visor_flags() {
        let indoors = visibility(false);
        let invisible = VisibilityContext {
            speaker_invisible: true,
            ..indoors
        };
        assert_eq!(active_flags(&invisible), invisibility::SCP268);
        assert!(!proximity_visible(&invisible));
        // SCP-1344's wearer ignores both the invisibility and the out-of-range flag.
        let visor = VisibilityContext {
            listener_scp1344: true,
            ..invisible
        };
        assert_eq!(ignored_flags(&visor), invisibility::SCP1344_BYPASS);
        assert!(proximity_visible(&visor));
        assert!(proximity_visible(&VisibilityContext {
            listener_scp1344: true,
            listener: [37.0, 0.0, 0.0],
            ..indoors
        }));
        // The visor is an SCP-1344 effect on the listener, not the speaker.
        assert!(!proximity_visible(&VisibilityContext {
            speaker_invisible: true,
            ..indoors
        }));
        assert_eq!(ignored_flags(&indoors), invisibility::NONE);
        // Without a first-person speaker the flags never arise.
        assert!(proximity_visible(&VisibilityContext {
            speaker_invisible: true,
            speaker_fpc: false,
            ..indoors
        }));
    }

    #[test]
    fn overwatch_mutes_and_spatial_audio_follow_the_window() {
        use Channel::*;
        let plain = listening(0);
        // The window's channel mutes drop a channel entirely.
        let scp_muted = ReceiveContext {
            overwatch_disabled: 1 << ScpChat as u8,
            ..plain
        };
        assert_eq!(VoiceRole::Overwatch.receive(ScpChat, &scp_muted), None);
        assert_eq!(VoiceRole::Overwatch.receive(ScpChat, &plain), Some(ScpChat));
        // With spatial audio off, the spatial channels fold into the round summary.
        let flat = ReceiveContext {
            overwatch_spatial: false,
            ..plain
        };
        assert_eq!(
            VoiceRole::Overwatch.receive(Proximity, &flat),
            Some(RoundSummary)
        );
        assert_eq!(
            VoiceRole::Overwatch.receive(Radio, &flat),
            Some(RoundSummary)
        );
        assert_eq!(
            VoiceRole::Overwatch.receive(Mimicry, &flat),
            Some(RoundSummary)
        );
        // A muted channel stays muted; SCP chat and the headset keep their channel.
        let muted_and_flat = ReceiveContext {
            overwatch_disabled: 1 << Proximity as u8,
            overwatch_spatial: false,
            ..plain
        };
        assert_eq!(
            VoiceRole::Overwatch.receive(Proximity, &muted_and_flat),
            None
        );
        assert_eq!(VoiceRole::Overwatch.receive(ScpChat, &flat), Some(ScpChat));
        assert_eq!(VoiceRole::Overwatch.receive(Scp1576, &flat), Some(Scp1576));
        // The settings are kept per connection and reset with the role.
        let mut voice = Voice::default();
        voice.set_overwatch(3, 1 << Radio as u8, false);
        assert_eq!(voice.overwatch_disabled(3), 1 << Radio as u8);
        assert!(!voice.overwatch_spatial(3));
        assert!(voice.overwatch_spatial(4));
        voice.on_role_changed(3);
        assert_eq!(voice.overwatch_disabled(3), 0);
        assert!(voice.overwatch_spatial(3));
    }

    #[test]
    fn flood_limit_and_radio_tail_are_per_connection() {
        let mut voice = Voice::default();
        for _ in 0..MAX_PACKETS {
            assert!(voice.check_rate_limit(1, 1.0));
        }
        voice.set_channel(1, Channel::Radio, 1.0);
        assert!(!voice.check_rate_limit(1, 1.01));
        assert!(voice.check_rate_limit(2, 1.01));
        assert_eq!(voice.radio_speakers(1.01).collect::<Vec<_>>(), [1]);
        assert_eq!(voice.radio_speakers(1.11).count(), 0);
        assert!(voice.check_rate_limit(1, 1.5));
        voice.set_channel(1, Channel::Proximity, 1.5);
        assert_eq!(voice.radio_speakers(1.55).count(), 0);
    }

    #[test]
    fn speaking_uses_the_vanilla_silence_tolerance() {
        let mut voice = Voice::default();
        assert!(voice.check_rate_limit(42, 10.0));
        assert!(voice.is_sending(42, 10.099));
        assert!(!voice.is_sending(42, 10.1));
        assert!(!voice.is_sending(41, 10.05));
    }
}
