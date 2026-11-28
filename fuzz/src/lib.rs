//! Decoder fuzz targets for SLRusted's wire formats.
//!
//! cargo-fuzz/libFuzzer needs a nightly toolchain that is not available on this Windows
//! environment, so these are portable property-based targets (proptest) plus reproducible
//! offline corpus cases. Property tests exercise the targets with bounded inputs; they cannot
//! by themselves prove the absence of hangs, excessive allocation, or incorrect acceptance.
//!
//! The same functions are exposed as `fuzz_*` so a cargo-fuzz harness can call them directly
//! when a nightly toolchain is present (see fuzz/README.md).

/// Feeds bytes to a decoder. A `false` return is a clean rejection, not a failure.
pub fn fuzz_mirror_reader(data: &[u8]) -> bool {
    // Each decoder starts at offset zero, so earlier reads cannot consume its input.
    macro_rules! read {
        ($($method:ident),+ $(,)?) => {$({
            let _ = mirror_proto::NetworkReader::new(data).$method();
        })+};
    }
    read!(
        read_u8,
        read_i8,
        read_bool,
        read_u16,
        read_i16,
        read_u32,
        read_i32,
        read_u64,
        read_i64,
        read_f32,
        read_f64,
        read_var_u64,
        read_var_i64,
        read_string,
        read_bytes_and_size,
        read_array_len,
        read_vector2,
        read_vector3,
        read_quaternion,
        read_color32
    );
    true
}

/// A single Mirror message decode (id + payload). Must not panic on any bytes.
pub fn fuzz_mirror_message(data: &[u8]) -> bool {
    mirror_proto::Message::decode(data).is_ok()
}

/// Unbatching: a batch is a timestamp then var-length messages. Must reject malformed batches.
pub fn fuzz_unbatch(data: &[u8]) -> bool {
    mirror_proto::unbatch(data).is_ok()
}

/// Unpacking a message id.
pub fn fuzz_unpack(data: &[u8]) -> bool {
    mirror_proto::unpack(data).is_ok()
}

/// LiteNetLib packet verification on raw datagram bytes.
pub fn fuzz_litenet_packet(data: &[u8]) -> bool {
    litenet::packet::verify(data)
}

/// LiteNetLib DataReader (the preauth/connection-request format).
pub fn fuzz_litenet_data_reader(data: &[u8]) -> bool {
    macro_rules! read {
        ($($method:ident),+ $(,)?) => {$({
            let _ = litenet::DataReader::new(data).$method();
        })+};
    }
    read!(
        get_u8,
        get_bool,
        get_u16,
        get_i32,
        get_i64,
        get_string,
        get_bytes_with_length
    );
    true
}

/// Feed a bounded sequence into one host so later datagrams see earlier state.
pub fn fuzz_litenet_host_sequence(packets: &[Vec<u8>]) {
    let mut host = litenet::Host::new(litenet::Config::default());
    let addr = "127.0.0.1:9999".parse().expect("constant loopback address");
    let start = std::time::Instant::now();
    for (index, packet) in packets.iter().enumerate() {
        let now = start + std::time::Duration::from_millis(index as u64);
        host.receive(addr, packet, now);
        host.update(now);
        while host.poll_event().is_some() {}
        while host.poll_transmit().is_some() {}
    }
}

/// Feeds a datagram to a sans-IO LiteNetLib host; it must not panic or hang.
pub fn fuzz_litenet_host_receive(data: &[u8]) -> bool {
    let mut host = litenet::Host::new(litenet::Config::default());
    let addr: std::net::SocketAddr = "127.0.0.1:9999".parse().unwrap();
    host.receive(addr, data, std::time::Instant::now());
    // Drain events and transmits so nothing accumulates unbounded.
    while host.poll_event().is_some() {}
    while host.poll_transmit().is_some() {}
    true
}

/// The bot's component/identity decoder against a real schema (when available).
pub fn fuzz_bot_identity(
    schema: &sl_proto::Schema,
    behaviours: &[sl_proto::templates::BehaviourTemplate],
    data: &[u8],
    initial: bool,
) -> bool {
    sl_bot::decode::decode_identity(schema, data, behaviours, initial).is_ok()
}

/// RoleSyncInfo decode.
pub fn fuzz_role_sync(data: &[u8]) -> bool {
    sl_bot::decode::decode_role_sync(data, 0).is_ok()
}

/// StatMessage decode.
pub fn fuzz_stat(data: &[u8]) -> bool {
    sl_bot::decode::decode_stat(data).is_ok()
}

/// SSS entries pack decode.
pub fn fuzz_sss_pack(data: &[u8]) -> bool {
    sl_bot::decode::decode_entries_pack(data).is_ok()
}

