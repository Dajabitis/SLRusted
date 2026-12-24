//! Integration driver only: plugins.rs contains the actual public-only code.
//! Uses the stock extracted-data custom item fixture, RA dispatcher, Mirror
//! payloads, native medkit request and simulation clock. No mock host.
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
use super::examples::*;
use super::{Fixture, fixture};
use crate::item;
use mirror_proto::{Message, function_hash, unbatch};
use sl_game::admin::{self, Ctx, HandlerKind, Handlers, Requests, Sender, ServerInfo, ServerRoles};
use sl_game::auth::{AuthSettings, Authentication};
use sl_game::doors::Doors;
use sl_game::slforge_sdk::*;

impl Fixture {
    fn game(&mut self) -> Game<'_> {
        Game::new(
            &mut self.session,
            &self.players,
            &mut self.world,
            &mut self.server,
            self.now,
        )
    }

    fn joined(&mut self) {
        let handle = self.players.get(1).unwrap();
        self.server
            .plugin_events()
            .dispatch(&mut sl_plugin_api::PlayerJoined {
                connection_id: 1,
                net_id: handle.net_id,
                player_id: handle.player_id,
                player_incarnation: self.session.plugin_player_incarnation(1),
            });
    }

    fn medkits(&self) -> usize {
        self.session
            .inventory_items(1)
            .iter()
            .filter(|(_, ty)| *ty == item::MEDKIT)
            .count()
    }

    fn command(&mut self, sender: Sender, query: &str) -> String {
        self.command_with_permissions(sender, query, 0)
    }

    fn command_with_permissions(
        &mut self,
        sender: Sender,
        query: &str,
        permissions: u64,
    ) -> String {
        let mut roles = ServerRoles::default();
        roles.on_player_added(1);
        let player = roles.get_mut(1).unwrap();
        player.permissions = permissions;
        player.remote_admin = true;
        let mut ctx = Ctx {
            handlers: &Handlers::new(),
            handler: HandlerKind::RemoteAdmin,
            invoked_as: String::new(),
            info: &ServerInfo::default(),
            session: &mut self.session,
            players: &mut self.players,
            world: &mut self.world,
            server: &mut self.server,
            doors: &mut Doors::new(self.schema.clone()),
            auth: &mut Authentication::new(AuthSettings::default(), None),
            roles: &mut roles,
            data: &mut sl_admin::AdminData::in_memory(),
            join_order: &[1, 2],
            schema: &self.schema,
            now: self.now,
            utc: chrono::Utc::now(),
            requests: &mut Requests::default(),
            query: None,
        };
        admin::execute_command(&mut ctx, &sender, query).expect("RA response")
    }

    fn banner(&mut self, targeted: bool, text: &str) {
        let hits = self.banner_hits(targeted, text);
        assert_eq!(hits, if targeted { [1, 0] } else { [1, 1] }, "{text}");
    }

    fn banner_hits(&mut self, targeted: bool, text: &str) -> [usize; 2] {
        let signature = if targeted {
            "System.Void Broadcast::TargetAddElement(Mirror.NetworkConnection,System.String,System.UInt16,Broadcast/BroadcastFlags)"
        } else {
            "System.Void Broadcast::RpcAddElement(System.String,System.UInt16,Broadcast/BroadcastFlags)"
        };
        let expected = admin::broadcast::element_payload(text, 5, admin::broadcast::flags::NORMAL);
        let host_id = self.players.host().unwrap().net_id;
        self.server.flush(self.now);
        let mut hits = [0; 2];
        while let Some(t) = self.server.poll_transmit() {
            if !(1..=2).contains(&t.conn) {
                continue;
            }
            for message in unbatch(&t.data).unwrap().1 {
                if let Ok(Some(Message::Rpc(call))) = Message::decode(message)
                    && call.net_id == host_id
                    && call.function_hash == function_hash(signature)
                    && call.payload == expected
                {
                    hits[(t.conn - 1) as usize] += 1;
                }
            }
        }
        hits
    }

    fn test_world(&mut self, plugins: &mut Plugins) {
        let path = super::fixture_data_root().join("world/identities.json");
        let templates = sl_proto::Templates::load(&self.schema, &path).unwrap();
        let door = templates
            .nested
            .values()
            .find(|t| {
                t.behaviours
                    .iter()
                    .any(|b| b.door.as_ref().is_some_and(|d| d.damageable))
            })
            .expect("door prefab");
        self.session
            .set_rooms(sl_game::zones::Rooms::new(&self.facility));
        let position = self.session.room_position(0).expect("real room");
        let rotation = [0.0, 0.0, 0.0, 1.0];
        let mut doors = Doors::new(self.schema.clone());
        let id = self.world.spawn(
            &mut self.server,
            sl_game::objects::instantiate(door),
            None,
            self.now,
        );
        doors.add(id, door, position, rotation);
        doors.set_room(id, 0);
        let keep = self
            .session
            .plugin_spawn_pickup(
                item::MEDKIT,
                position,
                rotation,
                &mut self.world,
                &mut self.server,
                self.now,
            )
            .unwrap();
        plugins
            .load(&mut self.game().with_doors(&mut doors), WorldInteraction)
            .unwrap();
        let views = self.session.pickup_views(&self.world);
        assert_eq!(views.len(), 1);
        assert_eq!(views[0].net_id, keep, "only the temporary item was retired");
        let captured = self.game().with_doors(&mut doors).doors().unwrap()[0];
        doors.set_room(id, 1);
        let game = self.game().with_doors(&mut doors);
        let rebound = game.rooms().nth(1).expect("second room");
        assert_eq!(captured.room(&game), Some(rebound), "resolve current room");
    }
}

