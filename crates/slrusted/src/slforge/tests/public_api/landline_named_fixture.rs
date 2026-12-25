//! Named/Greenfield human and SCP-079 phone observations from actual offline Session transitions.
use super::*;
use sl_game::map::{apply_spawn_state, map_objects};
use sl_game::session::landline::{self, phone_state};
use sl_plugin_api::LandlineUsed;
use std::sync::Mutex;

const SECOND: ConnectionId = 2;

struct Trace {
    case: &'static str,

    active: bool,
    native_total: u64,
    typed_cost: u64,
    log: PathBuf,
    native: Arc<Mutex<Vec<String>>>,
    expected: Vec<String>,
    id: &'static str,
    operation: &'static str,
}

impl Trace {
    fn new(id: &'static str, operation: &'static str) -> Self {
        let (case, active, installs_active, flag) =
            match std::env::var("SLFORGE_LOCAL_OBSERVATIONS_CASE").as_deref() {
                Ok("green") => ("green", true, true, Some("1")),
                Ok("green-idle") => ("green-idle", false, false, Some("1")),
                Ok("green-off") => ("green-off", false, true, None),
                _ => panic!("explicit local observations case required"),
            };
        let requested = std::env::var_os("SLFORGE_PRIVATE_LOCAL_OBSERVATIONS_POST");
        assert_eq!(requested.as_deref(), flag.map(std::ffi::OsStr::new));
        let root = PathBuf::from(std::env::var_os("SLFORGE_PUBLIC_API_FIXTURE").unwrap());
        let manifest = root.join("plugins").join(id).join("plugin.json");
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(manifest).unwrap()).unwrap();
        assert_eq!(manifest["id"].as_str(), Some(id));
        assert_eq!(manifest["apiVersion"].as_u64(), Some(2));
        assert_eq!(
            manifest["entryAssembly"].as_str(),
            Some("LocalObservationNamedWitness.dll")
        );
        assert_eq!(
            manifest["entryType"].as_str(),
            Some(if installs_active {
                "LandlineObservationProbe"
            } else {
                "IdleObservationProbe"
            })
        );
        let log = PathBuf::from(
            std::env::var_os("SLFORGE_LOCAL_OBSERVATIONS_LOG").expect("absolute witness log"),
        );
        assert!(log.is_absolute() && log.parent().unwrap().is_dir() && !log.exists());
        Self {
            case,

            active,
            native_total: 0,
            typed_cost: 0,
            log,
            native: Default::default(),
            expected: vec!["enable".into()],
            id,
            operation,
        }
    }

    fn start(&self) -> (Harness, u32) {
        let (fixture, pickup) = Harness::with_map_options(false);
        #[cfg(all(
            feature = "greenfield-game-interop",
            target_arch = "x86_64",
            target_endian = "little"
        ))]
        assert!(fixture.runtime.greenfield.is_some());
        self.assert_managed();
        (fixture, pickup)
    }

    fn assert_managed(&self) {
        let actual = std::fs::read_to_string(&self.log).unwrap();
        assert_eq!(actual, format!("{}\n", self.expected.join("\n")));
    }

    fn assert_pending(&self) {
        assert!(
            self.native.lock().unwrap().is_empty(),
            "post fact crossed before drain"
        );
        self.assert_managed();
    }

    fn stage(&mut self, f: &mut Harness, facts: &[String], retired: bool) {
        f.session.drain_pending_events(&mut f.server, &f.players);
        let actual = std::mem::take(&mut *self.native.lock().unwrap());
        assert_eq!(actual.as_slice(), facts);
        self.native_total += actual.len() as u64;
        println!(
            "LOCAL_OBSERVATION_STAGE route={} native={} retired={retired}",
            self.operation,
            actual.len()
        );
        for row in &actual {
            println!("LOCAL_OBSERVATION_NATIVE {row}");
        }
        if self.active && !retired {
            self.expected
                .extend(facts.iter().map(|row| format!("typed;{row}")));
        }
        self.assert_managed();
        let costs = f.runtime.take_cost_snapshot();
        let route = costs
            .iter()
            .filter(|row| row.operation == self.operation)
            .collect::<Vec<_>>();
        if self.active && !retired && !facts.is_empty() {
            assert_eq!(route.len(), 1);
            let row = route[0];
            assert_eq!(row.plugin_id, self.id);
            assert_eq!(
                (row.calls, row.rejections, row.dropped_records),
                (actual.len() as u64, 0, 0)
            );
            self.typed_cost += row.calls;
        } else {
            assert!(route.is_empty(), "inactive or retired route charged");
        }
    }

    fn retire(&mut self, f: &mut Harness) {
        f.runtime.shutdown_with_bus(f.server.plugin_events());
        assert!(f.runtime.shutdown);
        #[cfg(all(
            feature = "greenfield-game-interop",
            target_arch = "x86_64",
            target_endian = "little"
        ))]
        assert!(f.runtime.greenfield.is_none());
        self.expected.push("disable".into());
        self.assert_managed();
    }

    fn report(&self, arm: &str, native: u64, active_typed: u64) {
        assert_eq!(self.native_total, native);
        assert_eq!(self.typed_cost, if self.active { active_typed } else { 0 });
        println!(
            "LOCAL_{arm}_PASS case={} native={} managed={}",
            self.case, self.native_total, self.typed_cost
        );
    }
}

