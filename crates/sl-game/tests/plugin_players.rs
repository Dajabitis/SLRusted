//! What plugins do to players: a death text of their own, a role only the others are told, and
//! ghosts. Needs the extracted data.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use mirror_proto::{NetworkReader, message_id, unbatch, unpack};
use sl_game::damage::{Attacker, DamageHandler, HITMARKER, Outcome, translation};
use sl_game::fpc::{FPC_POSITION, read_player_id};
use sl_game::objectives::COMPLETION_MESSAGE;
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::pocket_dimension::ItemAction;
use sl_game::respawn::Wave;
use sl_game::roles::{ROLE_SYNC_INFO, role};
use sl_game::session::plugins::decisions::{action, listen};
use sl_game::session::plugins::players::SeenRole;
use sl_game::session::spectating::SPECTATABLE_VISIBILITY_MESSAGE;
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_game::waypoints::Waypoints;
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::world::World;
use sl_net::{MirrorServer, ServerConfig};

struct Game {
    session: Session,
    players: Players,
    world: World,
    server: MirrorServer,
    ready: Vec<(i32, String)>,
    now: f64,
}

impl Game {
    /// Three players: a Class-D, a scientist and a spectator.
    fn new() -> Option<Self> {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let paths = [
            "schema/schema.json",
            "world/identities.json",
            "world/mapgen.json",
            "world/roles.json",
        ]
        .map(|file| data.join(file));
        if paths.iter().any(|path| !path.exists()) {
            assert!(
                std::env::var_os("SLRUSTED_STRICT_FIXTURES").is_none(),
                "extracted data missing"
            );
            eprintln!("skipped: extracted data missing");
            return None;
        }
        let schema = Arc::new(sl_proto::Schema::load(&paths[0]).unwrap());
        let templates = sl_proto::Templates::load(&schema, &paths[1]).unwrap();
        let facility = MapGenerator::new(&MapGenData::load(&paths[2]).unwrap())
            .unwrap()
            .generate(1_337);
        let roles: Vec<HumanRoleData> =
            serde_json::from_str(&std::fs::read_to_string(&paths[3]).unwrap()).unwrap();
        let mut server = MirrorServer::new(ServerConfig::default());
        let mut world = World::new();
        let factory =
            PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap();
        let mut players = Players::new(factory, "plugin-players-test".into());
        players.spawn_host(&mut world, &mut server, 0.0).unwrap();
        let spawnpoints = RoleSpawnpoints::new(&roles, &facility, &mut rand::thread_rng());
        let mut session = Session::new(
            SessionConfig::default(),
            schema,
            spawnpoints,
            Waypoints::default(),
            None,
            20,
        );
        session.set_admin_toy_templates(&templates, Some(0));
        let mut game = Self {
            session,
            players,
            world,
            server,
            ready: Vec::new(),
            now: 0.0,
        };
        for conn in 1..=3 {
            game.join(conn);
        }
        game.update();
        game.set_role(1, role::CLASS_D);
        game.set_role(2, role::SCIENTIST);
        game.set_role(3, role::SPECTATOR);
        game.update();
        game.messages("");
        Some(game)
    }

    fn join(&mut self, conn: i32) {
        self.server.on_connected(conn, self.now);
        self.players
            .on_add_player(&mut self.world, &mut self.server, conn, self.now)
            .unwrap()
            .unwrap();
        self.server.set_ready(conn);
        self.session.on_player_added(conn);
        self.ready.push((conn, format!("ID_Offline_{conn}")));
    }

    fn update(&mut self) {
        self.now += 1.0;
        self.session.update(
            &self.players,
            &mut self.world,
            &mut self.server,
            &self.ready,
            self.now,
        );
    }

    fn set_role(&mut self, conn: i32, role: i8) {
        self.session.set_role(
            conn,
            role,
            &self.players,
            &mut self.world,
            &mut self.server,
            self.now,
            &mut rand::thread_rng(),
        );
    }

