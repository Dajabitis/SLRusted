//! Encodings compared byte for byte with the game's own Mirror.dll
//! (`tests/fixtures/mirror_vectors.json`, from `tools/litenet-harness mirror-vectors`).

use mirror_proto::component::{
    ComponentState, ListChange, SyncList, SyncVars, serialize_component,
};
use mirror_proto::messages::SceneOperation;
use mirror_proto::{
    Batcher, Message, NetworkReader, NetworkWriter, RemoteCall, Spawn, message_id, pack, unbatch,
    unpack,
};

fn fixture() -> Option<serde_json::Value> {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mirror_vectors.json");
    if !path.exists() {
        eprintln!("skipped: generate local mirror_vectors.json using tools/litenet-harness");
        return None;
    }
    let data = std::fs::read_to_string(path).expect("read local mirror_vectors.json");
    Some(serde_json::from_str(&data).expect("regenerate invalid mirror_vectors.json"))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02X}")).collect()
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn var_ints_match_mirror() {
    let Some(f) = fixture() else { return };
    for (v, expected) in f["varuints"]
        .as_array()
        .unwrap()
        .iter()
        .zip(f["varuint_hex"].as_array().unwrap())
    {
        let v: u64 = v.as_str().unwrap().parse().unwrap();
        let mut w = NetworkWriter::new();
        w.write_var_u64(v);
        assert_eq!(
            hex(w.as_bytes()),
            expected.as_str().unwrap(),
            "var uint {v}"
        );
        assert_eq!(NetworkReader::new(w.as_bytes()).read_var_u64().unwrap(), v);
    }
    for (v, expected) in f["varints"]
        .as_array()
        .unwrap()
        .iter()
        .zip(f["varint_hex"].as_array().unwrap())
    {
        let v: i64 = v.as_str().unwrap().parse().unwrap();
        let mut w = NetworkWriter::new();
        w.write_var_i64(v);
        assert_eq!(hex(w.as_bytes()), expected.as_str().unwrap(), "var int {v}");
    }
}

#[test]
fn values_match_mirror() {
    let Some(f) = fixture() else { return };
    let mut w = NetworkWriter::new();
    w.write_string(None)
        .write_string(Some(""))
        .write_string(Some("zażółć 🙂"));
    w.write_bytes_and_size(None)
        .write_bytes_and_size(Some(&[]))
        .write_bytes_and_size(Some(&[1, 2, 3]));
    w.write_array_len(Some(2))
        .write_i32(7)
        .write_i32(-8)
        .write_array_len(None);
    w.write_nullable(false, |_| {}).write_nullable(true, |w| {
        w.write_i32(42);
    });
    w.write_vector3([1.5, -2.0, 3.25])
        .write_quaternion([0.1, 0.2, 0.3, 0.9])
        .write_color32([1, 2, 3, 4]);
    w.write_f64(1234.5678)
        .write_bool(true)
        .write_u64(0x0102030405060708);
    let expected = f["mixed_hex"].as_str().unwrap().to_owned();
    assert_eq!(hex(w.as_bytes()), expected);

    let bytes = unhex(&expected);
    let mut r = NetworkReader::new(&bytes);
    assert_eq!(r.read_string().unwrap(), None);
    assert_eq!(r.read_string().unwrap().as_deref(), Some(""));
    assert_eq!(r.read_string().unwrap().as_deref(), Some("zażółć 🙂"));
    assert_eq!(r.read_bytes_and_size().unwrap(), None);
    assert_eq!(r.read_bytes_and_size().unwrap(), Some(&[][..]));
    assert_eq!(r.read_bytes_and_size().unwrap(), Some(&[1u8, 2, 3][..]));
    assert_eq!(r.read_array_len().unwrap(), Some(2));
}

