//! The server-specific settings examples through `Session`: the primitive spawner spawns and
//! edits toys from the user's values, per-toy destroy buttons and destroy-all work,
//! FacilityManagement is validated per action, the pages example sends per-user packs, and
//! malformed responses disconnect. Needs the extracted data.

use std::{collections::HashMap, path::Path, sync::Arc};

use mirror_proto::{NetworkReader, NetworkWriter, message_id, stable_hash, unbatch};
use sl_admin::permissions::perm;
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::roles::role;
use sl_game::session::{Session, SessionConfig};
use sl_game::spawnpoints::RoleSpawnpoints;
use sl_game::sss::{ENTRIES_PACK, UPDATE_MESSAGE};
use sl_game::waypoints::Waypoints;
use sl_net::world::World;
use sl_net::{ConnectionId, MirrorServer, ServerConfig};

struct Fixture {
    session: Session,
    players: Players,
    world: World,
    server: MirrorServer,
    permissions: HashMap<ConnectionId, u64>,
    logged: HashMap<ConnectionId, String>,
    /// Decoded transmits per connection, drained on every read.
    inbox: HashMap<ConnectionId, Vec<(u16, Vec<u8>)>>,
}

/// `SSPrimitiveSpawnerExample.ExampleId` / `SSLightSpawnerExample.ExampleId`.
const CONFIRM: i32 = 0;
const DESTROY_ALL_PRIMITIVES: i32 = 1;
const LIGHT_CONFIRM: i32 = 11;
const LIGHT_DESTROY_ALL: i32 = 12;

fn fixture() -> Option<Fixture> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let (schema, identities) = (
        root.join("schema/schema.json"),
        root.join("world/identities.json"),
    );
    if !schema.exists() || !identities.exists() {
        eprintln!("skipped: extracted data missing");
        return None;
    }
    let schema = Arc::new(sl_proto::Schema::load(&schema).unwrap());
    let templates = sl_proto::Templates::load(&schema, &identities).unwrap();
    let factory =
        PlayerFactory::new(schema.clone(), &templates, PlayerConfig::default(), 0).unwrap();
    let mut rng = rand::thread_rng();
    let roles: Vec<sl_game::spawnpoints::HumanRoleData> =
        match std::fs::read_to_string(root.join("world/roles.json")) {
            Ok(text) => serde_json::from_str(&text).unwrap(),
            Err(_) => Vec::new(),
        };
    let mut session = Session::new(
        SessionConfig::default(),
        schema,
        RoleSpawnpoints::new(&roles, &sl_mapgen::Facility::default(), &mut rng),
        // One anchor at the origin so client positions round-trip through waypoint 1.
        Waypoints::from_net_ids(vec![(100, [0.0, 0.0, 0.0])]),
        None,
        20,
    );
    session.set_admin_toy_templates(&templates, Some(0));
    let mut players = Players::new(factory, "salt".into());
    let mut world = World::new();
    let mut server = MirrorServer::new(ServerConfig::default());
    players.spawn_host(&mut world, &mut server, 0.0).unwrap();
    let mut permissions = HashMap::new();
    let mut logged = HashMap::new();
    for conn in [1, 2] {
        server.on_connected(conn, 0.0);
        players
            .on_add_player(&mut world, &mut server, conn, 0.0)
            .unwrap();
        session.on_player_added(conn);
        session.set_role(
            conn,
            role::CLASS_D,
            &players,
            &mut world,
            &mut server,
            0.0,
            &mut rng,
        );
        logged.insert(conn, format!("Player{conn} (id{conn}@steam)"));
    }
    // Player 1 manages the facility; player 2 does not.
    permissions.insert(1, perm::FACILITY_MANAGEMENT);
    permissions.insert(2, 0);
    session.set_sss_permissions(permissions.clone());
    Some(Fixture {
        session,
        players,
        world,
        server,
        permissions,
        logged,
        inbox: HashMap::new(),
    })
}