    fn fake_role(&mut self, conn: i32, fake: Option<i8>) -> bool {
        self.session
            .plugin_set_fake_role(conn, fake, &self.players, &mut self.server, self.now)
    }

    fn seen_role(&mut self, conn: i32, viewer: i32, seen: Option<i8>) -> bool {
        let seen = seen.map(|role| SeenRole {
            role,
            unit_name_id: None,
        });
        self.session.plugin_set_seen_role(
            conn,
            viewer,
            seen,
            &self.players,
            &mut self.server,
            self.now,
        )
    }

    fn ghost(&mut self, conn: i32, on: bool) -> bool {
        self.session
            .plugin_set_ghost(conn, on, &self.players, &mut self.server, self.now)
    }

    /// Everything sent since the last call, as `(receiver, payload)` of one message type.
    fn messages(&mut self, name: &str) -> Vec<(i32, Vec<u8>)> {
        // Past the send interval, so the batches go out.
        self.now += 1.0;
        self.server.broadcast(self.now, |_| vec![]);
        let mut out = Vec::new();
        while let Some(transmit) = self.server.poll_transmit() {
            for message in unbatch(&transmit.data).unwrap().1 {
                let (id, payload) = unpack(message).unwrap();
                if id == message_id(name) {
                    out.push((transmit.conn, payload.to_vec()));
                }
            }
        }
        out
    }

    /// `(receiver, role)` of every `RoleSyncInfo` about `target`.
    fn told_roles(&mut self, target: i32) -> Vec<(i32, i8)> {
        let net_id = self.players.get(target).unwrap().net_id;
        self.messages(ROLE_SYNC_INFO)
            .into_iter()
            .filter_map(|(conn, payload)| {
                let mut reader = NetworkReader::new(&payload);
                (reader.read_u32().unwrap() == net_id).then(|| (conn, reader.read_i8().unwrap()))
            })
            .collect()
    }

    /// Whether `receiver` is sent the position of `target`.
    fn sees(&mut self, receiver: i32, target: i32) -> bool {
        self.messages("");
        self.update();
        let player_id = self.players.get(target).unwrap().player_id;
        let sent = self.messages(FPC_POSITION);
        assert!(sent.iter().any(|(conn, _)| *conn == receiver));
        // The only bodies are players 1 and 2, so the list has at most the other one.
        sent.iter()
            .filter(|(conn, _)| *conn == receiver)
            .any(|(_, payload)| {
                let mut reader = NetworkReader::new(payload);
                reader.read_u16().unwrap() > 0 && read_player_id(&mut reader).unwrap() == player_id
            })
    }
}

#[test]
fn only_the_others_are_told_a_fake_role_until_the_role_changes() {
    let Some(mut game) = Game::new() else { return };
    assert!(game.fake_role(1, Some(role::SCP_173)));
    let mut told = game.told_roles(1);
    told.sort_unstable();
    assert_eq!(told, [(2, role::SCP_173), (3, role::SCP_173)]);
    assert_eq!(game.session.role(1).unwrap().role, role::CLASS_D);

    assert!(game.fake_role(1, None));
    let mut told = game.told_roles(1);
    told.sort_unstable();
    assert_eq!(told, [(2, role::CLASS_D), (3, role::CLASS_D)]);

    assert!(game.fake_role(1, Some(role::SCP_173)));
    game.messages("");
    game.set_role(1, role::SCIENTIST);
    assert!(
        game.told_roles(1)
            .iter()
            .all(|(_, told)| *told == role::SCIENTIST)
    );
}