#[test]
fn rust_sdk_drops_only_the_requested_carried_serial() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    let pid = f.players.get(1).unwrap().player_id;
    let other_pid = f.players.get(2).unwrap().player_id;
    let mut game = f.game();
    let inv = game.player(pid).unwrap().inventory();
    let other = game.player(other_pid).unwrap().inventory();
    let previous = inv.items_with_serials(&game).unwrap();
    inv.add(&mut game, ItemType::MEDKIT).unwrap();
    inv.add(&mut game, ItemType::MEDKIT).unwrap();
    let new_medkits: Vec<_> = inv
        .items_with_serials(&game)
        .unwrap()
        .into_iter()
        .filter(|(serial, item)| {
            item.kind == ItemType::MEDKIT && previous.iter().all(|(old, _)| old != serial)
        })
        .map(|(serial, _)| serial)
        .collect();
    let [keep, drop] = new_medkits[..] else {
        panic!("two fresh medkits")
    };
    assert_eq!(other.drop_by_serial(&mut game, drop), Err(Error::Rejected));
    assert_eq!(inv.drop_by_serial(&mut game, drop), Ok(()));
    assert_eq!(inv.drop_by_serial(&mut game, drop), Err(Error::Rejected));
    let current = inv.items_with_serials(&game).unwrap();
    assert!(current.iter().any(|(serial, _)| *serial == keep));
    assert!(current.iter().all(|(serial, _)| *serial != drop));
    assert!(
        f.session
            .pickup_views(&f.world)
            .iter()
            .any(|item| item.serial == drop)
    );
}

#[test]
fn rust_sdk_retires_exact_custom_item_without_dropping_it() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    let pid = f.players.get(1).unwrap().player_id;
    let mut plugins = Plugins::default();
    plugins.load(&mut f.game(), MedicalInjector).unwrap();
    let inv = f.game().player(pid).unwrap().inventory();
    let before = inv.items_with_serials(&f.game()).unwrap();
    let first = inv.add_custom::<MedicalInjector>(&mut f.game()).unwrap();
    first.set_state(&mut f.game(), "first").unwrap();
    let sibling = inv.add_custom::<MedicalInjector>(&mut f.game()).unwrap();
    sibling.set_state(&mut f.game(), "sibling").unwrap();
    let world_count = f.session.pickup_views(&f.world).len();
    first.destroy(&mut f.game()).unwrap();
    assert_eq!(first.destroy(&mut f.game()), Err(Error::Stale));
    assert_eq!(sibling.state(&f.game()), Ok("sibling"));
    assert_eq!(f.session.pickup_views(&f.world).len(), world_count);

    let held = inv.items_with_serials(&f.game()).unwrap();
    assert_eq!(held.len(), before.len() + 1);
    let sibling_serial = held
        .iter()
        .find(|(serial, _)| before.iter().all(|(old, _)| old != serial))
        .unwrap()
        .0;
    inv.drop_by_serial(&mut f.game(), sibling_serial).unwrap();
    assert!(
        f.session
            .pickup_views(&f.world)
            .iter()
            .any(|item| item.serial == sibling_serial)
    );
    sibling.destroy(&mut f.game()).unwrap();
    assert_eq!(sibling.destroy(&mut f.game()), Err(Error::Stale));
    assert_eq!(f.session.pickup_views(&f.world).len(), world_count);
    plugins.shutdown(&mut f.game());
}

#[test]
fn spectator_join_gets_a_welcome_without_an_inventory_mutation() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    f.session.set_role(
        1,
        sl_game::roles::role::SPECTATOR,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    );
    let mut plugins = Plugins::default();
    plugins.load(&mut f.game(), WelcomePlugin).unwrap();
    let before = f.medkits();
    f.joined();
    assert_eq!(plugins.drain(&mut f.game()), Ok(1));
    f.banner(true, "Welcome!");
    assert_eq!(f.medkits(), before);
    plugins.shutdown(&mut f.game());
}

#[test]
fn sender_command_is_private_and_never_retargets_a_new_life_or_plugin() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    let mut plugins = Plugins::default();
    let run = |f: &mut Fixture| f.command(Sender::Player(1), "rp-status");
    assert_eq!(run(&mut f), "Unknown command!");
    assert!(!plugins.has_pending());
    plugins.load(&mut f.game(), AdminCommands).unwrap();
    assert_eq!(
        f.command(Sender::Console, "rp-status"),
        "Status not queued."
    );
    assert_eq!(
        f.command(Sender::Player(1), "rp-status 2"),
        "Usage: rp-status"
    );
    assert!(!plugins.has_pending());
    assert_eq!(run(&mut f), "Status queued.");
    assert_eq!(f.banner_hits(true, "On duty."), [0, 0], "no eager reply");
    assert_eq!(plugins.drain(&mut f.game()), Ok(1));
    f.banner(true, "On duty.");

    assert_eq!(run(&mut f), "Status queued.");
    let before = f.session.plugin_player_incarnation(1);
    f.set_scientist(1);
    assert_ne!(before, f.session.plugin_player_incarnation(1));
    assert_eq!(plugins.drain(&mut f.game()), Ok(1));
    assert_eq!(f.banner_hits(true, "On duty."), [0, 0], "new life");

    assert_eq!(run(&mut f), "Status queued.");
    let old = f.session.plugin_player_incarnation(1);
    let net = f.players.get(1).unwrap().net_id;
    f.session.on_disconnected(1, Some(net));
    f.players
        .on_disconnected(&mut f.world, &mut f.server, 1, f.now);
    f.server.on_disconnected(1);
    f.server.on_connected(1, f.now);
    f.server.set_ready(1);
    f.players
        .on_add_player(&mut f.world, &mut f.server, 1, f.now)
        .unwrap();
    f.session.on_player_added(1);
    f.set_scientist(1);
    assert_ne!(old, f.session.plugin_player_incarnation(1));
    assert_eq!(plugins.drain(&mut f.game()), Ok(1));
    assert_eq!(f.banner_hits(true, "On duty."), [0, 0], "reused slot");

    assert_eq!(run(&mut f), "Status queued.");
    plugins.unload::<AdminCommands>(&mut f.game()).unwrap();
    plugins.load(&mut f.game(), AdminCommands).unwrap();
    assert_eq!(plugins.drain(&mut f.game()), Ok(0));
    assert_eq!(f.banner_hits(true, "On duty."), [0, 0], "retired plugin");
    assert_eq!(run(&mut f), "Status queued.");
    assert_eq!(plugins.drain(&mut f.game()), Ok(1));
    f.banner(true, "On duty.");
    plugins.shutdown(&mut f.game());
    assert_eq!(run(&mut f), "Unknown command!");
    assert!(!plugins.has_pending());
}