impl Fixture {
    fn activate(&mut self, index: usize, now: f64) -> (bool, String) {
        self.session
            .sss_activate(index, &self.players, &mut self.server, now)
    }

    /// A client's value report: type code, setting id, then the serialized value.
    fn respond(
        &mut self,
        conn: ConnectionId,
        type_code: u8,
        id: i32,
        value: &[u8],
        now: f64,
    ) -> bool {
        let mut w = NetworkWriter::new();
        w.write_u8(type_code)
            .write_i32(id)
            .write_i32(value.len() as i32)
            .write_bytes(value);
        self.session.sss_on_response(
            conn,
            w.as_bytes(),
            &self.permissions,
            &self.logged,
            &self.players,
            &mut self.world,
            &mut self.server,
            now,
        )
    }

    fn press(&mut self, conn: ConnectionId, id: i32, now: f64) -> bool {
        self.respond(conn, 6, id, &[], now)
    }

    fn slider(&mut self, conn: ConnectionId, id: i32, value: f32, now: f64) -> bool {
        let mut w = NetworkWriter::new();
        w.write_f32(value).write_bool(false);
        self.respond(conn, 4, id, w.as_bytes(), now)
    }

    fn dropdown(&mut self, conn: ConnectionId, id: i32, index: u8, now: f64) -> bool {
        self.respond(conn, 2, id, &[index], now)
    }

    fn two_buttons(&mut self, conn: ConnectionId, id: i32, is_b: bool, now: f64) -> bool {
        self.respond(conn, 3, id, &[u8::from(is_b)], now)
    }

    fn drain(&mut self, now: f64) {
        self.server.flush(now);
        while let Some(t) = self.server.poll_transmit() {
            for m in unbatch(&t.data).unwrap().1 {
                let (id, payload) = mirror_proto::unpack(m).unwrap();
                self.inbox
                    .entry(t.conn)
                    .or_default()
                    .push((id, payload.to_vec()));
            }
        }
    }

    /// Raw payloads of one message type sent to `conn` (other messages stay queued).
    fn raw(&mut self, conn: ConnectionId, name: &str, now: f64) -> Vec<Vec<u8>> {
        self.drain(now);
        let wanted = message_id(name);
        let queue = self.inbox.entry(conn).or_default();
        let mut out = Vec::new();
        queue.retain(|(id, payload)| {
            if *id == wanted {
                out.push(payload.clone());
                false
            } else {
                true
            }
        });
        out
    }
}

/// The setting ids of an `SSSEntriesPack` payload (version, count, then entries).
fn pack_ids(payload: &[u8]) -> Vec<(u8, i32)> {
    let mut r = NetworkReader::new(payload);
    let _version = r.read_i32().unwrap();
    let count = r.read_u8().unwrap();
    let mut out = Vec::new();
    for _ in 0..count {
        let type_code = r.read_u8().unwrap();
        let id = r.read_i32().unwrap();
        out.push((type_code, id));
        // Skip the entry: label, hint, collection, server-only, then the type's fields.
        let _label = r.read_string().unwrap();
        let _hint = r.read_string().unwrap();
        let _collection = r.read_u8().unwrap();
        let _server_only = r.read_bool().unwrap();
        match type_code {
            0 => {
                r.read_bool().unwrap();
            }
            1 => {
                r.read_bool().unwrap();
                r.read_bool().unwrap();
                r.read_i32().unwrap();
            }
            2 => {
                r.read_u8().unwrap();
                r.read_u8().unwrap();
                let options = r.read_u8().unwrap();
                for _ in 0..options {
                    r.read_string().unwrap();
                }
            }
            3 => {
                r.read_string().unwrap();
                r.read_string().unwrap();
                r.read_bool().unwrap();
            }
            4 => {
                r.read_f32().unwrap();
                r.read_f32().unwrap();
                r.read_f32().unwrap();
                r.read_bool().unwrap();
                r.read_string().unwrap();
                r.read_string().unwrap();
            }
            5 => {
                r.read_string().unwrap();
                r.read_string().unwrap();
                r.read_u16().unwrap();
                r.read_u8().unwrap();
            }
            6 => {
                r.read_f32().unwrap();
                r.read_string().unwrap();
            }
            7 => {
                r.read_u8().unwrap();
                r.read_i32().unwrap();
            }
            other => panic!("unknown type code {other}"),
        }
    }
    assert_eq!(r.remaining(), 0, "the pack is fully consumed");
    out
}

