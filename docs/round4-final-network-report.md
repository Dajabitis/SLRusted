# Round 4 final network investigation — checkpoint

Status: **incomplete; no performance or production acceptance**. The baseline is
`0139a9ad4de67efc4ae74797023452fbeb876fd6` on
`optimization/round4-final-network`. This is a source investigation, not a claim that the
requested independent network execution, pilots, or load matrix were completed.

## Existing execution and evidence

The game owner holds `Session`, `World`, `MirrorServer`, `NetDriver`, `UdpHost` and `Host`.
The outer loop calls `NetDriver::poll_receive`: `UdpHost::poll` drains a bounded number of
socket events, calls `Host::update` and flushes datagrams, then the owner handles transport
events and synchronously decides connection requests. Mirror events and game/plugin handlers
run on the owner. `poll_send` broadcasts packed states, moves each Mirror transmit into
`Host::send`, and flushes UDP. The loop separately flushes pending traffic; the existing clocks
and phase ordering are unchanged.

`Host` owns peers, retransmission and ACK state, fragmentation, event and datagram queues.
Reliable admission uses existing per-peer and global byte budgets; rejection in the driver
causes disconnect. IDs can be reused (`next_peer_id` consumes `free_ids`), so an asynchronous
command addressed solely by the present numeric ID could reach a later connection. A transport
thread also needs a request/decision handshake without transferring preauthentication, plugins,
Mirror lifecycle or mutable game state away from the owner. Shutdown and connection errors need
an ordered, bounded response protocol. These are engineering constraints, not evidence that a
thread cannot be made safe or fast.

`World::prepare_tick` reuses a visibility index only when both revision and active slot assignment
are unchanged; shared owner/observer serialization and packed caches already exist. FPC packet
preparation mutates per-recipient send state on the owner; its existing scoped executor has a
128-by-128 staging limit and returns ordered results before sending. `Session::on_voice` checks
current speaker and recipient state on the owner and caches a packed voice frame per resulting
channel for that invocation. Moving those checks to a worker or retaining a recipient list across
state changes needs an explicit validity contract.

The preceding [network report](round4-network-report.md) measured synthetic Mirror broadcast and
batch drain without UDP; its 100-recipient, stable-dirty production-stage p95 was 467 → 297 µs
across that earlier change, under reported competing load. Its loopback tests were correctness
smokes and not transport throughput measurements. The earlier packing experiment showed no
consistent win; those historical results cannot measure a new independent transport thread.
`Probe::NetPoll` includes receive, host update, flush, and owner-side transport event handling;
`Probe::NetSend` includes replication broadcast, transport admission and UDP flush. Neither
separately measures transport CPU or voice. See also [Round 3.5](round35-network-optimization.md)
and the [runtime contract](round4-runtime-contract.md).

## Candidate status and missing measurements

No candidate was implemented or benchmarked in this checkpoint. The independent transport thread,
limited socket-only split, voice changes and recipient-parallel preparation remain **unassessed**,
not rejected by a pilot. No CPU slot was reserved, no queue contract or new telemetry was added,
and the sequential mode and production defaults remain unchanged. The source review alone does
not establish that transport is cheap, that a new thread is unprofitable, or that the goal has
been met.

During the investigation another Cargo release build targeting
`D:/SLRusted-night/17-gameplay-parallelism-target` was active. It was not stopped, and no
comparative benchmark was run concurrently. No shared benchmark-lock agreement was established.
A clean worktree and baseline were verified at the start; the D: volume had approximately 148 GiB
free. The game client was not launched. No data, extracted assets, keys or other worktrees were
modified.

Before deciding a candidate, measure the current transport on independent loopback connections,
including owner CPU, frame and network phase percentiles, datagrams, bytes, delivery latency,
queue/backlog and memory. Add controlled loss, fragments, slow peers, churn, restart and
multi-speaker voice fixtures, and distinguish real sockets from synthetic recipients. Establish a
shared lock with the Gameplay work and reject contaminated samples. For any proposed split,
bound both queue entries and bytes, preserve reliable failure semantics, tag all connection work
with generations, account for the network thread in the shared CPU budget, and test lifecycle,
ordering and failure paths before a matched A/B pilot. A network thread would require genuine
per-thread CPU and queue latency/depth telemetry; occupancy wall time is not CPU time. The
Monitor contract and integration tests must be extended only for metrics actually measured.

No new release builds or local A/B numbers are claimed here; the limited loopback run is described below. The prior
integration checks are recorded in [the integration report](round4-integration-report.md); they
are not a substitute for validating a future implementation. Full workspace retesting of the
unchanged production baseline was intentionally not repeated. Client acceptance remains open.