#[test]
fn rust_training_role_example_checks_permission_and_original_life() {
    use sl_admin::permissions::perm::FORCECLASS_WITHOUT_RESTRICTIONS;
    use sl_game::roles::{role, spawn_flags};

    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    let mut plugins = Plugins::default();
    plugins.load(&mut f.game(), AdminCommands).unwrap();
    let command = "rp-training-role";
    let denied = f.command(Sender::Player(1), command);
    assert!(denied.contains("do not have permission"), "{denied}");
    assert_eq!(
        f.command(Sender::Console, command),
        "Training role not queued."
    );
    assert!(!plugins.has_pending());

    let request = |f: &mut Fixture| {
        f.command_with_permissions(Sender::Player(1), command, FORCECLASS_WITHOUT_RESTRICTIONS)
    };
    assert_eq!(request(&mut f), "Training role queued.");
    f.set_scientist(1);
    assert_eq!(plugins.drain(&mut f.game()), Ok(1));
    assert_eq!(f.session.role(1).unwrap().role, role::SCIENTIST);

    assert_eq!(request(&mut f), "Training role queued.");
    assert_eq!(f.session.role(1).unwrap().role, role::SCIENTIST);
    assert_eq!(plugins.drain(&mut f.game()), Ok(1));
    let state = f.session.role(1).unwrap();
    assert_eq!(state.role, role::CLASS_D);
    assert_eq!(
        state.spawn_flags,
        spawn_flags::ASSIGN_INVENTORY | spawn_flags::USE_SPAWNPOINT
    );
    assert_eq!(f.session.role(2).unwrap().role, role::SCIENTIST);
    plugins.shutdown(&mut f.game());
}

#[test]
fn six_rust_plugins_through_gameplay_and_permissions() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    f.step(0.0);
    let mut plugins = Plugins::default();
    f.test_world(&mut plugins);
    let pid = f.players.get(1).unwrap().player_id;
    f.session.set_nickname(1, "Finor".to_owned());
    let p = {
        let mut game = f.game();
        plugins.load(&mut game, WelcomePlugin).unwrap();
        plugins.load(&mut game, DamageModifier).unwrap();
        plugins.load(&mut game, MedicalInjector).unwrap();
        plugins.load(&mut game, Bleeding).unwrap();
        plugins.load(&mut game, AdminCommands).unwrap();
        let p = game.player(pid).unwrap();
        assert_eq!(game.player_named("finor"), Some(p));
        assert_eq!(game.item_type("Medkit"), Some(ItemType::MEDKIT));
        assert_eq!(p.role(&game), Ok(Role::SCIENTIST));
        p
    };
    let before = f.medkits();
    f.joined();
    assert_eq!(f.medkits(), before, "no reentrant inventory mutation");
    assert_eq!(plugins.drain(&mut f.game()), Ok(1));
    assert_eq!(f.medkits(), before + 1);
    f.banner(true, "Welcome!");

    let hp = p.health(&f.game()).unwrap();
    assert_eq!(p.damage(&mut f.game(), 10.0), Ok(false));
    assert_eq!(p.health(&f.game()), Ok(hp - 5.0));
    assert_eq!(p.damage(&mut f.game(), 99.0), Ok(false));
    assert_eq!(p.health(&f.game()), Ok(hp - 5.0));
    plugins.unload::<DamageModifier>(&mut f.game()).unwrap();
    assert_eq!(p.damage(&mut f.game(), 10.0), Ok(false));
    assert_eq!(p.health(&f.game()), Ok(hp - 15.0));

    let denied = f.command(Sender::Player(1), "rp-msg forbidden");
    assert!(denied.contains("do not have permission"), "{denied}");
    assert_eq!(
        f.command(Sender::Console, "rp-notice"),
        "Usage: rp-notice <message>"
    );
    assert_eq!(f.command(Sender::Player(1), "dx-inject"), "Console only.");
    assert_eq!(plugins.drain(&mut f.game()), Ok(0));
    assert_eq!(
        f.command(Sender::Console, "rp-msg Public API"),
        "Notice queued."
    );
    assert_eq!(plugins.drain(&mut f.game()), Ok(1));
    f.banner(false, "Public API");
    plugins.unload::<AdminCommands>(&mut f.game()).unwrap();
    assert_eq!(
        f.command(Sender::Console, "rp-msg Public API"),
        "Unknown command!"
    );

    assert_eq!(f.command(Sender::Console, "dx-inject"), "injector queued");
    assert_eq!(plugins.drain(&mut f.game()), Ok(1));
    let injector = f
        .session
        .inventory_items(1)
        .into_iter()
        .filter(|(s, ty)| {
            *ty == item::MEDKIT
                && f.session.custom_item_type_of(*s).as_deref() == Some("public:injector")
        })
        .collect::<Vec<_>>();
    assert_eq!(injector.len(), 1);
    let serial = injector[0].0;
    p.set_health(&mut f.game(), 10.0).unwrap();
    f.select(1, serial);
    f.use_held(1, serial);
    assert_eq!(f.session.custom_item_type_of(serial), None);
    let baseline = p.health(&f.game()).unwrap();
    assert!(
        (10.0..=93.0).contains(&baseline),
        "native medkit HP {baseline}"
    );
    assert_eq!(
        plugins.drain(&mut f.game()),
        Ok(3),
        "item owner, observer and OnApplied"
    );
    let applied = baseline + 7.0;
    assert_eq!(p.health(&f.game()), Ok(applied));
    f.banner(true, "You are bleeding!");
    let inc = f.session.plugin_player_incarnation(1);
    let stacks = f
        .session
        .custom_effect_generations(1, inc, "public:bleeding");
    assert_eq!(stacks.len(), 1);
    let info = f.session.custom_effect_info(1, inc, stacks[0]).unwrap();
    assert_eq!(
        (info.1, info.2, info.3, info.4.as_str()),
        (2.0, 1.25, 0.0, "bleeding")
    );
    for (dt, loss, count) in [
        (0.25, 0.0, 0),
        (0.26, 10.0, 1),
        (0.51, 20.0, 1),
        (0.28, 20.0, 1),
        (0.5, 20.0, 0),
    ] {
        f.step(dt);
        assert_eq!(plugins.drain(&mut f.game()), Ok(count));
        assert_eq!(
            p.health(&f.game()),
            Ok(applied - loss),
            "simulation time {}",
            f.now
        );
    }
    assert_eq!(p.effects().has::<Bleeding>(&f.game()), Ok(false));
    f.banner(true, "Bleeding stopped.");
    assert_eq!(plugins.callback_failures(), 0);
    plugins.shutdown(&mut f.game());
    println!("SLFORGE_DX_RUST_PLUGINS_VERIFIED=6");
}