#[test]
fn primitive_spawner_spawns_edits_and_destroys_toys() {
    let Some(mut f) = fixture() else { return };
    let (ok, response) = f.activate(4, 1.0);
    assert!(ok, "{response}");
    assert_eq!(response, "Primitive Spawner activated.");
    // The pack goes only to the FacilityManagement holder.
    let packs = f.raw(1, ENTRIES_PACK, 1.0);
    assert_eq!(packs.len(), 1);
    let ids = pack_ids(&packs[0]);
    assert!(ids.contains(&(6, CONFIRM)));
    assert!(ids.contains(&(2, 2)), "the type dropdown");
    assert!(
        f.raw(2, ENTRIES_PACK, 1.0).is_empty(),
        "no permission, no pack"
    );

    // Choose Cylinder (2), scale X 3, invisible but collidable, then confirm.
    assert!(f.dropdown(1, 2, 2, 2.0));
    assert!(f.slider(1, 9, 3.0, 2.1));
    assert!(f.two_buttons(1, 7, false, 2.2));
    assert!(f.press(1, CONFIRM, 3.0));
    let toy_ids = f.session.admin_toy_ids();
    assert_eq!(toy_ids.len(), 1);
    let toy = toy_ids[0];
    let object = f.world.get(toy).unwrap();
    assert_eq!(object.asset_id, 1321952889);
    assert_eq!(object.scale, [3.0, 1.0, 1.0]);
    // The destroy section appeared: a destroy-all button and a per-toy button (id = netId).
    let packs = f.raw(1, ENTRIES_PACK, 3.0);
    let ids = pack_ids(packs.last().unwrap());
    assert!(ids.contains(&(6, DESTROY_ALL_PRIMITIVES)));
    assert!(ids.contains(&(6, toy as i32)));
    // The per-toy button's hint names the spawner and the round time.
    let pack = packs.last().unwrap();
    let text = String::from_utf8_lossy(pack);
    assert!(text.contains("Spawned by Player1 (id1@steam)"), "{text}");

    // Player 2 cannot spawn even by pressing the button directly.
    assert!(f.press(2, CONFIRM, 4.0));
    assert_eq!(f.session.admin_toy_ids().len(), 1);

    // The per-toy destroy button destroys the toy and removes the section.
    assert!(f.press(1, toy as i32, 5.0));
    assert!(f.session.admin_toy_ids().is_empty());
    assert!(f.world.get(toy).is_none());
    let packs = f.raw(1, ENTRIES_PACK, 5.0);
    let ids = pack_ids(packs.last().unwrap());
    assert!(!ids.contains(&(6, DESTROY_ALL_PRIMITIVES)), "regenerated");

    // Spawn three, then destroy all.
    for now in [6.0, 7.0, 8.0] {
        assert!(f.press(1, CONFIRM, now));
    }
    assert_eq!(f.session.admin_toy_ids().len(), 3);
    assert!(f.press(1, DESTROY_ALL_PRIMITIVES, 9.0));
    assert!(f.session.admin_toy_ids().is_empty());
}