fn identity(conn: i32, net: u32, player: i32, incarnation: u64) -> String {
    format!("{conn};{net};{player};{incarnation}")
}

fn live_identity(f: &Harness, conn: ConnectionId) -> String {
    let actor = f.players.get(conn).expect("live in-memory actor");
    let incarnation = f.session.plugin_player_incarnation(conn);
    assert!(actor.net_id != 0 && incarnation != 0);
    identity(conn, actor.net_id, actor.player_id, incarnation)
}

fn assign_role(f: &mut Harness, conn: ConnectionId, id: i8) {
    assert!(f.session.set_role_with_flags(
        conn,
        id,
        0,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    ));
}

fn place(f: &mut Harness, conn: ConnectionId, location: [f32; 3]) {
    assert!(f.session.teleport(conn, location, &mut f.server, f.now));
    assert_eq!(f.session.role(conn).unwrap().position, location);
}

struct Phone {
    id: u32,
    position: [f32; 3],
    component: usize,
    state_field: usize,
}

fn stock_phones(f: &mut Harness) -> [Phone; 2] {
    let root = PathBuf::from(std::env::var_os("SLRUSTED_TEST_DATA").expect("pinned PB1 assets"));
    let templates =
        sl_proto::Templates::load(&f.schema, &root.join("world/identities.json")).unwrap();
    let mapgen = MapGenData::load(root.join("world/mapgen.json")).unwrap();
    let facility = MapGenerator::new(&mapgen).unwrap().generate(12345);
    let (mut map, _) = map_objects(&facility, &templates);
    let mut clock = 0;
    apply_spawn_state(&f.schema, &mut map, &mut clock).unwrap();
    let mut phones = Vec::new();
    for placed in map {
        let Some(component) = placed.template.behaviour_index(landline::SCRIPT) else {
            continue;
        };
        let behaviour = &placed.template.behaviours[component];
        if behaviour.path != placed.template.object {
            continue;
        }
        let state_field = behaviour
            .sync_var_index("<CurState>k__BackingField")
            .expect("stock phone state");
        let id = f.world.spawn(&mut f.server, placed.object, None, f.now);
        f.session.register_facility_object(
            id,
            &placed.template,
            placed.world_position,
            placed.world_rotation,
            None,
            &mut f.world,
        );
        phones.push(Phone {
            id,
            position: placed.world_position,
            component,
            state_field,
        });
        if phones.len() == 2 {
            break;
        }
    }
    phones
        .try_into()
        .ok()
        .expect("two actual stock phone identities")
}

