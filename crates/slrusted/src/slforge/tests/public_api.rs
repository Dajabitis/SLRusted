//! Six publicly authored C# examples, one real CLR, real gameplay and no network sockets.
//! Unlike the standalone SDK tests, no ABI callbacks or game objects are mocked here.
use super::*;
use mirror_proto::{Message, function_hash, unbatch};
use sl_game::admin::{self, Ctx, HandlerKind, Handlers, Requests, Sender, ServerInfo, ServerRoles};
use sl_game::auth::{AuthSettings, Authentication};
use sl_game::inventory::{Inventories, ItemData, item};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::roles::role;
use sl_game::spawnpoints::{HumanRoleData, RoleSpawnpoints};
use sl_mapgen::{MapGenData, MapGenerator};
use sl_net::ConnectionId;

const PLAYER: ConnectionId = 1;
const INJECTOR: &str = "public:injector";
const BLEEDING: &str = "public:bleeding";

struct Harness {
    runtime: Runtime,
    schema: Arc<sl_proto::Schema>,
    root: PathBuf,
    session: Session,
    world: World,
    server: MirrorServer,
    players: Players,
    doors: Doors,
    ready: [(ConnectionId, String); 1],
    now: f64,
}

#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod before_damage_optin;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod greenfield_healed_boot;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod nextgen_native_on;

#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod admin_toy_interacted_named_fixture;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod audio_log_named_fixture;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod before_custom_effect_boot;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod before_role_change_boot;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod cassie_queue_named_fixture;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod cassie_radio_installed_case;
mod command_queue_fixture;
mod command_system_fixture;
mod connection_closed_named_boot;
mod connection_opened_named_boot;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod connection_opening_boot;
mod cosmetic_fixture;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod custom_effect_post_boot;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod custom_effect_tick_named_oracle;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod decontamination_named_fixture;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod drop_boot;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod escape_reclaim_boot;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod facility_prop_installed_case;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod firearm_fire_named_fixture;
#[cfg(feature = "greenfield-game-interop")]
mod greenfield_view_fixture;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod handcuff_post_boot;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod intercom_post_boot;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod inventory_state_post_boot;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod item_lifecycle_post_boot;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod item_use_completed_boot;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod jailbird_named_fixture;
mod landline_named_fixture;
mod light_fixture;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod map_reads_fixture;
mod marker_fixture;
mod medical_pulse_fixture;
mod medkit_refill_fixture;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod microhid_named_fixture;
mod nvd_ads_fixture;
mod outcome_event_fixture;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod owner_work_phase;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod pickup_boot;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod player_transitions_boot;
mod player_view_fixture;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod pocket_post_boot;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod radio_toggled_named_fixture;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod round_observations_boot;
mod scene_fixture;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod scoped_game_reads_fixture;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod scp049_resurrection_named_fixture;
mod scp914_outcome_fixture;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod scp914_outcome_named_boot;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod scp914_post_boot;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod session_observations_boot;
mod spectating_named_fixture;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod stock_effect_named_boot;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod tesla_shocked_named_fixture;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod throw_grenade_named_fixture;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod voice_observations_named_fixture;
mod waiting_for_players_fixture;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod warhead_post_boot;
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod wave_spawned_named_fixture;

mod player_outcome_post_boot;

impl Harness {
    fn new() -> Self {
        let (mut f, original) = Self::with_map();
        f.drain();
        assert_eq!(f.read("world-interaction/world.txt").trim(), "verified");
        let pickups = f.session.pickup_views(&f.world);
        assert_eq!(pickups.len(), 1, "temporary pickup not retired");
        assert_eq!(pickups[0].net_id, original, "original pickup replaced");
        assert!(!f.doors.ra_doors(&f.world).is_empty());
        f
    }

    fn with_map() -> (Self, u32) {
        Self::with_map_options(false)
    }

    fn with_map_options(toys: bool) -> (Self, u32) {
        Self::with_game_config(toys, Default::default())
    }