#[test]
fn rust_role_assignment_preserves_native_flags_and_rejects_stale_players() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    let pid = f.players.get(1).unwrap().player_id;
    let net = f.players.get(1).unwrap().net_id;
    let player = f.game().player(pid).unwrap();
    player
        .inventory()
        .add(&mut f.game(), ItemType::RADIO)
        .unwrap();
    let carried = f.session.inventory_items(1);
    let events = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let record = events.clone();
    let _subscription = f
        .server
        .plugin_events()
        .subscribe::<sl_plugin_api::RoleChangeCompleted>(move |event| {
            if event.connection_id == 1 {
                record
                    .lock()
                    .unwrap()
                    .push((event.new_role, event.spawn_flags));
            }
        })
        .unwrap();
    let owner_flags = |f: &mut Fixture, net, role| {
        let mut flags = Vec::new();
        f.server.flush(f.now);
        while let Some(tx) = f.server.poll_transmit() {
            if tx.conn != 1 {
                continue;
            }
            for message in unbatch(&tx.data).unwrap().1 {
                let (id, payload) = mirror_proto::unpack(message).unwrap();
                if id == mirror_proto::message_id(sl_game::roles::ROLE_SYNC_INFO) {
                    let mut r = mirror_proto::NetworkReader::new(payload);
                    if r.read_u32().unwrap() == net && r.read_i8().unwrap() == role {
                        flags.push(r.read_u8().unwrap());
                    }
                }
            }
        }
        flags
    };
    let _ = owner_flags(&mut f, net, RoleTypeId::CLASS_D.id());
    assert_eq!(
        player.set_role(
            &mut f.game(),
            RoleTypeId::from_id(i8::MAX),
            RoleSpawnFlags::ALL
        ),
        Err(Error::Rejected)
    );
    assert_eq!(
        player.role(&f.game()).unwrap().type_id(),
        RoleTypeId::SCIENTIST
    );
    assert!(events.lock().unwrap().is_empty());
    assert_eq!(f.session.inventory_items(1), carried);

    for (role, flags, expected) in [
        (RoleTypeId::CLASS_D, RoleSpawnFlags::NONE, 0),
        (
            RoleTypeId::SCIENTIST,
            RoleSpawnFlags::ASSIGN_INVENTORY | RoleSpawnFlags::SHOW_INTRO_SCREEN,
            5,
        ),
        (RoleTypeId::CLASS_D, RoleSpawnFlags::ALL, 255),
    ] {
        let current = f.game().player(pid).unwrap();
        current.set_role(&mut f.game(), role, flags).unwrap();
        assert_eq!(current.role(&f.game()), Err(Error::Stale));
        assert_eq!(
            f.game()
                .player(pid)
                .unwrap()
                .role(&f.game())
                .unwrap()
                .type_id(),
            role
        );
        assert_eq!(
            events.lock().unwrap().drain(..).collect::<Vec<_>>(),
            [(role.id(), expected)]
        );
        assert_eq!(owner_flags(&mut f, net, role.id()), [expected]);
        if expected == 0 {
            assert_eq!(f.session.inventory_items(1), carried);
        } else {
            assert_ne!(f.session.inventory_items(1), carried);
        }
    }

    let before_disconnect = f.game().player(pid).unwrap();
    f.session.on_disconnected(1, Some(net));
    f.players
        .on_disconnected(&mut f.world, &mut f.server, 1, f.now);
    f.server.on_disconnected(1);
    f.server.on_connected(1, f.now);
    f.server.set_ready(1);
    f.players
        .on_add_player(&mut f.world, &mut f.server, 1, f.now)
        .unwrap();
    f.session.on_player_added(1);
    f.set_scientist(1);
    events.lock().unwrap().clear();
    let replacement_pid = f.players.get(1).unwrap().player_id;
    let replacement = f.game().player(replacement_pid).unwrap();
    assert_eq!(
        before_disconnect.set_role(&mut f.game(), RoleTypeId::CLASS_D, RoleSpawnFlags::ALL),
        Err(Error::Stale)
    );
    assert_eq!(
        replacement.role(&f.game()).unwrap().type_id(),
        RoleTypeId::SCIENTIST
    );
    assert!(events.lock().unwrap().is_empty());
    replacement
        .set_role(&mut f.game(), RoleTypeId::CLASS_D, RoleSpawnFlags::NONE)
        .unwrap();
    assert_eq!(
        events.lock().unwrap().as_slice(),
        [(RoleTypeId::CLASS_D.id(), 0)]
    );
}

