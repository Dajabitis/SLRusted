# Property-based decoder tests

`sl-fuzz` uses stable Rust and proptest, plus a small synthetic regression corpus. Each
`NetworkReader` and LiteNetLib `DataReader` operation receives the input from offset zero.
The suite also checks truncated strings/batches, unregistered message IDs, Command envelope
round trips, and bounded sequences sent to one sans-I/O LiteNetLib host.

```powershell
cargo test -p sl-fuzz

# Established LiteNetLib peers, fragmented messages, loss and reordering.
cargo test -p litenet --test loopback fragmented_messages_survive_loss_reorder_and_duplicates

# Override the fixed default seed and case count for a reproducible alternative run.
$env:PROPTEST_CASES = '10000'
$env:PROPTEST_RNG_SEED = '12345'
cargo test -p sl-fuzz --test proptest_decoders

# Optional local schema-aware checks; no data is written to this directory.
$env:SLRUSTED_TEST_DATA = 'D:/path/to/private/data'
$env:PROPTEST_CASES = '128'
cargo test -p sl-fuzz --test schema_decoders -- --nocapture
```

Without `PROPTEST_CASES`, the decoder properties use 2048 cases each, and the schema
property uses 512. Without `PROPTEST_RNG_SEED`, a fixed seed is used. Proptest persists
minimized failures beside the test source as `.proptest-regressions` files; inspect each
failure before committing and keep only synthetic inputs without game-derived or sensitive
data. Missing default data skips schema-aware tests; an explicitly specified invalid data
path fails rather than silently skipping.

The tests cover the inputs generated in that run, not all inputs. They do not prove the
absence of hangs, OOM or excessive allocation; proptest cannot interrupt a stuck decoder in
the same process. Use a bounded external process timeout for fuzz jobs. The raw datagram
sequences do not guarantee an established peer or valid fragmented message. The separate
LiteNetLib property establishes two synthetic peers and checks fragmented reliable messages
in both directions under reproducible simulated loss, reordering and duplicates; it uses 64
cases by default and honors the same case-count and seed environment variables. The Command
property tests only the Mirror envelope, not every gameplay handler, ownership check or RPC.
There are currently no `cargo-fuzz`/libFuzzer targets in this repository; the exported
functions can serve as building blocks for them.
