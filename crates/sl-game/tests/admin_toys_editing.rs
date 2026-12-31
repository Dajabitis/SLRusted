//! Admin toy editing: every type's SyncVar setters, the parent chain (`RpcChangeParent`), the
//! initial state late joiners receive, speaker audio and round-restart cleanup. Needs the
//! extracted data (skipped when absent).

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
use std::{path::Path, sync::Arc};

use mirror_proto::{
    Message, NetworkReader, component::serialize_server, function_hash, message_id, unbatch, unpack,
};
use sl_game::admin_toys::{AUDIO_MESSAGE, AdminToys, PlacedKind, PlacedToy, Pose, ToyKind};
use sl_game::geometry::{euler, rotate};
use sl_game::player::{PlayerConfig, PlayerFactory};
use sl_game::players::Players;
use sl_game::waypoints::Waypoints;
use sl_net::world::{NetObject, World};
use sl_net::{ConnectionId, MirrorServer, ServerConfig};

/// `AdminToyBase.RpcChangeParent`'s Weaver hash.
const RPC_CHANGE_PARENT: u16 = 6504;

struct Fixture {
    toys: AdminToys,
    world: World,
    server: MirrorServer,
    waypoints: Waypoints,
    templates: sl_proto::Templates,
}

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
    let mut toys = AdminToys::with_schema(schema);
    toys.set_camera_map_count(Some(100));
    let (loaded, missing) = toys.load(&templates);
    assert_eq!(loaded, 15, "missing: {missing:?}");
    let mut world = World::new();
    let mut server = MirrorServer::new(ServerConfig::default());
    server.on_connected(1, 0.0);
    world.add_player(&mut server, 1, NetObject::new(0, 1, vec![]), 0.0);
    Some(Fixture {
        toys,
        world,
        server,
        waypoints: Waypoints::default(),
        templates,
    })
}

impl Fixture {
    fn spawn(&mut self, kind: ToyKind, args: &[&str], now: f64) -> u32 {
        self.toys
            .spawn(
                kind,
                1,
                args,
                Pose {
                    camera: [0.0, 2.0, 0.0],
                    camera_rotation: [0.0, 0.0, 0.0, 1.0],
                    feet: [0.0, 0.0, 0.0],
                    yaw: 0.0,
                    fpc: true,
                    room: [0, 0, 0],
                },
                None,
                &mut self.world,
                &mut self.waypoints,
                &mut self.server,
                now,
            )
            .unwrap()
    }

    fn template(&self, kind: ToyKind) -> &sl_proto::ObjectTemplate {
        self.templates
            .prefabs
            .values()
            .find(|t| t.object == kind.prefab())
            .unwrap()
    }

    fn var(&self, net_id: u32, kind: ToyKind, name: &str) -> Vec<u8> {
        let template = self.template(kind);
        let component = template.behaviour_index(kind.script()).unwrap();
        let index = template.behaviours[component].sync_var_index(name).unwrap();
        let object = self.world.get(net_id).unwrap();
        object.components[component]
            .state()
            .sync_vars
            .get(index)
            .to_vec()
    }

    fn tail(&self, net_id: u32, kind: ToyKind) -> Vec<u8> {
        let template = self.template(kind);
        let component = template.behaviour_index(kind.script()).unwrap();
        self.world.get(net_id).unwrap().components[component]
            .state()
            .initial_tail
            .clone()
    }

    /// Every decoded message sent to `conn` on the next flush.
    fn sent(&mut self, conn: ConnectionId, now: f64) -> Vec<Message> {
        self.server.flush(now);
        let mut out = Vec::new();
        while let Some(t) = self.server.poll_transmit() {
            if t.conn != conn {
                continue;
            }
            for m in unbatch(&t.data).unwrap().1 {
                out.push(Message::decode(m).unwrap().unwrap());
            }
        }
        out
    }

    fn rpcs(&mut self, now: f64) -> Vec<mirror_proto::RemoteCall> {
        self.sent(1, now)
            .into_iter()
            .filter_map(|m| match m {
                Message::Rpc(call) => Some(call),
                _ => None,
            })
            .collect()
    }
}