#[test]
fn rust_player_current_room_uses_authoritative_position_and_life() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    let mut a = f.facility.rooms[0].clone();
    a.position = [0.0, 0.0, 0.0];
    a.not_aligned_with_grid = false;
    a.additional_preculling_points.clear();
    let mut b = a.clone();
    b.position = [30.0, 0.0, 0.0];
    f.session
        .set_rooms(sl_game::zones::Rooms::new(&sl_mapgen::Facility {
            rooms: vec![a, b],
            ..Default::default()
        }));
    let pid = f.players.get(1).unwrap().player_id;
    let p = f.game().player(pid).unwrap();
    let rooms = f.game().rooms().collect::<Vec<_>>();
    for (pos, expected) in [
        ([0.0, 0.0, 0.0], Some(rooms[0])),
        ([30.0, 0.0, 0.0], Some(rooms[1])),
        ([3000.0, 300.0, 3000.0], None),
    ] {
        p.teleport(&mut f.game(), pos).unwrap();
        assert_eq!(p.current_room(&f.game()), Ok(expected));
    }
    f.set_scientist(1);
    assert_eq!(p.current_room(&f.game()), Err(Error::Stale));
    let fresh = f.game().player(pid).unwrap();
    fresh.teleport(&mut f.game(), [30.0, 0.0, 0.0]).unwrap();
    assert_eq!(fresh.current_room(&f.game()), Ok(Some(rooms[1])));
}

#[test]
fn rust_firearm_ads_reports_only_committed_held_weapon_edges() {
    use sl_game::firearms::{FirearmTemplates, write_autosync};
    use std::sync::{Arc, Mutex};

    struct Probe(Arc<Mutex<Vec<FirearmAdsChanged>>>);
    impl Plugin for Probe {
        const ID: &'static str = "ads-outcome-probe";

        fn register(&self, cx: &mut Registration<'_>) -> Result {
            let events = self.0.clone();
            cx.on_firearm_ads_changed(move |_game, value| {
                events.lock().unwrap().push(value);
                Ok(())
            })
        }
    }

    let mut f = fixture().expect("required PB1 firearm fixtures");
    let source = super::fixture_data_root().join("world/items.json");
    let templates = FirearmTemplates::parse(&std::fs::read_to_string(source).unwrap()).unwrap();
    let kind = item::GUN_FSP9;
    let ads = templates
        .get(kind)
        .unwrap()
        .inaccuracy_tmpl
        .ads_sync_id
        .unwrap();
    let inventory = f.session.inventories_mut().unwrap();
    let serial = inventory
        .give(1, kind, 1, &f.players, &mut f.world, &mut f.server, f.now)
        .unwrap();
    inventory
        .select_serial(1, serial, &f.players, &mut f.world)
        .unwrap();
    let cmd = |flag: u8| {
        let mut writer = mirror_proto::NetworkWriter::new();
        write_autosync(&mut writer, serial, kind, &[ads, flag]);
        writer.into_bytes()
    };
    let events = Arc::new(Mutex::new(Vec::new()));
    let mut plugins = Plugins::default();
    plugins.load(&mut f.game(), Probe(events.clone())).unwrap();

    let _ = f.session.on_autosync(2, &cmd(1), f.now);
    assert!(!f.session.on_autosync(1, &cmd(2), f.now));
    f.step(0.01);
    assert!(
        !plugins.has_pending(),
        "foreign and malformed input are not commits"
    );

    assert!(f.session.on_autosync(1, &cmd(1), f.now));
    assert!(!plugins.has_pending(), "input is not a transition");
    f.step(0.01);
    assert!(
        !plugins.has_pending(),
        "mid-draw aim input is still uncommitted"
    );
    f.steps(2.0);
    assert_eq!(plugins.drain(&mut f.game()), Ok(1));

    assert!(f.session.on_autosync(1, &cmd(1), f.now));
    f.step(0.1);
    assert_eq!(plugins.drain(&mut f.game()), Ok(0), "unchanged aim input");
    assert!(f.session.on_autosync(1, &cmd(0), f.now));
    f.step(0.1);
    assert_eq!(plugins.drain(&mut f.game()), Ok(1));

    let row = events.lock().unwrap();
    assert_eq!(row.len(), 2);
    assert!(row[0].aimed && !row[1].aimed);
    assert!(row.iter().all(|e| e.connection_id == 1
        && e.net_id == f.players.get(1).unwrap().net_id
        && e.player_id == f.players.get(1).unwrap().player_id
        && e.player_incarnation == f.session.plugin_player_incarnation(1)
        && e.serial == serial
        && e.item_type == kind));
    drop(row);

    assert!(f.session.on_autosync(1, &cmd(1), f.now));
    f.step(0.1);
    assert_eq!(plugins.drain(&mut f.game()), Ok(1));
    let _ = f
        .session
        .inventories_mut()
        .unwrap()
        .select_serial(1, 0, &f.players, &mut f.world);
    assert!(f.session.inventories().unwrap().current(1).is_none());
    f.step(0.1);
    assert_eq!(
        plugins.drain(&mut f.game()),
        Ok(0),
        "holster reset is not an aim edge"
    );
    plugins.shutdown(&mut f.game());
}

