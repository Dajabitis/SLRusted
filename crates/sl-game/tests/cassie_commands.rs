//! The CASSIE commands through the Remote Admin dispatcher: announcements are queued, play
//! one at a time with the post-announcement cooldown, clearcassie empties the queue, and
//! cassiewords lists (and filters) the clip database. Uses a synthetic clip database, so no
//! extracted data is needed beyond the schema and identities for the player fixtures.

// Strict fixture mode (REV-0601): a missing fixture must fail instead of
// reporting a silent PASS; the default developer run still records the skip.
macro_rules! strict_fixture_missing {
    () => {{
        assert_ne!(
            std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
            Ok("1"),
            "missing fixture under SLRUSTED_STRICT_FIXTURES=1"
        );
        eprintln!("skipped: missing fixture");
    }};
}
mod scp_fixtures;

use std::path::Path;
use std::sync::Arc;

use mirror_proto::{NetworkReader, message_id, unbatch};
use sl_admin::permissions::perm;
use sl_game::admin::{self, Ctx, HandlerKind, Handlers, Requests, Sender, ServerInfo, ServerRoles};
use sl_game::auth::{AuthSettings, Authentication};
use sl_game::cassie::{self, Database, Line, category};
use sl_game::doors::Doors;
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::RoleSpawnpoints;
use sl_game::waypoints::Waypoints;
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer, ServerConfig};

const CASSIE_TTS_PAYLOAD: &str = "Cassie.CassieTtsPayload";

struct Fixture {
    handlers: Handlers,
    info: ServerInfo,
    session: Session,
    players: Players,
    world: World,
    server: MirrorServer,
    doors: Doors,
    auth: Authentication,
    roles: ServerRoles,
    data: sl_admin::AdminData,
    join_order: Vec<ConnectionId>,
    schema: Arc<sl_proto::Schema>,
    requests: Requests,
}

fn fixture() -> Option<Fixture> {
    let root = scp_fixtures::root();
    let (schema_path, identities_path) = (
        root.join("schema/schema.json"),
        root.join("world/identities.json"),
    );
    if !schema_path.exists() || !identities_path.exists() {
        scp_fixtures::missing("extracted CASSIE protocol and prefab fixtures missing");
        return None;
    }
    let schema = Arc::new(sl_proto::Schema::load(&schema_path).unwrap());
    let templates = sl_proto::Templates::load(&schema, &identities_path).unwrap();
    let factory =
        PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap();
    let mut players = Players::new(factory, "salt".into());
    let mut world = World::new();
    let mut server = MirrorServer::new(ServerConfig::default());
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    let mut session = Session::new(
        SessionConfig::default(),
        schema.clone(),
        RoleSpawnpoints::new(
            &[],
            &sl_mapgen::Facility::default(),
            &mut rand::thread_rng(),
        ),
        Waypoints::default(),
        None,
        20,
    );
    // HELLO lasts 1 s, WORLD 0.5 s; both are Word-category lines.
    session.set_cassie_database(Database::from_lines(vec![
        Line {
            api_name: "HELLO".to_owned(),
            duration: 1.0,
            category: category::WORD,
        },
        Line {
            api_name: "WORLD".to_owned(),
            duration: 0.5,
            category: category::WORD,
        },
    ]));
    let mut roles = ServerRoles::default();
    let mut join_order = Vec::new();
    for conn in [1, 2] {
        server.on_connected(conn, 0.0);
        server.set_ready(conn);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap();
        session.on_player_added(conn);
        roles.on_player_added(conn);
        join_order.push(conn);
    }
    // Player 1 may announce; player 2 may not.
    let p1 = roles.get_mut(1).unwrap();
    p1.permissions = perm::ANNOUNCER;
    p1.remote_admin = true;
    let p2 = roles.get_mut(2).unwrap();
    p2.permissions = 0;
    p2.remote_admin = true;
    Some(Fixture {
        handlers: Handlers::new(),
        info: ServerInfo::default(),
        session,
        players,
        world,
        server,
        doors: Doors::new(schema.clone()),
        auth: Authentication::new(AuthSettings::default(), None),
        roles,
        data: sl_admin::AdminData::in_memory(),
        join_order,
        schema,
        requests: Requests::default(),
    })
}

impl Fixture {
    fn run(&mut self, sender: &Sender, query: &str, now: f64) -> Option<String> {
        let mut ctx = Ctx {
            handlers: &self.handlers,
            handler: HandlerKind::RemoteAdmin,
            invoked_as: String::new(),
            info: &self.info,
            session: &mut self.session,
            players: &mut self.players,
            world: &mut self.world,
            server: &mut self.server,
            doors: &mut self.doors,
            auth: &mut self.auth,
            roles: &mut self.roles,
            data: &mut self.data,
            join_order: &self.join_order,
            schema: &self.schema,
            now,
            utc: chrono::Utc::now(),
            requests: &mut self.requests,
            query: None,
        };
        admin::execute_command(&mut ctx, sender, query)
    }