#[test]
fn base_transform_smoothing_and_static_sync() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    let toy = f.spawn(ToyKind::PrimitiveObject, &["PrimitiveObject", "Cube"], 0.0);
    assert!(f.toys.set_transform(
        toy,
        Some([5.0, 6.0, 7.0]),
        Some(euler(0.0, 90.0, 0.0)),
        Some([2.0, 3.0, 4.0]),
        &mut f.world,
        &mut f.waypoints,
        None,
        &mut f.server,
        1.0,
    ));
    let bytes = f.var(toy, ToyKind::PrimitiveObject, "Position");
    let mut r = NetworkReader::new(&bytes);
    assert_eq!(
        [
            r.read_f32().unwrap(),
            r.read_f32().unwrap(),
            r.read_f32().unwrap()
        ],
        [5.0, 6.0, 7.0]
    );
    let bytes = f.var(toy, ToyKind::PrimitiveObject, "Scale");
    let mut r = NetworkReader::new(&bytes);
    assert_eq!(
        [
            r.read_f32().unwrap(),
            r.read_f32().unwrap(),
            r.read_f32().unwrap()
        ],
        [2.0, 3.0, 4.0]
    );
    let object = f.world.get(toy).unwrap();
    assert_eq!(object.position, [5.0, 6.0, 7.0]);
    assert_eq!(object.scale, [2.0, 3.0, 4.0]);
    // Non-finite input is rejected without touching the state.
    assert!(!f.toys.set_transform(
        toy,
        Some([f32::NAN, 0.0, 0.0]),
        None,
        None,
        &mut f.world,
        &mut f.waypoints,
        None,
        &mut f.server,
        1.0,
    ));
    assert!(f.toys.set_smoothing(toy, 60, &mut f.world));
    assert_eq!(
        f.var(toy, ToyKind::PrimitiveObject, "MovementSmoothing"),
        [60]
    );
    assert_eq!(f.toys.smoothing(toy), 60);
    // `Time.deltaTime * smoothing * SmoothingMultiplier (0.3)`.
    assert!((AdminToys::smoothing_factor(60, 0.016) - 0.288).abs() < 1e-6);
    assert!(f.toys.set_static(toy, true, &mut f.world, &mut f.waypoints));
    assert_eq!(f.var(toy, ToyKind::PrimitiveObject, "IsStatic"), [1]);
    assert!(f.toys.is_static(toy));
    // Unknown ids are refused.
    assert!(!f.toys.set_smoothing(9999, 1, &mut f.world));
    assert!(
        !f.toys
            .set_static(9999, true, &mut f.world, &mut f.waypoints)
    );
}

/// A client moves every toy that is not static in every frame, so blocks of a map are static
/// except while they are being moved.
#[test]
fn placed_toys_rest_unless_they_move() {
    let Some(mut f) = fixture() else { return };
    let placed = |kind, is_static| PlacedToy {
        kind,
        position: [1.0, 2.0, 3.0],
        rotation: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0; 3],
        smoothing: 60,
        is_static,
        room: [0; 3],
        hidden: false,
        parent: 0,
        parent_toy: None,
        local: None,
    };
    let cube = PlacedKind::Primitive {
        shape: 3,
        color: [1.0; 4],
        flags: 3,
    };
    let waypoint = PlacedKind::Waypoint {
        priority: 0.0,
        visualize: false,
    };
    let toys = [placed(cube, false), placed(waypoint, false)];
    let ids = f.toys.spawn_placed(
        &toys,
        None,
        &mut f.world,
        &mut f.waypoints,
        &mut f.server,
        0.0,
    );
    let ids: Vec<u32> = ids.into_iter().map(Result::unwrap).collect();
    let is_static = |f: &Fixture| f.var(ids[0], ToyKind::PrimitiveObject, "IsStatic");
    assert_eq!(is_static(&f), [1]);
    assert_eq!(f.var(ids[1], ToyKind::Waypoint, "IsStatic"), [0]);
    let shift = |f: &mut Fixture, x: f32, now: f64| {
        assert!(f.toys.set_transform(
            ids[0],
            Some([x, 0.0, 0.0]),
            None,
            None,
            &mut f.world,
            &mut f.waypoints,
            None,
            &mut f.server,
            now,
        ));
        f.toys.rest(&mut f.world, now);
    };
    shift(&mut f, 5.0, 10.0);
    assert_eq!(is_static(&f), [0], "clients follow it");
    shift(&mut f, 6.0, 10.8);
    f.toys.rest(&mut f.world, 11.5);
    assert_eq!(is_static(&f), [0], "it may still be gliding");
    f.toys.rest(&mut f.world, 11.9);
    assert_eq!(is_static(&f), [1]);
    shift(&mut f, 7.0, 20.0);
    assert_eq!(is_static(&f), [0]);
    // Whoever sets the flag decides.
    f.toys
        .set_static(ids[0], false, &mut f.world, &mut f.waypoints);
    f.toys.rest(&mut f.world, 30.0);
    assert_eq!(is_static(&f), [0]);
}