#[test]
fn lifecycle_rejects_stale_handles_and_queued_work() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    f.step(0.0);
    let mut plugins = Plugins::default();
    let pid = f.players.get(1).unwrap().player_id;
    let p = f.game().player(pid).unwrap();
    plugins.load(&mut f.game(), WelcomePlugin).unwrap();
    let before = f.medkits();
    f.joined();
    plugins.unload::<WelcomePlugin>(&mut f.game()).unwrap();
    plugins.load(&mut f.game(), WelcomePlugin).unwrap();
    assert_eq!(plugins.drain(&mut f.game()), Ok(0));
    assert_eq!(f.medkits(), before, "no old queued work after reload");

    plugins.load(&mut f.game(), MedicalInjector).unwrap();
    let a = p
        .inventory()
        .add_custom::<MedicalInjector>(&mut f.game())
        .unwrap();
    let other = f.players.get(2).unwrap().player_id;
    let second = f.game().player(other).unwrap();
    let b = second
        .inventory()
        .add_custom::<MedicalInjector>(&mut f.game())
        .unwrap();
    a.set_state(&mut f.game(), "dose:3").unwrap();
    b.set_state(&mut f.game(), "dose:4").unwrap();
    assert_eq!(a.state(&f.game()), Ok("dose:3"));
    assert_eq!(b.state(&f.game()), Ok("dose:4"));
    plugins.unload::<MedicalInjector>(&mut f.game()).unwrap();
    assert_eq!(a.state(&f.game()), Err(Error::Stale));
    assert_eq!(b.state(&f.game()), Err(Error::Stale));

    plugins.load(&mut f.game(), Bleeding).unwrap();
    let effect = p
        .effects()
        .apply::<Bleeding>(&mut f.game(), 2.0, 2.0)
        .unwrap();
    assert_eq!(plugins.drain(&mut f.game()), Ok(1));
    assert_eq!(effect.state(&f.game()), Ok("bleeding"));
    let hp = p.health(&f.game()).unwrap();
    f.step(0.55);
    effect.remove(&mut f.game()).unwrap();
    plugins.drain(&mut f.game()).unwrap();
    assert_eq!(p.health(&f.game()), Ok(hp), "manually removed queued tick");
    assert_eq!(effect.refresh(&mut f.game(), 1.0, 1.0), Err(Error::Stale));
    let last = p
        .effects()
        .apply::<Bleeding>(&mut f.game(), 0.5, 1.0)
        .unwrap();
    plugins.drain(&mut f.game()).unwrap();
    f.step(0.5);
    plugins.drain(&mut f.game()).unwrap();
    assert_eq!(p.health(&f.game()), Ok(hp - 5.0), "expiry tick once");
    assert_eq!(last.state(&f.game()), Err(Error::Stale));
    f.set_scientist(1);
    assert_eq!(p.heal(&mut f.game(), 1.0), Err(Error::Stale));
    plugins.shutdown(&mut f.game());
}

