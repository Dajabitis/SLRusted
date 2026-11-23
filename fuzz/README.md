# Fuzz targets

Decoder fuzzing for SLRusted's wire formats. cargo-fuzz/libFuzzer requires a nightly
toolchain with a sanitizer-capable target; this Windows environment has only stable MSVC,
so the targets are **portable property-based tests (proptest)** plus **reproducible offline
corpus cases**. The same decoder entry points are exposed as `fuzz_*` functions in
`fuzz/src/lib.rs` so a cargo-fuzz harness can call them unchanged when nightly is available.

## Targets

| Function | Decoder | Checks |
|---|---|---|
| `fuzz_mirror_reader` | `mirror_proto::NetworkReader` primitives | no panic, bounded reads |
| `fuzz_mirror_message` | `Message::decode` | no panic on any id/payload |
| `fuzz_unbatch` | `unbatch` | malformed batches rejected |
| `fuzz_unpack` | `unpack` | short messages rejected |
| `fuzz_litenet_packet` | `litenet::packet::verify` | header bounds |
| `fuzz_litenet_data_reader` | `litenet::DataReader` | preauth format reads |
| `fuzz_litenet_host_receive` | sans-IO `Host::receive` | no panic/hang on datagrams |
| `fuzz_bot_identity` | bot component/identity decoder (real schema) | safety byte, list mask, SyncVars |
| `fuzz_role_sync` | `RoleSyncInfo` | no panic |
| `fuzz_stat` | `StatMessage` | width per sync id |
| `fuzz_sss_pack` | `SSSEntriesPack` | type codes, trailing bytes |
| `fuzz_subroutine` | `SubroutineMessage` | length prefix bounds |
| `fuzz_fpc_sync` | `FpcSyncData` | flag bits |
| `fuzz_relative_position` | `RelativePosition` | waypoint 0 short form |
| `fuzz_sss_response` | `SSSClientResponse` | envelope length |
| `fuzz_mirror_server_on_data` | sans-IO `MirrorServer::on_data` | malformed → disconnect, not panic |
| `fuzz_varint_roundtrip` | varuint encode/decode | round-trip equality |
| `fuzz_string_length` | `read_string` | declared length vs payload |

## Running

```sh
# Property-based targets (2048 cases each by default):
cargo test -p sl-fuzz

# More cases:
PROPTEST_CASES=10000 cargo test -p sl-fuzz --test proptest_decoders

# Schema-aware targets (need data/schema + data/world; skip when absent):
cargo test -p sl-fuzz --test schema_decoders
```

## What is checked

- **Panic**: every target asserts the decoder returns instead of panicking.
- **Infinite loop / hang**: proptest's per-case timeout and the bounded readers catch these.
- **Integer overflow / excessive allocation / OOM**: `read_bytes_and_size` and `read_array_len`
  enforce `ALLOCATION_LIMIT`; over-long declared lengths are rejected (see the corpus tests).
- **Uncontrolled buffer growth**: the host/server targets drain events and transmits.
- **Accepting a corrupted message as valid**: length and trailing-byte checks; the regression
  corpus replays the exact payloads that exposed earlier decoder bugs.
- **Valid null misread**: `read_string(None)` and nullable reads are exercised.
- **Fragmentation**: `fuzz_litenet_host_receive` feeds fragment-flagged datagrams.

## Offline corpus

`fuzz/src/lib.rs` `CORPUS` holds hand-picked edge cases (empty, all-0xFF, varint boundaries,
fragment headers, truncated strings). These are the reproducible seeds a coverage-guided
fuzzer would start from; they contain no game data and are safe to commit.

## cargo-fuzz (when nightly is available)

```sh
rustup toolchain install nightly
cargo install cargo-fuzz
# Each fuzz_* function maps to a fuzz_target! that calls it with the libFuzzer bytes.
cargo fuzz run mirror_reader
```

All fuzzing runs against the local libraries only — never against public game servers or the
Central Server.