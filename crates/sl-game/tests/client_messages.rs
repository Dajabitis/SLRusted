//! The three client messages that used to be logged as unhandled: `VcPrivacyMessage`,
//! `Scp1344StatusMessage` and `NicknameSync.CmdSetNick`. Needs the extracted data for the
//! player prefab (skipped when absent).

use std::path::Path;
use std::sync::Arc;

use mirror_proto::{NetworkWriter, function_hash, message_id};
use sl_game::nickname::CMD_SET_NICK;
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::session::{NickCommand, Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::waypoints::Waypoints;
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::world::World;
use sl_net::{MirrorServer, ServerConfig};

struct Fixture {
    session: Session,
    players: Players,
    world: World,
}

impl Fixture {
    fn new(online: bool) -> Option<Self> {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let files = [
            "schema/schema.json",
            "world/identities.json",
            "world/mapgen.json",
            "world/roles.json",
        ];
        let paths: Vec<_> = files.iter().map(|file| data.join(file)).collect();
        if paths.iter().any(|path| !path.exists()) {
            eprintln!("skipped: extracted data missing");
            return None;
        }
        let schema = Arc::new(sl_proto::Schema::load(&paths[0]).unwrap());
        let templates = sl_proto::Templates::load(&schema, &paths[1]).unwrap();
        let facility = MapGenerator::new(&MapGenData::load(&paths[2]).unwrap())
            .unwrap()
            .generate(9_137);
        let role_data: Vec<HumanRoleData> =
            serde_json::from_str(&std::fs::read_to_string(&paths[3]).unwrap()).unwrap();
        let mut server = MirrorServer::new(ServerConfig::default());
        let mut world = World::new();
        let factory =
            PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap();
        let mut players = Players::new(factory, "client-messages-test".into());
        players.spawn_host(&mut world, &mut server, 0.0).unwrap();
        let spawnpoints = RoleSpawnpoints::new(&role_data, &facility, &mut rand::thread_rng());
        let session = Session::new(
            SessionConfig {
                online_mode: online,
                ..Default::default()
            },
            schema,
            spawnpoints,
            Waypoints::default(),
            None,
            20,
        );
        server.on_connected(1, 0.0);
        players
            .on_add_player(&mut world, &mut server, 1, 0.0)
            .unwrap()
            .unwrap();
        Some(Self {
            session,
            players,
            world,
        })
    }

    /// `_myNickSync` as it would be sent on the wire.
    fn nickname(&self) -> Vec<u8> {
        let player = self.players.get(1).unwrap();
        self.players
            .factory
            .get(
                self.world.get(player.net_id).unwrap(),
                "NicknameSync",
                "_myNickSync",
            )
            .unwrap()
            .to_vec()
    }

    fn set_nick(&mut self, payload: &[u8]) -> Option<NickCommand> {
        self.session
            .on_set_nick(1, payload, &self.players, &mut self.world)
    }
}

fn encoded_string(value: &str) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    w.write_string(Some(value));
    w.into_bytes()
}

fn null_string() -> Vec<u8> {
    let mut w = NetworkWriter::new();
    w.write_string(None);
    w.into_bytes()
}

fn scp1344(serial: u16, state: u8) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    w.write_u16(serial).write_u8(state);
    w.into_bytes()
}

#[test]
fn the_message_ids_and_the_command_hash_match_the_1429_schema() {
    assert_eq!(
        message_id("VoiceChat.VoiceChatPrivacySettings+VcPrivacyMessage"),
        3611
    );
    assert_eq!(
        message_id("InventorySystem.Items.Usables.Scp1344.Scp1344StatusMessage"),
        42458
    );
    assert_eq!(function_hash(CMD_SET_NICK), 38921);
}