    fn with_game_config(
        toys: bool,
        mut session_config: sl_game::session::SessionConfig,
    ) -> (Self, u32) {
        session_config.late_join_time = 60.0;
        let data = std::env::var_os("SLRUSTED_TEST_DATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"));
        let schema = Arc::new(sl_proto::Schema::load(&data.join("schema/schema.json")).unwrap());
        let templates =
            sl_proto::Templates::load(&schema, &data.join("world/identities.json")).unwrap();
        let facility =
            MapGenerator::new(&MapGenData::load(data.join("world/mapgen.json")).unwrap())
                .unwrap()
                .generate(12345);
        let roles: Vec<HumanRoleData> =
            serde_json::from_slice(&std::fs::read(data.join("world/roles.json")).unwrap()).unwrap();
        let item_text = std::fs::read_to_string(data.join("world/items.json")).unwrap();
        let items = ItemData::parse(&item_text).unwrap();
        let items_json: serde_json::Value = serde_json::from_str(&item_text).unwrap();
        let medkit_asset = items_json["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["item_type"].as_i64() == Some(i64::from(item::MEDKIT)))
            .unwrap()["pickup"]["asset_id"]
            .as_u64()
            .unwrap() as u32;

        let mut world = World::new();
        let mut server = MirrorServer::new(Default::default());
        let mut doors = Doors::new(schema.clone());
        let factory =
            PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap();
        let mut players = Players::new(factory, "offline".into());
        players.spawn_host(&mut world, &mut server, 0.0).unwrap();
        let mut session = Session::new(
            session_config,
            schema.clone(),
            RoleSpawnpoints::new(&roles, &facility, &mut rand::thread_rng()),
            Default::default(),
            None,
            20,
        );
        session.set_rooms(sl_game::zones::Rooms::new(&facility));
        session.set_inventories(Inventories::new(items));
        if toys {
            let (loaded, missing) = session.set_admin_toy_templates(&templates, Some(0));
            assert!(loaded > 0, "required toy templates missing: {missing:?}");
            session.set_physics(
                sl_physics::PhysicsWorld::new(
                    sl_physics::Layers {
                        names: vec!["Default".to_owned()],
                        collision_matrix: vec![1],
                    },
                    Vec::new(),
                    Vec::new(),
                ),
                &world,
            );
        }
        session.add_pickup_template(
            item::MEDKIT,
            templates.prefabs[&medkit_asset].clone(),
            Some(1.0),
        );
        // Real room, registered door and pickup. A vacuous empty Map.* must not pass.
        let position = session.room_position(0).expect("first room");
        let rotation = [0.0, 0.0, 0.0, 1.0];
        let door = templates
            .nested
            .values()
            .find(|t| {
                t.behaviours
                    .iter()
                    .any(|b| b.door.as_ref().is_some_and(|d| d.damageable))
            })
            .expect("door template");
        let door_id = world.spawn(&mut server, sl_game::objects::instantiate(door), None, 0.0);
        doors.add(door_id, door, position, rotation);
        doors.set_room(door_id, 0);
        let original = session
            .plugin_spawn_pickup(
                item::MEDKIT,
                position,
                rotation,
                &mut world,
                &mut server,
                0.0,
            )
            .expect("original pickup");

        let root =
            PathBuf::from(std::env::var_os("SLFORGE_PUBLIC_API_FIXTURE").expect("fixture root"));
        let scope = ManagedScope {
            plugins: root.join("plugins"),
            dependencies: vec![],
            configs: root.join("configs"),
            data: root.join("data"),
            embedded_root: None,
        };
        let settings = SlForgeSettings {
            dotnet_root: None,
            enabled: true,
            mode: Default::default(),
            host: std::env::var_os("SLFORGE_GAMEPLAY_HOST")
                .expect("managed host")
                .into(),
            nethost: std::env::var_os("SLFORGE_NETHOST").expect("nethost").into(),
            plugins: scope.plugins.clone(),
        };
        let runtime = Runtime::start(&settings, vec![scope], &mut server).expect("managed runtime");
        let f = Self {
            runtime,
            schema,
            root,
            session,
            world,
            server,
            players,
            doors,
            ready: [(PLAYER, "ID_Offline_1".into())],
            now: 0.0,
        };
        (f, original)
    }