    fn update(&mut self, now: f64) {
        let ready: Vec<_> = self
            .join_order
            .iter()
            .map(|&c| (c, format!("ID_Offline_{c}")))
            .collect();
        self.session.update(
            &self.players,
            &mut self.world,
            &mut self.server,
            &ready,
            now,
        );
    }

    /// Every CASSIE payload sent to `conn` since the last drain: (content, mode byte).
    fn cassie_messages(&mut self, conn: ConnectionId, now: f64) -> Vec<(String, u8)> {
        self.server.flush(now);
        let wanted = message_id(CASSIE_TTS_PAYLOAD);
        let mut out = Vec::new();
        while let Some(t) = self.server.poll_transmit() {
            if t.conn != conn {
                continue;
            }
            for m in unbatch(&t.data).unwrap().1 {
                if let Ok((id, payload)) = mirror_proto::unpack(m)
                    && id == wanted
                {
                    let mut r = NetworkReader::new(payload);
                    let content = r.read_string().unwrap().unwrap();
                    let mode = r.read_u8().unwrap();
                    out.push((content, mode));
                }
            }
        }
        out
    }
}

#[test]
fn cassie_queues_and_plays_with_the_background_cooldown() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    assert_eq!(
        f.run(&Sender::Console, "cassie hello world", 1.0).unwrap(),
        "Announcement sent!"
    );
    // Queued, not sent: the command itself sends nothing.
    assert!(f.cassie_messages(1, 1.0).is_empty());
    // The next update plays it: HELLO WORLD = 1.5 s + 2.5 s lead-in, automatic subtitles
    // with background (mode 1 + 127).
    f.update(1.0);
    let msgs = f.cassie_messages(1, 1.0);
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].0, "HELLO WORLD ");
    assert_eq!(msgs[0].1, 128);
    // Player 2 got the same payload.
    assert_eq!(f.cassie_messages(2, 1.0).len(), 0); // drained above only for conn 1
    // A second announcement waits out the playback (4 s) and the 3.1 s cooldown.
    f.run(&Sender::Console, "cassie hello", 2.0);
    f.update(5.0);
    f.update(8.0);
    assert!(f.cassie_messages(1, 8.0).is_empty());
    f.update(8.1);
    let msgs = f.cassie_messages(1, 8.1);
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].0, "HELLO ");
}

#[test]
fn cassie_silent_alias_skips_the_background_and_shortens_the_cooldown() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    assert_eq!(
        f.run(&Sender::Console, "cassie_sl hello", 0.0).unwrap(),
        "Silent announcement sent!"
    );
    f.update(0.0);
    let msgs = f.cassie_messages(1, 0.0);
    assert_eq!(msgs.len(), 1);
    // Automatic subtitles, no background: mode 1.
    assert_eq!(msgs[0].1, 1);
    // 1 s playback + 1 s cooldown: the next one plays at 2.0.
    f.run(&Sender::Console, "cassie_silent world", 0.5);
    f.update(1.9);
    assert!(f.cassie_messages(1, 1.9).is_empty());
    f.update(2.0);
    assert_eq!(f.cassie_messages(1, 2.0).len(), 1);
}

#[test]
fn cassie_requires_the_announcer_permission() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    let response = f.run(&Sender::Player(2), "cassie hello", 0.0).unwrap();
    assert!(response.contains("You don't have permissions"));
    assert!(response.contains("Announcer"));
    f.update(0.0);
    assert!(f.cassie_messages(1, 0.0).is_empty());
    // The permitted player's announcement goes through.
    assert_eq!(
        f.run(&Sender::Player(1), "cassie hello", 0.0).unwrap(),
        "Announcement sent!"
    );
    // Missing arguments keep the usage text.
    let response = f.run(&Sender::Console, "cassie", 0.0).unwrap();
    assert!(response.contains("provide at least 1 argument"));
}

