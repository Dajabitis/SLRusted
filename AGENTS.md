# SLRusted — working rules for agents

Read [STATUS](STATUS.md), [PLAN](PLAN.md) and [Architecture](docs/ARCHITECTURE.md) first. Code, comments, commits and documentation are in English. The target is SCP:SL 15.0 Public Beta 2. Do not infer the checkout SHA from a copied worktree `.git` pointer or a report.

## Non-negotiable boundaries

- Preserve owner-thread architecture and accepted behaviour. No new project, broad refactor, global audit or speculative solver change. Do not reopen accepted cases without concrete evidence.
- Never commit game-derived `data/`, original DLLs/assets, decompiled source, private vectors/oracle dumps, secrets, cached keys or operator logs. No `git add -f` on private files. Cite original type/method names in comments but implement original Rust. Do not paste Central keys in code/logs.
- Do not use the official Central Server for testing without explicit authorized scope. Loopback Oracle, local fixtures and transport interop only. No weakening security for compatibility.
- Never launch the game client; owner operates it. Ask before killing processes, including server/VM. No main, tags, push or release replacement without permission.
- Use the existing compatible Cargo target and all CPU threads but two. Avoid duplicate targets and running simultaneous compilers. Keep worktrees isolated and prevent conflicting edits. Python with `-I`.

## Evidence and implementation

- Check rules and values against matching installed Dedicated DLLs, schema, prefabs, animations and measured native behaviour. The game's code is in `Northwood.SCPSL.dll` of 15.0. Sources of older versions are not authoritative.
- Prefer extracted data to magic numbers. Use named `roles::role::*`, `inventory::item::*`, categories/team helpers, schema enum and protocol identifiers. If a value is a source constant, name the original definition. Never guess animation timing; inspect controller transitions/events.
- Reuse existing paths and helpers. Match code style and C# counterpart comments. Validate packet lengths, ranges, finite values and ownership; reject malformed input through the existing handler contract, no `unwrap` on client-controlled input or missing map lookups.
- Every behaviour fix gets a regression that fails before it. Use unit tests or real-data integration tests. Extractor changes require corresponding fresh data and tests. Do not weaken assertions, change tolerance to hide an error or generate expected results from the implementation under test.
- Optional missing fixtures may skip only when the test contract explicitly allows it; strict mode must fail for required missing fixtures. Report skipped/ignored/missing separately, not as PASS. Source review, successful compile, offline smoke, Oracle replay and original-client QA are different evidence levels.

## Verification

```sh
rustfmt --edition 2024 --config skip_children=true <changed files>
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

Format only the files you change, never the whole workspace with `cargo fmt --all`: it rewrites old code and makes changes from the original hard to merge. In `crates/sl-game/src/session.rs` and `crates/slrusted/src/main.rs` format only your own lines.

Use `SLRUSTED_STRICT_FIXTURES=1`, `SLRUSTED_TEST_DATA`, `SL_MANAGED` and host fixture variables where required. Changes that touch no code, such as `.md` files, need no build, Clippy or tests. For small changes run only the tests they affect. Run everything before a bigger release, on the exact candidate SHA. Record OS, command, fixture/version coverage, counts, errors and logs. See [Operations](docs/OPERATIONS.md).

## Documentation and commits

Update STATUS for changed evidence, PLAN only if priorities change, CLIENT_QA_REQUIRED for actual manual cases, CHANGELOG for meaningful milestones. Architecture and Operations are durable guides; avoid one report file per fix. Keep detailed raw data/logs privately and reference evidence by SHA, path and scenario. Preserve historical reports in a dated external archive. Do not promote old PASS or candidate descriptions to current fact.

Commit focused changes with a short imperative English subject and explanatory body when needed. No `Co-Authored-By` or other mention of an AI, and only the GitHub noreply address as author. Inspect actual staged paths. Documentation cleanup must not modify code, tests, generated data, manifests or build identity. Distinguish documentation commit from binary build SHA. Use the existing branch and worktree unless authorized to change them.