// Deliberately separate from the historical PB1 fixture. All input pins are
// private, same-build local diagnostic evidence; they do not admit authority.
fn pb2_phone_pair() -> [sl_game::map::MapObject; 2] {
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};
    use std::{collections::BTreeMap, fs, io::Write};

    fn sha(bytes: &[u8]) -> String {
        format!("{:x}", Sha256::digest(bytes))
    }
    fn vecf<const N: usize>(v: &Value) -> [f32; N] {
        let values = serde_json::from_value::<Vec<f32>>(v.clone()).expect("authored vector");
        assert!(values.iter().all(|v| v.is_finite()));
        values.try_into().expect("authored vector length")
    }
    fn rotate(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
        let u = [q[0], q[1], q[2]];
        let cross = |a: [f32; 3], b: [f32; 3]| {
            [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ]
        };
        let t = cross(u, v).map(|x| 2.0 * x);
        let ut = cross(u, t);
        std::array::from_fn(|i| v[i] + q[3] * t[i] + ut[i])
    }
    fn qmul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
        let [ax, ay, az, aw] = a;
        let [bx, by, bz, bw] = b;
        [
            aw * bx + ax * bw + ay * bz - az * by,
            aw * by - ax * bz + ay * bw + az * bx,
            aw * bz + ax * by - ay * bx + az * bw,
            aw * bw - ax * bx - ay * by - az * bz,
        ]
    }
    assert_eq!(
        std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
        Ok("1")
    );
    let root = PathBuf::from(
        std::env::var_os("SLRUSTED_TEST_DATA").expect("explicit PB2 diagnostic root"),
    );
    assert!(root.is_absolute() && root.is_dir());
    let root = root.canonicalize().expect("canonical scoped PB2 root");
    let pins = [
        (
            "schema/schema.json",
            "e058b413aa472839fa7b408e96c0cbd9ed7ec481e7b6ea235fd4f2acd2af7214",
        ),
        (
            "world/cassie.json",
            "c6b057f5c04c454928cd6c3148214e087bfc2d0d2f096f7905b0114873aee7f7",
        ),
        (
            "world/chopper.json",
            "3c45ac1a9fb80cf073d20097b765bc9c121d56451e5f1169f81cb17febb3d987",
        ),
        (
            "world/colliders.json",
            "eec0c81657dafe40b1b9aad9f2ca93badf0f2894a26bb1190f6c62d13862ab8a",
        ),
        (
            "world/disguises.json",
            "d473f74cae94f82a0cbb4f13e2c5e948cafe4609eac9433316c7e6f2671ecace",
        ),
        (
            "world/elevators.json",
            "d17c8be8846e42d6f19208600211442ab4788bef6264952747460e50959b14c9",
        ),
        (
            "world/emergency.json",
            "1d770359ecf9c162aa54c03c4b50eea38d8cb923d274e302d8140a69c19c88e7",
        ),
        (
            "world/identities.json",
            "3f9084fa9f9b201ecfa8ff7b722ca76800c155a2e86abec3418afd8e642c0420",
        ),
        (
            "world/items.json",
            "9f10fa091c5b152bd5b765977602d8afe64509bbe3b38fc62c1c7e97e89279e8",
        ),
        (
            "world/locker_anim.json",
            "41ca8dc2af7a1c412e0ceedf61222b4f99052d9ed1628d0a9ecd9e32fb4ddf67",
        ),
        (
            "world/mapgen.json",
            "9e3eb76017b6a8eceaf08c33faee5523618d06abf0305d309f36b7723b07a39c",
        ),
        (
            "world/roles.json",
            "99c56d6cecf7a888056937663ba627be7a42fbdc40ef0fb7159166ff64ffeb3c",
        ),
        (
            "world/server_roles.json",
            "588e3fb58789e6989bc1e30792d5d7fb344b84300da1d5cbd940f25757bcaf09",
        ),
    ];
    let verify_pins = || {
        for &(rel, pin) in &pins {
            let p = root.join(rel);
            assert!(p.canonicalize().unwrap().starts_with(&root));
            assert_eq!(sha(&fs::read(p).unwrap()), pin, "scoped PB2 file {rel}");
        }
    };
    verify_pins();
    let authored_path = PathBuf::from(
        std::env::var_os("SLFORGE_LANDLINE_PB2_AUTHORED_CHAIN")
            .expect("exact authored chain receipt"),
    );
    assert!(authored_path.is_absolute());
    let bytes = fs::read(&authored_path).unwrap();
    const AUTHORED_SHA: &str = "ee52d0f9478e5a78b9e3da9d8750ff2f1772e14cc541b6b5eac205e4a9470076";
    assert_eq!(sha(&bytes), AUTHORED_SHA);
    let authored: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(authored["format"], "pb2-phone-authored-transform-chain-v1");
    assert_eq!(authored["steam_build"], 27538155);
    assert_eq!(authored["count"], 21);
    assert_eq!(authored["seasonal_excluded"], 29);
    assert_eq!(authored["complete_runtime"], false);
    assert_eq!(authored["authority_admitted"], false);
    assert_eq!(authored["seed12345_observed"], false);
    let mut admitted = BTreeMap::new();
    for row in authored["rows"].as_array().unwrap() {
        let key = row["source_key"].as_str().unwrap();
        assert!(admitted.insert(key, row).is_none());
    }
    assert_eq!(admitted.len(), 21);

    // Data-only generation before any managed host, player or object is spawned.
    let schema = sl_proto::Schema::load(&root.join("schema/schema.json")).unwrap();
    assert_eq!(schema.game_version.as_deref(), Some("15.0.0"));
    let templates =
        sl_proto::Templates::load(&schema, &root.join("world/identities.json")).unwrap();
    for &key in admitted.keys() {
        assert!(
            templates.nested_by_source.contains_key(key),
            "authored phone is missing its exact source-key template"
        );
    }
    let mapgen = MapGenData::load(root.join("world/mapgen.json")).unwrap();
    let facility = MapGenerator::new(&mapgen).unwrap().generate(12345);
    assert_eq!(facility.seed, 12345);

    // Independent ordered roster from the generated room identities + authored
    // cohort, not from whatever templates happen to look like a phone.
    let expected: Vec<_> = facility
        .rooms
        .iter()
        .enumerate()
        .flat_map(|(index, room)| {
            let admitted = &admitted;
            room.identities.iter().filter_map(move |i| {
                let key = i.source_key.as_deref()?;
                admitted.contains_key(key).then_some((index, key))
            })
        })
        .collect();
    assert!(
        expected.len() >= 2,
        "fewer than two generated ordinary phones"
    );

    let (objects, missing) = sl_game::map::pb2_map_objects(&facility, &templates);
    let mut phones = Vec::new();
    let mut pair = Vec::new();
    for o in objects {
        let Some(component) = o.template.behaviour_index(landline::SCRIPT) else {
            continue;
        };
        let behaviour = &o.template.behaviours[component];
        if behaviour.path != o.template.object {
            continue;
        } // historical own-component selection
        let key = o.source_key.as_deref().expect("unqualified phone source");
        assert!(
            templates.nested_by_source.contains_key(key),
            "generated phone may not use room/path fallback"
        );
        let a = admitted
            .get(key)
            .expect("phone is not in approved ordinary authored cohort");
        assert!(
            behaviour.enabled && o.template.behaviours.len() == 1,
            "non-ordinary own phone template"
        );
        let room = facility
            .rooms
            .get(o.instance)
            .expect("phone must belong to generated room");
        let mut matches = room
            .identities
            .iter()
            .filter(|i| i.source_key.as_deref() == Some(key));
        let identity = matches.next().expect("phone missing from generated room");
        assert!(
            matches.next().is_none(),
            "ambiguous phone source in room instance"
        );
        assert!(identity.active && identity.active_self && !identity.extracted);
        assert_eq!(room.room, a["room_key"].as_str().unwrap());
        assert_eq!(o.path, a["path"].as_str().unwrap());
        assert_eq!(identity.path, o.path);
        assert_eq!(identity.object, o.template.object);
        assert_eq!(o.object.asset_id, identity.asset_id);
        let chain = a["chain"].as_array().unwrap();
        let owner = chain.last().unwrap();
        assert_eq!(owner["name"].as_str(), Some(o.template.object.as_str()));
        assert!(
            owner["game_object_key"].as_str().is_some()
                && owner["transform_key"].as_str().is_some()
        );
        let local = &a["parent_local"];
        assert_eq!(o.object.position, vecf::<3>(&local["local_position"]));
        assert_eq!(o.object.rotation, vecf::<4>(&local["local_rotation"]));
        assert_eq!(o.object.scale, vecf::<3>(&local["local_scale"]));
        assert_eq!(o.object.position, o.template.local_position);
        assert_eq!(o.object.rotation, o.template.local_rotation);
        assert_eq!(o.object.scale, o.template.local_scale);
        let relative = &a["room_relative"];
        let rotate_pos = rotate(room.rotation, vecf::<3>(&relative["local_position"]));
        let position: [f32; 3] = std::array::from_fn(|i| room.position[i] + rotate_pos[i]);
        let rotation = qmul(room.rotation, vecf::<4>(&relative["local_rotation"]));
        assert_eq!(o.world_position, identity.position);
        assert_eq!(o.world_rotation, identity.rotation);
        assert_eq!(o.world_scale, identity.scale);
        assert_eq!(o.world_position, position);
        assert_eq!(o.world_rotation, rotation);
        assert_eq!(o.world_scale, vecf::<3>(&relative["local_scale"]));
        if phones.len() < 2 {
            pair.push(json!({
                "source_key":key,"room_instance":o.instance,"room_key":room.room,"path":o.path,
                "owner":owner["game_object_key"],"transform":owner["transform_key"],
                "asset_id":identity.asset_id, "parent_local":local, "room_relative":relative,
                "world_position":o.world_position,"world_rotation":o.world_rotation,"world_scale":o.world_scale,
            }));
        }
        phones.push(o);
    }
    let observed: Vec<_> = phones
        .iter()
        .map(|o| (o.instance, o.source_key.as_deref().unwrap()))
        .collect();
    assert_eq!(
        observed, expected,
        "generated ordinary phone roster differs"
    );
    assert_ne!(observed[0], observed[1], "same generated phone twice");
    // Run ordinary phone naming state only over the verified phone cohort, never
    // spawn or apply state to other generated identities.
    let mut clock = 0;
    apply_spawn_state(&schema, &mut phones, &mut clock).unwrap();
    // Loaders read the profile after the first pin check. Refuse any drift before
    // publishing the pair or allowing the managed Host to start.
    verify_pins();
    assert_eq!(sha(&fs::read(&authored_path).unwrap()), AUTHORED_SHA);
    let log = PathBuf::from(
        std::env::var_os("SLFORGE_LANDLINE_PB2_PAIR_LOG").expect("fresh private pair receipt"),
    );
    assert!(log.is_absolute() && log.parent().unwrap().is_dir());
    let value = json!({
        "steam_build":27538155,"seed":facility.seed,"authored_sha256":AUTHORED_SHA,
        "scope":"scoped generated pair before managed host starts; not authority or delivery",
        "authority_admitted":false,"generated_phone_count":phones.len(),
        "unscoped_missing_count":missing.len(),"pair":pair,
    });
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(log)
        .unwrap();
    writeln!(file, "{}", serde_json::to_string_pretty(&value).unwrap()).unwrap();
    phones
        .into_iter()
        .take(2)
        .collect::<Vec<_>>()
        .try_into()
        .ok()
        .expect("two distinct scoped phones")
}