#[test]
fn voice_chat_privacy_flags_are_kept_per_connection() {
    let Some(mut f) = Fixture::new(false) else {
        return;
    };
    assert_eq!(f.session.vc_privacy_flags(1), None);
    // SettingsSelected | AllowMicCapture.
    assert!(f.session.on_vc_privacy(1, &[1 | 2], &f.players));
    assert_eq!(f.session.vc_privacy_flags(1), Some(3));
    // A later message replaces the flags, it does not merge them.
    assert!(f.session.on_vc_privacy(1, &[1 | 2 | 4], &f.players));
    assert_eq!(f.session.vc_privacy_flags(1), Some(7));
    // A payload without the flags byte does not deserialize.
    assert!(!f.session.on_vc_privacy(1, &[], &f.players));
    assert_eq!(f.session.vc_privacy_flags(1), Some(7));
    // A connection without a player is ignored, like `ReferenceHub.TryGetHub`.
    assert!(f.session.on_vc_privacy(9, &[7], &f.players));
    assert_eq!(f.session.vc_privacy_flags(9), None);
}

#[test]
fn scp1344_status_messages_are_accepted_and_short_ones_are_not() {
    let Some(mut f) = Fixture::new(false) else {
        return;
    };
    // `Inventory.OnLocalClientStarted`: the join-time Idle with serial 0.
    assert!(f.session.on_scp1344_status(1, &scp1344(0, 0), &f.players));
    // A worn item reporting its state, and an inspect request.
    assert!(f.session.on_scp1344_status(1, &scp1344(5, 4), &f.players));
    assert!(f.session.on_scp1344_status(1, &scp1344(0, 8), &f.players));
    // A truncated message would throw in Mirror.
    let short = scp1344(0, 0);
    assert!(!f.session.on_scp1344_status(1, &short[..2], &f.players));
    assert!(!f.session.on_scp1344_status(1, &[], &f.players));
}

#[test]
fn the_first_nickname_command_sanitizes_and_the_next_ones_are_ignored() {
    let Some(mut f) = Fixture::new(false) else {
        return;
    };
    let before = f.nickname();
    assert_eq!(
        f.set_nick(&encoded_string("[SL] <b>Paw</b>")),
        Some(NickCommand::Applied)
    );
    assert_eq!(
        f.nickname(),
        encoded_string("(SL) ＜b＞Paw＜/b＞"),
        "CleanNickName, SanitizeRichText and the square bracket replacement"
    );
    assert_eq!(f.session.nickname(1), Some("(SL) ＜b＞Paw＜/b＞"));
    // `NickSet` is now true: the command does nothing at all.
    assert_eq!(
        f.set_nick(&encoded_string("Other")),
        Some(NickCommand::Ignored)
    );
    assert_eq!(f.nickname(), encoded_string("(SL) ＜b＞Paw＜/b＞"));
    assert_ne!(before, f.nickname());
}

#[test]
fn nickname_command_fallbacks_match_the_original() {
    // Null, empty and overlong names: the game bans or kicks; the nickname is a placeholder.
    for (payload, expected) in [
        (null_string(), "(null)"),
        (encoded_string(" \u{200B} "), "Empty Name"),
        (encoded_string(&"y".repeat(1025)), "(too long)"),
    ] {
        let Some(mut f) = Fixture::new(false) else {
            return;
        };
        let empty = expected == "Empty Name";
        assert_eq!(
            f.set_nick(&payload),
            Some(if empty {
                NickCommand::Empty
            } else {
                NickCommand::Applied
            })
        );
        assert_eq!(f.nickname(), encoded_string(expected));
        assert_eq!(f.session.nickname(1), Some(expected));
    }
}

#[test]
fn a_nickname_command_that_does_not_deserialize_disconnects() {
    let Some(mut f) = Fixture::new(false) else {
        return;
    };
    let before = f.nickname();
    // Length 5 with one byte behind it.
    assert_eq!(f.set_nick(&[5, 0, b'a']), None);
    assert_eq!(f.nickname(), before);
    assert_eq!(f.session.nickname(1), None);
}

#[test]
fn online_mode_ignores_the_nickname_command() {
    let Some(mut f) = Fixture::new(true) else {
        return;
    };
    let before = f.nickname();
    assert_eq!(
        f.set_nick(&encoded_string("Pawmii")),
        Some(NickCommand::Ignored)
    );
    assert_eq!(f.nickname(), before);
    assert_eq!(f.session.nickname(1), None);
}