#[test]
fn one_viewer_can_be_told_another_role_than_the_rest() {
    let Some(mut game) = Game::new() else { return };
    assert!(game.seen_role(1, 2, Some(role::SCIENTIST)));
    assert_eq!(game.told_roles(1), [(2, role::SCIENTIST)]);
    // Told once, not every time it is set.
    assert!(game.seen_role(1, 2, Some(role::SCIENTIST)));
    assert!(game.told_roles(1).is_empty());

    assert!(game.fake_role(1, Some(role::SCP_173)));
    let mut told = game.told_roles(1);
    told.sort_unstable();
    assert_eq!(told, [(2, role::SCIENTIST), (3, role::SCP_173)]);
    assert!(game.seen_role(1, 2, None));
    assert_eq!(game.told_roles(1), [(2, role::SCP_173)]);

    assert!(game.seen_role(1, 2, Some(role::SCIENTIST)));
    game.messages("");
    game.set_role(1, role::CHAOS_CONSCRIPT);
    let told = game.told_roles(1);
    assert!(!told.is_empty());
    assert!(told.iter().all(|(_, told)| *told == role::CHAOS_CONSCRIPT));

    assert!(!game.seen_role(1, 1, Some(role::SCIENTIST)));
    assert!(!game.seen_role(1, 99, Some(role::SCIENTIST)));
}

#[test]
fn a_fake_role_needs_a_body_and_a_known_role() {
    let Some(mut game) = Game::new() else { return };
    assert!(!game.fake_role(3, Some(role::SCP_173)));
    assert!(!game.fake_role(1, Some(role::NONE)));
    assert!(!game.fake_role(1, Some(100)));
    assert!(!game.fake_role(99, Some(role::SCP_173)));
}

#[test]
fn a_ghost_is_hidden_and_unhurt_until_it_ends() {
    let Some(mut game) = Game::new() else { return };
    let near = game.session.role(2).unwrap().position;
    let now = game.now;
    assert!(game.session.teleport(1, near, &mut game.server, now));
    assert!(game.sees(2, 1));
    game.messages("");
    assert!(game.ghost(1, true));
    let hidden = game.messages(SPECTATABLE_VISIBILITY_MESSAGE);
    assert!(hidden.iter().any(|(conn, payload)| {
        let mut reader = NetworkReader::new(payload);
        *conn == 3 && read_player_id(&mut reader).is_ok() && reader.read_bool().unwrap()
    }));
    assert!(!game.sees(2, 1));
    assert!(game.sees(1, 2), "the ghost still sees the others");
    let hurt = |game: &mut Game| {
        game.session
            .deal_damage(
                1,
                DamageHandler::universal(10.0, translation::UNKNOWN),
                None,
                &game.players,
                &mut game.world,
                &mut game.server,
                game.now,
            )
            .0
    };
    assert_eq!(hurt(&mut game), Outcome::Nothing);
    assert!(game.ghost(1, false));
    assert!(game.sees(2, 1));
    assert_ne!(hurt(&mut game), Outcome::Nothing);

    assert!(game.ghost(1, true));
    game.set_role(1, role::SCIENTIST);
    assert!(!game.session.is_ghost(1));
    let now = game.now;
    assert!(game.session.teleport(1, near, &mut game.server, now));
    assert!(game.sees(2, 1));
    assert!(!game.ghost(3, true), "a spectator has no body to hide");
}

#[test]
fn a_kill_shows_its_own_text() {
    let Some(mut game) = Game::new() else { return };
    let reason = "Poleciał w kosmos.";
    assert!(game.session.plugin_kill(
        1,
        reason,
        &game.players,
        &mut game.world,
        &mut game.server,
        game.now,
    ));
    let net_id = game.players.get(1).unwrap().net_id;
    let sent = game.messages(ROLE_SYNC_INFO);
    let screen = sent
        .iter()
        .find(|(conn, payload)| *conn == 1 && payload[..4] == net_id.to_le_bytes())
        .expect("the dead player's new role");
    // Net id, role, spawn flags; SpectatorSpawnReason.Other, no killer; handler 8, velocity, text.
    let mut reader = NetworkReader::new(&screen.1[4 + 1 + 1 + 1 + 4..]);
    assert_eq!(reader.read_u8().unwrap(), 8, "CustomReasonDamageHandler");
    for _ in 0..3 {
        reader.read_i16().unwrap();
    }
    assert_eq!(reader.read_string().unwrap().as_deref(), Some(reason));
    assert_eq!(reader.remaining(), 0);
}