    fn read(&self, relative: &str) -> String {
        std::fs::read_to_string(self.root.join("data").join(relative))
            .unwrap_or_else(|e| panic!("missing evidence {relative}: {e}"))
    }

    fn host(&mut self, command: &str) {
        assert!(
            self.runtime.command_with_game_api(
                command,
                &mut self.session,
                &mut self.world,
                &mut self.doors,
                &mut self.server,
                &self.players,
                self.now,
            ),
            "unclaimed host command: {command}"
        );
    }

    fn drain(&mut self) {
        // The production drain is time- and count-limited; never depend on one batch.
        for _ in 0..32 {
            self.host("slforge drain");
            if !self.runtime.has_pending_work() {
                return;
            }
        }
        panic!("managed queue did not converge");
    }

    fn tick(&mut self, dt: f64) {
        self.now += dt;
        self.session.update(
            &self.players,
            &mut self.world,
            &mut self.server,
            &self.ready,
            self.now,
        );
    }

    fn health(&self) -> f32 {
        self.session.health(PLAYER).expect("live scientist").health
    }

    fn damage(&mut self, amount: f32) {
        assert_eq!(
            self.session.plugin_damage(
                PLAYER,
                amount,
                None,
                0,
                &self.players,
                &mut self.world,
                &mut self.server,
                self.now,
            ),
            Some(false)
        );
    }

    fn assert_banner(&mut self, targeted: bool, text: &str) {
        let signature = if targeted {
            "System.Void Broadcast::TargetAddElement(Mirror.NetworkConnection,System.String,System.UInt16,Broadcast/BroadcastFlags)"
        } else {
            "System.Void Broadcast::RpcAddElement(System.String,System.UInt16,Broadcast/BroadcastFlags)"
        };
        let expected = admin::broadcast::element_payload(text, 5, admin::broadcast::flags::NORMAL);
        let host_id = self.players.host().unwrap().net_id;
        self.server.flush(self.now);
        let mut matches = 0;
        while let Some(t) = self.server.poll_transmit() {
            if t.conn != PLAYER {
                continue;
            }
            for message in unbatch(&t.data).unwrap().1 {
                if let Ok(Some(Message::Rpc(call))) = Message::decode(message)
                    && call.net_id == host_id
                    && call.function_hash == function_hash(signature)
                    && call.payload == expected
                {
                    matches += 1;
                }
            }
        }
        assert_eq!(
            matches, 1,
            "expected exactly one {text:?} broadcast to player 1"
        );
    }

    fn connect(&mut self) -> sl_plugin_api::PlayerJoined {
        self.connect_at(PLAYER)
    }

    fn connect_at(&mut self, conn: ConnectionId) -> sl_plugin_api::PlayerJoined {
        self.server.on_connected(conn, self.now);
        let handle = self
            .players
            .on_add_player(&mut self.world, &mut self.server, conn, self.now)
            .unwrap()
            .expect("new player");
        self.session.on_player_added(conn);
        self.runtime.note_player_added(conn);
        // Same order as the server's offline AddPlayer path.
        let _ = self.session.on_ready_client(
            conn,
            &self.players,
            &mut self.world,
            &mut self.server,
            self.now,
        );
        sl_plugin_api::PlayerJoined {
            connection_id: conn,
            net_id: handle.net_id,
            player_id: handle.player_id,
            player_incarnation: self.session.plugin_player_incarnation(conn),
        }
    }