#[test]
fn rust_effect_extend_preserves_stack_identity_rate_state_and_tick_cadence() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    f.step(0.0);
    let mut plugins = Plugins::default();
    plugins.load(&mut f.game(), Bleeding).unwrap();
    let pid = f.players.get(1).unwrap().player_id;
    let p = f.game().player(pid).unwrap();
    p.set_health(&mut f.game(), 50.0).unwrap();
    let first = p
        .effects()
        .apply::<Bleeding>(&mut f.game(), 0.75, 2.0)
        .unwrap();
    let second = p
        .effects()
        .apply::<Bleeding>(&mut f.game(), 0.75, 1.0)
        .unwrap();
    assert_eq!(plugins.drain(&mut f.game()), Ok(2));
    first.set_state(&mut f.game(), "first").unwrap();
    second.set_state(&mut f.game(), "second").unwrap();
    let incarnation = f.session.plugin_player_incarnation(1);
    let ids = f
        .session
        .custom_effect_generations(1, incarnation, "public:bleeding");
    assert_eq!(ids.len(), 2);

    // Nonzero native healing rate exercises the existing compatibility parameter
    // also available through ABI22; the public Rust helper must preserve it.
    assert!(
        f.session
            .update_custom_effect_params(1, incarnation, ids[0], 2.0, 0.75, 4.0)
    );
    f.step(0.25);
    for invalid in [0.0, -0.5, f32::NAN, f32::INFINITY] {
        assert_eq!(first.extend(&mut f.game(), invalid), Err(Error::Invalid));
    }
    assert_eq!(first.extend(&mut f.game(), 3600.0), Err(Error::Rejected));
    assert_eq!(first.extend(&mut f.game(), 0.5), Ok(()));
    let live = |f: &Fixture, idx: usize| {
        let (_, intensity, remaining, rate, state) = f
            .session
            .custom_effect_info(1, incarnation, ids[idx])
            .unwrap();
        (intensity, remaining, rate, state)
    };
    assert_eq!(live(&f, 0), (2.0, 1.0, 4.0, "first".into()));
    assert_eq!(live(&f, 1), (1.0, 0.5, 0.0, "second".into()));

    f.step(0.25); // Original first tick: 2 HP accrued + both existing damage callbacks.
    assert_eq!(plugins.drain(&mut f.game()), Ok(2));
    assert_eq!(p.health(&f.game()), Ok(37.0));
    f.step(0.25); // The unextended sibling expires at its own deadline.
    assert_eq!(plugins.drain(&mut f.game()), Ok(1));
    assert_eq!(second.extend(&mut f.game(), 1.0), Err(Error::Stale));
    assert_eq!(first.state(&f.game()), Ok("first"));
    f.step(0.25); // The remaining stack keeps its second tick (and native rate).
    assert_eq!(plugins.drain(&mut f.game()), Ok(1));
    assert_eq!(p.health(&f.game()), Ok(29.0));
    f.set_scientist(1);
    assert_eq!(first.extend(&mut f.game(), 1.0), Err(Error::Stale));
    plugins.shutdown(&mut f.game());
}

#[test]
fn delayed_drain_preserves_only_ticks_from_a_started_expired_stack() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    f.step(0.0);
    let mut plugins = Plugins::default();
    plugins.load(&mut f.game(), Bleeding).unwrap();
    let pid = f.players.get(1).unwrap().player_id;
    let p = f.game().player(pid).unwrap();
    let hp = p.health(&f.game()).unwrap();

    p.effects()
        .apply::<Bleeding>(&mut f.game(), 1.25, 2.0)
        .unwrap();
    assert!(plugins.has_pending());
    plugins.drain(&mut f.game()).unwrap();
    assert!(!plugins.has_pending());
    f.step(0.51);
    f.step(0.79);
    assert_eq!(p.health(&f.game()), Ok(hp));
    assert_eq!(plugins.drain(&mut f.game()), Ok(3));
    assert_eq!(p.health(&f.game()), Ok(hp - 20.0), "both buffered ticks");
    assert!(!plugins.has_pending());

    // Neither the expired stack's startup nor a tick can attach to a
    // replacement stack when startup never reached an owner boundary.
    p.effects()
        .apply::<Bleeding>(&mut f.game(), 0.5, 2.0)
        .unwrap();
    f.step(0.51);
    let replacement = p
        .effects()
        .apply::<Bleeding>(&mut f.game(), 2.0, 3.0)
        .unwrap();
    plugins.drain(&mut f.game()).unwrap();
    assert_eq!(p.health(&f.game()), Ok(hp - 20.0));
    assert_eq!(replacement.state(&f.game()), Ok("bleeding"));
    plugins.shutdown(&mut f.game());
    assert!(!plugins.has_pending());
}

struct StartProbe;

impl Plugin for StartProbe {
    const ID: &'static str = "start-probe";
    fn register(&self, cx: &mut Registration<'_>) -> Result {
        cx.custom_effect::<Self>()
    }
}

impl CustomEffect for StartProbe {
    const ID: &'static str = "test:start";
    const TICK_SECONDS: f32 = 0.5;

    fn on_applied(game: &mut Game<'_>, ev: EffectEvent) -> Result {
        match ev.effect.state(game)? {
            "error" => Err(Error::Rejected),
            "panic" => panic!("deliberate startup failure"),
            _ => Ok(()),
        }
    }

    fn on_tick(_: &mut Game<'_>, _: EffectEvent) -> Result {
        Err(Error::Conflict) // No tick should reach this probe.
    }

    fn on_removed(game: &mut Game<'_>, ev: EffectRemoved) -> Result {
        if ev.cause != Removal::RoleChanged || ev.effect.state(game) != Err(Error::Stale) {
            return Err(Error::Conflict);
        }
        // The successful activation retains its original owner identity,
        // never the new life now occupying the same player slot.
        ev.player.heal(game, 1.0)
    }
}

#[test]
fn failed_starts_get_no_callbacks_and_role_removal_keeps_its_original_owner() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    f.step(0.0);
    let mut plugins = Plugins::default();
    plugins.load(&mut f.game(), StartProbe).unwrap();
    let pid = f.players.get(1).unwrap().player_id;
    let player = f.game().player(pid).unwrap();
    for (state, expected) in [("error", Error::Rejected), ("panic", Error::Panicked)] {
        player
            .effects()
            .apply_with_state::<StartProbe>(&mut f.game(), 0.5, 1.0, state)
            .unwrap();
        assert_eq!(plugins.drain(&mut f.game()), Err(expected));
        f.step(0.51);
        assert_eq!(
            plugins.drain(&mut f.game()),
            Ok(2),
            "tick/removal ignored after {state}"
        );
    }
    player
        .effects()
        .apply::<StartProbe>(&mut f.game(), 1.25, 1.0)
        .unwrap();
    assert_eq!(plugins.drain(&mut f.game()), Ok(1));
    f.set_scientist(1);
    assert!(!player.is_current(&f.game()));
    assert_eq!(plugins.drain(&mut f.game()), Err(Error::Stale));
    plugins.shutdown(&mut f.game());
}