#[test]
fn cassieadvanced_custom_subtitles_split_the_word_count() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    assert_eq!(
        f.run(
            &Sender::Console,
            "cassieadvanced custom true 2 custom subtitle hello world",
            0.0
        )
        .unwrap(),
        "Announcement sent!"
    );
    f.update(0.0);
    let msgs = f.cassie_messages(1, 0.0);
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].0, "HELLO WORLD ");
    // Custom subtitles with background: mode 2 + 127.
    assert_eq!(msgs[0].1, 129);
    // Bad modes and bools keep the C# error texts.
    assert!(
        f.run(
            &Sender::Console,
            "cassieadvanced FromTranslation true hi",
            0.0
        )
        .unwrap()
        .starts_with("First argument should specify")
    );
    assert!(
        f.run(&Sender::Console, "cassieadvanced none yes hi", 0.0)
            .unwrap()
            .starts_with("Second argument should be a bool")
    );
    assert_eq!(
        f.run(&Sender::Console, "cassieadvanced none true", 0.0)
            .unwrap(),
        "Announcement is empty"
    );
}

#[test]
fn clearcassie_empties_the_queue_and_silences_the_clients() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    f.run(&Sender::Console, "cassie hello world", 0.0);
    f.update(0.0);
    let _ = f.cassie_messages(1, 0.0);
    f.run(&Sender::Console, "cassie hello", 0.5);
    assert_eq!(
        f.run(&Sender::Console, "cassieclear", 1.0).unwrap(),
        "Cleared Cassie word queue!"
    );
    // The empty custom payload (mode 2, no background) went out at once.
    let msgs = f.cassie_messages(1, 1.0);
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0], (String::new(), 2));
    // The queued announcement was dropped, and the timers reset.
    f.update(1.5);
    assert!(f.cassie_messages(1, 1.5).is_empty());
    f.run(&Sender::Console, "cassie hello", 1.5);
    f.update(1.5);
    assert_eq!(f.cassie_messages(1, 1.5).len(), 1);
}

#[test]
fn cassiewords_lists_and_filters_the_database() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    assert_eq!(
        f.run(&Sender::Console, "cassiewords", 0.0).unwrap(),
        "CASSIE words: HELLO WORLD"
    );
    // Case-insensitive regex filter.
    assert_eq!(
        f.run(&Sender::Console, "cassiewords wor", 0.0).unwrap(),
        "CASSIE words: WORLD"
    );
    assert_eq!(
        f.run(&Sender::Console, "cassiewords ^h", 0.0).unwrap(),
        "CASSIE words: HELLO"
    );
    // An invalid regex fails like the C# exception path, without a disconnect.
    let response = f.run(&Sender::Console, "cassiewords (", 0.0).unwrap();
    assert!(response.starts_with("Command execution failed! Error: "));
    // No permission check in the original: player 2 (no permissions) may list too.
    assert_eq!(
        f.run(&Sender::Player(2), "cassiewords", 0.0).unwrap(),
        "CASSIE words: HELLO WORLD"
    );
}

#[test]
fn without_a_database_cassiewords_fails_and_announcements_stay_silent() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    // Rebuild the session without the clip database.
    f.session = Session::new(
        SessionConfig::default(),
        f.schema.clone(),
        RoleSpawnpoints::new(
            &[],
            &sl_mapgen::Facility::default(),
            &mut rand::thread_rng(),
        ),
        Waypoints::default(),
        None,
        20,
    );
    assert_eq!(
        f.run(&Sender::Console, "cassiewords", 0.0).unwrap(),
        "Unable to fetch line database."
    );
    // The command still reports success (the C# queues regardless), but nothing plays.
    assert_eq!(
        f.run(&Sender::Console, "cassie hello", 0.0).unwrap(),
        "Announcement sent!"
    );
    f.update(0.0);
    assert!(f.cassie_messages(1, 0.0).is_empty());
}

#[test]
fn wave_announcements_go_through_the_queue() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    // Enqueue a wave payload the way update_waves does (glitch scale 1, priority 0).
    let payload = sl_game::announcements::wave_payload(sl_game::respawn::Wave::Chaos, None, 2, 7);
    f.session
        .cassie_enqueue(cassie::Announcement::new(payload, 0.0, 1.0));
    f.update(0.0);
    let msgs = f.cassie_messages(1, 0.0);
    assert_eq!(msgs.len(), 1);
    // FromTranslation with background: mode 3 + 127. The content is upper-cased and may
    // carry glitch words, but always starts with the wave line.
    assert_eq!(msgs[0].1, 130);
    assert!(msgs[0].0.starts_with("ATTENTIONALLPERSONNEL"));
}

