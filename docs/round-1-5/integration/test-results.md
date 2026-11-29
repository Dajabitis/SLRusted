# Validation checkpoint

This is not final acceptance. The merged code was followed by two integration fixes; the
following commands were run on the resulting code unless otherwise stated.

| Check | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `cargo clippy --workspace --all-targets -- -D warnings` | Passed |
| `cargo test -p sl-config` | 39 passed, 0 ignored; doc tests: 0 |
| `cargo test -p sl-net` | 29 passed, 0 ignored; 1 doc test passed |
| `cargo test -p sl-profiling --all-targets --features profiling` | 34 passed, 0 ignored; other targets ran 0 tests |
| `cargo test -p sl-physics --features rapier-parallel` | 45 passed, 0 ignored; doc tests: 0 |
| `cargo check --workspace --all-targets --features slrusted/profiling,sl-physics/rapier-parallel` | Passed; compile check only |
| `cargo build --release -p slrusted` | Passed; SHA-256 of `slrusted.exe`: `b7a38e6fb83a4e579057db541f2e59eb1fbb9195d494bdf6010d079642449eeb` |
| `cargo test -p slforge-inprocess -- --test-threads=1`, with freshly built CLR fixture | 5 passed, 0 ignored; lifecycle log includes added/joined/leaving and three enable/disable pairs |
| `cargo test --workspace` | After both fixes: 1,477 passed, 1 ignored (`live_central_server_token_key`), 0 failed across 180 suites. The fixture environment was not set for this run. |
| Release server smoke without SLForge | Two separate offline loopback launches reached readiness and exited normally; no reconnect, plugin or persistent restart state was checked. |

The MTU 11 regression test was run before its fix and failed on unsigned subtraction overflow;
it passed afterward. The new config timestamp regression passed after its fix, but no red run
was recorded. Tests can conditionally return when locally extracted data or CLR fixtures are
missing; ordinary test totals do not expose every such return. Only `data/schema` and
`data/world` were copied locally for the workspace run, and neither is tracked by Git.

Not yet completed at final HEAD: combined feature tests,
SLForge server lifecycle/reconnect/shutdown smoke, client QA, and isolated
baseline-versus-integration benchmarks. See `source-review.md` for acceptance blockers.