#[test]
fn light_spawner_writes_the_nine_sync_vars() {
    let Some(mut f) = fixture() else { return };
    assert!(f.activate(5, 1.0).0);
    assert!(f.slider(1, 0, 7.5, 2.0)); // intensity
    assert!(f.slider(1, 1, 42.0, 2.1)); // range
    assert!(f.dropdown(1, 7, 2, 2.2)); // LightType.Point
    assert!(f.press(1, LIGHT_CONFIRM, 3.0));
    let toy = f.session.admin_toy_ids()[0];
    let object = f.world.get(toy).unwrap();
    assert_eq!(object.asset_id, 3956448839);
    let template = f
        .session
        .admin_toy_kind("LightSource")
        .map(|k| k.prefab().to_owned())
        .unwrap();
    let _ = template;
    // Read the SyncVars through the object's component state.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let schema = Arc::new(sl_proto::Schema::load(&root.join("schema/schema.json")).unwrap());
    let templates =
        sl_proto::Templates::load(&schema, &root.join("world/identities.json")).unwrap();
    let t = templates
        .prefabs
        .values()
        .find(|t| t.object == "LightSourceToy")
        .unwrap();
    let component = t.behaviour_index("AdminToys.LightSourceToy").unwrap();
    let var = |name: &str| {
        let index = t.behaviours[component].sync_var_index(name).unwrap();
        object.components[component]
            .state()
            .sync_vars
            .get(index)
            .to_vec()
    };
    let bytes = var("LightIntensity");
    let mut r = NetworkReader::new(&bytes);
    assert_eq!(r.read_f32().unwrap(), 7.5);
    let bytes = var("LightRange");
    let mut r = NetworkReader::new(&bytes);
    assert_eq!(r.read_f32().unwrap(), 42.0);
    let bytes = var("LightType");
    let mut r = NetworkReader::new(&bytes);
    assert_eq!(r.read_i32().unwrap(), 2);
    // Destroy-all works for lights too.
    assert!(f.press(1, LIGHT_CONFIRM, 4.0));
    assert_eq!(f.session.admin_toy_ids().len(), 2);
    assert!(f.press(1, LIGHT_DESTROY_ALL, 5.0));
    assert!(f.session.admin_toy_ids().is_empty());
}

#[test]
fn color_preview_updates_go_to_the_editing_user() {
    let Some(mut f) = fixture() else { return };
    assert!(f.activate(4, 1.0).0);
    let _ = f.raw(1, UPDATE_MESSAGE, 1.0);
    // Preset Red (index 3): the colour text area (id 8) updates for player 1 only.
    assert!(f.dropdown(1, 3, 3, 2.0));
    let updates = f.raw(1, UPDATE_MESSAGE, 2.0);
    assert_eq!(updates.len(), 1);
    let mut r = NetworkReader::new(&updates[0]);
    assert_eq!(r.read_i32().unwrap(), 8, "the colour info area");
    assert_eq!(r.read_u8().unwrap(), 7, "TextArea");
    let len = r.read_i32().unwrap() as usize;
    let payload = r.read_bytes(len).unwrap();
    let mut p = NetworkReader::new(payload);
    assert!(p.read_bool().unwrap(), "updateBase");
    let label = p.read_string().unwrap().unwrap();
    assert!(label.contains("#FF0000FF"), "{label}");
    assert!(f.raw(2, UPDATE_MESSAGE, 2.0).is_empty());
}

#[test]
fn pages_example_sends_per_user_packs() {
    let Some(mut f) = fixture() else { return };
    assert!(f.activate(3, 1.0).0);
    // Both players get the full pack on activation.
    assert_eq!(f.raw(1, ENTRIES_PACK, 1.0).len(), 1);
    assert_eq!(f.raw(2, ENTRIES_PACK, 1.0).len(), 1);
    // The selector's id is the label's stable hash.
    let selector = stable_hash("Page");
    assert!(f.dropdown(1, selector, 1, 2.0));
    let packs = f.raw(1, ENTRIES_PACK, 2.0);
    assert_eq!(packs.len(), 1, "page B goes to player 1 only");
    let ids = pack_ids(&packs[0]);
    assert!(ids.iter().any(|(_, id)| *id == stable_hash("Page B")));
    assert!(f.raw(2, ENTRIES_PACK, 2.0).is_empty());
    // Selecting the same page again sends nothing.
    assert!(f.dropdown(1, selector, 1, 3.0));
    assert!(f.raw(1, ENTRIES_PACK, 3.0).is_empty());
    // Out-of-range selections clamp to the last page.
    assert!(f.dropdown(1, selector, 200, 4.0));
    let packs = f.raw(1, ENTRIES_PACK, 4.0);
    let ids = pack_ids(&packs[0]);
    assert!(ids.iter().any(|(_, id)| *id == stable_hash("Page C")));
}