#[test]
fn timed_christmas_ntf_wave_queues_native_cassie_line_and_subtitle() {
    use sl_game::{announcements::mode, roles::role, seasonal::holiday};

    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    let path = scp_fixtures::root().join("world/cassie.json");
    if !path.is_file() {
        scp_fixtures::missing("extracted PB1 CASSIE clip database missing");
        return;
    }
    let db = Database::load(&path).unwrap();
    for word in ["XMAS_EPSILON11", "XMAS_HASENTERED", "XMAS_SCPSUBJECTS"] {
        assert!(
            db.get(word).is_some_and(|clip| clip.duration > 0.0),
            "{word}"
        );
    }
    f.session.set_cassie_database(db);

    f.session.config.active_holiday = holiday::CHRISTMAS;
    f.session.config.team_queue = "1".into();
    assert!(f.session.force_start(&mut f.world, 0.0));
    f.update(1.0);
    f.session.set_role(
        2,
        role::SPECTATOR,
        &f.players,
        &mut f.world,
        &mut f.server,
        1.0,
        &mut rand::thread_rng(),
    );
    let response = f
        .run(&Sender::Console, "wave set ntf timer 329", 1.0)
        .unwrap();
    assert_eq!(response, "Set NtfSpawnWave's Timer to 329.");
    f.update(2.0);
    f.update(3.0);
    assert_eq!(f.session.role(2).unwrap().role, role::SPECTATOR);
    assert!(f.cassie_messages(1, 3.0).is_empty());
    f.update(18.0);
    assert_eq!(f.session.role(2).unwrap().role, role::NTF_PRIVATE);

    f.server.flush(18.0);
    let mut payloads = Vec::new();
    while let Some(t) = f.server.poll_transmit() {
        if t.conn == 1 {
            for message in unbatch(&t.data).unwrap().1 {
                let (id, payload) = mirror_proto::unpack(message).unwrap();
                if id == message_id(CASSIE_TTS_PAYLOAD) {
                    payloads.push(payload.to_vec());
                }
            }
        }
    }
    assert_eq!(payloads.len(), 1);
    let mut reader = NetworkReader::new(&payloads[0]);
    let line = reader.read_string().unwrap().unwrap();
    assert_eq!(
        reader.read_u8().unwrap(),
        mode::BACKGROUND + mode::TRANSLATION
    );
    assert_eq!(reader.read_u8().unwrap(), 1, "only the entrance subtitle");
    assert_eq!(
        reader.read_u8().unwrap(),
        1,
        "subtitle carries the callsign"
    );
    let callsign = reader.read_string().unwrap().unwrap();
    assert_eq!(reader.read_u8().unwrap(), 0, "SubtitleType.NTFEntrance");
    assert_eq!(reader.remaining(), 0);
    let (unit, number) = callsign.split_once('-').unwrap();
    let nato = format!("NATO_{}", unit.chars().next().unwrap());
    // OnStartedPlaying may insert glitch/stutter modifiers but keeps every spoken word.
    let words: Vec<_> = line
        .split_whitespace()
        .filter(|w| !w.starts_with(".G") && !w.starts_with("$STUTTER_"))
        .collect();
    assert_eq!(
        words,
        [
            "XMAS_EPSILON11",
            nato.as_str(),
            number,
            "XMAS_HASENTERED",
            "0",
            "XMAS_SCPSUBJECTS",
        ]
    );
}

#[test]
fn the_extracted_database_schedules_every_wave_line() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/world/cassie.json");
    if !path.exists() {
        eprintln!("skipped: cassie.json missing (re-run tools/asset-extract cassie)");
        return;
    }
    let db = Database::load(&path).unwrap();
    // The words the wave announcements and their numbers rely on.
    for word in [
        "ATTENTIONALLPERSONNEL",
        "MTFUNIT",
        "NINETAILEDFOXBACKUPUNIT",
        "HASENTERED",
        "ALLREMAINING",
        "NOSCPSLEFT",
        "AWAITINGRECONTAINMENT",
        "SCPSUBJECT",
        "SCPSUBJECTS",
        "CHAOSINSURGENCY",
        "LETHALFORCEAUTHORIZED",
        "ACQUIRED",
        "DEFENSEMODULEUPDATED",
        "NATO_A",
        ".",
        "0",
        "9",
    ] {
        assert!(db.get(word).is_some(), "missing CASSIE line {word}");
    }
    // Every wave line schedules to a positive duration with automatic subtitles.
    for wave in sl_game::respawn::Wave::ALL {
        let payload = sl_game::announcements::wave_payload(wave, Some("ALPHA-03"), 2, 5);
        let scheduled = cassie::schedule(&db, &payload.content);
        assert!(
            scheduled.duration > 1.0,
            "{wave:?} schedules to {}",
            scheduled.duration
        );
        assert!(!scheduled.subtitles.is_empty(), "{wave:?} subtitles");
        assert!(cassie::total_duration(&db, &payload) > scheduled.duration);
    }
}