#[test]
fn primitive_type_color_and_flags_update() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    let toy = f.spawn(
        ToyKind::PrimitiveObject,
        &[
            "PrimitiveObject",
            "Cube",
            "#ff0000",
            "1",
            "Collidable, Visible",
        ],
        0.0,
    );
    assert!(f.toys.set_primitive_type(toy, 2, &mut f.world, None)); // Cylinder
    let bytes = f.var(toy, ToyKind::PrimitiveObject, "PrimitiveType");
    let mut r = NetworkReader::new(&bytes);
    assert_eq!(r.read_i32().unwrap(), 2);
    assert!(!f.toys.set_primitive_type(toy, 11, &mut f.world, None));
    assert!(!f.toys.set_primitive_type(toy, -1, &mut f.world, None));
    assert!(
        f.toys
            .set_primitive_color(toy, [0.0, 1.0, 0.0, 0.5], &mut f.world)
    );
    let bytes = f.var(toy, ToyKind::PrimitiveObject, "MaterialColor");
    let mut r = NetworkReader::new(&bytes);
    assert_eq!(
        [
            r.read_f32().unwrap(),
            r.read_f32().unwrap(),
            r.read_f32().unwrap(),
            r.read_f32().unwrap()
        ],
        [0.0, 1.0, 0.0, 0.5]
    );
    assert!(
        !f.toys
            .set_primitive_color(toy, [f32::INFINITY, 0.0, 0.0, 1.0], &mut f.world)
    );
    // Invisible but collidable: only the Collidable bit.
    assert!(f.toys.set_primitive_flags(toy, 1, &mut f.world, None));
    assert_eq!(f.var(toy, ToyKind::PrimitiveObject, "PrimitiveFlags"), [1]);
    // The setters only apply to primitives.
    let light = f.spawn(ToyKind::LightSource, &["LightSource"], 1.0);
    assert!(!f.toys.set_primitive_type(light, 0, &mut f.world, None));
    assert!(!f.toys.set_primitive_flags(light, 3, &mut f.world, None));
}

#[test]
fn light_sync_vars_update() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    let toy = f.spawn(ToyKind::LightSource, &["LightSource"], 0.0);
    // The prefab defaults: intensity 1, range 10, white, Hard shadows, Spot, spot angle 30.
    let bytes = f.var(toy, ToyKind::LightSource, "LightIntensity");
    let mut r = NetworkReader::new(&bytes);
    assert_eq!(r.read_f32().unwrap(), 1.0);
    let bytes = f.var(toy, ToyKind::LightSource, "LightRange");
    let mut r = NetworkReader::new(&bytes);
    assert_eq!(r.read_f32().unwrap(), 10.0);
    let bytes = f.var(toy, ToyKind::LightSource, "ShadowType");
    let mut r = NetworkReader::new(&bytes);
    assert_eq!(r.read_i32().unwrap(), 1, "LightShadows.Hard");
    let bytes = f.var(toy, ToyKind::LightSource, "LightType");
    let mut r = NetworkReader::new(&bytes);
    assert_eq!(
        r.read_i32().unwrap(),
        2,
        "LightType.Point (the prefab default)"
    );
    let bytes = f.var(toy, ToyKind::LightSource, "SpotAngle");
    let mut r = NetworkReader::new(&bytes);
    assert_eq!(r.read_f32().unwrap(), 30.0);

    use serde_json::json;
    for (field, value) in [
        ("LightIntensity", json!(5.0)),
        ("LightRange", json!(25.0)),
        (
            "LightColor",
            json!({"r": 1.0, "g": 0.0, "b": 0.0, "a": 1.0}),
        ),
        ("ShadowType", json!(2)),
        ("ShadowStrength", json!(0.8)),
        // Point is already the prefab default; Directional changes it.
        ("LightType", json!(1)),
        ("LightShape", json!(1)),
        ("SpotAngle", json!(60.0)),
        ("InnerSpotAngle", json!(20.0)),
    ] {
        assert!(
            f.toys.set_light_var(toy, field, value, &mut f.world),
            "{field}"
        );
    }
    let bytes = f.var(toy, ToyKind::LightSource, "LightIntensity");
    let mut r = NetworkReader::new(&bytes);
    assert_eq!(r.read_f32().unwrap(), 5.0);
    let bytes = f.var(toy, ToyKind::LightSource, "LightType");
    let mut r = NetworkReader::new(&bytes);
    assert_eq!(r.read_i32().unwrap(), 1, "Directional");
    assert!(
        !f.toys
            .set_light_var(toy, "NotAField", json!(0), &mut f.world)
    );
    let text = f.spawn(ToyKind::Text, &["Text", "hi"], 1.0);
    assert!(
        !f.toys
            .set_light_var(text, "LightIntensity", json!(1.0), &mut f.world)
    );
}