    fn join(&mut self) {
        let medkits = |s: &Session| {
            s.inventory_items(PLAYER)
                .iter()
                .filter(|(_, ty)| *ty == item::MEDKIT)
                .count()
        };
        // A lobby connection has no playable role yet. It should still be
        // welcomed and must not be handed an item until it can carry one.
        let mut lobby = self.connect();
        assert!(!self.session.role(PLAYER).unwrap().is_alive());
        self.server.plugin_events().dispatch(&mut lobby);
        self.drain();
        self.assert_banner(true, "Welcome!");
        assert_eq!(medkits(&self.session), 0);
        self.tick(0.0);
        assert!(self.session.force_start(&mut self.world, self.now));
        self.tick(1.0);

        // A late join on the same connection gets a fresh incarnation. An
        // old event still waiting for the safe phase must not target it.
        assert_eq!(
            self.command(Sender::Player(PLAYER), "rp-status"),
            "Status queued."
        );
        self.session.on_disconnected(PLAYER, Some(lobby.net_id));
        self.players
            .on_disconnected(&mut self.world, &mut self.server, PLAYER, self.now);
        self.server.on_disconnected(PLAYER);
        self.runtime.note_player_removed(PLAYER);
        let mut live = self.connect();
        assert_ne!(lobby.player_incarnation, live.player_incarnation);
        assert!(self.session.role(PLAYER).unwrap().is_alive());
        let before = medkits(&self.session);
        self.server.plugin_events().dispatch(&mut lobby);
        self.server.plugin_events().dispatch(&mut live);
        assert_eq!(medkits(&self.session), before, "mutated during bus borrow");
        self.drain();
        assert_eq!(medkits(&self.session), before + 1);
        self.assert_banner(true, "Welcome!");
        assert!(
            !self.root.join("data/admin-commands/status.txt").exists(),
            "old sender callback reached replacement connection"
        );
        self.session.set_role(
            PLAYER,
            role::SCIENTIST,
            &self.players,
            &mut self.world,
            &mut self.server,
            self.now,
            &mut rand::thread_rng(),
        );
        self.drain();
        assert_eq!(self.session.role(PLAYER).unwrap().role, role::SCIENTIST);
    }

    fn modifier(&mut self) {
        let before = self.health();
        self.damage(10.0);
        assert_eq!(self.health(), before - 5.0, "modify damage");
        self.damage(99.0);
        assert_eq!(self.health(), before - 5.0, "cancel damage");
        self.host("slforge unload damage-modifier");
        self.damage(10.0);
        assert_eq!(
            self.health(),
            before - 15.0,
            "modifier still active after unload"
        );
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
        // Deliberately use the real two-phase permission check, not an execute-only bus event.
        let mut roles = ServerRoles::default();
        roles.on_player_added(PLAYER);
        let player = roles.get_mut(PLAYER).unwrap();
        player.permissions = permissions;
        player.remote_admin = true;
        let mut handlers = Handlers::new();
        handlers.plugin_scope = self.runtime.plugin_scope();
        let mut ctx = Ctx {
            handlers: &handlers,
            handler: HandlerKind::RemoteAdmin,
            invoked_as: String::new(),
            info: &ServerInfo::default(),
            session: &mut self.session,
            players: &mut self.players,
            world: &mut self.world,
            server: &mut self.server,
            doors: &mut self.doors,
            auth: &mut Authentication::new(AuthSettings::default(), None),
            roles: &mut roles,
            data: &mut sl_admin::AdminData::in_memory(),
            join_order: &[PLAYER],
            schema: &self.schema,
            now: self.now,
            utc: chrono::Utc::now(),
            requests: &mut Requests::default(),
            query: None,
        };
        admin::execute_command(&mut ctx, &sender, query).expect("command response")
    }