#[test]
fn status_reports_and_join_filter() {
    let Some(mut f) = fixture() else { return };
    // A status report: version 1, tab open.
    let mut w = NetworkWriter::new();
    w.write_i32(1).write_bool(true);
    assert!(f.session.sss_on_status(1, w.as_bytes()));
    assert_eq!(f.session.sss_user_status(1), Some((1, true)));
    // Malformed reports disconnect.
    assert!(!f.session.sss_on_status(1, &[0, 0]));
    // While a spawner example is active, joiners get no pack.
    assert!(f.activate(4, 1.0).0);
    let _ = f.raw(1, ENTRIES_PACK, 1.5); // the activation pack
    f.session.sss_on_authenticated(1, &mut f.server, 2.0);
    assert!(f.raw(1, ENTRIES_PACK, 2.0).is_empty());
    // After stop, they do (an empty pack hides the tab).
    let (ok, response) = f
        .session
        .sss_deactivate(&f.players, &mut f.world, &mut f.server, 3.0);
    assert!(ok, "{response}");
    let _ = f.raw(1, ENTRIES_PACK, 3.5); // the deactivate SendToAll pack
    f.session.sss_on_authenticated(1, &mut f.server, 4.0);
    let packs = f.raw(1, ENTRIES_PACK, 4.0);
    assert_eq!(packs.len(), 1);
    assert!(pack_ids(&packs[0]).is_empty());
    // Activating twice or over another example is refused.
    assert!(f.activate(0, 5.0).0);
    let (ok, response) = f.activate(0, 6.0);
    assert!(!ok);
    assert!(response.contains("already active"));
    let (ok, response) = f.activate(4, 7.0);
    assert!(!ok);
    assert!(response.contains("Another example"));
    let (ok, response) = f.activate(9, 8.0);
    assert!(!ok);
    assert_eq!(response, "Index 9 out of range.");
}

#[test]
fn malformed_responses_disconnect_and_unknown_ids_are_ignored() {
    let Some(mut f) = fixture() else { return };
    assert!(f.activate(4, 1.0).0);
    // A truncated response.
    assert!(!f.session.sss_on_response(
        1,
        &[6, 0],
        &f.permissions,
        &f.logged,
        &f.players,
        &mut f.world,
        &mut f.server,
        2.0,
    ));
    // A type code outside the table.
    let mut w = NetworkWriter::new();
    w.write_u8(9).write_i32(0).write_i32(0);
    assert!(!f.session.sss_on_response(
        1,
        w.as_bytes(),
        &f.permissions,
        &f.logged,
        &f.players,
        &mut f.world,
        &mut f.server,
        2.0,
    ));
    // A slider payload with a NaN.
    let mut value = NetworkWriter::new();
    value.write_f32(f32::NAN).write_bool(false);
    assert!(!f.respond(1, 4, 9, value.as_bytes(), 2.0));
    // An unknown setting id is ignored (ServerPrevalidateClientResponse fails).
    assert!(f.press(1, 424242, 3.0));
    assert!(f.session.admin_toy_ids().is_empty());
    // A button id that is not a toy's net id falls through to the switch.
    assert!(f.press(1, 999999, 4.0));
}