/// `Scp106PocketItemManager.TimerRange` and the time of the warning.
const LONGEST_POCKET_WAIT: f64 = 240.0;

/// The rarity whose items always come back.
const UNIQUE: usize = 2;

#[test]
fn a_plugin_moves_the_items_that_leave_the_pocket_dimension() {
    let Some(mut game) = Game::new() else { return };
    let position = [1.0, 2.0, 3.0];
    let due = |game: &mut Game| {
        let start = game.now;
        game.session.add_pocket_item(77, UNIQUE, position, start);
        game.now += LONGEST_POCKET_WAIT + 1.0;
    };

    due(&mut game);
    assert_eq!(game.session.plugin_next_pocket_action(game.now), None);
    let own = game
        .session
        .update_pocket_items(&mut game.world, &mut game.server, game.now);
    assert!(own.is_empty(), "the plugin has them: {own:?}");
    let (warn, fall) = (
        ItemAction::Warn {
            net_id: 77,
            position,
        },
        ItemAction::Return {
            net_id: 77,
            position,
        },
    );
    assert_eq!(game.session.plugin_next_pocket_action(game.now), Some(warn));
    assert_eq!(game.session.plugin_next_pocket_action(game.now), Some(fall));
    assert_eq!(game.session.plugin_next_pocket_action(game.now), None);

    // Nobody asks any more.
    due(&mut game);
    let own = game
        .session
        .update_pocket_items(&mut game.world, &mut game.server, game.now);
    assert_eq!(own, [warn, fall]);
}

#[test]
fn a_plugin_says_whom_its_sinkhole_slows() {
    let Some(mut game) = Game::new() else { return };
    let position = game.session.role(1).unwrap().position;
    let hole = game
        .session
        .plugin_spawn_sinkhole(
            position,
            [0.0, 0.0, 0.0, 1.0],
            [0.1; 3],
            &mut game.world,
            &mut game.server,
            game.now,
        )
        .unwrap();
    let is_slowed = |game: &mut Game| {
        game.update();
        game.session.effect_intensity(1, "Sinkhole") > 0
    };
    assert!(!is_slowed(&mut game), "nobody has a say");

    let (allows, asked) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicUsize::new(0)),
    );
    let (says, counts) = (allows.clone(), asked.clone());
    game.session.plugin_listen(listen::ACTION);
    game.session
        .set_plugin_judge(Some(Arc::new(move |question| {
            if question.subject.action == action::SINKHOLE && question.subject.net_id == hole {
                assert_eq!(question.subject.item, 1);
                counts.fetch_add(1, Ordering::Relaxed);
                question.allowed = says.load(Ordering::Relaxed);
            }
        })));
    assert!(!is_slowed(&mut game), "refused");
    let refused = asked.load(Ordering::Relaxed);
    assert!(refused > 0);
    allows.store(true, Ordering::Relaxed);
    assert!(is_slowed(&mut game), "allowed");
    let entered = asked.load(Ordering::Relaxed);
    assert!(is_slowed(&mut game));
    assert_eq!(
        asked.load(Ordering::Relaxed),
        entered,
        "asked once for those inside"
    );

    assert!(
        game.session
            .plugin_destroy_corpse(hole, &mut game.world, &mut game.server, game.now,)
    );
    game.update();
    assert!(!is_slowed(&mut game), "gone");
}