struct AliasProbe;
impl Plugin for AliasProbe {
    const ID: &'static str = "alias-probe";
    fn register(&self, cx: &mut Registration<'_>) -> Result {
        assert_eq!(
            cx.command("rp-trial", &["!bad"], "", |_| Ok("unexpected".into())),
            Err(Error::Invalid)
        );
        assert_eq!(
            cx.command("rp-trial", &["RP-TRIAL"], "", |_| Ok("unexpected".into())),
            Err(Error::Conflict)
        );
        cx.command("rp-trial", &["rp-correct"], "", |_| Ok("ok".into()))
    }
}

#[test]
fn rejected_aliases_do_not_reserve_the_command_or_leak_callbacks() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    let mut plugins = Plugins::default();
    plugins.load(&mut f.game(), AliasProbe).unwrap();
    assert_eq!(f.command(Sender::Console, "rp-trial"), "ok");
    assert_eq!(f.command(Sender::Console, "RP-CORRECT"), "ok");
    plugins.shutdown(&mut f.game());
    assert_eq!(f.command(Sender::Console, "rp-trial"), "Unknown command!");
}

type DamageObservations = std::sync::Arc<std::sync::Mutex<Vec<(Player, Role, f32, bool)>>>;
struct DamageGuard(DamageObservations);

impl Plugin for DamageGuard {
    const ID: &'static str = "damage-guard";
    fn register(&self, cx: &mut Registration<'_>) -> Result {
        cx.on_hurting(|ev| {
            let original = ev.damage();
            for invalid in [
                f32::NAN,
                f32::INFINITY,
                f32::NEG_INFINITY,
                -1.0,
                sl_plugin_api::MAX_PLUGIN_DAMAGE + 1.0,
            ] {
                assert_eq!(ev.set_damage(invalid), Err(Error::Invalid));
                assert_eq!(ev.damage(), original);
            }
            if original >= 0. {
                ev.set_damage(sl_plugin_api::MAX_PLUGIN_DAMAGE)?;
                ev.set_damage(0.)?;
            }
            ev.cancel();
            Ok(())
        })?;
        let seen = self.0.clone();
        cx.on_hurting(move |ev| {
            seen.lock()
                .unwrap()
                .push((ev.player, ev.role, ev.damage(), ev.is_cancelled()));
            Ok(())
        })
    }
}

#[test]
fn damage_hook_preserves_live_snapshots_bounds_sentinel_and_sticky_cancellation() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    let pid = f.players.get(1).unwrap().player_id;
    let seen = std::sync::Arc::default();
    let mut plugins = Plugins::default();
    plugins
        .load(&mut f.game(), DamageGuard(std::sync::Arc::clone(&seen)))
        .unwrap();
    let player = f.game().player(pid).unwrap();
    let hp = player.health(&f.game()).unwrap();
    assert_eq!(player.damage(&mut f.game(), 14.), Ok(false));
    assert_eq!(player.health(&f.game()), Ok(hp));
    let _ = f.session.deal_damage(
        1,
        sl_game::damage::DamageHandler::universal(
            sl_game::damage::KILL,
            sl_game::damage::translation::UNKNOWN,
        ),
        None,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
    );
    assert_eq!(player.health(&f.game()), Ok(hp));
    assert_eq!(
        *seen.lock().unwrap(),
        [
            (player, Role::SCIENTIST, 0., true),
            (player, Role::SCIENTIST, sl_game::damage::KILL, true)
        ]
    );
    assert_eq!(plugins.callback_failures(), 0);
    plugins.shutdown(&mut f.game());
    assert!(
        !f.server
            .plugin_events()
            .has_handlers::<sl_plugin_api::BeforeDamage>()
    );
    assert_eq!(player.damage(&mut f.game(), 14.), Ok(false));
    assert_eq!(player.health(&f.game()), Ok(hp - 14.));
}

struct Faulty;
impl Plugin for Faulty {
    const ID: &'static str = "faulty";
    fn register(&self, cx: &mut Registration<'_>) -> Result {
        cx.on_hurting(|ev| {
            ev.cancel();
            ev.set_damage(1.0)?;
            Err(Error::Rejected)
        })?;
        cx.on_hurting(|ev| {
            ev.set_damage(2.0)?;
            panic!("intentional callback failure");
        })
    }
}

struct InvalidLoad;
impl Plugin for InvalidLoad {
    const ID: &'static str = "rollback";
    fn register(&self, cx: &mut Registration<'_>) -> Result {
        cx.custom_item::<MedicalInjector>()?;
        cx.custom_effect::<Bleeding>()?;
        Err(Error::Rejected)
    }
}

#[test]
fn invalid_plugin_rolls_back_and_bad_handlers_do_not_commit_partial_edits() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    let mut plugins = Plugins::default();
    let pid = f.players.get(1).unwrap().player_id;
    let mut game = f.game();
    assert_eq!(plugins.load(&mut game, InvalidLoad), Err(Error::Rejected));
    plugins.load(&mut game, MedicalInjector).unwrap();
    plugins.load(&mut game, Bleeding).unwrap();
    plugins.load(&mut game, Faulty).unwrap();
    plugins.load(&mut game, DamageModifier).unwrap();
    let p = game.player(pid).unwrap();
    let hp = p.health(&game).unwrap();
    p.damage(&mut game, 10.0).unwrap();
    assert_eq!(p.health(&game), Ok(hp - 5.0));
    assert_eq!(plugins.callback_failures(), 2);
    plugins.shutdown(&mut game);
}
