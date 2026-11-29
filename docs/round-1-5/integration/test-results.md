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
| `cargo check --workspace --all-targets --features slrusted/profiling,sl-physics/rapier-parallel` | Passed; compile check only |
| `cargo test --workspace` | Started before the two fixes; its output cannot establish final-HEAD validation. A repeat is required. |

The MTU 11 regression test was run before its fix and failed on unsigned subtraction overflow;
it passed afterward. The new config timestamp regression passed after its fix, but no red run
was recorded. Tests can conditionally return when locally extracted data or CLR fixtures are
missing; ordinary test totals do not expose every such return. Only `data/schema` and
`data/world` were copied locally for the workspace run, and neither is tracked by Git.

Not yet run at final HEAD: full workspace tests, separate and combined feature tests, release
build, actual CLR fixture and lifecycle/reconnect/shutdown smoke, client QA, and isolated
baseline-versus-integration benchmarks. See `source-review.md` for acceptance blockers.