    fn commands(&mut self) {
        let status = "admin-commands/status.txt";
        let sent = self.root.join("data").join(status);
        assert_eq!(
            self.command(Sender::Console, "rp-status"),
            "Status not queued."
        );
        assert_eq!(
            self.command(Sender::Player(PLAYER), "rp-status 2"),
            "Usage: rp-status"
        );
        self.drain();
        assert!(!sent.exists());
        assert_eq!(
            self.command(Sender::Player(PLAYER), "rp-status"),
            "Status queued."
        );
        assert!(
            !sent.exists(),
            "sender mutated state during command dispatch"
        );
        self.drain();
        self.assert_banner(true, "On duty.");
        assert_eq!(self.read(status).lines().collect::<Vec<_>>(), ["sent"]);
        assert_eq!(
            self.command(Sender::Player(PLAYER), "rp-status"),
            "Status queued."
        );
        self.host("slforge reload admin-commands");
        self.drain();
        assert_eq!(
            self.read(status).lines().collect::<Vec<_>>(),
            ["sent"],
            "retired generation callback executed"
        );
        assert_eq!(
            self.command(Sender::Player(PLAYER), "rp-status"),
            "Status queued."
        );
        self.drain();
        self.assert_banner(true, "On duty.");
        assert_eq!(
            self.read(status).lines().collect::<Vec<_>>(),
            ["sent", "sent"]
        );
        let receipt = self.root.join("data/admin-commands/notice.txt");
        let denied = self.command(Sender::Player(PLAYER), "rp-msg forbidden");
        assert!(denied.contains("do not have permission"), "{denied}");
        assert_eq!(
            self.command(Sender::Console, "rp-notice"),
            "Usage: rp-notice <message>"
        );
        self.drain();
        assert!(!receipt.exists(), "denied/invalid command performed work");
        assert_eq!(
            self.command(Sender::Console, "rp-msg Public API"),
            "Notice queued."
        );
        assert!(!receipt.exists(), "command claimed work before owner drain");
        self.drain();
        assert_eq!(self.read("admin-commands/notice.txt").trim(), "Public API");
        self.assert_banner(false, "Public API");
        self.host("slforge unload admin-commands");
        assert_eq!(
            self.command(Sender::Player(PLAYER), "rp-status"),
            "Unknown command!"
        );
        assert_eq!(
            self.command(Sender::Console, "rp-msg Public API"),
            "Unknown command!"
        );
    }

    fn injector_and_bleeding(&mut self) {
        assert_eq!(
            self.command(Sender::Console, "dx-inject"),
            "injector queued"
        );
        self.drain();
        let inventory = self.session.inventory_items(PLAYER);
        let injectors: Vec<_> = inventory
            .iter()
            .filter(|(s, ty)| {
                *ty == item::MEDKIT
                    && self.session.custom_item_type_of(*s).as_deref() == Some(INJECTOR)
            })
            .collect();
        assert_eq!(injectors.len(), 1);
        let serial = injectors[0].0;
        assert!(
            self.session
                .set_health(PLAYER, 10.0, &self.players, &mut self.server, self.now)
        );
        let _ = self.session.on_select_item(
            PLAYER,
            &serial.to_le_bytes(),
            &self.players,
            &mut self.world,
            &mut self.server,
            self.now,
        );
        assert_eq!(
            self.session
                .inventories()
                .unwrap()
                .current(PLAYER)
                .unwrap()
                .0,
            serial
        );
        let mut payload = vec![0];
        payload.extend_from_slice(&serial.to_le_bytes());
        assert!(
            self.session
                .on_usable(PLAYER, &payload, &mut self.server, self.now)
        );
        for _ in 0..50 {
            self.tick(0.1);
        }
        assert!(self.session.custom_item_type_of(serial).is_none());
        let baseline = self.health();
        assert!(
            (10.0..=93.0).contains(&baseline),
            "native medkit HP {baseline}"
        );
        self.drain();
        assert_eq!(
            self.read("medical-injector/dx.log").trim(),
            "inject-use:dose:7"
        );
        assert_eq!(
            self.health(),
            baseline + 7.0,
            "custom healing separate from medkit"
        );
        let inc = self.session.plugin_player_incarnation(PLAYER);
        let live = self
            .session
            .custom_effect_generations(PLAYER, inc, BLEEDING);
        assert_eq!(live.len(), 1);
        let info = self
            .session
            .custom_effect_info(PLAYER, inc, live[0])
            .unwrap();
        assert_eq!(
            (info.1, info.2, info.3),
            (2.0, 1.25, 0.0),
            "generic, non-healing effect"
        );
        let applied = self.health();
        for (dt, loss) in [
            (0.25, 0.0),
            (0.26, 10.0),
            (0.51, 20.0),
            (0.28, 20.0),
            (0.50, 20.0),
        ] {
            self.tick(dt);
            self.drain();
            assert_eq!(self.health(), applied - loss, "bleeding HP at {}", self.now);
        }
        assert!(
            self.session
                .custom_effect_info(PLAYER, inc, live[0])
                .is_none()
        );
        assert_eq!(
            self.read("bleeding/dx.log").lines().collect::<Vec<_>>(),
            ["bleed-applied", "bleed-tick", "bleed-tick", "bleed-removed"]
        );
    }

