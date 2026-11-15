//! `VoiceTransceiver`: validate a speaker and route Opus frames without decoding them.

use std::collections::HashMap;

use mirror_proto::{NetworkReader, NetworkWriter, message_id, pack};
use sl_net::ConnectionId;

use crate::fpc::{read_player_id, write_player_id};
use crate::roles::{is_human, is_scp, role};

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

/// The channels supported by the server's voice modules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Channel {
    Proximity = 1,
    Radio = 2,
    ScpChat = 3,
    Spectator = 4,
    RoundSummary = 5,
    PreGameLobby = 9,
    Intercom = 6,
    Scp1576 = 8,
}

impl Channel {
    fn client(value: u8) -> Option<Self> {
        [
            Self::Proximity,
            Self::Radio,
            Self::ScpChat,
            Self::Spectator,
            Self::PreGameLobby,
            Self::Intercom,
            Self::Scp1576,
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
    Spectator,
    Overwatch,
    Lobby,
}

impl VoiceRole {
    pub fn for_role(id: i8) -> Option<Self> {
        Some(match id {
            role::NONE => Self::Lobby,
            role::SPECTATOR => Self::Spectator,
            role::OVERWATCH => Self::Overwatch,
            _ if is_human(id) => Self::Human,
            _ if is_scp(id) || id == role::SCP_049_2 => Self::Scp,
            _ => return None,
        })
    }

    pub fn may_send(self, channel: Channel, has_radio: bool) -> bool {
        matches!(
            (self, channel),
            (Self::Human, Channel::Proximity)
                | (Self::Scp, Channel::ScpChat)
                | (Self::Spectator | Self::Overwatch, Channel::Spectator)
                | (Self::Lobby, Channel::PreGameLobby)
        ) || (self == Self::Human && channel == Channel::Radio && has_radio)
    }

    pub fn receive(
        self,
        channel: Channel,
        flags: u8,
        round_started: bool,
        summary: bool,
        within_scp_proximity: bool,
    ) -> Option<Channel> {
        // VoiceChatReceivePrefs.GroupMuteFlags.
        const MUTE_SPECTATORS: u8 = 1;
        const MUTE_ALIVE: u8 = 2;
        const MUTE_LOBBY: u8 = 4;
        const MUTE_SUMMARY: u8 = 8;
        if self == Self::Lobby && flags & MUTE_LOBBY != 0 {
            return None;
        }
        if self == Self::Spectator && channel == Channel::PreGameLobby && !round_started {
            return Some(Channel::Spectator);
        }
        if self == Self::Overwatch && matches!(channel, Channel::ScpChat | Channel::PreGameLobby) {
            return Some(channel);
        }
        if summary && flags & MUTE_SUMMARY == 0 {
            return Some(Channel::RoundSummary);
        }
        if channel == Channel::Intercom {
            return Some(Channel::Intercom);
        }
        match (self, channel) {
            (Self::Human, Channel::Proximity | Channel::Radio)
            | (Self::Scp, Channel::ScpChat | Channel::Radio)
            | (Self::Lobby, Channel::PreGameLobby) => Some(channel),
            (Self::Scp, Channel::Proximity) if within_scp_proximity => Some(channel),
            (
                Self::Spectator | Self::Overwatch | Self::Lobby,
                Channel::Proximity | Channel::Radio,
            ) if flags & MUTE_ALIVE == 0 => Some(channel),
            (Self::Spectator | Self::Overwatch, Channel::Spectator)
                if flags & MUTE_SPECTATORS == 0 =>
            {
                Some(channel)
            }
            _ => None,
        }
    }
}

#[derive(Default)]
struct PeerState {
    flags: u8,
    window_start: f64,
    packets: u16,
    radio_until: f64,
    speaking_until: f64,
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

    pub fn accept(&mut self, conn: ConnectionId, channel: Channel, now: f64) -> bool {
        let peer = self.peers.entry(conn).or_default();
        if now - peer.window_start >= RATE_WINDOW {
            peer.window_start = now;
            peer.packets = 0;
        }
        if peer.packets >= MAX_PACKETS {
            return false;
        }
        peer.packets += 1;
        peer.radio_until = if channel == Channel::Radio {
            now + RADIO_TAIL
        } else {
            now
        };
        peer.speaking_until = now + 0.1;
        true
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
    }

    #[test]
    fn channels_respect_roles_and_listener_preferences() {
        use Channel::*;
        assert!(!VoiceRole::Human.may_send(Radio, false));
        assert!(!VoiceRole::Human.may_send(Intercom, true));
        assert!(VoiceRole::Human.may_send(Radio, true));
        assert!(!VoiceRole::Spectator.may_send(Proximity, true));
        assert!(!VoiceRole::Human.may_send(RoundSummary, true));
        assert_eq!(
            VoiceRole::Human.receive(Spectator, 0, true, false, true),
            None
        );
        assert_eq!(
            VoiceRole::Scp.receive(Intercom, 0, true, false, false),
            Some(Intercom)
        );
        assert_eq!(
            VoiceRole::Human.receive(Intercom, 0, true, true, false),
            Some(RoundSummary)
        );
        assert_eq!(
            VoiceRole::Human.receive(Spectator, 0, true, true, true),
            Some(RoundSummary)
        );
        assert_eq!(
            VoiceRole::Human.receive(Spectator, 8, true, true, true),
            None
        );
        assert_eq!(
            VoiceRole::Spectator.receive(Radio, 2, true, false, true),
            None
        );
        assert_eq!(
            VoiceRole::Scp.receive(Proximity, 0, true, false, false),
            None
        );
    }

    #[test]
    fn flood_limit_and_radio_tail_are_per_connection() {
        let mut voice = Voice::default();
        for _ in 0..MAX_PACKETS {
            assert!(voice.accept(1, Channel::Radio, 1.0));
        }
        assert!(!voice.accept(1, Channel::Radio, 1.01));
        assert!(voice.accept(2, Channel::Proximity, 1.01));
        assert_eq!(voice.radio_speakers(1.01).collect::<Vec<_>>(), [1]);
        assert_eq!(voice.radio_speakers(1.11).count(), 0);
        assert!(voice.accept(1, Channel::Proximity, 1.5));
    }

    #[test]
    fn speaking_uses_the_vanilla_silence_tolerance() {
        let mut voice = Voice::default();
        assert!(voice.accept(42, Channel::Proximity, 10.0));
        assert!(voice.is_sending(42, 10.099));
        assert!(!voice.is_sending(42, 10.1));
        assert!(!voice.is_sending(41, 10.05));
    }
}