#[test]
fn abilities_example_boosts_and_drains_health() {
    let Some(mut f) = fixture() else { return };
    assert!(f.activate(1, 1.0).0);
    let health_before = f.session.health(1).unwrap().health;
    // Press the speed boost key (id 0, keybind): MovementBoost 60 while human.
    assert!(f.respond(1, 1, 0, &[1], 2.0));
    let handle = f.players.get(1).unwrap();
    let component = f
        .players
        .factory
        .component_index("PlayerEffectsController")
        .unwrap() as usize;
    let index = f
        .players
        .factory
        .effect_index("CustomPlayerEffects.MovementBoost")
        .unwrap();
    let intensity = f.world.get(handle.net_id).unwrap().components[component]
        .state()
        .lists[0]
        .items()[index][0];
    assert_eq!(intensity, 60);
    // Moving drains 5 HP/s: two teleports 0.1 s apart give the player a velocity. An earlier
    // update starts the frame clock so the drain step has a non-zero delta time.
    f.session
        .update(&f.players, &mut f.world, &mut f.server, &[], 2.9);
    assert!(f.session.teleport(1, [0.0, 0.0, 0.0], &mut f.server, 3.0));
    assert!(f.session.teleport(1, [0.2, 0.0, 0.0], &mut f.server, 3.1));
    f.session
        .update(&f.players, &mut f.world, &mut f.server, &[], 3.2);
    let health_after = f.session.health(1).unwrap().health;
    assert!(
        health_after < health_before,
        "{health_before} -> {health_after}"
    );
    // Releasing the key disables the boost.
    assert!(f.respond(1, 1, 0, &[0], 4.0));
    let intensity = f.world.get(handle.net_id).unwrap().components[component]
        .state()
        .lists[0]
        .items()[index][0];
    assert_eq!(intensity, 0);
    // Toggle mode: one press enables, the next disables.
    assert!(f.two_buttons(1, 1, true, 5.0));
    assert!(f.respond(1, 1, 0, &[1], 6.0));
    let intensity = f.world.get(handle.net_id).unwrap().components[component]
        .state()
        .lists[0]
        .items()[index][0];
    assert_eq!(intensity, 60);
    assert!(f.respond(1, 1, 0, &[1], 7.0));
    let intensity = f.world.get(handle.net_id).unwrap().components[component]
        .state()
        .lists[0]
        .items()[index][0];
    assert_eq!(intensity, 0);
}

#[test]
fn text_area_scanner_lists_humans_with_distances() {
    let Some(mut f) = fixture() else { return };
    assert!(f.activate(2, 1.0).0);
    let scan_button = stable_hash("Scan for players");
    let scan_area = stable_hash("Not scanned yet");
    assert!(f.press(1, scan_button, 2.0));
    let updates = f.raw(1, UPDATE_MESSAGE, 2.0);
    assert_eq!(updates.len(), 1);
    let mut r = NetworkReader::new(&updates[0]);
    assert_eq!(r.read_i32().unwrap(), scan_area);
    assert_eq!(r.read_u8().unwrap(), 7, "TextArea");
    let len = r.read_i32().unwrap() as usize;
    let payload = r.read_bytes(len).unwrap();
    let mut p = NetworkReader::new(payload);
    assert!(p.read_bool().unwrap());
    let label = p.read_string().unwrap().unwrap();
    assert!(label.starts_with("Detected humans: "), "{label}");
    assert!(label.contains("<color=#"), "the coloured role name");
    assert!(label.contains(" m"), "the distance");
    // A spectator is told the role is not supported.
    let mut rng = rand::thread_rng();
    f.session.set_role(
        2,
        role::SPECTATOR,
        &f.players,
        &mut f.world,
        &mut f.server,
        3.0,
        &mut rng,
    );
    assert!(f.press(2, scan_button, 4.0));
    let updates = f.raw(2, UPDATE_MESSAGE, 4.0);
    let mut r = NetworkReader::new(&updates[0]);
    let _id = r.read_i32().unwrap();
    let _type = r.read_u8().unwrap();
    let len = r.read_i32().unwrap() as usize;
    let payload = r.read_bytes(len).unwrap();
    let mut p = NetworkReader::new(payload);
    p.read_bool().unwrap();
    assert_eq!(
        p.read_string().unwrap().unwrap(),
        "Your current role is not supported."
    );
}
