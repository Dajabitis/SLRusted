# SLRusted — working rules for agents

Read [STATUS](STATUS.md), [PLAN](PLAN.md) and [Architecture](docs/ARCHITECTURE.md) first. Reply to the owner in Russian; code, comments, commits and README in English. Target the actual branch/version; 15.0 migration and Alpha 4 14.2.9 are separate. Do not infer the checkout SHA from a copied worktree `.git` pointer or a report.

## Non-negotiable boundaries

- Preserve owner-thread architecture and accepted behaviour. No new project, broad refactor, global audit or speculative solver change. Do not reopen accepted cases without concrete evidence.
- Never commit game-derived `data/`, original DLLs/assets, decompiled source, private vectors/oracle dumps, secrets, cached keys or operator logs. No `git add -f` on private files. Cite original type/method names in comments but implement original Rust. Do not paste Central keys in code/logs.
- Do not use the official Central Server for testing without explicit authorized scope. Loopback Oracle, local fixtures and transport interop only. No weakening security for compatibility.
- Never launch the game client; owner operates it. Ask before killing processes, including server/VM. No main, tags, push or release replacement without permission.
- Existing compatible Cargo target, `--jobs 2`, monitor D:. Avoid duplicate targets and running simultaneous compilers. Keep worktrees isolated and prevent conflicting edits. Python with `-I`.

## Evidence and implementation

- Check rules and values against matching installed Dedicated DLLs, schema, prefabs, animations and measured native behaviour. Current migration uses `Northwood.SCPSL.dll` 15.0; 14.2.9 uses `Assembly-CSharp.dll`. Older 14.2.8/14.1.3 sources are historical, not authoritative for 15.0.
- Prefer extracted data to magic numbers. Use named `roles::role::*`, `inventory::item::*`, categories/team helpers, schema enum and protocol identifiers. If a value is a source constant, name the original definition. Never guess animation timing; inspect controller transitions/events.
- Reuse existing paths and helpers. Match code style and C# counterpart comments. Validate packet lengths, ranges, finite values and ownership; reject malformed input through the existing handler contract, no `unwrap` on client-controlled input or missing map lookups.
- Every behaviour fix gets a regression that fails before it. Use unit tests or real-data integration tests. Extractor changes require corresponding fresh data and tests. Do not weaken assertions, change tolerance to hide an error or generate expected results from the implementation under test.
- Optional missing fixtures may skip only when the test contract explicitly allows it; strict mode must fail for required missing fixtures. Report skipped/ignored/missing separately, not as PASS. Source review, successful compile, offline smoke, Oracle replay and original-client QA are different evidence levels.

## Verification

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --jobs 2 -- -D warnings
cargo test --locked --workspace --jobs 2
```

Use `SLRUSTED_STRICT_FIXTURES=1`, `SLRUSTED_TEST_DATA`, `SL_MANAGED` and host fixture variables where required. During development rerun affected tests, then run the full selected release gate on the exact candidate SHA. Record OS, command, fixture/version coverage, counts, errors and logs. See [Operations](docs/OPERATIONS.md).

## Documentation and commits

Update STATUS for changed evidence, PLAN only if priorities change, CLIENT_QA_REQUIRED for actual manual cases, CHANGELOG for meaningful milestones. Architecture and Operations are durable guides; avoid one report file per fix. Keep detailed raw data/logs privately and reference evidence by SHA, path and scenario. Preserve historical reports in a dated external archive. Do not promote old PASS or candidate descriptions to current fact.

Commit focused changes with a short imperative English subject and explanatory body when needed. Inspect actual staged paths. Documentation cleanup must not modify code, tests, generated data, manifests or build identity. Distinguish documentation commit from binary build SHA. Use the existing branch and worktree unless authorized to change them.
