//! Server-specific settings that plugins define, through `Session`.

use std::collections::HashMap;
use std::sync::Arc;

use mirror_proto::{NetworkWriter, message_id, unbatch, unpack};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::session::plugins::settings::SettingAnswer;
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::sss::{
    ENTRIES_PACK, Kind, Setting, UPDATE_MESSAGE, read_entries_pack, write_entries_pack,
};
use sl_game::waypoints::Waypoints;
use sl_net::world::World;
use sl_net::{MirrorServer, ServerConfig};

mod scp_fixtures;

const ME: i32 = 1;
const BUTTONS: u8 = 3;

struct Game {
    session: Session,
    players: Players,
    world: World,
    server: MirrorServer,
    now: f64,
}

fn game() -> Option<Game> {
    let root = scp_fixtures::root();
    let paths = [
        "schema/schema.json",
        "world/identities.json",
        "world/roles.json",
    ]
    .map(|f| root.join(f));
    if paths.iter().any(|p| !p.exists()) {
        scp_fixtures::missing("extracted schema, identities and roles are required");
        return None;
    }
    let schema = Arc::new(sl_proto::Schema::load(&paths[0]).unwrap());
    let templates = sl_proto::Templates::load(&schema, &paths[1]).unwrap();
    let roles: Vec<HumanRoleData> =
        serde_json::from_str(&std::fs::read_to_string(&paths[2]).unwrap()).unwrap();
    let mut rng = rand::thread_rng();
    let factory =
        PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap();
    let mut session = Session::new(
        SessionConfig::default(),
        schema,
        RoleSpawnpoints::new(&roles, &sl_mapgen::Facility::default(), &mut rng),
        Waypoints::from_net_ids(vec![(100, [0.0; 3])]),
        None,
        20,
    );
    let mut players = Players::new(factory, "salt".into());
    let mut world = World::new();
    let mut server = MirrorServer::new(ServerConfig::default());
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    server.on_connected(ME, 0.0);
    players
        .on_add_player(&mut world, &mut server, ME, 0.0)
        .unwrap();
    session.on_player_added(ME);
    Some(Game {
        session,
        players,
        world,
        server,
        now: 1.0,
    })
}

impl Game {
    /// What the player got of one kind of message.
    fn received(&mut self, name: &str) -> Vec<Vec<u8>> {
        self.now += 1.0;
        self.server.broadcast(self.now, |_| vec![]);
        let mut out = Vec::new();
        while let Some(t) = self.server.poll_transmit() {
            for message in unbatch(&t.data).unwrap().1 {
                let (id, body) = unpack(message).unwrap();
                if id == message_id(name) {
                    out.push(body.to_vec());
                }
            }
        }
        out
    }

    fn respond(&mut self, type_code: u8, id: i32, value: &[u8]) -> bool {
        let mut w = NetworkWriter::new();
        w.write_u8(type_code).write_i32(id);
        w.write_i32(value.len() as i32).write_bytes(value);
        self.session.sss_on_response(
            ME,
            w.as_bytes(),
            &HashMap::new(),
            &HashMap::new(),
            &self.players,
            &mut self.world,
            &mut self.server,
            1.0,
        )
    }
}

fn every_kind() -> Vec<Setting> {
    let text = |s: &str| s.to_owned();
    let kinds = [
        Kind::GroupHeader {
            reduced_padding: true,
        },
        Kind::Keybind {
            prevent_gui: true,
            allow_spectator: false,
            suggested_key: 104,
        },
        Kind::Dropdown {
            options: vec![text("a"), text("b")],
            default_index: 1,
            entry_type: 3,
        },
        Kind::TwoButtons {
            option_a: text("on"),
            option_b: text("off"),
            default_is_b: true,
        },
        Kind::Slider {
            default: 2.0,
            min: 1.0,
            max: 5.0,
            integer: true,
            value_format: text("0.##"),
            display_format: text("{0}"),
        },
        Kind::Plaintext {
            default_text: None,
            placeholder: text("..."),
            char_limit: 64,
            content_type: 2,
        },
        Kind::Button {
            hold_time: 0.5,
            button_text: text("go"),
        },
        Kind::TextArea {
            foldout: 3,
            alignment: 257,
        },
    ];
    let named = |(id, kind)| Setting::new(Some(id), format!("Zażółć {id}"), kind).hint("why");
    (0..).zip(kinds).map(named).collect()
}