/// `Hitmarker.SendHitmarkerDirectly`: size, sound and kind go to the player and their spectators.
#[test]
fn a_hitmarker_is_shown_to_the_player_and_whoever_spectates_them() {
    let Some(mut game) = Game::new() else { return };
    let show = |game: &mut Game, conn, size, audio, kind| {
        let (players, server) = (&game.players, &mut game.server);
        let shown = game
            .session
            .show_hitmarker(conn, size, audio, kind, players, server, game.now);
        let mut sent = game.messages(HITMARKER);
        sent.sort();
        (shown, sent)
    };
    let regular = vec![100, 1, 1, 0, 0, 0];
    assert_eq!(
        show(&mut game, 1, 1.0, true, 1),
        (true, vec![(1, regular.clone())])
    );

    let target = game.players.get(1).unwrap().net_id.to_le_bytes();
    assert!(game.session.on_spectated_net_id(
        3,
        &target,
        &game.players,
        &mut game.server,
        game.now
    ));
    assert_eq!(
        show(&mut game, 1, 1.0, true, 1).1,
        [(1, regular.clone()), (3, regular)]
    );
    let blocked = vec![255, 0, 2, 0, 0, 0];
    assert_eq!(
        show(&mut game, 1, 9.0, false, 2).1,
        [(1, blocked.clone()), (3, blocked.clone())],
        "the size has a limit"
    );
    assert_eq!(show(&mut game, 2, 9.0, false, 2).1, [(2, blocked)]);
    assert_eq!(show(&mut game, 9, 1.0, true, 1), (false, vec![]));
}

/// `ObjectiveEvents.KillingEnemyCompleting`, `ServerEvents.ModifyingFactionInfluence` and
/// `AchievingMilestone`.
#[test]
fn a_plugin_changes_what_a_kill_is_worth() {
    let Some(mut game) = Game::new() else { return };
    game.set_role(2, role::SCP_173);
    let [killer, victim] = [1, 2].map(|conn| game.players.get(conn).unwrap().net_id);
    let asked = Arc::new(Mutex::new(Vec::new()));
    let list = asked.clone();
    game.session.plugin_listen(listen::ACTION);
    game.session.set_plugin_judge(Some(Arc::new(move |q| {
        let subject = q.subject;
        match subject.action {
            action::OBJECTIVE => {
                assert_eq!((q.player_net_id, subject.net_id), (killer, victim));
                let mut reward: serde_json::Value = serde_json::from_str(&q.effect).unwrap();
                assert_eq!(reward["faction"], 2, "FoundationEnemy");
                assert_eq!(
                    (&reward["influence"], &reward["time"]),
                    (&15.0.into(), &(-10.0).into())
                );
                reward["faction"] = 1.into();
                reward["influence"] = 45.into();
                reward["time"] = (-20).into();
                reward["send"] = false.into();
                q.effect = reward.to_string().into();
            }
            action::INFLUENCE => {
                assert_eq!((subject.item, q.duration), (1, 45.0));
                q.duration = 50.0;
            }
            action::MILESTONE => {
                assert_eq!((subject.item, subject.detail, subject.serial), (1, 40, 0));
                q.allowed = false;
            }
            _ => return,
        }
        list.lock().unwrap().push(subject.action);
    })));
    let wave = |game: &Game, wave| game.session.wave_debug(wave, game.now);
    let (ntf, chaos) = (wave(&game, Wave::Ntf), wave(&game, Wave::Chaos));
    let killed = game.session.deal_damage(
        2,
        DamageHandler {
            attacker: Some(Attacker {
                net_id: killer,
                player_id: game.players.get(1).unwrap().player_id,
                nickname: "killer".to_owned(),
                role: role::CLASS_D,
                unit_name_id: 0,
            }),
            ..DamageHandler::universal(1e6, translation::UNKNOWN)
        },
        None,
        &game.players,
        &mut game.world,
        &mut game.server,
        game.now,
    );
    assert_eq!(killed.0, Outcome::Death);
    let order = [action::OBJECTIVE, action::INFLUENCE, action::MILESTONE];
    assert_eq!(*asked.lock().unwrap(), order);
    let after = wave(&game, Wave::Ntf);
    assert_eq!(after.influence, 50.0);
    assert_eq!(after.tokens, ntf.tokens, "the milestone was refused");
    assert_eq!(after.elapsed - ntf.elapsed, 20.0);
    assert_eq!(wave(&game, Wave::Chaos).influence, chaos.influence);
    assert!(
        game.messages(COMPLETION_MESSAGE).is_empty(),
        "nobody is shown it"
    );
}
