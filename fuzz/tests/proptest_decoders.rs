//! Property-based fuzzing of the wire decoders. Each property feeds arbitrary bytes and
//! asserts the decoder never panics and never accepts a malformed payload as valid.
//!
//! Run with: cargo test -p sl-fuzz --test proptest_decoders
//! Increase cases: PROPTEST_CASES=10000 cargo test -p sl-fuzz --test proptest_decoders

use proptest::prelude::*;
use sl_fuzz::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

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
}