fn spawn_pb2_phones(f: &mut Harness, prechecked: [sl_game::map::MapObject; 2]) -> [Phone; 2] {
    prechecked.map(|placed| {
        let component = placed.template.behaviour_index(landline::SCRIPT).unwrap();
        let state_field = placed.template.behaviours[component]
            .sync_var_index("<CurState>k__BackingField")
            .expect("scoped phone state");
        let id = f.world.spawn(&mut f.server, placed.object, None, f.now);
        f.session.register_facility_object(
            id,
            &placed.template,
            placed.world_position,
            placed.world_rotation,
            None,
            &mut f.world,
        );
        Phone {
            id,
            position: placed.world_position,
            component,
            state_field,
        }
    })
}

fn assert_phone(f: &Harness, phone: &Phone, state: i32) {
    assert_eq!(f.session.phone_state(phone.id), Some(state));
    let object = f.world.get(phone.id).expect("registered phone object");
    assert_eq!(
        object.components[phone.component]
            .state()
            .sync_vars
            .get(phone.state_field),
        state.to_le_bytes()
    );
}

fn use_phone(f: &mut Harness, conn: ConnectionId, phone: &Phone) {
    assert!(
        f.session
            .interact_phone(conn, phone.id, 0, &f.players, &mut f.world, f.now)
    );
}