/// SubroutineMessage decode.
pub fn fuzz_subroutine(data: &[u8]) -> bool {
    let mut r = mirror_proto::NetworkReader::new(data);
    sl_game::subroutines::SubroutineMessage::read(&mut r).is_ok()
}

/// FpcSyncData decode.
pub fn fuzz_fpc_sync(data: &[u8]) -> bool {
    let mut r = mirror_proto::NetworkReader::new(data);
    sl_game::fpc::SyncData::read(&mut r).is_ok()
}

/// RelativePosition decode.
pub fn fuzz_relative_position(data: &[u8]) -> bool {
    let mut r = mirror_proto::NetworkReader::new(data);
    sl_game::waypoints::RelativePosition::read(&mut r).is_ok()
}

/// SSSClientResponse envelope decode.
pub fn fuzz_sss_response(data: &[u8]) -> bool {
    sl_game::sss::ClientResponse::read(data).is_some()
}

/// The sans-IO Mirror server's on_data: a malformed batch must disconnect, not panic.
pub fn fuzz_mirror_server_on_data(data: &[u8]) -> bool {
    let mut server = sl_net::MirrorServer::new(sl_net::ServerConfig::default());
    server.on_connected(1, 0.0);
    server.on_data(1, data, 0.0);
    while server.poll_event().is_some() {}
    while server.poll_transmit().is_some() {}
    while server.poll_disconnect().is_some() {}
    true
}

/// A varint round-trip property: encode then decode must agree, and decode must never panic.
pub fn fuzz_varint_roundtrip(value: u64) -> bool {
    let mut w = mirror_proto::NetworkWriter::new();
    w.write_var_u64(value);
    let mut r = mirror_proto::NetworkReader::new(w.as_bytes());
    match r.read_var_u64() {
        Ok(v) => v == value && r.remaining() == 0,
        Err(_) => false,
    }
}

/// String length boundaries: a declared length larger than the payload must be rejected.
pub fn fuzz_string_length(data: &[u8]) -> bool {
    let mut r = mirror_proto::NetworkReader::new(data);
    // read_string must not allocate beyond the payload or the allocation limit.
    let _ = r.read_string();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Offline corpus: hand-picked edge cases that must not panic. These are the reproducible
    /// seeds a fuzzer would start from; kept in-repo (no game data).
    const CORPUS: &[&[u8]] = &[
        &[],
        &[0],
        &[0xFF],
        &[0xFF; 9],
        &[0xFF; 64],
        &[0x00; 8],
        &[0x01, 0x00, 0x00, 0x00],
        &[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF],
        b"\x00\x00",
        b"\x01\x00a",
        b"\xff\xff\xff\xff",
        &[0xFA, 0x08, 0x00, 0x10],
        &[0x80 | 1, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    ];

    #[test]
    fn corpus_never_panics() {
        for &data in CORPUS {
            fuzz_mirror_reader(data);
            fuzz_mirror_message(data);
            fuzz_unbatch(data);
            fuzz_unpack(data);
            fuzz_litenet_packet(data);
            fuzz_litenet_data_reader(data);
            fuzz_litenet_host_receive(data);
            fuzz_role_sync(data);
            fuzz_stat(data);
            fuzz_sss_pack(data);
            fuzz_subroutine(data);
            fuzz_fpc_sync(data);
            fuzz_relative_position(data);
            fuzz_sss_response(data);
            fuzz_mirror_server_on_data(data);
            fuzz_string_length(data);
        }
    }

    #[test]
    fn varint_boundaries_round_trip() {
        for v in [
            0u64,
            240,
            241,
            2287,
            2288,
            67823,
            67824,
            16_777_215,
            u64::MAX,
        ] {
            assert!(fuzz_varint_roundtrip(v), "varint {v}");
        }
    }

    #[test]
    fn truncated_string_is_rejected_not_accepted() {
        // Declares a 100-byte string but carries only 3 bytes.
        let data = [101u8, 0, b'a', b'b', b'c'];
        let mut r = mirror_proto::NetworkReader::new(&data);
        assert!(r.read_string().is_err());
    }

    #[test]
    fn over_long_bytes_and_size_is_rejected() {
        // Declares a length above the allocation limit.
        let mut w = mirror_proto::NetworkWriter::new();
        w.write_u32(u32::MAX);
        let mut r = mirror_proto::NetworkReader::new(w.as_bytes());
        assert!(r.read_bytes_and_size().is_err());
    }

    #[test]
    fn malformed_batch_disconnects_not_panics() {
        let mut server = sl_net::MirrorServer::new(sl_net::ServerConfig::default());
        server.on_connected(1, 0.0);
        server.on_data(1, &[0xFF; 3], 0.0);
        assert!(server.poll_disconnect().is_some());
    }
}
