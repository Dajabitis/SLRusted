> **Historical reference — not current acceptance.** Kept at this path because source code or tooling refers to it. Version-specific claims and measurements apply only to the original recorded run. See [current status](../STATUS.md) and [documentation index](HISTORY.md).

> **Alpha 5:** The sparse fragment storage, expiry without disconnect, immediate
> owner cleanup and unbounded receive loop described below are historical.
> See [owner UDP and worker limits](archive/pb1/ALPHA5-OWNER-UDP-PROVENANCE.md#receive-limits-at-4b0e7de0)
> for the current paths and the limits of the evidence.

# Network resource limits

SLRusted enforces defensive resource limits, some stricter than the original transport. The
defaults are engineering choices, not proven maxima for every legitimate client. In particular,
the reassembly cap is below the wire maximum and a long stall can trigger queue or timeout
limits. This document records the historical original-server audit, current limits and tests;
broader client and loss testing is still required.

All limits are compile-time defaults in `litenet::Limits`, `sl_net::ServerConfig` and
`sl_auth::PreauthConfig`. They are not yet exposed in `slrusted.toml`; production compatibility
under all workloads is unverified. Where a limit drops data it increments a metric (see
[observability](observability.md)) rather than logging per packet.

## Original behavior (decompiled 14.2.9)

Checked against `LiteNetLib.LiteNetPeer`, `LiteNetLib.LiteNetManager`,
`LiteNetLib.NetConstants` and `CustomLiteNetLib4MirrorTransport`:

- **Fragment assemblies**: `_holdedFragments` is capped at `32 * ChannelsCount * 2`
  (384 with 6 channels). There is **no TTL** — an incomplete assembly lives until the peer
  disconnects. Reassembled size is bounded only by `MaxFragmentsCount * (MTU - 10)` ≈ 66 MB.
- **Pending connection requests**: `_requestsDict` has **no cap and no TTL**; an entry lives
  until it is accepted or rejected.
- **Unreliable send queue**: `_unreliableChannel` grows by doubling with **no bound**.
- **Message rate**: Mirror has **no per-connection message rate limit**. The Remote Admin
  "commands" rate limit (150 per 3 s) is the only rate guard, and it is already ported.
- **Preauth challenges**: `challenges` has a TTL (8 s, cleaned every 4 s) and per-IP/user
  rate limits, but **no cap on the number of live challenges**. `SuppressIssued` only
  suppresses the log line, not the challenge itself.

## Limits added

### `litenet::Limits`

| Limit | Default | Original | Justification |
|---|---|---|---|
| `max_reassembled_size` | 8 MiB | ~66 MB (wire max) | Above the tested 400 KiB message, but below the wire maximum; the largest legitimate payload has not been proven. Over it, the assembly is freed and the message dropped. |
| `fragment_timeout_ms` | 10 000 | none | A reliable sender resends missing parts within ~`resend_delay` (tens of ms). 10 s is generous; a peer that stops mid-message cannot pin memory. |
| `max_pending_requests` | 4096 | none | Preauth answers each request in well under a ms. 4096 covers a join storm far beyond the slot count. Over it, new requests are refused (the sender retries). |
| `pending_request_timeout_ms` | 10 000 | none | An unanswered request (e.g. preauth ignored it) is freed after 10 s. |
| `max_transmit_queue` | 65 536 datagrams | none | The send tick drains every frame. 65 536 datagrams (~64 MB) is far beyond a full server's per-tick output. Over it, datagrams are dropped; reliable data recovers on the next resend. |
| `max_unreliable_queue` | 4096 per peer | none | Unreliable data (movement, voice) is superseded by the next packet. Over the bound the oldest backlog is dropped. |

The fragment-assembly count cap (`32 * channels * 2`) is kept exactly as the original.
Incomplete assemblies now allocate entries only for fragments actually received, rather than
reserving one slot for every declared part on the first packet. This leaves the existing wire
and size limits unchanged. Metadata can still grow with the number of fragments and peers;
the change is not a proof of a global memory bound.

### `sl_net::ServerConfig::message_rate_limit`

- **Default**: 4096 game messages/second per connection, token bucket with a one-second burst.
- **Original**: none.
- **Justification**: 4096 is an engineering threshold. Sustained real-client traffic and
  catch-up bursts have not been exhaustively measured.
- **Behavior over the limit**: the message is **dropped, never disconnected** — a lagging
  client catching up must not be kicked. Mirror's own protocol (ping/pong/ready/time
  snapshot) is exempt. `0` disables the guard (matches the original).