#[test]
#[ignore = "requires pinned local PB1 and exact Named/Greenfield SDK2 phone witness"]
fn installed_named_landline_delivers_only_state_changes_after_commit() {
    installed_landline_delivers_only_state_changes_after_commit(false);
}

#[test]
#[ignore = "requires exact PB2 build 27538155 scoped authored chain, pinned diagnostic data and installed witness"]
fn installed_pb2_landline_delivers_only_state_changes_after_commit() {
    installed_landline_delivers_only_state_changes_after_commit(true);
}

fn installed_landline_delivers_only_state_changes_after_commit(pb2: bool) {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let prechecked = pb2.then(pb2_phone_pair);
    let mut trace = Trace::new("witness.local.landline-named", "landline_used");
    let (mut f, _) = trace.start();
    let [a, b] = if let Some(pair) = prechecked {
        spawn_pb2_phones(&mut f, pair)
    } else {
        stock_phones(&mut f)
    };
    f.connect();
    f.connect_at(SECOND);
    assign_role(&mut f, PLAYER, role::CLASS_D);
    assign_role(&mut f, SECOND, role::SCIENTIST);
    assert!(f.server.is_ready(PLAYER) && f.server.is_ready(SECOND));
    let actor_a = live_identity(&f, PLAYER);
    let actor_b = live_identity(&f, SECOND);
    let native = trace.native.clone();
    let watch = f
        .server
        .plugin_events()
        .subscribe::<LandlineUsed>(move |v| {
            let actor = identity(v.connection_id, v.net_id, v.player_id, v.player_incarnation);
            native
                .lock()
                .unwrap()
                .push(format!("42;{actor};{};{}", v.phone_net_id, v.state));
        })
        .unwrap();

    place(&mut f, SECOND, b.position);
    place(
        &mut f,
        PLAYER,
        [a.position[0] + 20.0, a.position[1], a.position[2]],
    );
    use_phone(&mut f, PLAYER, &a); // Targets a phone, but fails distance verification.
    assert_phone(&f, &a, phone_state::IDLE);
    assert_phone(&f, &b, phone_state::IDLE);
    trace.stage(&mut f, &[], false);

    place(&mut f, PLAYER, a.position);
    use_phone(&mut f, PLAYER, &a);
    assert_phone(&f, &a, phone_state::DIALING_OUT);
    assert_phone(&f, &b, phone_state::RINGING);
    trace.assert_pending();
    trace.stage(&mut f, &[format!("42;{actor_a};{};1", a.id)], false);

    use_phone(&mut f, PLAYER, &a);
    assert_phone(&f, &a, phone_state::DIALING_OUT);
    trace.stage(&mut f, &[], false);

    use_phone(&mut f, SECOND, &b);
    assert_phone(&f, &b, phone_state::IN_CALL);
    trace.assert_pending();
    trace.stage(&mut f, &[format!("42;{actor_b};{};3", b.id)], false);
    f.now += 0.1;
    f.session
        .update_landline(&f.players, &mut f.world, &mut f.server, f.now, 0.1);
    assert_phone(&f, &a, phone_state::IN_CALL);
    trace.stage(&mut f, &[], false);

    trace.retire(&mut f);
    use_phone(&mut f, SECOND, &b);
    assert_phone(&f, &b, phone_state::DISCONNECTED);
    trace.assert_pending();
    trace.stage(&mut f, &[format!("42;{actor_b};{};5", b.id)], true);
    trace.stage(&mut f, &[], true);
    assert!(f.server.plugin_events().unsubscribe(watch));
    trace.report("LANDLINE_POST", 3, 2);
}