#[test]
fn text_format_size_and_arguments_sync() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    let toy = f.spawn(ToyKind::Text, &["Text", "Hello", "world"], 0.0);
    let bytes = f.var(toy, ToyKind::Text, "_textFormat");
    let mut r = NetworkReader::new(&bytes);
    assert_eq!(r.read_string().unwrap().as_deref(), Some("Hello world"));
    let bytes = f.var(toy, ToyKind::Text, "_displaySize");
    let mut r = NetworkReader::new(&bytes);
    assert_eq!(
        [r.read_f32().unwrap(), r.read_f32().unwrap()],
        [200.0, 50.0]
    );

    // Unicode (Cyrillic, CJK) survives the UTF-8 wire encoding.
    assert!(f.toys.set_text(
        toy,
        Some("Привет, 世界! <color=red>{0}</color>"),
        &mut f.world
    ));
    let bytes = f.var(toy, ToyKind::Text, "_textFormat");
    let mut r = NetworkReader::new(&bytes);
    assert_eq!(
        r.read_string().unwrap().as_deref(),
        Some("Привет, 世界! <color=red>{0}</color>")
    );
    // Empty and null both render nothing.
    assert!(f.toys.set_text(toy, Some(""), &mut f.world));
    assert!(f.toys.set_text(toy, None, &mut f.world));
    let bytes = f.var(toy, ToyKind::Text, "_textFormat");
    let mut r = NetworkReader::new(&bytes);
    assert_eq!(r.read_string().unwrap(), None);
    // Mirror's WriteString bound is the only limit.
    let long = "x".repeat(mirror_proto::buffer::MAX_STRING_LENGTH + 1);
    assert!(!f.toys.set_text(toy, Some(&long), &mut f.world));

    assert!(f.toys.set_text_size(toy, [300.0, 80.0], &mut f.world));
    let bytes = f.var(toy, ToyKind::Text, "_displaySize");
    let mut r = NetworkReader::new(&bytes);
    assert_eq!(
        [r.read_f32().unwrap(), r.read_f32().unwrap()],
        [300.0, 80.0]
    );
    assert!(!f.toys.set_text_size(toy, [f32::NAN, 1.0], &mut f.world));

    // The Arguments SyncList: replace, then read the items back as Mirror strings.
    let args = ["первый".to_owned(), "second".to_owned()];
    assert!(f.toys.set_text_arguments(toy, &args, &mut f.world));
    let template = f.template(ToyKind::Text);
    let component = template.behaviour_index(ToyKind::Text.script()).unwrap();
    let object = f.world.get(toy).unwrap();
    let list = &object.components[component].state().lists[0];
    assert_eq!(list.items().len(), 2);
    for (item, expected) in list.items().iter().zip(args) {
        let mut r = NetworkReader::new(item);
        assert_eq!(r.read_string().unwrap().as_deref(), Some(expected.as_str()));
    }
    assert!(list.has_changes(), "the observers get a delta");
    assert!(f.toys.set_text_arguments(toy, &[], &mut f.world));
    let object = f.world.get(toy).unwrap();
    assert!(
        object.components[component].state().lists[0]
            .items()
            .is_empty()
    );
}