    fn issue_active_pair(&mut self) -> (u16, u64) {
        assert_eq!(
            self.command(Sender::Console, "dx-inject"),
            "injector queued"
        );
        self.drain();
        let serials: Vec<_> = self
            .session
            .inventory_items(PLAYER)
            .into_iter()
            .filter_map(|(serial, _)| {
                (self.session.custom_item_type_of(serial).as_deref() == Some(INJECTOR))
                    .then_some(serial)
            })
            .collect();
        assert_eq!(serials.len(), 1, "one grant from the current generation");
        let effect = self
            .session
            .apply_custom_effect(
                PLAYER,
                BLEEDING,
                2.0,
                3.0,
                0.0,
                "",
                &self.players,
                &mut self.server,
            )
            .expect("active effect for lifecycle probe");
        self.drain();
        let incarnation = self.session.plugin_player_incarnation(PLAYER);
        assert!(
            self.session
                .custom_effect_info(PLAYER, incarnation, effect)
                .is_some()
        );
        (serials[0], effect)
    }

    fn assert_retired(&self, serial: u16) {
        assert!(self.session.custom_item_type_of(serial).is_none());
        assert!(
            !self
                .session
                .inventory_items(PLAYER)
                .iter()
                .any(|(s, _)| *s == serial),
            "retired injector left a normal item in inventory"
        );
        assert!(
            !self
                .session
                .pickup_views(&self.world)
                .iter()
                .any(|p| p.serial == serial),
            "retired injector leaked a world pickup"
        );
    }

    fn retire_content(&mut self) {
        let inc = self.session.plugin_player_incarnation(PLAYER);
        let old_registration = self.session.custom_item_type_generation(INJECTOR).unwrap();
        let (serial, effect) = self.issue_active_pair();
        self.host("slforge reload bleeding");
        self.host("slforge reload medical-injector");
        self.drain();
        assert!(
            self.session
                .custom_effect_info(PLAYER, inc, effect)
                .is_none()
        );
        self.assert_retired(serial);
        assert_ne!(
            self.session.custom_item_type_generation(INJECTOR).unwrap(),
            old_registration
        );
        let (new_serial, new_effect) = self.issue_active_pair();
        assert_ne!(effect, new_effect);
        // Unregister while the real owner-command context is still published.
        // A final CLR shutdown by itself has no live game borrow.
        self.host("slforge unload bleeding");
        self.host("slforge unload medical-injector");
        self.drain();
        assert!(
            self.session
                .custom_effect_info(PLAYER, inc, new_effect)
                .is_none()
        );
        self.assert_retired(new_serial);
        assert!(self.session.custom_item_type_generation(INJECTOR).is_none());
        assert_eq!(
            self.command(Sender::Console, "dx-inject"),
            "Unknown command!"
        );
        let registration = self
            .session
            .register_custom_effect_type(BLEEDING, "cleanup-proof", 0.5)
            .expect("effect name must be reusable after unloading its owner");
        assert_eq!(
            self.session
                .unregister_custom_effect_type(BLEEDING, registration, &mut self.server),
            Some(0)
        );
        let hp = self.health();
        self.tick(0.6);
        self.drain();
        assert_eq!(self.health(), hp, "retired tick ran after unload");
        assert_eq!(
            self.read("bleeding/dx.log").lines().collect::<Vec<_>>(),
            [
                "bleed-applied",
                "bleed-tick",
                "bleed-tick",
                "bleed-removed",
                "bleed-applied",
                "bleed-applied"
            ],
            "one activation per stack; no duplicate, late or retired callbacks"
        );
    }
}

#[test]
#[ignore = "run slforge/tests/run-public-api.ps1 with the .NET 10 nethost"]
fn managed_public_api_round_trip() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let mut f = Harness::new();
    f.join();
    f.modifier();
    f.commands();
    f.injector_and_bleeding();
    f.retire_content();
    f.runtime.shutdown();
    println!("SLFORGE_DX_MANAGED_VERIFIED=6");
}

#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
mod operator_unload_boot;