fn scp079_stock_phone_fixture(f: &mut Harness) -> ([Phone; 2], u8, u8, u16, i32) {
    use sl_game::scp079::{self, Cameras, Params};
    use sl_game::zones::coords;

    let root = PathBuf::from(std::env::var_os("SLRUSTED_TEST_DATA").expect("pinned PB1 assets"));
    let templates =
        sl_proto::Templates::load(&f.schema, &root.join("world/identities.json")).unwrap();
    let mapgen = MapGenData::load(root.join("world/mapgen.json")).unwrap();
    let facility = MapGenerator::new(&mapgen).unwrap().generate(12345);
    let data: Vec<HumanRoleData> =
        serde_json::from_slice(&std::fs::read(root.join("world/roles.json")).unwrap()).unwrap();
    let params = Params::from_roles(&data).expect("stock SCP-079 subroutines");
    let cameras = Cameras::build(&mapgen, &facility);
    let rooms = f.session.rooms_ref();
    let origin = cameras.default_camera(rooms).expect("stock initial camera");
    let initial = cameras
        .camera(origin)
        .expect("initial camera is not a map camera");
    let initial_room = rooms.room_position(initial.room).unwrap();
    let (mut map, _) = map_objects(&facility, &templates);
    let mut clock = 0;
    apply_spawn_state(&f.schema, &mut map, &mut clock).unwrap();
    let mut phones = Vec::new();
    for (index, placed) in map.iter().enumerate() {
        let Some(component) = placed.template.behaviour_index(landline::SCRIPT) else {
            continue;
        };
        let behaviour = &placed.template.behaviours[component];
        if behaviour.path != placed.template.object {
            continue;
        }
        let Some(room) = rooms.room_at(placed.world_position, None) else {
            continue;
        };
        let field = behaviour
            .sync_var_index("<CurState>k__BackingField")
            .expect("stock phone state");
        let actor_camera = cameras
            .closest_in_room(room, placed.world_position, |_| None)
            .and_then(|id| cameras.camera(id))
            .map(|camera| {
                let position = rooms.room_position(room).unwrap();
                let cost = scp079::switch_cost(
                    initial.position,
                    rooms.room_zone(initial.room),
                    coords(initial_room),
                    camera.position,
                    rooms.room_zone(room),
                    coords(position),
                );
                (camera.id, cost)
            });
        phones.push((index, component, field, room, actor_camera));
    }
    let ((a, ac, af, room, _), (b, bc, bf, other_room, _), camera, aux) = phones
        .iter()
        .filter_map(|&candidate| {
            let (camera, cost) = candidate.4?;
            if cost as f32 > params.aux_max[0] {
                return None;
            }
            let other = *phones.iter().find(|phone| phone.3 != candidate.3)?;
            Some((candidate, other, camera, cost))
        })
        .min_by_key(|(candidate, _, _, cost)| (*cost, candidate.0))
        .expect("affordable stock camera for one phone and a stock phone in another room");
    let mut registered = map
        .into_iter()
        .enumerate()
        .filter_map(|(index, placed)| {
            let (component, state_field, room) = if index == a {
                (ac, af, room)
            } else if index == b {
                (bc, bf, other_room)
            } else {
                return None;
            };
            let id = f.world.spawn(&mut f.server, placed.object, None, f.now);
            f.session.register_facility_object(
                id,
                &placed.template,
                placed.world_position,
                placed.world_rotation,
                Some(room),
                &mut f.world,
            );
            assert!(f.session.phone_handles(id));
            Some((
                index,
                Phone {
                    id,
                    position: placed.world_position,
                    component,
                    state_field,
                },
            ))
        })
        .collect::<Vec<_>>();
    registered.sort_by_key(|(index, _)| *index != a);
    let [local, remote]: [Phone; 2] = registered
        .into_iter()
        .map(|(_, p)| p)
        .collect::<Vec<_>>()
        .try_into()
        .ok()
        .expect("two distinct stock phones");
    assert_eq!(cameras.room_of(camera), Some(room));
    let indices = (params.camera, params.phone);
    f.session.set_scp079(params, cameras);
    ([local, remote], indices.0, indices.1, camera, aux)
}