#[test]
fn capybara_interactable_speaker_and_waypoint_setters() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    use serde_json::json;

    let capybara = f.spawn(ToyKind::Capybara, &["Capybara"], 0.0);
    assert_eq!(f.var(capybara, ToyKind::Capybara, "CollisionsEnabled"), [1]);
    assert!(
        f.toys
            .set_capybara_collisions(capybara, false, &mut f.world, None)
    );
    assert_eq!(f.var(capybara, ToyKind::Capybara, "CollisionsEnabled"), [0]);
    assert!(
        !f.toys
            .set_capybara_collisions(9999, true, &mut f.world, None)
    );

    let interactable = f.spawn(
        ToyKind::InvisibleInteractable,
        &["Interactable", "Sphere", "2"],
        1.0,
    );
    assert!(f.toys.can_search(interactable));
    assert!(
        f.toys
            .set_interactable_locked(interactable, true, &mut f.world)
    );
    assert!(!f.toys.can_search(interactable));
    assert_eq!(
        f.var(interactable, ToyKind::InvisibleInteractable, "IsLocked"),
        [1]
    );
    assert!(
        f.toys
            .set_interactable_duration(interactable, 5.0, &mut f.world)
    );
    let bytes = f.var(
        interactable,
        ToyKind::InvisibleInteractable,
        "InteractionDuration",
    );
    let mut r = NetworkReader::new(&bytes);
    assert_eq!(r.read_f32().unwrap(), 5.0);
    assert!(
        !f.toys
            .set_interactable_duration(interactable, f32::NAN, &mut f.world)
    );
    // Duration 0 is an instant interaction, not a search.
    assert!(
        f.toys
            .set_interactable_duration(interactable, 0.0, &mut f.world)
    );
    assert!(!f.toys.can_search(interactable));

    let speaker = f.spawn(ToyKind::Speaker, &["Speaker"], 2.0);
    assert!(f.toys.set_speaker_controller(speaker, 7, &mut f.world));
    assert_eq!(f.var(speaker, ToyKind::Speaker, "ControllerId"), [7]);
    for (field, value) in [
        ("IsSpatial", json!(false)),
        ("Volume", json!(0.5)),
        ("MinDistance", json!(2.0)),
        ("MaxDistance", json!(30.0)),
    ] {
        assert!(
            f.toys.set_speaker_var(speaker, field, value, &mut f.world),
            "{field}"
        );
    }
    assert!(
        !f.toys
            .set_speaker_var(speaker, "Nope", json!(0), &mut f.world)
    );
    assert!(!f.toys.set_speaker_controller(capybara, 1, &mut f.world));

    let waypoint = f.spawn(ToyKind::Waypoint, &["Waypoint", "10", "20", "30", "5"], 3.0);
    // Bounds clamp to MaxBounds and take the absolute value.
    assert!(f.toys.set_waypoint_bounds(
        waypoint,
        [300.0, -5.0, 10.0],
        &mut f.world,
        &mut f.waypoints
    ));
    let bytes = f.var(waypoint, ToyKind::Waypoint, "BoundsSize");
    let mut r = NetworkReader::new(&bytes);
    let bounds = [
        r.read_f32().unwrap(),
        r.read_f32().unwrap(),
        r.read_f32().unwrap(),
    ];
    assert!((bounds[0] - 255.9961).abs() < 1e-4);
    assert_eq!(bounds[1], 5.0);
    assert_eq!(bounds[2], 10.0);
    assert!(
        f.toys
            .set_waypoint_priority(waypoint, -3.0, &mut f.world, &mut f.waypoints)
    );
    let bytes = f.var(waypoint, ToyKind::Waypoint, "Priority");
    let mut r = NetworkReader::new(&bytes);
    assert_eq!(r.read_f32().unwrap(), -3.0);
    assert!(f.toys.set_waypoint_visualize(waypoint, true, &mut f.world));
    assert_eq!(f.var(waypoint, ToyKind::Waypoint, "VisualizeBounds"), [1]);
    assert!(
        !f.toys
            .set_waypoint_bounds(speaker, [1.0; 3], &mut f.world, &mut f.waypoints)
    );
    // The waypoint pose follows the toy.
    assert!(f.toys.set_transform(
        waypoint,
        Some([50.0, 0.0, 0.0]),
        None,
        None,
        &mut f.world,
        &mut f.waypoints,
        None,
        &mut f.server,
        4.0,
    ));
    let rel = f.waypoints.relative([51.0, 0.0, 0.0]);
    let world = f.waypoints.world(&rel);
    assert!((world[0] - 51.0).abs() < 0.01, "{world:?}");
}

