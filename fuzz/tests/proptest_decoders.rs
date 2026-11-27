//! Property-based fuzzing of the wire decoders. Each property feeds arbitrary bytes and
//! asserts the decoder never panics and never accepts a malformed payload as valid.
//!
//! Run with: cargo test -p sl-fuzz --test proptest_decoders
//! Increase cases: PROPTEST_CASES=10000 cargo test -p sl-fuzz --test proptest_decoders

use proptest::prelude::*;
use sl_fuzz::*;

mod support;

proptest! {
    #![proptest_config(support::config(2048))]

    #[test]
    fn mirror_reader_never_panics(data in proptest::collection::vec(any::<u8>(), 0..256)) {
        fuzz_mirror_reader(&data);
    }

    #[test]
    fn mirror_message_never_panics(data in proptest::collection::vec(any::<u8>(), 0..256)) {
        fuzz_mirror_message(&data);
    }

    #[test]
    fn unbatch_never_panics(data in proptest::collection::vec(any::<u8>(), 0..256)) {
        fuzz_unbatch(&data);
    }

    #[test]
    fn litenet_packet_never_panics(data in proptest::collection::vec(any::<u8>(), 0..64)) {
        fuzz_litenet_packet(&data);
    }

    #[test]
    fn litenet_data_reader_never_panics(data in proptest::collection::vec(any::<u8>(), 0..128)) {
        fuzz_litenet_data_reader(&data);
    }

    #[test]
    fn litenet_host_receive_never_panics(data in proptest::collection::vec(any::<u8>(), 0..128)) {
        fuzz_litenet_host_receive(&data);
    }

    #[test]
    fn litenet_host_sequence_never_panics(packets in proptest::collection::vec(proptest::collection::vec(any::<u8>(), 0..128), 0..12)) {
        fuzz_litenet_host_sequence(&packets);
    }

    #[test]
    fn role_sync_never_panics(data in proptest::collection::vec(any::<u8>(), 0..64)) {
        fuzz_role_sync(&data);
    }

    #[test]
    fn stat_never_panics(data in proptest::collection::vec(any::<u8>(), 0..32)) {
        fuzz_stat(&data);
    }

    #[test]
    fn sss_pack_never_panics(data in proptest::collection::vec(any::<u8>(), 0..256)) {
        fuzz_sss_pack(&data);
    }

    #[test]
    fn subroutine_never_panics(data in proptest::collection::vec(any::<u8>(), 0..128)) {
        fuzz_subroutine(&data);
    }

    #[test]
    fn fpc_sync_never_panics(data in proptest::collection::vec(any::<u8>(), 0..32)) {
        fuzz_fpc_sync(&data);
    }

    #[test]
    fn relative_position_never_panics(data in proptest::collection::vec(any::<u8>(), 0..16)) {
        fuzz_relative_position(&data);
    }

    #[test]
    fn sss_response_never_panics(data in proptest::collection::vec(any::<u8>(), 0..64)) {
        fuzz_sss_response(&data);
    }

    #[test]
    fn mirror_server_on_data_never_panics(data in proptest::collection::vec(any::<u8>(), 0..256)) {
        fuzz_mirror_server_on_data(&data);
    }

    #[test]
    fn varint_round_trips(value in any::<u64>()) {
        prop_assert!(fuzz_varint_roundtrip(value));
    }

    #[test]
    fn string_length_never_panics(data in proptest::collection::vec(any::<u8>(), 0..64)) {
        fuzz_string_length(&data);
    }

    #[test]
    fn truncated_strings_are_rejected(payload in proptest::collection::vec(any::<u8>(), 0..128)) {
        let mut data = ((payload.len() + 2) as u16).to_le_bytes().to_vec();
        data.extend_from_slice(&payload);
        prop_assert!(mirror_proto::NetworkReader::new(&data).read_string().is_err());
    }

    #[test]
    fn truncated_batches_disconnect(data in proptest::collection::vec(any::<u8>(), 0..8)) {
        let mut server = sl_net::MirrorServer::new(sl_net::ServerConfig::default());
        server.on_connected(1, 0.0);
        server.on_data(1, &data, 0.0);
        prop_assert!(server.poll_disconnect().is_some());
    }

    #[test]
    fn unregistered_message_ids_disconnect(id in any::<u16>(), payload in proptest::collection::vec(any::<u8>(), 0..128)) {
        let message = mirror_proto::pack(id, &payload);
        prop_assume!(matches!(mirror_proto::Message::decode(&message), Ok(None)));
        let mut batch = mirror_proto::Batcher::new(usize::MAX);
        batch.add_message(&message, 0.0);
        let mut server = sl_net::MirrorServer::new(sl_net::ServerConfig::default());
        server.on_connected(1, 0.0);
        server.on_data(1, &batch.take_batch().expect("one message"), 0.0);
        prop_assert!(server.poll_disconnect().is_some());
    }

    #[test]
    fn command_envelope_round_trips_and_rejects_truncation(
        net_id in any::<u32>(), component in any::<u8>(), hash in any::<u16>(),
        payload in proptest::collection::vec(any::<u8>(), 0..256)
    ) {
        let command = mirror_proto::Message::Command(mirror_proto::RemoteCall {
            net_id, component_index: component, function_hash: hash, payload,
        });
        let encoded = command.encode();
        prop_assert_eq!(mirror_proto::Message::decode(&encoded).unwrap(), Some(command));
        prop_assert!(mirror_proto::Message::decode(&encoded[..encoded.len() - 1]).is_err());
    }
}