#[test]
fn batches_match_mirror() {
    let Some(f) = fixture() else { return };
    let mut b = Batcher::new(30);
    for i in 0..5u8 {
        b.add_message(&[i; 10], 1.5);
    }
    let ours: Vec<String> = std::iter::from_fn(|| b.take_batch())
        .map(|batch| hex(&batch))
        .collect();
    let theirs: Vec<String> = f["batches_hex"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect();
    assert_eq!(ours, theirs);
    let first = unhex(&theirs[0]);
    let (ts, messages) = unbatch(&first).unwrap();
    assert_eq!((ts, messages.len()), (1.5, 2));
}

#[test]
fn packed_message_matches_mirror() {
    let Some(f) = fixture() else { return };
    let mut payload = NetworkWriter::new();
    payload.write_f64(98.25);
    let packed = pack(message_id("Mirror.NetworkPingMessage"), payload.as_bytes());
    assert_eq!(hex(&packed), f["ping_hex"].as_str().unwrap());
    let (id, rest) = unpack(&packed).unwrap();
    assert_eq!(id, message_id("Mirror.NetworkPingMessage"));
    assert_eq!(rest, payload.as_bytes());
}

fn primitive_toy() -> ComponentState {
    let enc = |f: &dyn Fn(&mut NetworkWriter)| {
        let mut w = NetworkWriter::new();
        f(&mut w);
        w.into_bytes()
    };
    let values = vec![
        enc(&|w| {
            w.write_vector3([1.0, 2.0, 3.0]);
        }),
        enc(&|w| {
            w.write_quaternion([0.0, 0.0, 0.0, 1.0]);
        }),
        enc(&|w| {
            w.write_vector3([1.0; 3]);
        }),
        vec![60],
        vec![1],
        enc(&|w| {
            w.write_i32(2); // PrimitiveType.Cylinder
        }),
        enc(&|w| {
            w.write_f32(0.5)
                .write_f32(0.25)
                .write_f32(1.0)
                .write_f32(1.0);
        }),
        vec![3],
    ];
    ComponentState::new(SyncVars::new(vec![5, 3], values), 0)
}

#[test]
fn component_state_matches_mirror() {
    let Some(f) = fixture() else { return };
    let mut toy = primitive_toy();
    let mut all = NetworkWriter::new();
    toy.sync_vars.serialize(&mut all, true);
    assert_eq!(hex(all.as_bytes()), f["toy_all_hex"].as_str().unwrap());

    // The game's SetSyncVarDirtyBit(2 | 0x40) marks Rotation and MaterialColor.
    toy.sync_vars.set_dirty_bits(2 | 0x40);
    let mut delta = NetworkWriter::new();
    serialize_component(&toy, &mut delta, false);
    assert_eq!(hex(delta.as_bytes()), f["toy_delta_hex"].as_str().unwrap());
}

#[test]
fn sync_list_matches_mirror() {
    let Some(f) = fixture() else { return };
    let s = |v: &str| {
        let mut w = NetworkWriter::new();
        w.write_string(Some(v));
        w.into_bytes()
    };
    let mut list = SyncList::default();
    list.apply(ListChange::Add(s("a")));
    list.apply(ListChange::Add(s("bc")));
    list.apply(ListChange::Insert(0, s("z")));
    list.apply(ListChange::RemoveAt(1));
    list.apply(ListChange::Set(0, s("y")));
    let (mut all, mut delta) = (NetworkWriter::new(), NetworkWriter::new());
    list.serialize_all(&mut all);
    list.serialize_delta(&mut delta);
    assert_eq!(hex(all.as_bytes()), f["list_all_hex"].as_str().unwrap());
    assert_eq!(hex(delta.as_bytes()), f["list_delta_hex"].as_str().unwrap());
    list.apply(ListChange::Clear);
    let mut cleared = NetworkWriter::new();
    list.serialize_delta(&mut cleared);
    assert_eq!(
        hex(cleared.as_bytes()),
        f["list_cleared_hex"].as_str().unwrap()
    );
}

#[test]
fn core_messages_match_mirror() {
    let Some(f) = fixture() else { return };
    let ours = [
        Message::Scene {
            scene_name: Some("Facility".into()),
            operation: SceneOperation::LoadAdditive,
            custom_handling: true,
        },
        Message::Spawn(Spawn {
            net_id: 77,
            is_local_player: true,
            is_owner: false,
            scene_id: 0x1122334455667788,
            asset_id: 0xDEADBEEF,
            position: [1.0, 2.0, 3.0],
            rotation: [0.0, 0.5, 0.0, 0.5],
            scale: [1.0; 3],
            payload: Some(vec![1, 2, 3]),
        }),
        Message::Rpc(RemoteCall {
            net_id: 5,
            component_index: 2,
            function_hash: 0xABCD,
            payload: vec![9],
        }),
        Message::ChangeOwner {
            net_id: 6,
            is_owner: true,
            is_local_player: false,
        },
        Message::EntityState {
            net_id: 8,
            payload: vec![],
        },
        Message::Ready,
        Message::ObjectDestroy { net_id: 99 },
    ];
    let theirs = f["packed_hex"].as_array().unwrap().clone();
    assert_eq!(ours.len(), theirs.len());
    for (m, t) in ours.iter().zip(theirs) {
        let t = t.as_str().unwrap();
        assert_eq!(hex(&m.encode()), t, "{}", m.type_name());
        assert_eq!(Message::decode(&unhex(t)).unwrap().as_ref(), Some(m));
    }
}