fn pack(settings: &[Setting], version: i32) -> Vec<u8> {
    let mut w = NetworkWriter::new();
    write_entries_pack(&mut w, settings, version);
    w.into_bytes()
}

#[test]
fn a_pack_of_every_kind_is_read_as_it_was_written() {
    let bytes = pack(&every_kind(), 7);
    let (version, settings) = read_entries_pack(&bytes).unwrap();
    assert_eq!((version, settings.len()), (7, 8));
    assert_eq!(pack(&settings, version), bytes);
    for short in 0..bytes.len() {
        assert!(read_entries_pack(&bytes[..short]).is_none(), "{short}");
    }
    assert!(read_entries_pack(&[bytes, vec![0]].concat()).is_none());
}

#[test]
fn a_player_gets_the_settings_and_their_answers_reach_the_plugin() {
    let Some(mut game) = game() else { return };
    let settings = every_kind();
    assert!(game.respond(BUTTONS, 3, &[1]), "nothing is defined yet");

    let server = &mut game.server;
    game.session
        .plugin_define_settings(Some(settings.clone()), server, 1.0);
    let sent = game
        .session
        .plugin_send_settings(ME, 4, settings.clone(), server, 1.0);
    assert!(sent);
    assert_eq!(game.received(ENTRIES_PACK), [pack(&settings, 4)]);

    assert!(game.respond(BUTTONS, 3, &[1]));
    let mut status = NetworkWriter::new();
    status.write_i32(4).write_bool(true);
    assert!(game.session.sss_on_status(ME, status.as_bytes()));
    // Not defined, of another type, and one that has no value.
    assert!(game.respond(BUTTONS, 99, &[1]));
    assert!(game.respond(1, 3, &[1]));
    assert!(game.respond(0, 0, &[]));
    let value = SettingAnswer::Value {
        type_code: BUTTONS,
        id: 3,
        payload: vec![1],
    };
    let status = SettingAnswer::Status {
        version: 4,
        tab_open: true,
    };
    assert_eq!(game.session.plugin_next_setting_answer(), Some((ME, value)));
    assert_eq!(
        game.session.plugin_next_setting_answer(),
        Some((ME, status))
    );
    assert_eq!(game.session.plugin_next_setting_answer(), None);
    assert!(!game.respond(BUTTONS, 3, &[]), "a malformed value");
}

#[test]
fn updates_need_a_known_setting_and_unloading_takes_all_back() {
    let Some(mut game) = game() else { return };
    let settings = every_kind();
    let (session, server) = (&mut game.session, &mut game.server);
    session.plugin_define_settings(Some(settings.clone()), server, 1.0);
    assert!(!session.plugin_update_setting(ME, 3, BUTTONS, &[0, 1, 1], server, 1.0));
    assert!(session.plugin_send_settings(ME, 1, settings, server, 1.0));
    assert!(session.plugin_update_setting(ME, 3, BUTTONS, &[0, 1, 1], server, 1.0));
    assert!(!session.plugin_update_setting(ME, 3, 4, &[0, 1, 1], server, 1.0));
    assert_eq!(
        game.received(UPDATE_MESSAGE),
        [[3, 0, 0, 0, BUTTONS, 3, 0, 0, 0, 0, 1, 1]]
    );

    game.session
        .plugin_define_settings(None, &mut game.server, 1.0);
    assert_eq!(game.received(ENTRIES_PACK), [pack(&[], 1)]);
    game.respond(BUTTONS, 3, &[1]);
    assert_eq!(game.session.plugin_next_setting_answer(), None);
}
