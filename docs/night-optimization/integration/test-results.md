# Validation results — integration work in progress

Tests below were run on Windows in `D:/SLRusted-new-main` using Rust 1.99.1,
with local `data/schema` and `data/world` present. They do not establish client
compatibility or eliminate the issues in `source-review.md`.

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | PASS |
| `cargo clippy --workspace --all-targets -- -D warnings` | PASS after fixing a redundant closure |
| `cargo test --workspace` | PASS: 1430 passed, 0 failed, 1 ignored across 178 suites |
| Ignored test | `live_central_server_token_key`, requires the real Central Server |
| Profiling feature, all targets | 17 library and 3 harness tests passed, including clock conversion and completed-thread record regressions |
| Rapier parallel feature | 38 library tests passed; zero-worker regression also passed with and without the feature |
| `sl-game --lib` after allocation merge | 462 passed |
| `sl-net --lib` after replication merge | 11 passed |
| `litenet --test limits` after transport merge | 10 passed; additional UDP burst regression passed separately |
| Data-dependent `config_hot_reload_during_an_active_round` | PASS with a real local server, including invalid configuration rejection |
| CLR in-process fixtures | PASS with rebuilt managed host and explicit environment; see `slforge-validation.md` |
| CLR fixture through real `Session` damage | PASS; not an official-client damage test |
| Feature Clippy | PASS for `slrusted/profiling` and `sl-physics/rapier-parallel` separately |
| Combined feature compilation | PASS for `profiling,sl-physics/rapier-parallel` |
| Default Release build | PASS; code commit `7f5a93ab8431e4126e113ed8b7d42c7e34a1d4c9`, SHA-256 `20327f88ef7471878300d273d9804ee0eec3ed4f4fd5ec856b39b2156c432f32`, built 2026-11-29 10:53:53 local time, Rust 1.99.1, default features, no RUSTFLAGS |
| Release smoke, SLForge disabled | PASS using the binary above |
| Release unified module smoke | PASS with embedded CLR and the binary above; managed example checks Rust/C# service paths and shutdown order |
| Corrected common replication workload | Builds and runs; checks nonzero observers, expected dirty-message counts and encoded bytes. Baseline comparison still pending. |

Workspace test totals follow the Rust test harness. Conditional early returns
are counted as passes by that harness; the default captured output does not
identify all of them. The prior 1399/0/1 result was from a different revision
and included conditional skips. The CLR runs above used explicit environment
variables and are not inferred from those default totals. Official client QA and
isolated performance comparison remain open.