### `sl_auth::PreauthConfig::max_challenges`

- **Default**: 8192 live challenges.
- **Original**: none (only the 8 s TTL and per-IP/user rate limits).
- **Justification**: the per-IP rate limit already caps one address to one challenge per
  window; 8192 covers thousands of distinct addresses joining inside the 8 s window. Over
  it, new challenges are refused (`Decision::Ignore`); the sender retries.

## Cleanup on disconnect

- `litenet`: a removed peer drops its channels, fragment assemblies and unreliable queue.
- `sl-net`: `on_disconnected` removes the connection (batchers, rate bucket).
- `sl-game`: `Session::on_disconnected`, `Players::on_disconnected`, `Authentication::
  on_disconnected`, `ServerRoles::on_disconnected` remove per-player state.
- `slrusted`: the "logged once" set (`seen`) is pruned of the disconnected connection's
  entries, so a long session with many reconnects does not accumulate them.

## Tests

- `crates/litenet/tests/limits.rs`: a 400 KB legitimate message reassembles; an oversized
  message is dropped and the connection survives; incomplete assemblies expire while the peer
  stays connected, and the gauge follows concurrent, completed and timed-out assemblies; pending
  requests, the transmit queue and the unreliable queue are bounded. Receive-generated
  protocol responses also obey the existing transmit cap and byte accounting.
- `crates/litenet/src/host.rs`: a first fragment declaring the maximum part count stores only
  the part actually received; out-of-order parts and duplicates still reconstruct the payload,
  and an invalid first part does not retain an empty assembly.
- `crates/sl-net/tests/rate_limit.rs`: a normal command rate passes; a flood is dropped
  without disconnect and the connection recovers; Mirror protocol is exempt; `0` disables
  the guard; game messages are guarded too.
- `crates/sl-auth/tests/challenge_cap.rs`: the challenge map is bounded and a fresh challenge
  is issued after the TTL cleanup.
- `crates/litenet/tests/interop.rs`: the real game's LiteNetLib still interoperates in both
  directions with the limits active (no false disconnects on legitimate traffic).

## What is deliberately NOT limited

- Tickrate, send rate and the gameplay simulation are unchanged.
- Authentication and anti-cheat decisions are unchanged; the guards only bound resource
  growth, they do not alter any accept/reject decision for a legitimate client.
- The Remote Admin command rate limit (150/3 s) is the game's own and is kept as-is.

## Remaining gaps

- `UdpHost::poll` drains datagrams until the socket would block; there is no explicit per-tick
  receive budget. The socket read buffer is `MAX_PACKET_SIZE * 2`, and behavior for oversized
  datagrams depends on the OS; this is not a proof of compatibility with every client packet.
- Reliable in-flight packets use a fixed window, but each reliable channel's outgoing queue is
  a `VecDeque` with no independent limit. Mirror's `Batcher` similarly holds completed batches
  without a separate RPC queue cap. Long-lived backpressure needs measurement and a compatible
  policy before adding thresholds.
- `World` has no independent maximum network-object count. Its memory depends on the scene and
  gameplay; no arbitrary maximum has been introduced.
- The current tests cover the listed synthetic limits, not official-client compatibility at
  every boundary, sustained queue growth, or every timeout and restart scenario.