#[test]
fn parenting_syncs_rpc_tail_and_world_pose() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    let parent = f.spawn(ToyKind::PrimitiveObject, &["PrimitiveObject", "Cube"], 0.0);
    let child = f.spawn(ToyKind::Text, &["Text", "riding"], 0.1);
    assert!(f.toys.set_transform(
        parent,
        Some([10.0, 0.0, 0.0]),
        Some(euler(0.0, 90.0, 0.0)),
        Some([3.0; 3]),
        &mut f.world,
        &mut f.waypoints,
        None,
        &mut f.server,
        1.0,
    ));
    assert!(f.toys.set_transform(
        child,
        Some([1.0, 0.0, 0.0]),
        None,
        Some([2.0; 3]),
        &mut f.world,
        &mut f.waypoints,
        None,
        &mut f.server,
        1.1,
    ));
    assert!(f.toys.set_parent(
        child,
        parent,
        &mut f.world,
        &mut f.waypoints,
        None,
        &mut f.server,
        2.0
    ));
    // `RpcChangeParent(uint)` to the observers.
    let rpcs = f.rpcs(2.0);
    let change = rpcs
        .iter()
        .find(|c| c.net_id == child && c.function_hash == RPC_CHANGE_PARENT)
        .expect("RpcChangeParent");
    assert_eq!(
        change.function_hash,
        function_hash("System.Void AdminToys.AdminToyBase::RpcChangeParent(System.UInt32)")
    );
    let mut r = NetworkReader::new(&change.payload);
    assert_eq!(r.read_u32().unwrap(), parent);
    // The initial tail carries the parent id for late joiners.
    assert_eq!(f.tail(child, ToyKind::Text)[..4], parent.to_le_bytes());
    // World pose: the local pose under the parent's rotation and scale, which `SetParent` with
    // `worldPositionStays: false` also puts on the distance between them.
    let (position, _, scale) = f.toys.world_pose(child, &f.world).unwrap();
    let expected = sl_game::geometry::add(
        [10.0, 0.0, 0.0],
        rotate(euler(0.0, 90.0, 0.0), [3.0, 0.0, 0.0]),
    );
    for i in 0..3 {
        assert!(
            (position[i] - expected[i]).abs() < 1e-5,
            "{position:?} vs {expected:?}"
        );
        assert!((scale[i] - 6.0).abs() < 1e-5, "{scale:?}");
    }
    // The SyncVars keep the LOCAL pose.
    let bytes = f.var(child, ToyKind::Text, "Position");
    let mut r = NetworkReader::new(&bytes);
    assert_eq!(
        [
            r.read_f32().unwrap(),
            r.read_f32().unwrap(),
            r.read_f32().unwrap()
        ],
        [1.0, 0.0, 0.0]
    );
    // Moving the parent moves the child's world pose.
    assert!(f.toys.set_transform(
        parent,
        Some([20.0, 0.0, 0.0]),
        None,
        None,
        &mut f.world,
        &mut f.waypoints,
        None,
        &mut f.server,
        3.0,
    ));
    let (position, _, _) = f.toys.world_pose(child, &f.world).unwrap();
    assert!((position[0] - 20.0).abs() < 1e-5);

    // Cycles and self-parenting are refused; unknown parents too.
    assert!(!f.toys.set_parent(
        parent,
        child,
        &mut f.world,
        &mut f.waypoints,
        None,
        &mut f.server,
        4.0
    ));
    assert!(!f.toys.set_parent(
        child,
        child,
        &mut f.world,
        &mut f.waypoints,
        None,
        &mut f.server,
        4.0
    ));
    assert!(!f.toys.set_parent(
        child,
        9999,
        &mut f.world,
        &mut f.waypoints,
        None,
        &mut f.server,
        4.0
    ));

    // Destroying the parent unparents the child (RpcChangeParent(0), tail 0).
    f.toys
        .destroy(parent, &mut f.world, &mut f.waypoints, &mut f.server, 5.0);
    let rpcs = f.rpcs(5.0);
    let unparent = rpcs
        .iter()
        .find(|c| c.net_id == child && c.function_hash == RPC_CHANGE_PARENT)
        .expect("the child is unparented");
    let mut r = NetworkReader::new(&unparent.payload);
    assert_eq!(r.read_u32().unwrap(), 0);
    assert_eq!(f.tail(child, ToyKind::Text)[..4], [0, 0, 0, 0]);
    let (position, _, scale) = f.toys.world_pose(child, &f.world).unwrap();
    assert_eq!(position, [1.0, 0.0, 0.0]);
    assert_eq!(scale, [2.0; 3]);
}