## Preliminary 20-connection loopback baseline

After the competing Cargo processes had exited, one local `sl-bot load` run used the existing
Round 4 integration release executables, private extracted data, 20 independent loopback
connections, seed 12345, and a six-second steady-state window after all joins. No named Cargo,
`rustc` or `runtime_session` process was observed in the process snapshots during the run, but
there was no agreed lock or continuous background-load measurement. This is a preliminary smoke,
not an isolated baseline, candidate comparison, or 120/255 TPS result. No voice, controlled
loss, churn or restart was exercised.

All 20 joined and remained alive; there were zero bot poll failures, unexpected disconnects,
undecodable messages or duplicate spawns. The report recorded 112 preauthentication rejections
across startup; their cause was not investigated, so they should not be interpreted as clean
connection admission. During the six-second window, 360 game-tick samples had histogram bucket
upper bounds p50/p95/p99 of 2.896/4.096/4.096 ms; 3181 frame samples had upper bounds
0.04525/2.896/4.096 ms. The two endpoints recorded 20 active connections and 653 objects;
RSS was 175,730,688 → 176,087,040 bytes. Send queue samples were zero and queue-drop counter
was zero, which does not establish a queue high-water mark or reliable delivery. The report
records 202 ms until the player gauge returned to baseline, not a proof of memory recovery.

Raw local output: `D:/SLRusted-night/16-network-parallelism-target/baseline20/load-20.json`.
Command: `sl-bot load --data <private-data> --binary <integration-slrusted> --clients 20
--seconds 6 --metrics --report <baseline20>`. Executable SHA-256: server
`F648DB99138C431D96D12159BA28BC89A43B70BA8192EFB9C8C4B25C60988430`, bot
`5E5A6D179E502F07DD05ECCBF39CAF614BFE6C6C37B6E09C6DEAF99B368F86C7`. These existing artifacts
were not rebuilt in this worktree; the reported hashes identify the binaries, not their source
provenance. Network phase, CPU, delivered latency, retransmission and allocator measurements are
absent from this bot report.

## Integration

No production files were changed, and there is no candidate to merge or enable. Do not close
Round 4 on the basis of this checkpoint. Complete the missing baseline, correctness fixtures,
pilots and any accepted implementation before final integration. The report commit can be
identified with `git log -- docs/round4-final-network-report.md`; a Git commit cannot contain its
own hash.

## Experimental network-thread pilot (work in progress)

An opt-in `network-thread-experiment` candidate moves `UdpHost` and `Host` to a persistent
thread; the owner retains Mirror and gameplay. Bounded message/byte queues fail the transport
explicitly on overflow, commands use peer generations, and request decisions check the pending
request identity. One CPU slot is reserved. Prometheus receives queue, cumulative latency,
wall-work/wait and sampled thread CPU data. The feature is not accepted: shutdown/restart,
loss/retransmission, lifecycle ordering, queue saturation and Monitor integration require further
validation, and no production default changed.

One six-second loopback pair at 120 TPS used distinct loopback IPs and 20/100/200 real protocol
connections. Frame p95 bucket upper bounds in milliseconds (sequential → threaded) were
4.096 → 2.896, 8.192 → 4.096, and 23.168 → 11.584. Net-poll p95 was 0.724 → 0.002828,
2.896 → 0.008, and 8.192 → 0.016. At 200, game ticks sampled 403 → 678 in six seconds;
neither result establishes stable 120 TPS. These single fixed-order runs lack a benchmark lock,
continuous competing-load monitoring, repeated pairs, delivery-latency and full equivalence
checks. They are exploratory, not acceptance. Reports and executable hashes are under
`D:/SLRusted-night/16-network-parallelism-target/pilot/`.

The earlier 112 preauth rejects were not individually recorded. A new three-client same-IP
control recorded 12 reason-12 (`RateLimit`) rejections, matching the server count of 12; the
20-client distinct-IP pilot had zero. The bot now supports distinct local loopback addresses.
The original count remains unattributed, but the control demonstrates the shared-IP limitation.

Default workspace Clippy passed. Workspace tests with private data passed on rerun after placing
the test server at the path expected by the fixture; the first attempt failed because the server
binary was absent there. Targeted threaded tests and the 20-client UDP loopback suite passed.
Further required work includes 255 TPS, matched repeated pilots, loss and voice workloads,
feature-combination checks, and integration of queue/CPU telemetry into Monitor.