fn scp079_landline_subroutine(f: &mut Harness, index: u8, payload: Vec<u8>) {
    use sl_game::subroutines::SubroutineMessage;
    let message = SubroutineMessage {
        index,
        target: f.players.get(PLAYER).expect("live SCP-079").player_id,
        role: role::SCP_079,
        payload,
    };
    let mut writer = mirror_proto::NetworkWriter::new();
    message.write(&mut writer);
    f.session
        .on_subroutine(
            PLAYER,
            writer.as_bytes(),
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
        )
        .expect("stock SCP-079 subroutine");
}

fn stock_phone_reference(phone: Option<&Phone>) -> Vec<u8> {
    let mut writer = mirror_proto::NetworkWriter::new();
    writer.write_u32(phone.map_or(0, |p| p.id));
    if let Some(phone) = phone {
        writer.write_u8(u8::try_from(phone.component).expect("stock component index"));
    }
    writer.into_bytes()
}

fn scp079_phone_updates(f: &mut Harness, phone_index: u8) -> Vec<Vec<u8>> {
    use sl_game::subroutines::{SUBROUTINE_MESSAGE, SubroutineMessage};
    let actor = f.players.get(PLAYER).expect("live SCP-079").player_id;
    let mut payloads = Vec::new();
    f.server.flush(f.now);
    while let Some(packet) = f.server.poll_transmit() {
        if packet.conn != PLAYER {
            continue;
        }
        for message in unbatch(&packet.data).expect("stock Mirror frame").1 {
            let (id, body) = mirror_proto::unpack(message).expect("stock Mirror message");
            if id != mirror_proto::message_id(SUBROUTINE_MESSAGE) {
                continue;
            }
            let update = SubroutineMessage::read(&mut mirror_proto::NetworkReader::new(body))
                .expect("stock subroutine RPC");
            if update.role == role::SCP_079 && update.index == phone_index && update.target == actor
            {
                payloads.push(update.payload);
            }
        }
    }
    payloads
}

#[test]
#[ignore = "requires pinned local PB1 and exact Named/Greenfield SDK2 phone witness"]
fn installed_named_scp079_landline_publishes_only_committed_phone_changes() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let mut trace = Trace::new("witness.local.landline-named", "landline_used");
    let (mut f, _) = trace.start();
    let ([near, far], camera_index, phone_index, camera, need_aux) =
        scp079_stock_phone_fixture(&mut f);
    let actor = f.connect_at(PLAYER);
    let human = f.connect_at(SECOND);
    f.session
        .set_scp079_ids(PLAYER, actor.player_id, actor.net_id);
    f.session
        .set_scp079_ids(SECOND, human.player_id, human.net_id);
    assign_role(&mut f, PLAYER, role::SCP_079);
    assign_role(&mut f, SECOND, role::CLASS_D);
    assert!(f.server.is_ready(PLAYER) && f.server.is_ready(SECOND));
    assert!(f.session.scp079_camera(PLAYER).is_some());
    for _ in 0..400 {
        if f.session.scp079_aux(PLAYER).unwrap() >= need_aux as f32 {
            break;
        }
        f.tick(0.25);
    }
    assert!(f.session.scp079_aux(PLAYER).unwrap() >= need_aux as f32);
    let mut switch = mirror_proto::NetworkWriter::new();
    switch.write_u8(0).write_u16(camera);
    scp079_landline_subroutine(&mut f, camera_index, switch.into_bytes());
    assert_eq!(f.session.scp079_camera(PLAYER), Some(camera));
    place(&mut f, SECOND, far.position);
    let actor_id = live_identity(&f, PLAYER);
    let human_id = live_identity(&f, SECOND);
    let native = trace.native.clone();
    let watch = f
        .server
        .plugin_events()
        .subscribe::<LandlineUsed>(move |v| {
            let actor = identity(v.connection_id, v.net_id, v.player_id, v.player_incarnation);
            native
                .lock()
                .unwrap()
                .push(format!("42;{actor};{};{}", v.phone_net_id, v.state));
        })
        .unwrap();
    let _ = scp079_phone_updates(&mut f, phone_index);

    scp079_landline_subroutine(&mut f, phone_index, stock_phone_reference(Some(&far)));
    assert_phone(&f, &near, phone_state::IDLE);
    assert_phone(&f, &far, phone_state::IDLE);
    assert_eq!(
        scp079_phone_updates(&mut f, phone_index),
        [stock_phone_reference(None)]
    );
    trace.stage(&mut f, &[], false);

    scp079_landline_subroutine(&mut f, phone_index, stock_phone_reference(Some(&near)));
    assert_phone(&f, &near, phone_state::DIALING_OUT);
    assert_phone(&f, &far, phone_state::RINGING);
    assert_eq!(
        scp079_phone_updates(&mut f, phone_index),
        [stock_phone_reference(Some(&near))]
    );
    trace.assert_pending();
    trace.stage(&mut f, &[format!("42;{actor_id};{};1", near.id)], false);

    scp079_landline_subroutine(&mut f, phone_index, stock_phone_reference(Some(&near)));
    assert_phone(&f, &near, phone_state::DIALING_OUT);
    assert_eq!(
        scp079_phone_updates(&mut f, phone_index),
        [stock_phone_reference(Some(&near))]
    );
    trace.stage(&mut f, &[], false);

    use_phone(&mut f, SECOND, &far);
    assert_phone(&f, &far, phone_state::IN_CALL);
    trace.assert_pending();
    trace.stage(&mut f, &[format!("42;{human_id};{};3", far.id)], false);
    f.now += 0.1;
    f.session
        .update_landline(&f.players, &mut f.world, &mut f.server, f.now, 0.1);
    assert_phone(&f, &near, phone_state::IN_CALL);
    trace.stage(&mut f, &[], false);

    scp079_landline_subroutine(&mut f, phone_index, stock_phone_reference(None));
    assert_phone(&f, &near, phone_state::DISCONNECTED);
    assert_phone(&f, &far, phone_state::DISCONNECTED);
    assert_eq!(
        scp079_phone_updates(&mut f, phone_index),
        [stock_phone_reference(None)]
    );
    trace.assert_pending();
    trace.stage(&mut f, &[format!("42;{actor_id};{};5", near.id)], false);

    // Advance only the landline timer past the extracted cooldown; no
    // other gameplay state or phone state is forced by the harness.
    for _ in 0..120 {
        if [near.id, far.id]
            .into_iter()
            .all(|id| f.session.phone_state(id) == Some(phone_state::IDLE))
        {
            break;
        }
        f.now += 0.25;
        f.session
            .update_landline(&f.players, &mut f.world, &mut f.server, f.now, 0.25);
    }
    assert_phone(&f, &near, phone_state::IDLE);
    assert_phone(&f, &far, phone_state::IDLE);
    trace.stage(&mut f, &[], false);
    trace.retire(&mut f);
    scp079_landline_subroutine(&mut f, phone_index, stock_phone_reference(Some(&near)));
    assert_phone(&f, &near, phone_state::DIALING_OUT);
    assert_eq!(
        scp079_phone_updates(&mut f, phone_index),
        [stock_phone_reference(Some(&near))]
    );
    trace.assert_pending();
    trace.stage(&mut f, &[format!("42;{actor_id};{};1", near.id)], true);
    trace.stage(&mut f, &[], true);
    assert!(f.server.plugin_events().unsubscribe(watch));
    trace.report("LANDLINE_079", 4, 3);
}

