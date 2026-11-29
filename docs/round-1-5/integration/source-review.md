# Round 1.5 integration review — in progress

This is a checkpoint, not an acceptance report. The six source branches have been merged,
but their production behavior and the required validation and benchmarks remain under review.
Do not treat the merged branch as a verified server foundation.

## Findings requiring resolution

- SLForge dispatch can hold a mutable borrow of `MirrorServer`'s event bus while a managed
  callback calls `player_set_health`, which constructs a mutable reference to the same server.
  Owner-thread and callback-depth checks do not establish Rust aliasing safety. Nested service
  callbacks also need a separate aliasing review: `service_ctx` manufactures a mutable reference
  before entering managed code. These are source-review findings, not results of a dynamic UB test.
- `service_drain` stores a response on status 3 but does not consult the pending response on the
  next call: it drains the event queue again. An indistinguishable identical new request and
  retry also need an explicit protocol-level identity or another unambiguous contract.
- Profiling bounds retained samples but the per-thread registry retains finished thread entries
  until `collect_records`; arbitrary thread churn during a collection can still grow the registry.
- Before the local config change, automatic polling compared only modification time and length,
  so an equal-size rewrite with the same timestamp could not trigger reload. The integration
  branch compares observed contents as well; this adds file reads at the polling interval and
  needs an isolated performance measurement. A focused regression passed locally.
- MTU 11 caused an intermediate unsigned subtraction overflow in `max_message_size`, even
  though the final result is positive. A focused test failed before the arithmetic fix and passed
  afterward. This does not validate arbitrary small MTUs throughout the transport stack; those
  boundaries still require a separate audit.

The agent reports in the parent directory are historical reports for separate branches; their
test, smoke and benchmark results do not establish the state of this integration.
