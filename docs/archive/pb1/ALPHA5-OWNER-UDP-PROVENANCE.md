# Alpha 5 owner UDP integration provenance

This local integration applies only the crate delta 0a555b02..5db2434c4404840a208b49fb27c8b34e6cbb3be6 over verified parity 80260e3a9911e62d6e82623a5d25c6e22c7b4a9c, descended from e2af5183610d52ca3a4276e11558b07c21c927bf. The equivalent prerequisite patches already in e2af5183 were not replayed. The applied main.rs hunks select bounded owner ingress for default gameplay and keep event credit through owner dispatch; the optional network worker branch is not made default.

Source-slice verification (not a combined RC run):
- 5db2434c, Linux: ordinary default game-owner constructor, real UDP in a loopback-only isolated namespace, 1/1; marker OWNER_UDP_GAME_DEFAULT_RELIABLE_OK. Test log SHA-256 D2C6CBBC4B3FEEEBA480CDF216E47A7CB7391C2E0DB9C3F771476902C02F9EE2.
- 44c484ca, Linux: isolated loopback with deliberately reduced ordinary budget for continuation and terminal cleanup, 1/1; marker OWNER_UDP_LOOPBACK_ORDINARY_OK. Test log SHA-256 2230E2E830D3D2D8377D8883390359E32C11D64771328D4454AE5C7C52F83977.
- 5db2434c, Windows x64: fresh compilation checks for default and optional network worker passed. This is not a Windows UDP runtime check.

No game/server/stock-client or Central Server execution is implied. The combined suite, Windows release artifact verification and original client acceptance are separate gates.

## Receive limits at 4b0e7de0

Source review only. The [historical limits](../../resource-limits.md) are not the
contract of the Alpha 5 gameplay driver.

### Default gameplay path

- [`main.rs`](../../../crates/slrusted/src/main.rs) uses `NetDriver::bind_game_owner`. Each
  `UdpHost::poll` permits 4,096 receive attempts by default (datagrams,
  resets and interruptions; WouldBlock ends the turn). This is not a TPS limit.
- [`channel.rs`](../../../crates/litenet/src/channel.rs) records a new reliable ACK only after the owner
  path retains a body or fragment. A gap without a funded prefix or a refused
  reservation leaves responsibility with the sender. An ACK is not proof of
  gameplay execution: Mirror validation, rate and scene rules still apply.
- `Config::owner_ingress_limits` sets 24,576 ordinary units and 105,905,584
  bytes shared across peers at the default six channels. Each admitted
  generation also has one MTU for progress and one MTU for a successor behind
  a funded fragment group. These are receive credits, not an RSS bound:
  application decoding, metadata, transmit queues and OS buffers are separate.
- `OrderedOwnerIngress::reserve_fragment_group` charges the bounded input
  extent, its assembly output and all descriptors before accepting a group.
  The group keeps its lease during assembly and publication. An incomplete
  group reaching the 10 s deadline causes a transport disconnect, not silent
  expiry on a live generation. Completed work drains before the owner close.
- `OwnerReceiveSchedule` rotates ready cursors. The owner callback retains
  its dispatch lease; the close barrier waits for the disconnect callback to
  release its receipt before the slot can admit its replacement. This does
  not prove throughput, equal quotas or latency under sustained load.

### Optional network thread

`network-thread-experiment` selects `ThreadTransport`, not the default owner
ledger. It uses `UdpHost::bind` and the legacy reassembler. The channel can
record its ACK before assembly; `Peer::expire_received_groups` removes expired
partials without itself closing the peer. Do not assume the same delivery
guarantee as the default path. The 8,192-message / 16 MiB queue defaults are
not hard process bounds: lifecycle/control events may exceed them to avoid
stranding an owner, and data overflow requests a peer disconnect.

### Evidence still needed

`netdriver_poll_witness.rs` uses in-memory transport. The two ignored tests
in `netdriver_owner_udp.rs` need an independently verified loopback-only
executor **before** binding. A runner flag alone is not isolation. Linux
loopback does not establish Windows Winsock behaviour, and owner-path
results do not cover the optional worker. Record platform, source and binary
identity, feature set and each actual outcome separately.