/// The exact old d00e8544 GameHost must independently prove its advertised 560-byte
/// table; this installed arm only establishes attributable startup/refusal and ACK.
#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
#[test]
#[ignore = "requires exact prior full-560 GameHost, pinned SDK2 witness and offline guard"]
fn installed_old_560_local_observations_gate() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let case = std::env::var("SLFORGE_LOCAL_OBSERVATIONS_CASE").unwrap();
    assert!(matches!(case.as_str(), "old-on" | "old-off"));
    let requested = std::env::var_os("SLFORGE_PRIVATE_LOCAL_OBSERVATIONS_POST");
    assert_eq!(
        requested.as_deref(),
        (case == "old-on").then_some(std::ffi::OsStr::new("1"))
    );
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_THROWN_GRENADE_POST").as_deref(),
        Ok("1")
    );
    let path = |name| PathBuf::from(std::env::var_os(name).expect(name));
    let log = path("SLFORGE_LOCAL_OBSERVATIONS_LOG");
    let root = path("SLFORGE_PUBLIC_API_FIXTURE").canonicalize().unwrap();
    assert!(log.is_absolute() && log.parent().unwrap().is_dir() && !log.exists());
    let manifest = root.join("plugins/witness.local.landline-named/plugin.json");
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(manifest).unwrap()).unwrap();
    assert_eq!(
        manifest["entryType"].as_str(),
        Some("LandlineObservationProbe")
    );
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

        host: path("SLFORGE_GAMEPLAY_HOST").canonicalize().unwrap(),
        nethost: path("SLFORGE_NETHOST").canonicalize().unwrap(),
        plugins: scope.plugins.clone(),
    };
    let mut server = MirrorServer::new(Default::default());
    let running = Runtime::start(&settings, vec![scope], &mut server);
    if case == "old-on" {
        assert!(
            running.is_none(),
            "old 560 provider may not silently start an explicitly requested 576 cohort"
        );
    } else {
        let mut running = running.expect("old 560 must still start with new option absent");
        assert!(running.greenfield.is_some());
        running.shutdown_with_bus(server.plugin_events());
        assert!(running.shutdown && running.greenfield.is_none());
    }
    assert_eq!(std::fs::read_to_string(log).unwrap(), "enable\ndisable\n");
    println!("LOCAL_OBSERVATIONS_OLD_560_PASS case={case}");
}
