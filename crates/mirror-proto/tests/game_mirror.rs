//! Encodings compared byte for byte with the game's own Mirror.dll
//! (`tests/fixtures/mirror_vectors.json`, from `tools/litenet-harness mirror-vectors`).

use mirror_proto::{Batcher, NetworkReader, NetworkWriter, message_id, pack, unbatch, unpack};

fn fixture() -> serde_json::Value {
    serde_json::from_str(include_str!("fixtures/mirror_vectors.json")).unwrap()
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
    let f = fixture();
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
    let expected = fixture()["mixed_hex"].as_str().unwrap().to_owned();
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
    let mut b = Batcher::new(30);
    for i in 0..5u8 {
        b.add_message(&[i; 10], 1.5);
    }
    let ours: Vec<String> = std::iter::from_fn(|| b.take_batch())
        .map(|batch| hex(&batch))
        .collect();
    let theirs: Vec<String> = fixture()["batches_hex"]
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
    let mut payload = NetworkWriter::new();
    payload.write_f64(98.25);
    let packed = pack(message_id("Mirror.NetworkPingMessage"), payload.as_bytes());
    assert_eq!(hex(&packed), fixture()["ping_hex"].as_str().unwrap());
    let (id, rest) = unpack(&packed).unwrap();
    assert_eq!(id, message_id("Mirror.NetworkPingMessage"));
    assert_eq!(rest, payload.as_bytes());
}