#[test]
fn parenting_to_a_non_toy_object_resolves_its_pose() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    // `ServerParentId` names any NetworkIdentity: a map object (a door, a chamber) works too.
    let mut anchor = NetObject::new(0, 777, vec![]);
    anchor.position = [30.0, 5.0, -10.0];
    anchor.rotation = euler(0.0, 180.0, 0.0);
    anchor.scale = [2.0; 3];
    let anchor_id = f.world.spawn(&mut f.server, anchor, None, 0.0);
    let child = f.spawn(ToyKind::Text, &["Text", "on a door"], 0.1);
    assert!(f.toys.set_transform(
        child,
        Some([1.0, 0.0, 0.0]),
        None,
        None,
        &mut f.world,
        &mut f.waypoints,
        None,
        &mut f.server,
        0.2,
    ));
    assert!(f.toys.set_parent(
        child,
        anchor_id,
        &mut f.world,
        &mut f.waypoints,
        None,
        &mut f.server,
        1.0
    ));
    assert_eq!(f.tail(child, ToyKind::Text)[..4], anchor_id.to_le_bytes());
    // 180 degrees around Y flips the local +x offset, which the anchor doubles: 30 - 2 = 28.
    let (position, _, scale) = f.toys.world_pose(child, &f.world).unwrap();
    assert!((position[0] - 28.0).abs() < 1e-4, "{position:?}");
    assert!((position[1] - 5.0).abs() < 1e-4);
    assert!((position[2] + 10.0).abs() < 1e-4);
    assert!(scale.iter().all(|s| (s - 2.0).abs() < 1e-5), "{scale:?}");
    // An id that is neither a toy nor a spawned object is refused.
    assert!(!f.toys.set_parent(
        child,
        99999,
        &mut f.world,
        &mut f.waypoints,
        None,
        &mut f.server,
        2.0
    ));
}

#[test]
fn late_joiners_receive_the_current_initial_state() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    let parent = f.spawn(ToyKind::PrimitiveObject, &["PrimitiveObject", "Cube"], 0.0);
    let waypoint = f.spawn(ToyKind::Waypoint, &["Waypoint", "5", "5", "5"], 0.1);
    let camera = f.spawn(ToyKind::LczCamera, &["CameraLcz"], 0.2);
    let child = f.spawn(ToyKind::Text, &["Text", "late"], 0.3);
    assert!(f.toys.set_parent(
        child,
        parent,
        &mut f.world,
        &mut f.waypoints,
        None,
        &mut f.server,
        1.0
    ));
    assert!(f.toys.set_text(child, Some("updated"), &mut f.world));
    let _ = f.sent(1, 1.0);

    // A second client joins: every toy is replayed with its current initial state.
    f.server.on_connected(2, 2.0);
    f.world
        .add_player(&mut f.server, 2, NetObject::new(0, 2, vec![]), 2.0);
    let messages = f.sent(2, 2.0);
    let spawns: Vec<_> = messages
        .iter()
        .filter_map(|m| match m {
            Message::Spawn(s) => Some(s),
            _ => None,
        })
        .collect();
    for (net_id, kind, asset_id) in [
        (parent, ToyKind::PrimitiveObject, 1321952889u32),
        (waypoint, ToyKind::Waypoint, 3938583646),
        (camera, ToyKind::LczCamera, 2026969629),
        (child, ToyKind::Text, 162530276),
    ] {
        let spawn = spawns
            .iter()
            .find(|s| s.net_id == net_id)
            .expect("toy replayed");
        assert_eq!(spawn.asset_id, asset_id, "{}", kind.prefab());
        assert_eq!(spawn.scene_id, 0, "a prefab, not a scene object");
        // The payload equals the object's current initial serialization (parent id included).
        let object = f.world.get_mut(net_id).unwrap();
        let mut components: Vec<&mut dyn mirror_proto::component::Component> = object
            .components
            .iter_mut()
            .map(|c| &mut **c as &mut dyn mirror_proto::component::Component)
            .collect();
        let (_, observers) = serialize_server(&mut components, true, 2.0);
        assert_eq!(
            spawn.payload.as_deref(),
            Some(observers.as_slice()),
            "{}",
            kind.prefab()
        );
    }
    // The child's replayed tail names the parent; the waypoint's names its id; the camera's
    // its sync id (map interactables + 1).
    let child_spawn = spawns.iter().find(|s| s.net_id == child).unwrap();
    let payload = child_spawn.payload.as_ref().unwrap();
    assert!(
        payload.windows(4).any(|w| w == parent.to_le_bytes()),
        "the parent id is in the initial state"
    );
    assert_eq!(f.tail(waypoint, ToyKind::Waypoint)[4], 1);
    assert_eq!(
        f.tail(camera, ToyKind::LczCamera)[4..6],
        101u16.to_le_bytes()
    );
}