## Repeated 15-second loopback comparisons

At commit `64633e0`, existing saved sequential and experimental release binaries were run in
three alternating-order pairs for each of 20, 100 and 200 independent loopback connections at
120 and 255 configured TPS. There were no named Cargo/compiler/server/bot processes at the start
of each run; this was not continuous process or system CPU monitoring, so isolation is not
established. Each steady-state window was 15 seconds after clients joined. All runs reported all
clients connected without bot poll errors. Results below are ranges of per-run histogram bucket
upper bounds (milliseconds), not pooled exact percentiles.

| Connections | Target TPS | Sequential frame p95 | Threaded frame p95 | Sequential observed TPS | Threaded observed TPS |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 20 | 120 | 2.896 | 2.896 | 119.9–120.1 | 120.0 |
| 20 | 255 | 4.096–5.792 | 2.896 | 222.7–252.6 | 253.5–253.8 |
| 100 | 120 | 8.192 | 4.096 | 118.0–119.5 | 119.9–120.0 |
| 100 | 255 | 8.192–11.584 | 5.792 | 130.4–143.8 | 194.2–209.5 |
| 200 | 120 | 16.384 | 8.192 | 78.2–86.8 | 118.4–119.4 |
| 200 | 255 | 16.384 | 8.192 | 86.4–91.8 | 145.9–154.3 |

TPS here is game-tick histogram count divided by the recorded load window; it is not a full
input/output equivalence measure. Bot-observed counts do not cover every delivered message. The
Mirror sent counter varied across repeats (for example 100/120 threaded 362,680–515,545), and
the end snapshots sometimes contained queued command bytes or reliable backlog. Thus equal
useful work, delivery latency, complete draining, process/owner CPU, ACK/retransmit rates and
absence of deferred work are **not established**. Do not accept the candidate from these numbers.
The local JSON reports are `D:/SLRusted-night/16-network-parallelism-target/pilot/final-*`.

The existing opt-in threaded UDP connection-count stress test passed for 1, 20, 50, 64, 100 and
200 sockets, checking ordered reliable messages. A separate 20-client threaded run with a
32-second window reported three reconnects, two scene restarts, no bot poll errors and clean
server shutdown. These tests do not establish correctness under controlled loss or slow clients,
peer-ID reuse coverage, shutdown delivery, memory plateau or voice under load. In particular,
thread shutdown drains submitted commands into the transport but does not wait for outstanding
reliable acknowledgements. This remains an integration blocker for any claim of graceful delivery.
Voice and recipient-parallel replication were not newly measured or optimized; the prior packing
result is not evidence about a new candidate. Monitor UI and telemetry schema integration remain
open. No production acceptance or Round 4 closure is claimed.

## Bounded shutdown and loss test

Status: **EXPERIMENTAL_WITH_LIMITATIONS**. The experimental server's explicit shutdown first
flushes Mirror, then drains accepted commands and services transport ACKs and retransmission for
up to two seconds. It logs deadline expiry, remaining reliable queue charges, charges discarded
on peer teardown during the drain, and reliable commands rejected during the drain. These are
transport byte charges and command counts, not counts of undelivered application messages. An
unexpected error or panic is reported as an error; `Drop` still uses an immediate deadline rather
than guaranteeing delivery on abnormal exits. No delivery guarantee is claimed on forced exit.

New focused tests exercise a fragmented reliable message acknowledged before shutdown, a silent
receiver whose backlog remains at the deadline, and a UDP proxy dropping one channeled fragment
before successful reassembly. They do not prove all loss, duplicate, ordering, reconnect or
slow-client cases. Existing threaded `sl-net` tests and differential replication tests passed.
`cargo fmt --all --check`, default workspace strict Clippy, combined-feature strict Clippy,
workspace tests with local extracted data, and an experimental release build passed. A 20-client
loopback smoke passed; the server logged zero outstanding/discarded reliable charges at shutdown,
after bots disconnected. These checks do not prove memory plateau or full game-client behavior.

Voice routing and recipient-parallel preparation remain **EXPERIMENTAL_WITH_LIMITATIONS** as
investigations: no new multi-speaker load, candidate, or performance acceptance has been completed.
The existing sequential implementations remain in place; no claim that further optimization is
unprofitable is made. Network Thread Monitor integration, controlled slow-peer isolation,
deterministic end-to-end message accounting and latency, repeated post-change A/B, and full
shutdown behavior on errors remain open. The feature remains off by default and should not be
integrated as accepted until these gaps are closed.
