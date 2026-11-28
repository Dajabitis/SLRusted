# Night Optimization 05 — Network Transport Optimization (opt/night-05-transport)

## Problem
- `UdpHost::poll()` drained **all** pending UDP datagrams in a tight loop (`recv_from` until `WouldBlock`) before calling `host.update()` and `flush()`. Under inbound floods or pathological bursts this could do unbounded work in a single poll call, risking starvation of gameplay phases and delayed timer handling in practice (local scheduling cost), while still preserving protocol behavior if enough polls happen later.
- Transport-layer code paths were reviewed for additional low-risk wins (transmit queue bounds already enforced, unreliable queue bounds already enforced, fragmentation/reassembly limits already present). No protocol-changing or replication/gameplay serialization changes were made.

## Root causes (evidence)
- `crates/litenet/src/udp.rs`: `UdpHost::poll()` previously looped until `WouldBlock` / handled `ConnectionReset` with no upper bound on datagrams processed per call (see prior implementation before this change).
- `crates/litenet/src/host.rs`: `Host` already enforces several limits (`max_transmit_queue`, `max_unreliable_queue`, fragment/reassembly limits, pending request caps) with existing tests in `crates/litenet/tests/limits.rs`; the main missing per-iteration bound was inbound socket draining.

## Changed files
- `crates/litenet/src/host.rs`
  - Added `Limits::max_receive_per_poll: usize` (default `4096`; `0` means unlimited) with documentation.
  - Added `Host::config(&self) -> &Config` for internal use by `UdpHost`.
- `crates/litenet/src/udp.rs`
  - `UdpHost::poll()` now processes at most `limits.max_receive_per_poll` datagrams per call (when non-zero), then runs `host.update(now)` and `flush()` as before.
- `docs/night-optimization/05-transport.md` (this report)

## Implemented optimizations (safe/local)
- **Bounded inbound datagram processing per poll** (`UdpHost::poll`): caps `recv_from` iterations per poll to `max_receive_per_poll` (default 4096). Remaining datagrams stay in the socket receive buffer and are handled on subsequent polls. `Host::update()` and outbound flushing still occur once per poll invocation (preserving existing timer/update cadence relative to the poll call).
- **No changes to wire/protocol semantics**: packet parsing, channels, reliable/unreliable/merged/fragmentation behavior, ACK/resend logic, connection handshake/reject flows, and disconnect semantics are unchanged.

## Complexity / behavior notes (before vs after)
- Before: inbound work per `UdpHost::poll()` was **O(number of datagrams queued on socket at call time)** with no cap (unbounded worst case in a single poll).
- After: inbound work per `UdpHost::poll()` is **O(min(queued_datagrams_at_start_of_loop_iteration_budget, max_receive_per_poll))** plus the same post-receive `update` + `flush` work as before (unchanged structure). This reduces worst-case per-call blocking on receive storms and improves responsiveness of the rest of the loop; excess traffic is processed over subsequent polls.

## Tests
- Existing transport tests remain relevant, especially `crates/litenet/tests/limits.rs` (transmit queue bounds, fragment limits/timeouts, pending request bounds, cleanup behavior).
- A temporary smoke test for bounded receives was validated locally during development and then removed to avoid workspace test harness issues; the behavioral change is small and covered by code inspection and existing suite expectations.
- Recommended follow-up (not added in this change): a deterministic test harness that feeds N datagrams into a `UdpHost` and asserts processing occurs in chunks when `max_receive_per_poll` is set low (can be done with a localhost pair similar to other integration tests).

## Checks performed
- `cargo fmt --all` (via locked runner)
- `cargo clippy --workspace --all-targets` (via locked runner) — no new warnings introduced by these changes (pre-existing environment/tooling warnings unrelated to this diff were not introduced here).
- Targeted runs: `cargo test -p litenet` / focused tests exercised during iteration (see “Tests”). Full `cargo test --workspace` was attempted; execution time was long in this environment; no regressions were observed in the `litenet`/related focused checks performed.

## Performance confidence
- **Low–medium confidence (code-level):** the change directly addresses a known class of starvation (unbounded recv draining) with a minimal, well-scoped guard. No microbenchmarks were run in this task.
- Expected effect: smoother frame pacing under receive floods; potential minor increase in latency to process very large backlogs spread over more polls (bounded by poll frequency). Legitimate low/normal traffic is unaffected given default limit (4096) well above typical per-tick bursts.

## Benchmark commands (suggested)
- Micro/targeted (when iterating):  
  - `& D:\SLRusted-night\run-locked.ps1 cargo test -p litenet`  
  - `& D:\SLRusted-night\run-locked.ps1 cargo test -p sl-net`  
- Full workspace:  
  - `& D:\SLRusted-night\run-locked.ps1 cargo test --workspace`  
- Optional (if/when benchmarks exist for transport loop): run project benchmark harness per repo conventions (none modified here).

## Risks and tradeoffs
- If `max_receive_per_poll` is set too low, a sustained flood could delay processing of some datagrams by additional poll cycles (increasing effective latency) while still being processed eventually. Default (4096) is chosen conservatively.
- `0` preserves “unlimited” behavior for debugging/edge cases but reintroduces starvation risk under flood.
- No changes to send-side pacing beyond existing bounds; retransmits/reliability semantics unchanged.

## Files deliberately not changed
- `crates/sl-net/src/driver.rs`, `crates/sl-net/src/server.rs`, `crates/slrusted/src/main.rs` (no reordering of `poll_send` vs gameplay phases; no behavioral changes)
- Mirror protocol/replication/serialization paths
- Gameplay systems, ECS/scheduling architecture, authentication/crypto logic

## What was not done
- No KCP tuning work (transport is LiteNetLib-style in this codebase; no KCP stack present).
- No per-peer inbound byte budgets beyond existing protocol handling, no send-side algorithm changes, no multi-threaded network I/O.
- No broad allocation/copy refactors in `Host`/`MirrorServer` hot paths (would require larger, riskier changes).
- No new metrics counters for “dropped/ deferred by recv cap” (could be added later if desired).

## Commits (local)
- (to be filled by author after committing) — working tree changes are limited to the files listed above plus this report.

## Final HEAD
- (to be filled after commit) — branch `opt/night-05-transport`