#[test]
fn speaker_audio_goes_to_ready_clients_as_audio_messages() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let schema = Arc::new(sl_proto::Schema::load(&root.join("schema/schema.json")).unwrap());
    let factory = PlayerFactory::new(schema, &f.templates, PlayerConfig::default(), 0).unwrap();
    let mut players = Players::new(factory, "salt".into());
    players
        .spawn_host(&mut f.world, &mut f.server, 0.0)
        .unwrap();
    f.server.on_connected(3, 0.0);
    players
        .on_add_player(&mut f.world, &mut f.server, 3, 0.0)
        .unwrap();

    let speaker = f.spawn(ToyKind::Speaker, &["Speaker"], 1.0);
    assert!(f.toys.set_speaker_controller(speaker, 9, &mut f.world));
    let opus = [0xABu8; 100];
    assert!(f.toys.send_audio(9, &opus, &players, &mut f.server, 2.0));
    // No speaker listens to channel 4.
    assert!(!f.toys.send_audio(4, &opus, &players, &mut f.server, 2.0));
    // Frames over 512 bytes or under 3 are refused.
    assert!(
        !f.toys
            .send_audio(9, &[0; 513], &players, &mut f.server, 2.0)
    );
    assert!(!f.toys.send_audio(9, &[0; 2], &players, &mut f.server, 2.0));

    f.server.flush(2.0);
    let mut found = 0;
    while let Some(t) = f.server.poll_transmit() {
        for m in unbatch(&t.data).unwrap().1 {
            let (id, payload) = unpack(m).unwrap();
            if id != message_id(AUDIO_MESSAGE) {
                continue;
            }
            assert_eq!(t.conn, 3, "only the remote client, not the host");
            let mut r = NetworkReader::new(payload);
            assert_eq!(r.read_u8().unwrap(), 9);
            assert_eq!(r.read_u16().unwrap(), 100);
            assert_eq!(r.read_bytes(100).unwrap(), &opus[..]);
            assert_eq!(r.remaining(), 0);
            found += 1;
        }
    }
    assert_eq!(found, 1);
}

#[test]
fn session_clear_removes_every_toy_and_frees_waypoints() {
    let Some(mut f) = fixture() else {
        strict_fixture_missing!();
        return;
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let schema = Arc::new(sl_proto::Schema::load(&root.join("schema/schema.json")).unwrap());
    let mut rng = rand::thread_rng();
    let spawnpoints =
        sl_game::spawnpoints::RoleSpawnpoints::new(&[], &sl_mapgen::Facility::default(), &mut rng);
    let mut session = sl_game::session::Session::new(
        sl_game::session::SessionConfig::default(),
        schema,
        spawnpoints,
        Waypoints::default(),
        None,
        20,
    );
    session.set_admin_toy_templates(&f.templates, Some(0));
    let factory = PlayerFactory::new(
        Arc::new(sl_proto::Schema::load(&root.join("schema/schema.json")).unwrap()),
        &f.templates,
        PlayerConfig::default(),
        0,
    )
    .unwrap();
    let mut players = Players::new(factory, "salt".into());
    players
        .spawn_host(&mut f.world, &mut f.server, 0.0)
        .unwrap();
    f.server.on_connected(1, 0.0);
    players
        .on_add_player(&mut f.world, &mut f.server, 1, 0.0)
        .unwrap();
    session.on_player_added(1);
    session.set_role(
        1,
        sl_game::roles::role::CLASS_D,
        &players,
        &mut f.world,
        &mut f.server,
        0.0,
        &mut rng,
    );
    let mut ids = Vec::new();
    for kind in [
        ToyKind::PrimitiveObject,
        ToyKind::Text,
        ToyKind::Waypoint,
        ToyKind::LightSource,
    ] {
        ids.push(
            session
                .spawn_admin_toy(1, kind, &[kind.prefab()], &mut f.world, &mut f.server, 1.0)
                .unwrap(),
        );
    }
    assert_eq!(session.admin_toy_ids().len(), 4);
    assert_eq!(
        session.clear_admin_toys(&mut f.world, &mut f.server, 2.0),
        4
    );
    assert!(session.admin_toy_ids().is_empty());
    for id in ids {
        assert!(f.world.get(id).is_none());
    }
    // The waypoint id is free again.
    assert_eq!(session.waypoints.claim_id(), Some(1));
}
